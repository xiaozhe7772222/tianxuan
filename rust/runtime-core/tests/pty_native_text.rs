use tianxuan_runtime_core::pty::{
    DecodeError, NativePtyTextReader, NativeRead, ReadinessConfig, SessionStatus, WaitReason,
    NATIVE_OUTPUT_CAPACITY, NATIVE_READ_BYTES,
};
use tianxuan_runtime_core::shell::{TerminalOutput, TerminalStream};

fn reader() -> NativePtyTextReader {
    NativePtyTextReader::new(ReadinessConfig::default(), 0)
}

fn out(text: &str) -> TerminalOutput {
    TerminalOutput {
        stream: TerminalStream::Stdout,
        text: text.into(),
    }
}

#[test]
fn native_text_path_is_stable_across_every_two_cut_partition() {
    let bytes = "天玄🚀\r\n\x1b[31m红\x1b[0m\x1b]133;D;7\x1b\\tx> ".as_bytes();
    for first in 0..=bytes.len() {
        for second in first..=bytes.len() {
            let mut r = reader();
            let mut text = String::new();
            for (i, part) in [&bytes[..first], &bytes[first..second], &bytes[second..]]
                .into_iter()
                .enumerate()
            {
                match r.read_result(part, part.len() as i32, i as i64).unwrap() {
                    NativeRead::Output(frame) => {
                        assert_eq!(frame.stream, TerminalStream::Stdout);
                        assert!(!frame.text.is_empty());
                        text.push_str(&frame.text);
                    }
                    NativeRead::NoOutput => (),
                    _ => panic!("unexpected EOF"),
                }
            }
            assert_eq!(text, "天玄🚀\n红tx> ", "cuts {first},{second}");
            assert!(r.snapshot().prompt_text_seen);
            assert_eq!(
                r.read_result(b"ignored", -1, 4).unwrap(),
                NativeRead::EndOfStream(None)
            );
        }
    }
}

#[test]
fn marker_only_is_delivered_to_readiness_without_a_spurious_output_event() {
    let mut r = reader();
    let marker = b"\x1b]133;D;0\x07";
    assert_eq!(
        r.read_result(marker, marker.len() as i32, 99).unwrap(),
        NativeRead::NoOutput
    );
    let snap = r.snapshot();
    assert!(snap.prompt_seen && !snap.prompt_text_seen);
    assert_eq!(snap.last_output_at, 99);
    assert_eq!(
        r.read_result(b"tx> ", 4, 120).unwrap(),
        NativeRead::Output(out("tx> "))
    );
    assert!(r.snapshot().prompt_text_seen);
    // No foreground probe, even after the exact-prompt interval.
    assert_eq!(r.readiness_state(SessionStatus::Running, 149), None);
    assert_eq!(
        r.readiness_state(SessionStatus::Running, 3599),
        Some(WaitReason::InferredIdle)
    );
    r.reset_readiness(4000);
    assert!(!r.snapshot().prompt_seen);
    assert_eq!(r.readiness_state(SessionStatus::Running, 4001), None);
}

#[test]
fn partial_read_zero_result_and_errors_do_not_consume_stale_suffix_or_pending_prefix() {
    assert_eq!(NATIVE_READ_BYTES, 8192);
    assert_eq!(NATIVE_OUTPUT_CAPACITY, 1024);
    let mut r = reader();
    let mut b = [0u8; NATIVE_READ_BYTES];
    b[..2].copy_from_slice(&[0xe5, 0xa4]);
    assert_eq!(r.read_result(&b, 2, 0).unwrap(), NativeRead::NoOutput);
    assert_eq!(
        r.read_result(b"not read", 0, 1).unwrap(),
        NativeRead::NoOutput
    );
    assert_eq!(r.read_result(&[], 1, 2), Err(DecodeError::LengthOutOfRange));
    assert_eq!(
        r.read_result(&[1; 8193], 8193, 3),
        Err(DecodeError::LengthOutOfRange)
    );
    assert_eq!(
        r.read_result(&[0xa9, b'x'], 1, 4).unwrap(),
        NativeRead::Output(out("天"))
    );
}

#[test]
fn eof_handles_pending_cr_and_partial_utf8_once_in_input_order() {
    let mut r = reader();
    assert_eq!(
        r.read_result(b"a\r\xf0\x9f", 4, 5).unwrap(),
        NativeRead::Output(out("a"))
    );
    assert_eq!(
        r.read_result(b"", -1, 6).unwrap(),
        NativeRead::EndOfStream(Some(out("\n�")))
    );
    assert_eq!(r.finish(), Err(DecodeError::AlreadyFinished));
    assert_eq!(r.read_result(b"x", 1, 7), Err(DecodeError::AlreadyFinished));
    assert_eq!(r.readiness_state(SessionStatus::Running, 8), None);
    assert_eq!(
        r.readiness_state(SessionStatus::Exited, 8),
        Some(WaitReason::SessionExit)
    );
}

#[test]
fn host_eof_drops_an_incomplete_escape_and_does_not_mix_readers() {
    let mut a = reader();
    let mut b = reader();
    assert_eq!(
        a.read_result(b"\x1b]title", 7, 0).unwrap(),
        NativeRead::NoOutput
    );
    assert_eq!(
        b.read_result(b"separate", 8, 0).unwrap(),
        NativeRead::Output(out("separate"))
    );
    assert_eq!(a.finish().unwrap(), NativeRead::EndOfStream(None));
    assert_eq!(b.read_result(b"\r", 1, 1).unwrap(), NativeRead::NoOutput);
    assert_eq!(
        b.finish().unwrap(),
        NativeRead::EndOfStream(Some(out("\n")))
    );
}

#[test]
fn stream_names_preserve_the_wire_labels_and_debug_does_not_echo_terminal_text() {
    assert_eq!(TerminalStream::Stdout.as_str(), "STDOUT");
    assert_eq!(TerminalStream::Stderr.as_str(), "STDERR");
    assert_eq!(TerminalStream::System.as_str(), "SYSTEM");
    let frame = NativeRead::Output(out("synthetic private text"));
    let debug = format!("{frame:?}");
    assert!(!debug.contains("synthetic private text"));
    assert!(debug.contains("text_bytes"));
}
