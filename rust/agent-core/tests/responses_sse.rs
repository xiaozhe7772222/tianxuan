use tianxuan_agent_core::{
    provider_retry::{Action, Exit, Observed, Partial, Retry, RetryPolicy, Round},
    provider_sse::{
        Clock, Completion, Event, Progress, ResponsesStream, StreamError, StreamReport,
    },
    provider_stream::StreamFault,
};
fn at(ms: i64) -> Clock {
    Clock {
        wall_ms: ms,
        monotonic_ns: ms * 1_000_000,
    }
}
fn run<'a>(parts: impl IntoIterator<Item = &'a [u8]>) -> Result<StreamReport, StreamError> {
    let mut s = ResponsesStream::default();
    for p in parts {
        s.feed(p, at(1), true, &mut |_| Ok(()))?;
    }
    s.finish_v0460(at(10), true, &mut |_| Ok(()))
}
fn data(events: &[serde_json::Value]) -> String {
    use std::fmt::Write;
    let mut body = String::new();
    for event in events {
        write!(body, "data: {event}\n\n").unwrap();
    }
    body
}
fn done() -> serde_json::Value {
    serde_json::json!({"type":"response.completed","response":{}})
}

#[test]
fn four_pinned_bodies_at_every_byte_split_and_byte_at_a_time() {
    let mut rows = 0;
    let mut cuts = 0;
    for row in include_str!("fixtures/responses-sse.tsv").lines() {
        let (scenario, json) = row.split_once('\t').unwrap();
        let text = serde_json::from_str::<String>(json).unwrap();
        let bytes = text.as_bytes();
        let report = run(bytes.chunks(1));
        for offset in 0..=bytes.len() {
            let candidate = run([&bytes[..offset], &bytes[offset..]]);
            match (&report, candidate) {
                (Ok(expected), Ok(actual)) => {
                    assert!(expected.result == actual.result, "{scenario} at {offset}");
                    assert_eq!(expected.completion, actual.completion);
                }
                (Err(left), Err(right)) => assert_eq!(*left, right),
                _ => panic!("inconsistent split {offset} for {scenario}"),
            }
            cuts += 1;
        }
        rows += 1;
        if scenario == "failed" {
            assert_eq!(
                report.err(),
                Some(StreamError::ResponseFailed {
                    image_unsupported: false
                })
            );
            continue;
        }
        let report = report.unwrap();
        assert!(!report.reported_error);
        let result = report.result;
        if scenario == "incomplete" {
            assert_eq!(report.completion, Completion::EndOfInput);
            assert!(!result.usage.has_data());
        } else {
            assert_eq!(report.completion, Completion::Done);
            assert_eq!(
                (
                    result.usage.input_tokens,
                    result.usage.output_tokens,
                    result.usage.reasoning_tokens,
                    result.usage.cache_read_tokens
                ),
                (12, 5, 2, 3)
            );
        }
        if scenario == "tool" {
            assert_eq!(result.tool_calls.len(), 2);
            assert!(result.content.is_none());
            for (index, c) in result.tool_calls.iter().enumerate() {
                assert_eq!(c.id, format!("call_synthetic_{}", index + 1));
                assert_eq!(c.name, "fixture_echo");
                assert_eq!(
                    c.arguments_json,
                    format!(r#"{{"text":"样本{}"}}"#, index + 1)
                );
            }
        } else {
            assert_eq!(result.content.as_deref(), Some("天玄 · OK 🌓"));
            assert_eq!(result.reasoning_content.as_deref(), Some("合成测试"));
        }
    }
    assert_eq!((rows, cuts), (4, 8702));
}

#[test]
fn added_and_done_share_item_identity_and_deltas_are_not_duplicated_or_overwritten() {
    let body = data(&[
        serde_json::json!({"type":"response.output_item.added","item":{"type":"function_call","id":"b","call_id":"cb","name":"fixture"}}),
        serde_json::json!({"type":"response.function_call_arguments.delta","item_id":"a","delta":"a1"}),
        serde_json::json!({"type":"response.function_call_arguments.delta","item_id":"b","delta":"b1"}),
        serde_json::json!({"type":"response.function_call_arguments.delta","item_id":"a","delta":"a2"}),
        serde_json::json!({"type":"response.output_item.done","item":{"type":"function_call","id":"a","call_id":"ca","name":"second","arguments":"ignored"}}),
        serde_json::json!({"type":"response.output_item.done","item":{"type":"function_call","id":"b","call_id":"other","name":"other","arguments":"ignored"}}),
        serde_json::json!({"type":"response.output_item.done","item":{"type":"function_call","id":"c","call_id":" ","name":"third","arguments":"whole"}}),
        done(),
    ]);
    let result = run([body.as_bytes()]).unwrap().result;
    let items: Vec<_> = result
        .tool_calls
        .iter()
        .map(|c| (c.id.as_str(), c.name.as_str(), c.arguments_json.as_str()))
        .collect();
    assert_eq!(
        items,
        [
            ("cb", "fixture", "b1"),
            ("ca", "second", "a1a2"),
            ("c", "third", "whole")
        ]
    );
}

#[test]
fn no_synthetic_call_id_and_only_output_item_done_backfills_arguments() {
    let body = data(&[
        serde_json::json!({"type":"response.output_item.added","item":{"type":"function_call","arguments":"not used"}}),
        serde_json::json!({"type":"response.function_call_arguments.done","arguments":"ignored"}),
        serde_json::json!({"type":"response.output_item.done","item":{"type":"function_call","arguments":"  ","name":"test"}}),
        done(),
    ]);
    let result = run([body.as_bytes()]).unwrap().result;
    assert_eq!(result.tool_calls.len(), 1);
    assert_eq!(result.tool_calls[0].id, "");
    assert_eq!(result.tool_calls[0].name, "test");
    assert_eq!(result.tool_calls[0].arguments_json, "{}");
}

#[test]
fn reasoning_variants_timing_first_object_and_successful_completion_stop_once() {
    let mut s = ResponsesStream::default();
    let mut first = 0;
    let mut callback = |e: Event<'_>| {
        if let Event::FirstObject = e {
            first += 1;
        }
        Ok(())
    };
    s.feed(
        b": ping\r\nid: x\r\nevent: ignored\ndata: [DONE]\ndata: invalid\ndata: {}\n",
        at(1),
        true,
        &mut callback,
    )
    .unwrap();
    assert!(!s.gate().timeout());
    for (now, kind, delta) in [
        (2, "response.reasoning_text.delta", "r"),
        (5, "response.reasoning_summary_text.delta", "s"),
        (8, "response.output_text.delta", "<th"),
        (10, "response.output_text.delta", "ink>tag</think>ok"),
    ] {
        let event = data(&[serde_json::json!({"type":kind,"delta":delta})]);
        s.feed(event.as_bytes(), at(now), true, &mut callback)
            .unwrap();
    }
    let terminal = data(&[done(), serde_json::json!({"type":"error","message":"late"})]);
    s.feed(terminal.as_bytes(), at(20), true, &mut callback)
        .unwrap();
    let report = s.finish_v0460(at(25), true, &mut callback).unwrap();
    assert_eq!(first, 1);
    assert_eq!(report.result.reasoning_ms, Some(8));
    assert_eq!(report.result.content.as_deref(), Some("ok"));
    assert_eq!(report.result.reasoning_content.as_deref(), Some("rstag"));
    assert_eq!(report.completion, Completion::Done);
}

