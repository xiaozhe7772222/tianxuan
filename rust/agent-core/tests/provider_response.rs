use tianxuan_agent_core::provider_http::Api;
use tianxuan_agent_core::provider_response::{
    decode_nonstream, extract_think_tags, residual_reasoning, strip_think_tags, ChatResult,
    ChatUsage, DecodeError, ToolCallSpec,
};

fn decode(api: Api, body: &str) -> Result<ChatResult, DecodeError> {
    decode_nonstream(api, body, || None, true)
}

fn rejected(api: Api, body: &str, error: DecodeError) {
    assert_eq!(decode(api, body).err(), Some(error));
}

#[test]
fn all_six_offline_success_bodies_project_content_calls_and_usage() {
    let mut total = 0;
    for row in include_str!("fixtures/response-bodies.tsv").lines() {
        let mut cols = row.splitn(3, '\t');
        let api = match cols.next().unwrap() {
            "chat" => Api::Chat,
            "responses" => Api::Responses,
            "anthropic" => Api::Anthropic,
            _ => unreachable!(),
        };
        let scenario = cols.next().unwrap();
        let result = decode(api, cols.next().unwrap()).unwrap();
        assert!(result.knowledge_sources.is_empty());
        assert_eq!(result.reasoning_ms, None);
        assert!(!result.is_blank_response());
        let usage = ChatUsage {
            input_tokens: 12,
            output_tokens: 5,
            reasoning_tokens: if api == Api::Anthropic { 0 } else { 2 },
            cache_read_tokens: 3,
            cache_write_tokens: if api == Api::Anthropic { 4 } else { 0 },
        };
        assert_eq!(result.usage, usage);
        assert!(result.usage.has_data());
        if scenario == "ok" {
            assert_eq!(result.content.as_deref(), Some("天玄 · OK 🌓"));
            assert_eq!(result.reasoning_content.as_deref(), Some("合成测试"));
            assert!(!result.has_tool_calls());
        } else {
            assert_eq!(scenario, "tool");
            assert_eq!(result.content, None);
            assert_eq!(result.reasoning_content, None);
            assert!(result.has_tool_calls());
            assert_eq!(result.tool_calls.len(), 2);
            for (index, call) in result.tool_calls.iter().enumerate() {
                assert_eq!(call.name, "fixture_echo");
                assert_eq!(call.id, format!("call_synthetic_{}", index + 1));
                assert_eq!(
                    call.arguments_json,
                    format!(r#"{{"text":"样本{}"}}"#, index + 1)
                );
            }
        }
        total += 1;
    }
    assert_eq!(total, 6);
    assert_eq!(
        include_str!("fixtures/response-fields.tsv").lines().count(),
        39
    );
}

#[test]
fn blank_reasoning_uses_trimmed_utf16_not_bytes_or_scalar_count() {
    for text in [
        None,
        Some(""),
        Some("\u{001c}  "),
        Some(" 123456789012345 "),
        Some("😀😀😀😀😀😀😀x"),
    ] {
        assert!(residual_reasoning(text));
        let r = ChatResult {
            reasoning_content: text.map(str::to_owned),
            ..Default::default()
        };
        assert!(r.is_blank_response());
    }
    for text in ["1234567890123456", " 😃😃😃😃😃😃😃😃 "] {
        assert!(!residual_reasoning(Some(text)));
        let body =
            serde_json::json!({"choices":[{"message":{"content":" ","reasoning_content":text}}]})
                .to_string();
        assert_eq!(
            decode(Api::Chat, &body)
                .unwrap()
                .reasoning_content
                .as_deref(),
            Some(text)
        );
    }
    let r = ChatResult {
        tool_calls: vec![ToolCallSpec {
            id: "x".into(),
            name: String::new(),
            arguments_json: "{}".into(),
        }],
        ..Default::default()
    };
    assert!(!r.is_blank_response());
}

#[test]
fn tags_first_reasoning_all_closed_removed_and_unclosed_tail_is_distinct() {
    let cases = [
        (None, Some("explicit"), None, Some("explicit")),
        (Some(" \t"), Some(" "), Some(" \t"), Some(" ")),
        (Some(" plain "), None, Some(" plain "), None),
        (
            Some("pre<think> a\nb </think>mid<think>c</think>post"),
            None,
            Some("premidpost"),
            Some("a\nb"),
        ),
        (
            Some("<think>a</think> ok "),
            Some("  explicit  "),
            Some("ok"),
            Some("  explicit  "),
        ),
        (
            Some("<think>a</think> ok "),
            Some("\u{00a0}"),
            Some("ok"),
            Some("a"),
        ),
        (Some("<think>open"), None, None, Some("open")),
        (
            Some("x<think>first</think>y<think>left"),
            None,
            Some("xy<think>left"),
            Some("first"),
        ),
        (Some("<think> </think>"), None, None, None),
        (
            Some("<THINK>literal</THINK>"),
            None,
            Some("<THINK>literal</THINK>"),
            None,
        ),
    ];
    for (content, explicit, text, reasoning) in cases {
        let actual = extract_think_tags(content, explicit);
        assert_eq!(
            (actual.0.as_deref(), actual.1.as_deref()),
            (text, reasoning)
        );
    }
    assert_eq!(
        strip_think_tags(Some(" x<think>a</think>y<think>z ")).as_deref(),
        Some("xy")
    );
    assert_eq!(strip_think_tags(Some("   ")), None);
    assert_eq!(strip_think_tags(None), None);
}

#[test]
fn chat_first_choice_wins_but_later_typed_dto_must_still_decode() {
    let result=decode(Api::Chat,r#"{"extra":"ignored","choices":[{"message":{"content":"<think>private</think>one","reasoning_content":"primary"}},{"message":{"content":"two"}}]}"#).unwrap();
    assert_eq!(result.content.as_deref(), Some("one"));
    assert_eq!(result.reasoning_content.as_deref(), Some("primary"));
    rejected(
        Api::Chat,
        r#"{"choices":[{},{"message":{"content":"ignored"}}]}"#,
        DecodeError::EmptyResponse,
    );
    for bad in [
        r#"{"choices":null}"#,
        r#"{"choices":[null]}"#,
        r#"{"choices":[{"message":null}]}"#,
        r#"{"choices":[{"message":{"content":"valid"}},{"message":{"content":42}}]}"#,
        r#"{"choices":[{"message":{"tool_calls":[{"function":{"name":"x","arguments":"{}"}}]}}]}"#,
        r#"{"choices":[{"message":{"tool_calls":[{"id":"a","function":{"name":"x"}}]}}]}"#,
        r#"{"choices":[{"message":{"tool_calls":[{"id":"a","function":{"name":"x","arguments":{}}}]}}]}"#,
    ] {
        rejected(Api::Chat, bad, DecodeError::InvalidShape);
    }
}

#[test]
fn chat_filters_blank_names_preserves_arguments_lexically_and_never_imports_citations_or_timing() {
    let body = r#"{"choices":[{"message":{"tool_calls":[
        {"id":"ignored","function":{"name":"  ","arguments":"{}"}},
        {"id":" first ","function":{"name":"fixture_echo","arguments":"{\"z\":1, \"a\":2}"}},
        {"id":"second","type":"other","function":{"name":"same","arguments":" "}}
    ]}}],"knowledgeSources":[{"docId":"invented"}],"reasoningMs":999}"#;
    let r = decode(Api::Chat, body).unwrap();
    assert_eq!(r.tool_calls.len(), 2);
    assert_eq!(r.tool_calls[0].id, " first ");
    assert_eq!(r.tool_calls[0].arguments_json, r#"{"z":1, "a":2}"#);
    assert_eq!(r.tool_calls[1].arguments_json, "{}");
    assert_eq!(r.reasoning_ms, None);
    assert!(r.knowledge_sources.is_empty());
}

