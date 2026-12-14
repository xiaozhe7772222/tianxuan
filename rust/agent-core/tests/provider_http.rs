use tianxuan_agent_core::{
    provider_http::{
        context_overflow, invalid_output_tokens, looks_like_json, Api, Classification, Diagnostic,
        ErrorResponse, Kind,
    },
    provider_retry::{Action, Exit, Observed, Partial, Retry, RetryPolicy, Round},
};

const APIS: [Api; 3] = [Api::Chat, Api::Responses, Api::Anthropic];
const ASK: &str = r#"{"error":{"message":"temporarily rate limited"}}"#;
const OVERFLOW: &str = r#"{"error":{"message":"maximum context length exceeded"}}"#;
const OUTPUT: &str = r#"{"error":{"message":"Invalid max_tokens: must be greater than 0"}}"#;

fn response(api: Api, status: u16, body: &str) -> ErrorResponse<'_> {
    ErrorResponse {
        api,
        status,
        body,
        streaming: false,
        retry_after: None,
        now_epoch_seconds: 1000,
    }
}

fn classify(api: Api, streaming: bool, status: u16, body: &str) -> Classification {
    ErrorResponse {
        streaming,
        ..response(api, status, body)
    }
    .classify_v0460(|_| panic!("no date header"))
    .unwrap()
}

fn outer(c: Classification, active: bool) -> Action {
    Round::new(RetryPolicy::NETWORK_DEFAULT, 64_000, None)
        .fail(
            c.into_failure(),
            Observed {
                active,
                has_body: false,
                has_knowledge_sources: false,
                image_count: 2,
            },
        )
        .unwrap()
}

#[test]
fn marker_tables_and_upstream_bodies_are_distinct_and_exhaustive() {
    let mut fields = Vec::new();
    let mut invalid = Vec::new();
    let mut counts = [0_usize; 5];
    for line in include_str!("fixtures/provider-http.tsv").lines().skip(1) {
        let (tag, value) = line.split_once('\t').unwrap();
        match tag {
            "overflow" => {
                counts[0] += 1;
                assert!(context_overflow(&value.to_uppercase()));
            }
            "limit" => {
                counts[1] += 1;
                let body = serde_json::json!({"error":{"message":value}}).to_string();
                assert_eq!(
                    classify(Api::Chat, false, 429, &body).kind,
                    Kind::RateLimit {
                        quota_exhausted: true
                    }
                );
            }
            "field" => fields.push(value),
            "invalid" => invalid.push(value),
            "positive" => {
                counts[2] += 1;
                assert!(context_overflow(value));
                assert!(!invalid_output_tokens(value));
            }
            "negative" => {
                counts[3] += 1;
                assert!(!context_overflow(value));
            }
            "formatted429" => {
                counts[4] += 1;
                assert!(value.contains("额度已用尽"));
            }
            _ => panic!("unexpected row"),
        }
    }
    assert_eq!(counts, [18, 7, 6, 5, 1]);
    assert_eq!((fields.len(), invalid.len()), (4, 8));
    for field in fields {
        assert!(!invalid_output_tokens(field));
        for marker in &invalid {
            let text = format!("{marker} {field}");
            assert!(invalid_output_tokens(&text.to_uppercase()));
            assert!(!invalid_output_tokens(&format!("{text} context length")));
            assert!(!invalid_output_tokens(marker));
        }
    }
}

#[test]
fn every_api_in_both_modes_orders_status_before_body_and_overflow_before_output_errors() {
    for api in APIS {
        for streaming in [false, true] {
            for status in [200, 201, 204, 206, 299] {
                assert!(ErrorResponse {
                    streaming,
                    ..response(api, status, OVERFLOW)
                }
                .classify_v0460(|_| None)
                .is_none());
            }
            for status in 500..=599 {
                assert_eq!(
                    classify(api, streaming, status, OVERFLOW).kind,
                    Kind::TransientHttp
                );
            }
            assert_eq!(
                classify(api, streaming, 429, OVERFLOW).kind,
                Kind::RateLimit {
                    quota_exhausted: true
                }
            );
            for body in ["", "<html>413</html>", OUTPUT] {
                assert_eq!(
                    classify(api, streaming, 413, body).kind,
                    Kind::ContextOverflow
                );
            }
            assert_eq!(
                classify(api, streaming, 400, OVERFLOW).kind,
                Kind::ContextOverflow
            );
            assert_eq!(
                classify(api, streaming, 400, OUTPUT).kind,
                Kind::InvalidOutputTokens
            );
            assert_eq!(
                classify(api, streaming, 400, "bad tool schema").kind,
                Kind::Rejected
            );
        }
    }
}

