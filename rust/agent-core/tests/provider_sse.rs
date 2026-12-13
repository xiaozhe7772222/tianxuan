use tianxuan_agent_core::{
    provider_sse::{
        partial_lines, ChatStream, Clock, Completion, Event, Progress, StreamError, StreamReport,
    },
    provider_stream::StreamFault,
};

fn time(wall_ms: i64) -> Clock {
    Clock {
        wall_ms,
        monotonic_ns: wall_ms * 1_000_000,
    }
}
fn run<'a>(parts: impl IntoIterator<Item = &'a [u8]>) -> Result<StreamReport, StreamError> {
    let mut stream = ChatStream::default();
    for part in parts {
        stream.feed(part, time(1), true, &mut |_| Ok(()))?;
    }
    stream.finish_v0460(time(2), true, || None, &mut |_| Ok(()))
}
fn frame(delta: serde_json::Value) -> String {
    format!(
        "data: {}\n\n",
        serde_json::json!({"choices":[{"delta":delta}]})
    )
}
fn tool(delta: serde_json::Value) -> String {
    frame(serde_json::json!({"tool_calls":[delta]}))
}
const DONE: &str = "data: [DONE]\n\n";

#[test]
fn seven_pinned_chat_bodies_at_every_byte_split_and_byte_at_a_time() {
    let mut rows = 0;
    for row in include_str!("fixtures/chat-sse.tsv").lines() {
        let (scenario, json) = row.split_once('\t').unwrap();
        let body = serde_json::from_str::<String>(json).unwrap();
        let bytes = body.as_bytes();
        let report = run(bytes.chunks(1)).unwrap();
        for split in 0..=bytes.len() {
            let candidate = run([&bytes[..split], &bytes[split..]]).unwrap();
            assert!(
                report.result == candidate.result,
                "{scenario} split {split}"
            );
            assert_eq!(report.completion, candidate.completion);
            assert_eq!(report.reported_error, candidate.reported_error);
        }
        assert_eq!(
            report.completion,
            match scenario {
                "json-fallback" => Completion::JsonFallback,
                "incomplete" | "failed" => Completion::EndOfInput,
                _ => Completion::Done,
            }
        );
        assert_eq!(report.reported_error, scenario == "failed");
        let r = report.result;
        if matches!(scenario, "tool" | "tool-no-index") {
            assert!(r.content.is_none());
            assert_eq!(r.tool_calls.len(), 2);
            for (i, call) in r.tool_calls.iter().enumerate() {
                assert_eq!(call.id, format!("call_synthetic_{}", i + 1));
                assert_eq!(call.name, "fixture_echo");
                assert_eq!(
                    call.arguments_json,
                    format!(r#"{{"text":"样本{}"}}"#, i + 1)
                );
            }
        } else {
            assert_eq!(r.content.as_deref(), Some("天玄 · OK 🌓"));
            assert_eq!(r.reasoning_content.as_deref(), Some("合成测试"));
            assert!(r.tool_calls.is_empty());
        }
        if matches!(scenario, "incomplete" | "failed") {
            assert!(!r.usage.has_data());
        } else {
            assert_eq!(
                (
                    r.usage.input_tokens,
                    r.usage.output_tokens,
                    r.usage.reasoning_tokens,
                    r.usage.cache_read_tokens
                ),
                (12, 5, 2, 3)
            );
        }
        rows += 1;
    }
    assert_eq!(rows, 7);
}

#[test]
fn partial_line_counts_match_escaped_unclosed_and_repeated_field_cases() {
    for (text, field, expected) in [
        (r#"{"content":"first\nsecond\nthird"#, "content", Some(3)),
        (r#"{"content":"literal\\ntext"}"#, "content", Some(1)),
        (
            r#"{"path":"a.kt","oldText":"a\nb","newText":"a\nb\nc"#,
            "oldText",
            Some(2),
        ),
        (
            r#"{"path":"a.kt","oldText":"a\nb","newText":"a\nb\nc"#,
            "newText",
            Some(3),
        ),
        (r#"{"path":"a.kt","content"#, "content", None),
        (r#"{"content":"a\"b\nc","content":"d"}"#, "content", Some(2)),
        (r#"{"content":12,"content": "a\nb"}"#, "content", Some(2)),
        ("{\"content\" : \u{00a0}\"a\nb\n", "content", Some(3)),
        (r#"{"content":""}"#, "content", Some(1)),
        (r#"{"content" : null}"#, "content", None),
        (r#"{"content":"\\\n"}"#, "content", Some(2)),
    ] {
        assert_eq!(partial_lines(text, field), expected);
    }
}

#[test]
fn completion_is_insertion_order_not_numeric_slot_and_explicit_index_beats_id() {
    let mut body = String::new();
    for item in [
        serde_json::json!({"index":4,"id":"a","function":{"name":"fixture","arguments":"a1"}}),
        serde_json::json!({"index":0,"id":"b","function":{"name":"fixture","arguments":"b1"}}),
        serde_json::json!({"id":"c","function":{"name":"fixture","arguments":"c1"}}),
        serde_json::json!({"id":"a","function":{"arguments":"a2"}}),
        serde_json::json!({"index":"0","id":"a","function":{"arguments":"b2"}}),
        serde_json::json!({"id":"a","function":{"arguments":"a3"}}),
        serde_json::json!({"function":{"arguments":"a4"}}),
    ] {
        body += &tool(item);
    }
    body += DONE;
    let r = run([body.as_bytes()]).unwrap().result;
    let pairs: Vec<_> = r
        .tool_calls
        .iter()
        .map(|c| (c.id.as_str(), c.arguments_json.as_str()))
        .collect();
    assert_eq!(pairs, [("a", "a1a2a3a4"), ("a", "b1b2"), ("c", "c1")]);
}

#[test]
fn missing_slot_id_and_arguments_use_host_source_not_a_guessed_identifier() {
    let body = tool(serde_json::json!({"function":{"name":"fixture_echo"}})) + DONE;
    assert_eq!(
        run([body.as_bytes()]).err(),
        Some(StreamError::MissingIdSource)
    );
    let mut s = ChatStream::default();
    s.feed(body.as_bytes(), time(1), true, &mut |_| Ok(()))
        .unwrap();
    let r = s
        .finish_v0460(
            time(2),
            true,
            || Some([1, 2, 3, 4, 5, 6, 71, 8]),
            &mut |_| Ok(()),
        )
        .unwrap()
        .result;
    assert_eq!(r.tool_calls[0].id, "call_0102030405064708");
    assert_eq!(r.tool_calls[0].arguments_json, "{}");
}

#[test]
fn only_valid_objects_stop_watchdog_and_first_choice_and_final_usage_are_authoritative() {
    let mut s = ChatStream::default();
    let mut first = 0;
    let mut callback = |e: Event<'_>| {
        if let Event::FirstObject = e {
            first += 1;
        }
        Ok(())
    };
    s.feed(b": ping\r\nevent: message\r\nid: 1\r\nretry: 1\r\n\r\ndata: [1]\ndata: invalid\ndata: null\n",time(1),true,&mut callback).unwrap();
    s.feed(
        b"data: {\"usage\":{\"prompt_tokens\":1}}\n",
        time(2),
        true,
        &mut callback,
    )
    .unwrap();
    assert!(!s.gate().timeout());
    s.feed(b"data: {\"choices\":[{\"delta\":{\"reasoning_content\":null,\"reasoning\":\"ignored\"}},{\"delta\":{\"content\":\"ignored\"}}]}\n",time(3),true,&mut callback).unwrap();
    s.feed(
        frame(serde_json::json!({"reasoning":"sample"})).as_bytes(),
        time(4),
        true,
        &mut callback,
    )
    .unwrap();
    s.feed(
        frame(serde_json::json!({"content":"answer"})).as_bytes(),
        time(11),
        true,
        &mut callback,
    )
    .unwrap();
    let usage="data: {\"usage\":{\"prompt_tokens\":\"22\",\"completion_tokens\":5,\"prompt_tokens_details\":{\"cached_tokens\":0},\"prompt_cache_hit_tokens\":8,\"prompt_cache_miss_tokens\":4}}\n";
    s.feed(usage.as_bytes(), time(12), true, &mut callback)
        .unwrap();
    s.feed(b"data: {\"usage\":{\"completion_tokens\":999}}\ndata: [DONE]\ndata: {\"error\":\"ignored after done\"}\n",time(13),true,&mut callback).unwrap();
    let report = s
        .finish_v0460(time(20), true, || None, &mut callback)
        .unwrap();
    assert_eq!(first, 1);
    assert!(!report.reported_error);
    let r = report.result;
    assert_eq!(r.content.as_deref(), Some("answer"));
    assert_eq!(r.reasoning_content.as_deref(), Some("sample"));
    assert_eq!(r.reasoning_ms, Some(7));
    assert_eq!(
        (
            r.usage.input_tokens,
            r.usage.output_tokens,
            r.usage.cache_read_tokens,
            r.usage.cache_write_tokens
        ),
        (22, 5, 0, 4)
    );
}

#[test]
fn progress_throttles_changes_for_write_and_edit_but_force_emits_unchanged_tail() {
    let mut s = ChatStream::default();
    let mut records = Vec::new();
    let mut callback = |e: Event<'_>| {
        if let Event::ToolProgress(p) = e {
            records.push(p);
        }
        Ok(())
    };
    let mut push = |wall_ms, slot, name, arg| {
        let event = tool(
            serde_json::json!({"index":slot,"id":format!("c{slot}"),"function":{"name":name,"arguments":arg}}),
        );
        s.feed(event.as_bytes(), time(wall_ms), true, &mut callback)
            .unwrap();
    };
    push(10, 0, " WRITE ", r#"{"content":"a"#);
    push(209, 0, "", r#"\nb"#);
    push(210, 0, "", "");
    push(411, 0, "", "");
    push(420, 1, "edit", r#"{"oldText":"a\nb","newText":"a\nb\nc"#);
    push(430, 2, "read", "{}");
    s.feed(DONE.as_bytes(), time(450), true, &mut callback)
        .unwrap();
    let r = s
        .finish_v0460(time(451), true, || None, &mut callback)
        .unwrap()
        .result;
    assert_eq!(r.tool_calls.len(), 3);
    let write = |n| Progress {
        name: "write",
        added_lines: n,
        deleted_lines: 0,
    };
    let edit = Progress {
        name: "edit",
        added_lines: 3,
        deleted_lines: 2,
    };
    assert_eq!(records, [write(1), write(2), edit, write(2), edit]);
}

#[test]
fn non_sse_fallback_only_before_the_first_exact_data_line_and_empty_never_completes() {
    let raw = r#"{"choices":[{"message":{"content":"recovered"}}]}"#;
    let prefix = format!(": ping\n\nevent: hello\n{raw}");
    let fallback = run([prefix.as_bytes()]).unwrap();
    assert_eq!(fallback.completion, Completion::JsonFallback);
    assert_eq!(fallback.result.content.as_deref(), Some("recovered"));
    for text in [
        "",
        ": ping\n\n",
        DONE,
        "data: {}\n",
        "data: [1]\n",
        "data: invalid\n",
        "data: {\"error\":{\"message\":\"TX_SYNTHETIC_DO_NOT_LOG\"}}\n",
        "<html>denied</html>",
        "{\"choices\":[]}",
    ] {
        assert_eq!(
            run([text.as_bytes()]).err(),
            Some(StreamError::EmptyResponse)
        );
    }
    for text in [format!("data: invalid\n{raw}"), format!(" data: {raw}")] {
        assert_eq!(
            run([text.as_bytes()]).err(),
            Some(StreamError::EmptyResponse)
        );
    }
    let ending = frame(serde_json::json!({"content":"final"}));
    assert_eq!(
        run([ending.trim_end().as_bytes()]).unwrap().completion,
        Completion::EndOfInput
    );
}

#[test]
fn callback_fault_is_terminal_and_no_body_is_returned_after_stop_or_watchdog() {
    let body = frame(serde_json::json!({"content":"synthetic"}));
    for error in [StreamFault::LocalHandling, StreamFault::Cancelled] {
        let mut s = ChatStream::default();
        assert_eq!(
            s.feed(body.as_bytes(), time(1), true, &mut |e| {
                if matches!(e, Event::Text(_)) {
                    Err(error)
                } else {
                    Ok(())
                }
            }),
            Err(error.into())
        );
        assert_eq!(
            s.feed(DONE.as_bytes(), time(2), true, &mut |_| panic!(
                "late event"
            )),
            Err(error.into())
        );
        assert_eq!(
            s.finish_v0460(time(3), true, || None, &mut |_| panic!("late drain"))
                .err(),
            Some(error.into())
        );
    }
    let mut stopped = ChatStream::default();
    let gate = stopped.gate();
    assert_eq!(
        stopped.feed(body.as_bytes(), time(1), false, &mut |_| panic!(
            "cancelled"
        )),
        Err(StreamError::Cancelled)
    );
    assert!(!gate.timeout());
    let mut timeout = ChatStream::default();
    timeout
        .feed(b": ping\ndata: []\n", time(1), true, &mut |_| Ok(()))
        .unwrap();
    assert!(timeout.gate().timeout());
    assert_eq!(
        timeout.feed(body.as_bytes(), time(2), true, &mut |_| panic!("timed out")),
        Err(StreamError::TimedOut)
    );
    let mut late = ChatStream::default();
    late.feed(body.as_bytes(), time(1), true, &mut |_| Ok(()))
        .unwrap();
    assert_eq!(
        late.finish_v0460(time(2), false, || None, &mut |_| Ok(()))
            .err(),
        Some(StreamError::Cancelled)
    );
}
