use tianxuan_runtime_core::pty::{
    controlled_shell_env, normalize_terminal_text, IncrementalUtf8Decoder, SanitizedChunk,
    TerminalSanitizer, BASH_PROMPT_COMMAND, BASH_PS1, CONTROLLED_PROMPT, PROMPT_MARKER_PREFIX,
};

const MARK: &str = "\x1b]133;D;0\x07";

#[test]
fn controlled_environment_keeps_the_exact_protocol_and_separates_session_data() {
    let session = "项目-$? 'a'\n";
    assert_eq!(PROMPT_MARKER_PREFIX, "133;D;");
    assert_eq!(CONTROLLED_PROMPT, "tx> ");
    assert_eq!(BASH_PS1, CONTROLLED_PROMPT);
    assert_eq!(
        BASH_PROMPT_COMMAND,
        r#"printf "\033]133;D;%s\007" "$?"; PS1='tx> '"#
    );
    assert_eq!(
        controlled_shell_env(session),
        [
            ("TERM", "dumb"),
            ("PAGER", "cat"),
            ("GIT_PAGER", "cat"),
            ("TIANXUAN_SHELL", "1"),
            ("TIANXUAN_SESSION_ID", session),
            ("PS1", "tx> "),
            ("PROMPT_COMMAND", BASH_PROMPT_COMMAND),
            ("BASH_SILENCE_DEPRECATION_WARNING", "1"),
        ]
    );
}

#[test]
fn decoded_stream_preserves_text_and_marker_at_every_byte_split() {
    let input = "开🚀\r\n\x1b[31m红\x1b[0m\x1b]0;title\x07\x1b7!\x1b8\x1b]133;D;7\x1b\\tx> ";
    let bytes = input.as_bytes();
    for split in 0..=bytes.len() {
        let mut d = IncrementalUtf8Decoder::new(bytes.len()).unwrap();
        let mut s = TerminalSanitizer::default();
        let mut text = String::new();
        let mut tail = String::new();
        let mut count = 0;
        for part in [&bytes[..split], &bytes[split..]] {
            let chunk = s.push(&d.decode(part, part.len()).unwrap());
            text.push_str(&chunk.text);
            count += usize::from(chunk.prompt);
            if let Some(t) = chunk.prompt_tail {
                tail.push_str(&t);
            }
        }
        assert_eq!(d.finish().unwrap(), "");
        assert_eq!(s.flush(), "");
        assert_eq!(text, "开🚀\n红!tx> ", "split={split}");
        assert_eq!(tail, CONTROLLED_PROMPT, "split={split}");
        assert_eq!(count, 1, "split={split}");
    }
}

#[test]
fn marker_prefix_is_exact_and_only_the_latest_marker_owns_the_tail() {
    let mut s = TerminalSanitizer::default();
    for invalid in ["\x1b]133;D\x07", "\x1b]133;A;0\x07", "\x1b]x133;D;0\x07"] {
        assert_eq!(s.push(invalid), SanitizedChunk::default());
    }
    let input = format!("a{MARK}old{MARK}\x1b[0mtx> \x07\r\n");
    assert_eq!(
        s.push(&input),
        SanitizedChunk {
            text: "aoldtx> \n".into(),
            prompt: true,
            prompt_tail: Some("tx> \x07\r\n".into()),
        }
    );
    assert_eq!(s.push("more").prompt_tail.as_deref(), Some("more"));
    assert_eq!(s.push("").prompt_tail.as_deref(), Some(""));
    assert_eq!(s.flush(), "");
    assert_eq!(s.push("after").prompt_tail, None);
}

#[test]
fn both_osc_terminators_finish_at_the_first_match() {
    let mut s = TerminalSanitizer::default();
    assert_eq!(s.push("a\x1b]title\x07b\x1b]title\x1b\\c").text, "abc");
    assert_eq!(s.push("d\x1b]one\x1b\\e\x07f").text, "def");
    assert_eq!(s.push("g\x1b]133;D;").text, "g");
    assert!(s.push("42\x07").prompt);
    assert!(!s.push("t").prompt);
    assert_eq!(s.push("x> ").prompt_tail.as_deref(), Some("x> "));
}