#[test]
fn json_shape_gate_is_only_a_prefix_check_and_strips_one_initial_bom() {
    for value in ["{}", " \r\n[", "\u{feff}\t[ ]", "\u{00a0}{bad", "\u{001c}{"] {
        assert!(looks_like_json(value));
    }
    for value in [
        "",
        " ",
        "null",
        "true",
        "123",
        "<html>",
        "\u{feff}<!DOCTYPE html>",
        " \u{feff}{}",
        "\u{85}{}",
    ] {
        assert!(!looks_like_json(value));
    }
}

#[test]
fn common_diagnostics_do_not_leak_provider_text_or_header_data() {
    for (status, body, category) in [
        (400, "\u{feff} <html>hidden</html>", Diagnostic::WebPage),
        (401, "txt", Diagnostic::NonJson),
        (413, "", Diagnostic::BodyTooLarge),
        (
            403,
            r#"{"error":{"message":"Free Tier now closed"}}"#,
            Diagnostic::FreeQuota,
        ),
        (401, "{}", Diagnostic::Unauthorized),
        (
            429,
            r#"{"error":{"message":"UNAUTHORIZED"}}"#,
            Diagnostic::Unauthorized,
        ),
        (402, "{}", Diagnostic::Balance),
        (
            400,
            r#"{"error":{"message":"余额不足"}}"#,
            Diagnostic::Balance,
        ),
        (429, ASK, Diagnostic::RateOrQuota),
        (404, "{}", Diagnostic::NotFound),
        (400, r#"{"error":{"message":"  "}}"#, Diagnostic::NoDetail),
        (400, r#"{"error":{"message":false}}"#, Diagnostic::Detail),
        (400, r#"{"error":{"message":null}}"#, Diagnostic::Detail),
        (400, "{malformed", Diagnostic::Detail),
    ] {
        assert_eq!(
            classify(Api::Chat, false, status, body).diagnostic,
            category
        );
    }
    for api in APIS {
        for status in [400, 401, 402, 403, 404, 413, 429, 503] {
            let reply = ErrorResponse {
                retry_after: Some("TX_SYNTHETIC_DO_NOT_LOG"),
                ..response(
                    api,
                    status,
                    r#"{"error":{"message":"TX_SYNTHETIC_DO_NOT_LOG"}}"#,
                )
            }
            .classify_v0460(|_| None)
            .unwrap();
            assert!(!format!("{reply:?}").contains("TX_SYNTHETIC_DO_NOT_LOG"));
        }
    }
}

#[test]
fn original_429_false_positive_is_a_named_legacy_constraint_not_a_recommendation() {
    for api in APIS {
        let generic = classify(api, false, 429, ASK);
        assert_eq!(generic.diagnostic, Diagnostic::RateOrQuota);
        assert_eq!(
            generic.kind,
            Kind::RateLimit {
                quota_exhausted: true
            }
        );
        assert_eq!(
            outer(generic, true),
            Action::Exit {
                reason: Exit::QuotaExhausted,
                partial: Partial::RemoveBubble
            }
        );
        for body in [
            "<html>retry</html>",
            "wait",
            r#"{"error":{"message":"invalid API key"}}"#,
        ] {
            let reply = classify(api, true, 429, body);
            assert_eq!(
                reply.kind,
                Kind::RateLimit {
                    quota_exhausted: false
                }
            );
            assert_eq!(
                outer(reply, true),
                Action::ResetAndRetry(Retry::RateLimit { wait_seconds: 2 })
            );
        }
    }
}

#[test]
fn numeric_retry_after_is_signed_trimmed_clamped_and_precedes_dates() {
    for status in [429, 500, 524, 599] {
        for (raw, expected) in [
            ("-9223372036854775808", 1),
            ("0", 1),
            (" 1 ", 1),
            ("+12", 12),
            ("299", 299),
            ("300", 300),
            ("301", 300),
            ("9223372036854775807", 300),
        ] {
            let input = ErrorResponse {
                retry_after: Some(raw),
                ..response(Api::Chat, status, "")
            };
            assert_eq!(
                input
                    .classify_v0460(|_| panic!("date should not parse"))
                    .unwrap()
                    .retry_after_seconds,
                Some(expected)
            );
        }
    }
    let other = ErrorResponse {
        retry_after: Some("45"),
        ..response(Api::Chat, 400, "")
    };
    assert_eq!(
        other
            .classify_v0460(|_| panic!("date should not parse"))
            .unwrap()
            .retry_after_seconds,
        None
    );
}

#[test]
fn dates_require_429_and_a_future_absolute_time() {
    let raw = "  Thu, 1 Jan 1970 00:16:42 GMT  ";
    for (epoch, expect) in [
        (None, None),
        (Some(999), None),
        (Some(1000), None),
        (Some(1002), Some(2)),
        (Some(1301), Some(300)),
    ] {
        let input = ErrorResponse {
            retry_after: Some(raw),
            ..response(Api::Chat, 429, "")
        };
        let actual = input
            .classify_v0460(|s| {
                assert_eq!(s, raw.trim());
                epoch
            })
            .unwrap();
        assert_eq!(actual.retry_after_seconds, expect);
    }
    let transient = ErrorResponse {
        retry_after: Some(raw),
        ..response(Api::Responses, 503, "")
    };
    assert_eq!(
        transient
            .classify_v0460(|_| panic!("5xx ignores dates"))
            .unwrap()
            .retry_after_seconds,
        None
    );
}

#[test]
fn stream_body_limit_counts_utf16_units_only_for_chat_and_responses() {
    let marker = "context_length";
    let exact = format!("{}{marker}", "😀".repeat((512 - marker.len()) / 2));
    let cut = format!("x{exact}");
    assert_eq!(exact.encode_utf16().count(), 512);
    for api in APIS {
        assert_eq!(classify(api, true, 400, &exact).kind, Kind::ContextOverflow);
        assert_eq!(classify(api, false, 400, &cut).kind, Kind::ContextOverflow);
        assert_eq!(
            classify(api, true, 400, &cut).kind,
            if api == Api::Anthropic {
                Kind::ContextOverflow
            } else {
                Kind::Rejected
            }
        );
        let split = format!("{}😀{marker}", "x".repeat(511));
        assert_eq!(
            classify(api, true, 400, &split).kind,
            if api == Api::Anthropic {
                Kind::ContextOverflow
            } else {
                Kind::Rejected
            }
        );
    }
}

#[test]
fn stream_options_fallback_is_chat_stream_only_once_and_never_when_cancelled() {
    let body = r#"{"error":{"message":"unknown STREAM_OPTIONS"}}"#;
    for api in APIS {
        for streaming in [false, true] {
            for status in [400, 413, 429, 503] {
                let c = classify(api, streaming, status, body);
                for included_usage in [true, false] {
                    for active in [true, false] {
                        assert_eq!(
                            c.retry_without_stream_options(included_usage, active),
                            api == Api::Chat
                                && streaming
                                && status == 400
                                && included_usage
                                && active
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn responses_nested_error_and_custom_message_fallback_are_distinct() {
    let body = r#"{"response":{"error":{"message":"no image input"}},"ignored":"unrelated"}"#;
    let nested = classify(Api::Responses, false, 400, body);
    assert_eq!(nested.diagnostic, Diagnostic::Responses);
    assert_eq!(
        outer(nested, true),
        Action::ResetAndRetry(Retry::StripImages {
            count: 2,
            overflow: false
        })
    );
    let shadow =
        r#"{"error":{"message":"bad schema"},"response":{"error":{"message":"no image input"}}}"#;
    assert_eq!(
        outer(classify(Api::Responses, false, 400, shadow), true),
        Action::Exit {
            reason: Exit::ModelError,
            partial: Partial::RemoveBubble
        }
    );
    let distant = format!(
        r#"{{"filler":"{}","response":{{"error":{{"message":"image input"}}}}}}"#,
        "x".repeat(600)
    );
    assert_eq!(
        outer(classify(Api::Responses, false, 400, &distant), true),
        Action::ResetAndRetry(Retry::StripImages {
            count: 2,
            overflow: false
        })
    );
    assert_eq!(
        classify(Api::Anthropic, false, 400, &distant).diagnostic,
        Diagnostic::Anthropic
    );
    assert_eq!(
        outer(classify(Api::Anthropic, false, 400, &distant), true),
        Action::Exit {
            reason: Exit::ModelError,
            partial: Partial::RemoveBubble
        }
    );
}

#[test]
fn typed_http_errors_flow_to_the_outer_retry_machine_without_raw_messages() {
    for api in APIS {
        let transient = ErrorResponse {
            retry_after: Some("56"),
            ..response(api, 524, "")
        }
        .classify_v0460(|_| None)
        .unwrap();
        assert_eq!(transient.retry_after_seconds, Some(56));
        assert_eq!(
            outer(transient, true),
            Action::ResetAndRetry(Retry::Network {
                delay_ms: 1500,
                transient: true,
                budget: 3
            })
        );
        assert_eq!(
            outer(transient, false),
            Action::Exit {
                reason: Exit::Cancelled,
                partial: Partial::RemoveBubble
            }
        );
        assert_eq!(
            outer(classify(api, false, 400, OVERFLOW), true),
            Action::RequestMechanicalFold
        );
        assert_eq!(
            outer(classify(api, false, 400, OUTPUT), true),
            Action::ResetAndRetry(Retry::ReduceOutput { max_tokens: 4096 })
        );
        assert_eq!(
            outer(classify(api, false, 400, OUTPUT), false),
            Action::Exit {
                reason: Exit::Cancelled,
                partial: Partial::Unchanged
            }
        );
    }
}
