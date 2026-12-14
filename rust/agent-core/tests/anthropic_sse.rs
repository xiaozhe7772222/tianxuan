use std::fmt::Write;
use tianxuan_agent_core::provider_sse::{
    AnthropicStep, AnthropicStream, Clock, Completion, Event, PausedTurn, Progress, StreamError,
    StreamReport,
};
use tianxuan_agent_core::provider_stream::{StreamFault, MAX_STREAM_REASONING_CHARS};

fn clock(ms: i64) -> Clock {
    Clock {
        wall_ms: ms,
        monotonic_ns: ms * 1_000_000,
    }
}
fn fixture(name: &str) -> String {
    let (_, raw) = include_str!("fixtures/anthropic-sse.tsv")
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .find(|(tag, _)| *tag == name)
        .unwrap();
    serde_json::from_str(raw).unwrap()
}
fn events(values: &[serde_json::Value]) -> String {
    let mut s = String::new();
    for value in values {
        write!(s, "data: {value}\r\n\r\n").unwrap();
    }
    s
}
fn segment<'a>(
    mut s: AnthropicStream,
    parts: impl IntoIterator<Item = &'a [u8]>,
    now: i64,
) -> Result<AnthropicStep, StreamError> {
    for part in parts {
        s.feed(part, clock(now), true, &mut |_| Ok(()))?;
    }
    s.finish_segment_v0460(clock(now + 1), true, &mut |_| Ok(()))
}
fn complete(step: AnthropicStep) -> StreamReport {
    match step {
        AnthropicStep::Complete(r) => r,
        _ => panic!("unexpected pause"),
    }
}
fn paused(step: AnthropicStep) -> PausedTurn {
    match step {
        AnthropicStep::Paused(r) => r,
        _ => panic!("expected a pause"),
    }
}
fn stop() -> serde_json::Value {
    serde_json::json!({"type":"message_stop"})
}
fn pause() -> serde_json::Value {
    serde_json::json!({"type":"message_delta","delta":{"stop_reason":"pause_turn"}})
}
fn text(s: &str) -> serde_json::Value {
    serde_json::json!({"type":"content_block_delta","delta":{"type":"text_delta","text":s}})
}
fn thinking(s: &str) -> serde_json::Value {
    serde_json::json!({"type":"content_block_delta","delta":{"type":"thinking_delta","thinking":s}})
}