#[test]
fn call_id_fallback_requires_host_entropy_only_for_missing_or_blank_identifiers() {
    for (api, body) in [
        (
            Api::Chat,
            r#"{"choices":[{"message":{"tool_calls":[{"id":" ","function":{"name":"x","arguments":""}}]}}]}"#,
        ),
        (
            Api::Responses,
            r#"{"output":[{"type":"function_call","call_id":"","id":" "}]}"#,
        ),
        (
            Api::Anthropic,
            r#"{"content":[{"type":"tool_use","id":null}]}"#,
        ),
    ] {
        rejected(api, body, DecodeError::MissingIdSource);
        let mut generated = 0;
        let r = decode_nonstream(
            api,
            body,
            || {
                generated += 1;
                Some([0, 17, 34, 51, 68, 85, 70, 119])
            },
            true,
        )
        .unwrap();
        assert_eq!(generated, 1);
        assert_eq!(r.tool_calls[0].id, "call_0011223344554677");
        assert_eq!(r.tool_calls[0].arguments_json, "{}");
    }
}

#[test]
fn responses_concatenates_typed_parts_and_prefers_call_id_then_item_id() {
    let body = r#"{"output":[null,{"type":"message","content":[{"type":"output_text","text":"a"},{"type":"other","text":"skip"}]},
        {"type":"reasoning","summary":[{"type":"summary_text","text":"b"},{"type":"summary_text","text":"c"}]},
        {"type":"function_call","id":"fallback","call_id":"preferred","name":"fixture","arguments":"{\"a\": 1}"},
        {"type":"message","content":[{"type":"output_text","text":"<think>d</think>"}]},
        {"type":"function_call","id":"second","call_id":" ","arguments":"\t"}]}"#;
    let r = decode(Api::Responses, body).unwrap();
    assert_eq!(r.content.as_deref(), Some("a<think>d</think>"));
    assert_eq!(r.reasoning_content.as_deref(), Some("bc"));
    assert_eq!(r.tool_calls.len(), 2);
    assert_eq!(r.tool_calls[0].id, "preferred");
    assert_eq!(r.tool_calls[0].arguments_json, r#"{"a": 1}"#);
    assert_eq!(r.tool_calls[1].id, "second");
    assert_eq!(r.tool_calls[1].name, "");
    assert_eq!(r.tool_calls[1].arguments_json, "{}");
    rejected(
        Api::Responses,
        r#"{"output":[{"type":"message","content":null}]}"#,
        DecodeError::InvalidShape,
    );
}