#[test]
fn explicit_failure_and_generic_error_are_terminal_and_do_not_echo_detail() {
    for (event, expected) in [
        (
            serde_json::json!({"type":"response.failed","response":{"error":{"message":"image input TX_SYNTHETIC_DO_NOT_LOG"}}}),
            StreamError::ResponseFailed {
                image_unsupported: true,
            },
        ),
        (
            serde_json::json!({"type":"error","message":"TX_SYNTHETIC_DO_NOT_LOG","code":"unavailable"}),
            StreamError::ProviderError {
                image_unsupported: false,
            },
        ),
        (
            serde_json::json!({"type":"error","code":"image not supported"}),
            StreamError::ProviderError {
                image_unsupported: true,
            },
        ),
    ] {
        let body = data(&[
            serde_json::json!({"type":"response.output_text.delta","delta":"prefix"}),
            event,
            done(),
        ]);
        let mut s = ResponsesStream::default();
        assert_eq!(
            s.feed(body.as_bytes(), at(1), true, &mut |_| Ok(())),
            Err(expected)
        );
        assert!(!format!("{expected:?}").contains("TX_SYNTHETIC_DO_NOT_LOG"));
        assert_eq!(
            s.finish_v0460(at(2), true, &mut |_| panic!("must not emit"))
                .err(),
            Some(expected)
        );
        let mut round = Round::new(RetryPolicy::NETWORK_DEFAULT, 1, None);
        let action = round
            .fail(
                expected.into_failure(),
                Observed {
                    active: true,
                    has_body: true,
                    image_count: 1,
                    has_knowledge_sources: false,
                },
            )
            .unwrap();
        if expected
            == (StreamError::ProviderError {
                image_unsupported: false,
            })
        {
            assert_eq!(
                action,
                Action::Exit {
                    reason: Exit::ModelError,
                    partial: Partial::PersistPartial
                }
            );
        } else {
            assert_eq!(
                action,
                Action::ResetAndRetry(Retry::StripImages {
                    count: 1,
                    overflow: false
                })
            );
        }
    }
}