#[test]
fn five_pinned_segments_at_every_byte_boundary_and_one_byte_at_a_time() {
    let mut count = 0;
    for scenario in ["tool", "reasoning", "usage", "pause", "finish"] {
        let body = fixture(scenario);
        let bytes = body.as_bytes();
        let reference = segment(AnthropicStream::default(), bytes.chunks(1), 5).unwrap();
        for offset in 0..=bytes.len() {
            let candidate = segment(
                AnthropicStream::default(),
                [&bytes[..offset], &bytes[offset..]],
                5,
            )
            .unwrap();
            match (&reference, candidate) {
                (AnthropicStep::Complete(a), AnthropicStep::Complete(b)) => {
                    assert!(a.result == b.result, "{scenario} {offset}");
                    assert_eq!(a.completion, b.completion);
                }
                (AnthropicStep::Paused(a), AnthropicStep::Paused(b)) => {
                    assert_eq!(a.prefix().content, b.prefix().content);
                    assert_eq!(a.continuations(), b.continuations());
                }
                _ => panic!("mismatched terminal state"),
            }
            count += 1;
        }
        if scenario == "pause" {
            let p = paused(reference);
            assert_eq!(p.prefix().role, "assistant");
            assert_eq!(p.prefix().content, Some("前半段"));
            assert_eq!(p.continuations(), 1);
            continue;
        }
        let report = complete(reference);
        assert_eq!(report.completion, Completion::Done);
        let result = report.result;
        match scenario {
            "tool" => {
                assert_eq!(result.content.as_deref(), Some("正在分析文件"));
                assert_eq!(result.tool_calls.len(), 1);
                let c = &result.tool_calls[0];
                assert_eq!(c.id, "toolu_9");
                assert_eq!(c.name, "fixture_echo");
                assert_eq!(c.arguments_json, r#"{"text":"sample"}"#);
            }
            "reasoning" => {
                assert_eq!(result.content.as_deref(), Some("结论"));
                assert_eq!(result.reasoning_content.as_deref(), Some("先看看目录"));
            }
            "usage" => assert_eq!(
                (
                    result.usage.input_tokens,
                    result.usage.output_tokens,
                    result.usage.cache_read_tokens,
                    result.usage.cache_write_tokens
                ),
                (512, 96, 300, 50)
            ),
            "finish" => assert_eq!(result.content.as_deref(), Some("后半段")),
            _ => unreachable!(),
        }
    }
    assert_eq!(count, 2550);
}

#[test]
fn original_two_segment_case_combines_usage_and_has_an_independent_gate_per_segment() {
    let first = AnthropicStream::default();
    let gate = first.gate();
    let pause = paused(segment(first, [fixture("pause").as_bytes()], 1).unwrap());
    assert!(!gate.timeout());
    assert_eq!(pause.prefix().role, "assistant");
    assert!(pause.prefix().tool_calls.is_empty());
    assert!(!pause.incomplete());
    assert!(!pause.reported_error());
    let second = pause.resume_v0460(true).unwrap();
    assert!(!std::sync::Arc::ptr_eq(&gate, &second.gate()));
    let report = complete(segment(second, [fixture("finish").as_bytes()], 5).unwrap());
    assert_eq!(report.result.content.as_deref(), Some("前半段后半段"));
    assert_eq!(
        (
            report.result.usage.input_tokens,
            report.result.usage.output_tokens
        ),
        (30, 12)
    );
}

#[test]
fn continuation_is_assistant_only_and_contains_only_current_segments_text_and_calls() {
    let mut input = AnthropicStream::default();
    for i in 1..=2 {
        let body = events(&[
            text(&format!("segment {i}")),
            thinking("private"),
            serde_json::json!({"type":"content_block_start","index":2,"content_block":{"type":"tool_use","name":"fixture_echo","id":format!("f{i}")}}),
            pause(),
            stop(),
        ]);
        let p = paused(segment(input, [body.as_bytes()], i * 10).unwrap());
        assert_eq!(p.continuations(), i as u8);
        let prefix = p.prefix();
        assert_eq!(prefix.role, "assistant");
        assert_eq!(prefix.content, Some(format!("segment {i}").as_str()));
        assert_eq!(prefix.tool_calls.len(), 1);
        assert_eq!(prefix.tool_calls[0].id, format!("f{i}"));
        input = p.resume_v0460(true).unwrap();
    }
    let out =
        complete(segment(input, [events(&[text("end"), stop()]).as_bytes()], 30).unwrap()).result;
    assert_eq!(out.content.as_deref(), Some("segment 1segment 2end"));
    assert_eq!(out.reasoning_content.as_deref(), Some("privateprivate"));
    assert_eq!(out.reasoning_ms, Some(10));
    assert_eq!(out.tool_calls.len(), 2);
}

#[test]
fn pause_cap_is_eight_continuations_nine_segments_not_nine_retries() {
    let mut input = AnthropicStream::default();
    let body = fixture("pause");
    for n in 1..=8 {
        let p = paused(segment(input, [body.as_bytes()], n).unwrap());
        assert_eq!(p.continuations(), n as u8);
        input = p.resume_v0460(true).unwrap();
    }
    let done = complete(segment(input, [body.as_bytes()], 9).unwrap());
    assert_eq!(done.completion, Completion::PauseLimit);
    assert_eq!(done.result.content, Some("前半段".repeat(9)));
    assert_eq!(
        (
            done.result.usage.input_tokens,
            done.result.usage.output_tokens
        ),
        (90, 45)
    );
}

#[test]
fn blank_intermediate_is_not_a_final_answer_and_incomplete_flags_survive_pause() {
    let raw = events(&[
        serde_json::json!({"type":"error","message":"TX_SYNTHETIC_DO_NOT_LOG"}),
        pause(),
    ]);
    let p = paused(segment(AnthropicStream::default(), [raw.as_bytes()], 1).unwrap());
    assert_eq!(p.prefix().content, None);
    assert!(p.incomplete());
    assert!(p.reported_error());
    let report = complete(
        segment(
            p.resume_v0460(true).unwrap(),
            [fixture("finish").as_bytes()],
            2,
        )
        .unwrap(),
    );
    assert!(report.reported_error);
    assert_eq!(report.completion, Completion::EndOfInput);
    let quiet = events(&[thinking("short"), stop()]);
    assert_eq!(
        segment(AnthropicStream::default(), [quiet.as_bytes()], 1).err(),
        Some(StreamError::EmptyResponse)
    );
}

#[test]
fn block_index_uses_first_sight_and_missing_index_uses_zero_not_previous_slot() {
    let body = events(&[
        serde_json::json!({"type":"content_block_delta","index":3,"delta":{"type":"input_json_delta","partial_json":"abc"}}),
        serde_json::json!({"type":"content_block_start","index":3,"content_block":{"type":"tool_use","name":"x","id":"a","input":{"unused":1}}}),
        serde_json::json!({"type":"content_block_start","content_block":{"type":"tool_use","name":"y","id":"b"}}),
        serde_json::json!({"type":"content_block_delta","index":"bad","delta":{"type":"input_json_delta","partial_json":"zero"}}),
        serde_json::json!({"type":"content_block_start","index":7,"content_block":{"type":"tool_use","input":{"ignored":1}}}),
        stop(),
        text("ignored"),
    ]);
    let r = complete(segment(AnthropicStream::default(), [body.as_bytes()], 1).unwrap()).result;
    let rows: Vec<_> = r
        .tool_calls
        .iter()
        .map(|c| (c.id.as_str(), c.name.as_str(), c.arguments_json.as_str()))
        .collect();
    assert_eq!(
        rows,
        [("a", "x", "abc"), ("b", "y", "zero"), ("", "", "{}")]
    );
    assert_eq!(r.content, None);
}

#[test]
fn per_segment_reasoning_cap_does_not_mute_callbacks_or_parse_chat_tags() {
    let source = "q".repeat(MAX_STREAM_REASONING_CHARS as usize + 17);
    let mut s = AnthropicStream::default();
    let mut observed = 0;
    let mut callback = |event: Event<'_>| {
        if let Event::Reasoning(s) = event {
            observed += s.len();
        }
        Ok(())
    };
    let a = events(&[thinking(&source), pause(), stop()]);
    s.feed(a.as_bytes(), clock(3), true, &mut callback).unwrap();
    let p = paused(
        s.finish_segment_v0460(clock(4), true, &mut callback)
            .unwrap(),
    );
    assert!(p.prefix().content.is_none());
    let b = events(&[thinking("r"), text("<think>literal</think>"), stop()]);
    let mut s = p.resume_v0460(true).unwrap();
    s.feed(b.as_bytes(), clock(23), true, &mut callback)
        .unwrap();
    let r = complete(
        s.finish_segment_v0460(clock(25), true, &mut callback)
            .unwrap(),
    )
    .result;
    assert_eq!(r.reasoning_ms, Some(20));
    assert_eq!(observed, source.len() + 1);
    assert_eq!(
        r.reasoning_content.unwrap().len(),
        MAX_STREAM_REASONING_CHARS as usize + 1
    );
    assert_eq!(r.content.as_deref(), Some("<think>literal</think>"));
}