#[test]
fn anthropic_preserves_order_lexical_numbers_strings_and_null_vs_absent_input() {
    let body = r#"{"content":[
        null,{"type":"text","text":"a"},{"type":"thinking","thinking":"b"},
        {"type":"tool_use","id":"id","name":"fixture","input":{ "z": [ 1.20e+02, -0, 900719925474099312345, "\u0061" ], "a": { "last":true,"first":false } }},
        {"type":"text","text":"c"},{"type":"tool_use","id":"empty","input":null},{"type":"tool_use","id":"absent"}
    ]}"#;
    let r = decode(Api::Anthropic, body).unwrap();
    assert_eq!(r.content.as_deref(), Some("ac"));
    assert_eq!(r.reasoning_content.as_deref(), Some("b"));
    assert_eq!(r.tool_calls.len(), 3);
    assert_eq!(
        r.tool_calls[0].arguments_json,
        r#"{"z":[1.20e+02,-0,900719925474099312345,"a"],"a":{"last":true,"first":false}}"#
    );
    assert_eq!(r.tool_calls[1].arguments_json, "null");
    assert_eq!(r.tool_calls[2].arguments_json, "{}");
    rejected(
        Api::Anthropic,
        r#"{"content":{}}"#,
        DecodeError::InvalidShape,
    );
}

#[test]
fn usage_projection_covers_all_five_fields_and_nested_cache_precedence() {
    let base = serde_json::json!({"choices":[{"message":{"content":"ok"}}]});
    for cached in [None, Some(0), Some(80)] {
        let mut body = base.clone();
        body["usage"] = serde_json::json!({"prompt_tokens":120,"completion_tokens":45,
            "prompt_cache_hit_tokens":60,"prompt_cache_miss_tokens":40,
            "completion_tokens_details":{"reasoning_tokens":12},"prompt_tokens_details":{"cached_tokens":cached}});
        let usage = decode(Api::Chat, &body.to_string()).unwrap().usage;
        assert_eq!(
            usage,
            ChatUsage {
                input_tokens: 120,
                output_tokens: 45,
                reasoning_tokens: 12,
                cache_read_tokens: cached.unwrap_or(60),
                cache_write_tokens: 40
            }
        );
    }
    let usage=decode(Api::Responses,r#"{"output":[{"type":"message","content":[{"type":"output_text","text":"ok"}]}],"usage":{"input_tokens":"-1","output_tokens":"bad","total_tokens":55}}"#).unwrap().usage;
    assert_eq!(usage.input_tokens, -1);
    assert!(!usage.has_data());
    assert!(!ChatUsage::default().has_data());
    assert!(ChatUsage {
        cache_write_tokens: 1,
        ..Default::default()
    }
    .has_data());
    rejected(
        Api::Chat,
        r#"{"choices":[{"message":{"content":"ok"}}],"usage":{"prompt_tokens":"bad"}}"#,
        DecodeError::InvalidShape,
    );
}

#[test]
fn errors_are_typed_and_do_not_echo_invalid_response_text() {
    for api in [Api::Chat, Api::Responses, Api::Anthropic] {
        for (body, error) in [
            ("<html>TX_SYNTHETIC_DO_NOT_LOG", DecodeError::NonJson),
            ("{TX_SYNTHETIC_DO_NOT_LOG", DecodeError::InvalidJson),
            ("[]", DecodeError::InvalidShape),
            ("{}", DecodeError::EmptyResponse),
        ] {
            rejected(api, body, error);
        }
        assert_eq!(
            decode_nonstream(api, "invalid", || panic!("must not ask for ID"), false).err(),
            Some(DecodeError::Cancelled)
        );
    }
    rejected(
        Api::Chat,
        r#"{"choices":[{"message":{"content":" ","reasoning_content":"short"}}],"usage":{"prompt_tokens":10}}"#,
        DecodeError::EmptyResponse,
    );
    rejected(
        Api::Anthropic,
        r#"{"content":[{"type":"thinking","thinking":"short"}]}"#,
        DecodeError::EmptyResponse,
    );
    rejected(
        Api::Responses,
        r#"{"output":[{"type":"reasoning","summary":[{"type":"summary_text","text":"short"}]}]}"#,
        DecodeError::EmptyResponse,
    );
}