#[test]
fn responses_has_no_chat_fallback_and_completed_output_is_not_a_delta() {
    let done_only = data(&[
        serde_json::json!({"type":"response.completed","response":{"output":[{"type":"message","content":[{"type":"output_text","text":"ignored"}]}]}}),
    ]);
    for raw in [
        "",
        ": ping\n",
        "data: [DONE]\n",
        "{\"output\":[{}]}",
        done_only.as_str(),
        "data: {\"type\":\"response.output_item.added\",\"item\":{\"type\":\"message\"}}\n",
    ] {
        assert_eq!(
            run([raw.as_bytes()]).err(),
            Some(StreamError::EmptyResponse)
        );
    }
    let invalid =
        data(&[serde_json::json!({"type":"response.output_text.delta","delta":{"text":"bad"}})]);
    assert_eq!(
        run([invalid.as_bytes()]).err(),
        Some(StreamError::InvalidShape)
    );
}

#[test]
fn write_progress_is_never_executed_and_callback_cancel_or_timeout_stops_processing() {
    let body = data(&[
        serde_json::json!({"type":"response.output_item.added","item":{"type":"function_call","id":"item","name":"write"}}),
        serde_json::json!({"type":"response.function_call_arguments.delta","item_id":"item","delta":"{\"content\":\"a\\nb\"}"}),
        done(),
    ]);
    let mut s = ResponsesStream::default();
    let mut progress = Vec::new();
    let mut emit = |e: Event<'_>| {
        if let Event::ToolProgress(p) = e {
            progress.push(p);
        }
        Ok(())
    };
    s.feed(body.as_bytes(), at(1), true, &mut emit).unwrap();
    s.finish_v0460(at(2), true, &mut emit).unwrap();
    assert_eq!(
        progress,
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
    let mut s = ResponsesStream::default();
    assert_eq!(
        s.feed(
            body.as_bytes(),
            at(1),
            true,
            &mut |e| if matches!(e, Event::ToolProgress(_)) {
                Err(StreamFault::Cancelled)
            } else {
                Ok(())
            }
        ),
        Err(StreamError::Cancelled)
    );
    assert_eq!(
        s.finish_v0460(at(2), true, &mut |_| panic!("late")).err(),
        Some(StreamError::Cancelled)
    );
    let mut s = ResponsesStream::default();
    assert!(s.gate().timeout());
    assert_eq!(
        s.feed(body.as_bytes(), at(3), true, &mut |_| panic!("late")),
        Err(StreamError::TimedOut)
    );
}