#[test]
fn handles_csi_limits_and_short_escapes_without_slicing_utf8_mid_scalar() {
    let mut s = TerminalSanitizer::default();
    assert_eq!(s.push("a\x1b[?25lb\x1b[1;99@c\x1b[0~d\x1b7e").text, "abcde");
    assert_eq!(s.push("\x1b").text, "");
    assert_eq!(s.push("中好").text, "好");
    assert_eq!(s.push("\x1b🚀z").text, "�z");
    assert_eq!(s.push("\x1b[31").text, "");
    assert_eq!(s.push("m🦀").text, "🦀");
}

#[test]
fn crlf_normalization_keeps_the_trailing_cr_until_another_chunk_or_eof() {
    let mut s = TerminalSanitizer::default();
    assert_eq!(normalize_terminal_text("\r\n\rx\x07\n"), "\n\nx\n");
    assert_eq!(s.push("a\r").text, "a");
    assert_eq!(s.push("").text, "");
    assert_eq!(s.push("\x1b[0m").text, "");
    assert_eq!(s.push("\nb\rc\r").text, "\nb\nc");
    assert_eq!(s.push("d\r\r").text, "\nd\n");
    assert_eq!(s.flush(), "\n");
    assert_eq!(s.flush(), "");
}

#[test]
fn overlong_csi_is_discarded_through_its_final_byte_and_then_recovers() {
    let mut s = TerminalSanitizer::new(4);
    assert_eq!(s.push("a\x1b[123").text, "a");
    assert_eq!(s.push("456;").text, "");
    assert_eq!(s.push("78mback").text, "back");
    let mut tiny = TerminalSanitizer::new(0);
    assert_eq!(tiny.push("\x1b").text, "");
    assert_eq!(tiny.push("Aok").text, "ok");
}

#[test]
fn oversized_incomplete_osc_uses_utf8_byte_budget_and_does_not_publish_markers() {
    let mut s = TerminalSanitizer::new(10);
    assert_eq!(s.push("\x1b]133;D;天"), SanitizedChunk::default()); // 11 bytes, 9 scalars
    assert_eq!(
        s.push("untrusted\x07back"),
        SanitizedChunk {
            text: "back".into(),
            ..SanitizedChunk::default()
        }
    );
    let mut exact = TerminalSanitizer::new(11);
    assert_eq!(exact.push("\x1b]133;D;天"), SanitizedChunk::default());
    assert!(exact.push("\x07tx> ").prompt);
    // The budget applies to pending fragments, not complete sequences in one read.
    assert!(s.push("\x1b]133;D;大于十字节\x07").prompt);
}

#[test]
fn oversized_osc_survives_string_terminator_split_even_at_overflow_and_empty_reads() {
    for pieces in [
        vec!["\x1b]huge\x1b", "", "\\back"],
        vec!["\x1b]huge", "title\x1b", "", "\\back"],
        vec!["\x1b]huge", "\x1bno", "\x1b\\back"],
        vec!["\x1b]huge", "title", "\x07back"],
    ] {
        let mut s = TerminalSanitizer::new(3);
        let text: String = pieces.into_iter().map(|p| s.push(p).text).collect();
        assert_eq!(text, "back");
    }
}

#[test]
fn flush_clears_pending_discard_and_marker_state() {
    for size in [1, 8192] {
        for unfinished in ["\x1b", "\x1b[99;", "\x1b]133;D;0"] {
            let mut s = TerminalSanitizer::new(size);
            assert!(s.push(MARK).prompt);
            assert_eq!(s.push(&format!("ok\r{unfinished}")).text, "ok");
            assert_eq!(s.flush(), "\n");
            assert_eq!(
                s.push("next"),
                SanitizedChunk {
                    text: "next".into(),
                    ..SanitizedChunk::default()
                }
            );
        }
    }
}
