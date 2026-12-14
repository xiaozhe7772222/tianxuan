use std::fmt::Write;
use tianxuan_agent_core::provider_sse::audit::{audit, End, FrameKind, Issue, Protocol};

const CHAT: &str = include_str!("fixtures/chat-sse.tsv");
const RESPONSES: &str = include_str!("fixtures/responses-sse.tsv");
const ANTHROPIC: &str = include_str!("fixtures/anthropic-sse.tsv");
fn body(src: &str, name: &str) -> String {
    let row = src
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .find(|(tag, _)| *tag == name)
        .unwrap();
    serde_json::from_str(row.1).unwrap()
}

#[test]
fn all_sixteen_cases_match_the_independent_byte_range_and_frame_oracle() {
    let mut table = String::from("protocol\tcase\tline\tstart\tend\tkind\tissues\n");
    let mut totals = (0, 0);
    for (protocol, src) in [
        (Protocol::Chat, CHAT),
        (Protocol::Responses, RESPONSES),
        (Protocol::Anthropic, ANTHROPIC),
    ] {
        for row in src.lines() {
            let (scenario, encoded) = row.split_once('\t').unwrap();
            let input: String = serde_json::from_str(encoded).unwrap();
            let report = audit(protocol, &[input.as_bytes()]);
            let segment = &report.segments[0];
            assert_eq!(segment.number, 1);
            let expected_complete = !matches!(scenario, "incomplete" | "failed" | "pause");
            assert_eq!(
                report.framing_complete(),
                expected_complete,
                "{protocol:?} {scenario}"
            );
            if scenario == "pause" {
                assert_eq!(segment.issues, [Issue::MissingContinuation]);
            }
            if matches!(scenario, "incomplete" | "failed") {
                assert!(segment.issues.contains(&Issue::MissingTerminal));
            }
            for f in &segment.frames {
                assert!(f.start <= f.end && f.end <= input.len());
                writeln!(
                    table,
                    "{protocol:?}\t{scenario}\t{}\t{}\t{}\t{:?}\t{:?}",
                    f.line, f.start, f.end, f.kind, f.issues
                )
                .unwrap();
                totals.1 += 1;
            }
            totals.0 += 1;
        }
    }
    assert_eq!(totals, (16, 258));
    assert_eq!(table, include_str!("fixtures/sse-audit.tsv"));
}

#[test]
fn continue_past_failure_to_preserve_all_frame_diagnostics_without_echoing_text() {
    let raw=b"id: hidden-id\r\n: hidden-comment\r\nevent: error\r\ndata: {\"error\":{\"message\":\"TX_SYNTHETIC_DO_NOT_LOG\"}}\r\ndata: x\r\ndata: []\r\ndata: \xff\r\ndata: [DONE]\r\ndata: {}\r\ndata: [DONE]\r\nx-hidden\r\n";
    let report = audit(Protocol::Chat, &[raw]);
    assert!(!report.framing_complete());
    let frames = &report.segments[0].frames;
    assert_eq!(frames.len(), 11);
    assert_eq!(frames[0].kind, FrameKind::EventId);
    assert_eq!(frames[1].kind, FrameKind::Comment);
    assert_eq!(frames[2].issues, [Issue::ProviderError]);
    assert_eq!(frames[3].issues, [Issue::ProviderError]);
    assert_eq!(frames[4].issues, [Issue::InvalidJson]);
    assert_eq!(frames[5].issues, [Issue::NotAnObject]);
    assert_eq!(frames[6].issues, [Issue::InvalidUtf8]);
    assert_eq!(frames[7].kind, FrameKind::ChatDone);
    assert_eq!(frames[8].issues, [Issue::DataAfterTerminal]);
    assert_eq!(
        frames[9].issues,
        [Issue::DataAfterTerminal, Issue::DuplicateTerminal]
    );
    assert_eq!(frames[10].issues, [Issue::UnexpectedLine]);
    let log = format!("{report:?}");
    for text in [
        "TX_SYNTHETIC_DO_NOT_LOG",
        "hidden-id",
        "hidden-comment",
        "x-hidden",
    ] {
        assert!(!log.contains(text));
    }
}

#[test]
fn terminal_types_are_not_interchangeable_and_a_later_success_never_erases_a_failure() {
    let ends = [
        (Protocol::Chat, "data: [DONE]\n"),
        (
            Protocol::Responses,
            "data: {\"type\":\"response.completed\"}\n",
        ),
        (Protocol::Anthropic, "data: {\"type\":\"message_stop\"}\n"),
    ];
    for (protocol, expected) in ends {
        for (terminal, line) in ends {
            let raw = format!("data: {{\"type\":\"metadata\"}}\n{line}");
            let report = audit(protocol, &[raw.as_bytes()]);
            assert_eq!(report.framing_complete(), protocol == terminal);
            if protocol != terminal {
                assert!(report.segments[0].frames[1]
                    .issues
                    .contains(&Issue::WrongTerminator));
            }
        }
        let raw = format!("data: {{\"type\":\"error\"}}\n{expected}");
        let report = audit(protocol, &[raw.as_bytes()]);
        assert!(!report.framing_complete());
        assert_ne!(report.segments[0].end, End::Missing);
        assert!(report.segments[0].frames[0]
            .issues
            .contains(&Issue::ProviderError));
    }
}