#[test]
fn progress_cancellation_and_watchdog_are_terminal_with_no_automatic_continuation() {
    let p = paused(segment(AnthropicStream::default(), [fixture("pause").as_bytes()], 1).unwrap());
    assert_eq!(p.resume_v0460(false).err(), Some(StreamError::Cancelled));
    let body = events(&[
        serde_json::json!({"type":"content_block_start","index":2,"content_block":{"type":"tool_use","name":"write","id":"synthetic"}}),
        serde_json::json!({"type":"content_block_delta","index":2,"delta":{"type":"input_json_delta","partial_json":"{\"content\":\"x\\ny\"}"}}),
        stop(),
    ]);
    let mut s = AnthropicStream::default();
    let mut records = Vec::new();
    let mut emit = |e: Event<'_>| {
        if let Event::ToolProgress(p) = e {
            records.push(p);
        }
        Ok(())
    };
    s.feed(body.as_bytes(), clock(1), true, &mut emit).unwrap();
    s.finish_segment_v0460(clock(2), true, &mut emit).unwrap();
    assert_eq!(
        records,
        [
            Progress {
                name: "write",
                added_lines: 0,
                deleted_lines: 0
            },
            Progress {
                name: "write",
                added_lines: 2,
                deleted_lines: 0
            }
        ]
    );
    let mut s = AnthropicStream::default();
    assert_eq!(
        s.feed(body.as_bytes(), clock(1), true, &mut |_| Err(
            StreamFault::LocalHandling
        )),
        Err(StreamError::LocalHandling)
    );
    assert_eq!(
        s.finish_segment_v0460(clock(2), true, &mut |_| panic!("late"))
            .err(),
        Some(StreamError::LocalHandling)
    );
    let mut s = AnthropicStream::default();
    assert!(s.gate().timeout());
    assert_eq!(
        s.feed(body.as_bytes(), clock(1), true, &mut |_| panic!("late")),
        Err(StreamError::TimedOut)
    );
}
