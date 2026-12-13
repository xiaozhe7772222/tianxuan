use tianxuan_agent_core::provider_http::{Api, ErrorResponse, Kind, QuotaEvidence, QuotaReview};
use tianxuan_agent_core::provider_retry::{
    Action, Exit, Observed, Partial, Retry, RetryPolicy, Round,
};

const APIS: [Api; 3] = [Api::Chat, Api::Responses, Api::Anthropic];
const LIMIT: &str = r#"{"error":{"message":"temporarily rate limited"}}"#;

fn input(api: Api, streaming: bool, body: &str) -> ErrorResponse<'_> {
    ErrorResponse {
        api,
        streaming,
        status: 429,
        body,
        retry_after: Some("7"),
        now_epoch_seconds: 100,
    }
}

fn review(api: Api, streaming: bool, body: &str) -> QuotaReview {
    let r = input(api, streaming, body);
    let review = r.review_rate_limit(|_| None).unwrap();
    assert_eq!(r.classify_v0460(|_| None), Some(review.legacy));
    review
}

#[test]
fn corrected_candidate_uses_only_server_evidence_and_does_not_change_legacy_results() {
    for api in APIS {
        for streaming in [true, false] {
            for body in [
                LIMIT,
                r#"{"error":{"message":"Too Many Requests"}}"#,
                r#"{"error":{"message":"请求频率超限"}}"#,
                r#"{"error":{"message":"请求过于频繁"}}"#,
                r#"{"error":{"code":"rate_limit_exceeded"}}"#,
                r#"{"error":{"type":"RATE_LIMIT_ERROR"}}"#,
                r#"{"error":{"code":"too_many_requests","message":"try again"}}"#,
                "\u{feff}{\"error\":{\"message\":\"rate limit\"}}",
            ] {
                let r = review(api, streaming, body);
                assert_eq!(
                    r.legacy.kind,
                    Kind::RateLimit {
                        quota_exhausted: true
                    }
                );
                assert_eq!(r.evidence, QuotaEvidence::TemporaryLimit);
                let candidate = r.candidate().unwrap();
                assert_eq!(
                    candidate.kind,
                    Kind::RateLimit {
                        quota_exhausted: false
                    }
                );
                assert_eq!(candidate.retry_after_seconds, Some(7));
                assert_eq!(candidate.status, 429);
            }
        }
    }
}

#[test]
fn explicit_exhaustion_wins_even_with_temporary_words_or_retry_after() {
    for text in [
        "insufficient_quota",
        "allocated quota",
        "quota exceeded",
        "quota exhausted",
        "resource_exhausted",
        "余额不足",
        "额度已用尽",
        "insufficient balance",
        "insufficient_balance",
        "quota_exceeded",
        "quota_exhausted",
        "额度已耗尽",
    ] {
        for field in ["code", "type", "message"] {
            let mut body = serde_json::json!({"error":{"code":"rate_limit_error","message":"Too many requests"}});
            body["error"][field] = text.into();
            let r = review(Api::Chat, true, &body.to_string());
            assert_eq!(r.evidence, QuotaEvidence::Exhaustion);
            assert_eq!(
                r.candidate().unwrap().kind,
                Kind::RateLimit {
                    quota_exhausted: true
                }
            );
        }
    }
}

#[test]
fn no_extra_retry_for_unknown_truncated_untrusted_or_non429_input() {
    for body in [
        "",
        "Too many requests",
        "<html>rate limit</html>",
        "{",
        "[]",
        "{}",
        r#"{"error":"rate limit"}"#,
        r#"{"error":{"message":"try again"}}"#,
        r#"{"error":{"message":false}}"#,
        r#"{"irrelevant":"rate limit","error":{"hint":"too many requests"}}"#,
        r#"{"error":{"type":"other_rate_limit_error"}}"#,
    ] {
        let r = review(Api::Chat, true, body);
        assert_eq!(r.evidence, QuotaEvidence::Unknown);
        assert_eq!(r.candidate(), None);
    }
    for status in [200, 400, 401, 402, 403, 404, 413, 500, 503] {
        let req = ErrorResponse {
            status,
            ..input(Api::Chat, true, LIMIT)
        };
        assert_eq!(req.review_rate_limit(|_| panic!("not a 429")), None);
    }
    let long = format!(
        r#"{{"error":{{"message":"rate limit"}},"pad":"{}"}}"#,
        "😀".repeat(250)
    );
    for api in APIS {
        assert_eq!(
            review(api, false, &long).evidence,
            QuotaEvidence::TemporaryLimit
        );
        assert_eq!(
            review(api, true, &long).evidence,
            if api == Api::Anthropic {
                QuotaEvidence::TemporaryLimit
            } else {
                QuotaEvidence::Unknown
            }
        );
    }
}

#[test]
fn responses_nested_error_is_protocol_specific_and_does_not_override_a_primary_error() {
    let nested = r#"{"response":{"error":{"type":"rate_limit_error"}}}"#;
    for api in [Api::Chat, Api::Anthropic] {
        assert_eq!(review(api, false, nested).evidence, QuotaEvidence::Unknown);
    }
    assert_eq!(
        review(Api::Responses, false, nested).evidence,
        QuotaEvidence::TemporaryLimit
    );
    let conflict = r#"{"response":{"error":{"type":"rate_limit_error"}},"error":{"code":"insufficient_quota"}}"#;
    assert_eq!(
        review(Api::Responses, false, conflict).evidence,
        QuotaEvidence::Exhaustion
    );
}

#[test]
fn candidate_still_obeys_cancellation_and_the_original_large_context_retry_budget() {
    let reviewed = review(Api::Chat, true, LIMIT);
    let candidate = reviewed.candidate().unwrap();
    let sample = Observed {
        active: true,
        has_body: false,
        has_knowledge_sources: false,
        image_count: 0,
    };
    let mut round = Round::new(RetryPolicy::NETWORK_DEFAULT, 64_000, None);
    assert_eq!(
        round.fail(candidate.into_failure(), sample).unwrap(),
        Action::ResetAndRetry(Retry::RateLimit { wait_seconds: 7 })
    );
    assert_eq!(
        round.fail(candidate.into_failure(), sample).unwrap(),
        Action::Exit {
            reason: Exit::RateLimitExceeded,
            partial: Partial::RemoveBubble
        }
    );
    let mut stopped = Round::new(RetryPolicy::NETWORK_DEFAULT, 1, None);
    assert_eq!(
        stopped
            .fail(
                candidate.into_failure(),
                Observed {
                    active: false,
                    ..sample
                }
            )
            .unwrap(),
        Action::Exit {
            reason: Exit::Cancelled,
            partial: Partial::Unchanged
        }
    );
    assert_eq!(stopped.intent(), None);
}