#[test]
fn status_nested_errors_missing_type_and_invalid_bodies_are_never_success() {
    for event in [
        r#"{"type":"response.completed","response":{"status":"incomplete"}}"#,
        r#"{"type":"response.completed","response":{"status":"in_progress"}}"#,
        r#"{"type":"response.completed","response":{"error":{"message":"x"}}}"#,
        r#"{"type":"response.incomplete"}"#,
        r#"{"type":"response.failed"}"#,
        r#"{"type":null}"#,
    ] {
        let source = format!("data: {event}\n");
        let review = audit(Protocol::Responses, &[source.as_bytes()]);
        assert!(!review.framing_complete());
        assert!(!review.segments[0].frames[0].issues.is_empty());
    }
    for source in [
        "",
        "data: [DONE]\n",
        ": ping\n",
        "data: [1]\ndata: [DONE]",
        "<html>login</html>",
        " data: {}\n",
        "{\"error\":\"bad\"}",
        "[{}]",
        "{\"choices\":",
    ] {
        assert!(!audit(Protocol::Chat, &[source.as_bytes()]).framing_complete());
    }
    assert_eq!(audit(Protocol::Chat, &[]).issues, [Issue::EmptyInput]);
    let raw = b"event: hint\n{\n\"choices\":[]\n}\n";
    let result = audit(Protocol::Chat, &[raw]);
    assert_eq!(result.segments[0].end, End::ChatJson);
    // A syntactically complete envelope is NOT a claim of useful content.
    assert!(result.framing_complete());
    assert_eq!(result.segments[0].frames[1].end, raw.len());
    assert!(!audit(Protocol::Responses, &[raw]).framing_complete());
}

#[test]
fn pause_requires_a_fresh_segment_and_has_an_exact_eight_continuation_budget() {
    let pause = body(ANTHROPIC, "pause");
    let finish = body(ANTHROPIC, "finish");
    for count in 0..=8 {
        let mut valid = vec![pause.as_bytes(); count];
        valid.push(finish.as_bytes());
        let audit = audit(Protocol::Anthropic, &valid);
        assert!(audit.framing_complete());
        assert_eq!(audit.segments.len(), count + 1);
        for (index, segment) in audit.segments.iter().enumerate() {
            assert_eq!(segment.number, index + 1);
            assert_eq!(segment.pause_requested, index < count);
            assert_eq!(segment.end, End::MessageStop);
        }
    }
    let exceeded = audit(Protocol::Anthropic, &[pause.as_bytes(); 9]);
    assert!(!exceeded.framing_complete());
    assert_eq!(exceeded.segments[8].issues, [Issue::PauseLimit]);
    let too_many = audit(Protocol::Anthropic, &[pause.as_bytes(); 10]);
    assert!(too_many.issues.contains(&Issue::TooManySegments));
    let stray = audit(Protocol::Anthropic, &[finish.as_bytes(), finish.as_bytes()]);
    assert_eq!(stray.segments[1].issues, [Issue::UnexpectedContinuation]);
    let cut = pause.split("event: message_stop").next().unwrap();
    let missing = audit(Protocol::Anthropic, &[cut.as_bytes(), finish.as_bytes()]);
    assert!(missing.segments[0].issues.contains(&Issue::MissingTerminal));
    assert!(missing.segments[1]
        .issues
        .contains(&Issue::UnexpectedContinuation));
    for (protocol, src) in [(Protocol::Chat, CHAT), (Protocol::Responses, RESPONSES)] {
        let b = body(src, "ok");
        let r = audit(protocol, &[b.as_bytes(), b.as_bytes()]);
        assert!(!r.framing_complete());
        assert!(r.issues.contains(&Issue::TooManySegments));
    }
}

#[test]
fn non_ascii_offsets_and_final_line_without_newline_are_exact() {
    let input = ": 注释🌙\r\ndata: {\"text\":\"天玄\"}\r\ndata: [DONE]";
    let review = audit(Protocol::Chat, &[input.as_bytes()]);
    assert!(review.framing_complete());
    let f = &review.segments[0].frames;
    assert_eq!(&input[f[0].start..f[0].end], ": 注释🌙");
    assert_eq!(&input[f[1].start..f[1].end], "data: {\"text\":\"天玄\"}");
    assert_eq!(&input[f[2].start..f[2].end], "data: [DONE]");
    assert_eq!(f[2].end, input.len());
}

#[test]
fn mixed_protocol_keys_and_disagreeing_statuses_do_not_hide_errors() {
    for event in [
        r#"{"type":"response.completed","status":"failed","response":{"status":"completed"}}"#,
        r#"{"type":"response.completed","status":"completed","response":{"status":"canceled"}}"#,
        r#"{"type":"response.completed","response":{"status":false}}"#,
        r#"{"type":"response.completed","status":null}"#,
    ] {
        let input = format!("data: {event}\n");
        let report = audit(Protocol::Responses, &[input.as_bytes()]);
        assert!(!report.framing_complete());
        assert_eq!(
            report.segments[0].frames[0].issues,
            [Issue::IncompleteStatus]
        );
    }
    for event in [
        "data: {\"type\":\"response.completed\",\"choices\":[{}]}\ndata: [DONE]",
        "{\"type\":\"message_stop\",\"usage\":{}}",
        "event: message_stop\ndata: {}\ndata: [DONE]",
    ] {
        let report = audit(Protocol::Chat, &[event.as_bytes()]);
        assert!(!report.framing_complete());
        assert_eq!(
            report.segments[0].frames[0].issues,
            [Issue::WrongTerminator]
        );
    }
    let event = b"event: response.incomplete\ndata: {\"type\":\"response.completed\"}";
    let report = audit(Protocol::Responses, &[event]);
    assert!(!report.framing_complete());
    assert_eq!(
        report.segments[0].frames[0].issues,
        [Issue::IncompleteStatus]
    );
}
