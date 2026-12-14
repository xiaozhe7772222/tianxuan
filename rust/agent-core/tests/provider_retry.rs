use tianxuan_agent_core::provider_retry::{
    effective_limit, is_transient, Action, Cause, Exit, Failure, FoldResult, Observed, Partial,
    PolicyError, Retry, RetryPolicy, Round, TransitionError,
};

fn observed() -> Observed {
    Observed {
        active: true,
        has_body: true,
        has_knowledge_sources: false,
        image_count: 0,
    }
}

fn round() -> Round {
    Round::new(RetryPolicy::NETWORK_DEFAULT, 12_000, None)
}

const ORDINARY: Failure<'static> = Failure::Io(&[Cause::Other]);
const TRANSIENT: Failure<'static> = Failure::Io(&[Cause::Other, Cause::TransientHttp]);
const RATE: Failure<'static> = Failure::RateLimited {
    quota_exhausted: false,
    retry_after_seconds: None,
};
const QUOTA: Failure<'static> = Failure::RateLimited {
    quota_exhausted: true,
    retry_after_seconds: Some(2),
};

fn exit(reason: Exit, partial: Partial) -> Action {
    Action::Exit { reason, partial }
}

fn retry(round: &mut Round, failure: Failure<'_>, facts: Observed) -> Retry {
    match round.fail(failure, facts).unwrap() {
        Action::ResetAndRetry(retry) => retry,
        other => panic!("expected a retry; got {other:?}"),
    }
}

#[test]
fn checks_retry_configuration_and_bounded_node_oracle() {
    assert_eq!(
        RetryPolicy::new(true, -1, 0),
        Err(PolicyError::NegativeRetries)
    );
    assert_eq!(
        RetryPolicy::new(false, 3, -1),
        Err(PolicyError::NegativeDelay)
    );
    for enabled in [false, true] {
        let p = RetryPolicy::new(enabled, 3, 1000).unwrap();
        assert_eq!(p.max_attempts(), if enabled { 4 } else { 1 });
        for invalid in [i32::MIN, -1, 0] {
            assert_eq!(
                p.delay_for_retry(invalid),
                Err(PolicyError::InvalidRetryNumber)
            );
        }
    }
    assert_eq!(RetryPolicy::NETWORK_DEFAULT.max_attempts(), 6);
    assert_eq!(
        RetryPolicy::new(true, i32::MAX, 1).unwrap().max_attempts(),
        i32::MIN
    );
    let mut counts = (0, 0);
    for line in include_str!("fixtures/retry.tsv").lines().skip(1) {
        let parts: Vec<_> = line.split('\t').collect();
        assert_eq!(parts.len(), 5);
        match parts[0] {
            "limit" => {
                let p = RetryPolicy::new(true, parts[2].parse().unwrap(), 0).unwrap();
                let limit = p.network_limit(parts[1].parse().unwrap());
                assert_eq!(limit, parts[3].parse::<i32>().unwrap());
                assert_eq!(effective_limit(limit, false), limit);
                assert_eq!(
                    effective_limit(limit, true),
                    parts[4].parse::<i32>().unwrap()
                );
                counts.0 += 1;
            }
            "delay" => {
                for (enabled, index) in [(true, 3), (false, 4)] {
                    let p = RetryPolicy::new(enabled, 5, parts[1].parse().unwrap()).unwrap();
                    assert_eq!(
                        p.delay_for_retry(parts[2].parse().unwrap()).unwrap(),
                        parts[index].parse::<i64>().unwrap()
                    );
                }
                counts.1 += 1;
            }
            _ => panic!("unknown vector"),
        }
    }
    assert_eq!(counts, (36, 80));
}

#[test]
fn at_most_ten_causes_even_for_cycles_and_wrapped_timeouts() {
    for cause in [
        Cause::Socket,
        Cause::InterruptedIo,
        Cause::Ssl,
        Cause::Eof,
        Cause::TransientHttp,
    ] {
        for depth in 0..=11 {
            let mut chain = vec![Cause::Other; depth];
            chain.push(cause);
            assert_eq!(is_transient(chain), depth < 10);
        }
    }
    assert!(!is_transient(
        [Cause::Other, Cause::Other].into_iter().cycle()
    ));
    assert!(!is_transient([]));
}

#[test]
fn ordinary_default_retries_five_times_but_large_only_once() {
    for (tokens, limit) in [(63_999, 5), (64_000, 1)] {
        let mut r = Round::new(RetryPolicy::NETWORK_DEFAULT, tokens, Some(500));
        for index in 1..=limit {
            let intent = r.intent().unwrap();
            assert_eq!(intent.attempt, index);
            assert_eq!(intent.max_attempts, limit + 1);
            let action = retry(&mut r, ORDINARY, observed());
            assert_eq!(
                action,
                Retry::Network {
                    delay_ms: 1500_i64 << (index - 1),
                    transient: false,
                    budget: limit
                }
            );
            assert!(action.counts_stream_retry());
        }
        assert_eq!(
            r.fail(ORDINARY, observed()).unwrap(),
            exit(Exit::IoExceeded, Partial::PersistPartial)
        );
        assert!(r.intent().is_none());
        assert_eq!(r.succeed(), Err(TransitionError::NotRequesting));
    }
}

#[test]
fn large_context_transient_retries_can_outnumber_displayed_attempts() {
    let mut r = Round::new(RetryPolicy::NETWORK_DEFAULT, 100_000, None);
    for index in 1..=3 {
        assert_eq!(r.intent().unwrap().max_attempts, 2);
        assert_eq!(
            retry(&mut r, TRANSIENT, observed()),
            Retry::Network {
                delay_ms: 1_500_i64 << (index - 1),
                transient: true,
                budget: 3
            }
        );
    }
    assert_eq!(r.intent().unwrap().attempt, 4);
    assert_eq!(
        r.fail(
            TRANSIENT,
            Observed {
                has_body: false,
                ..observed()
            }
        )
        .unwrap(),
        exit(Exit::IoExceeded, Partial::RemoveBubble)
    );
}

#[test]
fn disabled_suppresses_delay_but_runner_still_uses_max_retries_and_floors() {
    let p = RetryPolicy::new(false, 0, 100).unwrap();
    let mut r = Round::new(p, 100, None);
    assert_eq!(r.intent().unwrap().max_attempts, 1);
    assert_eq!(
        retry(&mut r, TRANSIENT, observed()),
        Retry::Network {
            delay_ms: 0,
            transient: true,
            budget: 3
        }
    );
    assert_eq!(
        retry(&mut r, Failure::EmptyResponse, observed()),
        Retry::EmptyResponse { delay_ms: 0 }
    );
    assert_eq!(
        r.fail(RATE, observed()).unwrap(),
        exit(Exit::RateLimitExceeded, Partial::PersistPartial)
    );
}

#[test]
fn rate_limit_countdown_is_linear_or_the_structured_retry_after() {
    let mut r = Round::new(RetryPolicy::new(true, 40, 5000).unwrap(), 42, None);
    for n in 1..=40 {
        assert_eq!(
            retry(&mut r, RATE, observed()),
            Retry::RateLimit {
                wait_seconds: (2 * n).min(60)
            }
        );
    }
    assert_eq!(
        r.fail(RATE, observed()).unwrap(),
        exit(Exit::RateLimitExceeded, Partial::PersistPartial)
    );
    let mut r = round();
    assert_eq!(
        retry(
            &mut r,
            Failure::RateLimited {
                quota_exhausted: false,
                retry_after_seconds: Some(98)
            },
            observed()
        ),
        Retry::RateLimit { wait_seconds: 98 }
    );
    assert_eq!(
        r.fail(QUOTA, observed()).unwrap(),
        exit(Exit::QuotaExhausted, Partial::RemoveBubble)
    );
}

#[test]
fn empty_io_and_429_share_a_single_counter_not_separate_allowances() {
    for first in [RATE, ORDINARY, TRANSIENT, Failure::EmptyResponse] {
        let mut r = round();
        assert!(retry(&mut r, first, observed()).counts_stream_retry());
        assert_eq!(
            retry(&mut r, Failure::EmptyResponse, observed()),
            Retry::EmptyResponse { delay_ms: 3_000 }
        );
        assert_eq!(
            r.fail(Failure::EmptyResponse, observed()).unwrap(),
            exit(Exit::EmptyResponse, Partial::RemoveBubble)
        );
    }
}

#[test]
fn output_parameter_fallback_is_once_and_does_not_consume_network_budget() {
    for (configured, reduced) in [
        (None, 4_096),
        (Some(-1), 4_096),
        (Some(0), 4_096),
        (Some(1), 1),
        (Some(3), 1),
        (Some(12_001), 6_000),
        (Some(i32::MAX), 1_073_741_823),
    ] {
        let mut r = Round::new(RetryPolicy::NETWORK_DEFAULT, 100_000, configured);
        let action = retry(&mut r, Failure::InvalidOutputTokens, observed());
        assert_eq!(
            action,
            Retry::ReduceOutput {
                max_tokens: reduced
            }
        );
        assert!(!action.counts_stream_retry());
        assert_eq!(r.intent().unwrap().max_tokens, Some(reduced));
        assert_eq!(r.intent().unwrap().attempt, 1);
        assert!(retry(&mut r, ORDINARY, observed()).counts_stream_retry());
        assert_eq!(
            r.fail(Failure::InvalidOutputTokens, observed()).unwrap(),
            exit(Exit::InvalidOutputTokens, Partial::Unchanged)
        );
    }
}

#[test]
fn fold_blocks_requests_and_only_then_permits_exactly_one_image_strip() {
    let mut r = round();
    let images = Observed {
        image_count: 4,
        ..observed()
    };
    assert_eq!(
        r.after_fold(FoldResult::Folded),
        Err(TransitionError::NoPendingFold)
    );
    assert_eq!(
        r.fail(Failure::ContextOverflow, images).unwrap(),
        Action::RequestMechanicalFold
    );
    assert_eq!(r.intent(), None);
    assert_eq!(r.succeed(), Err(TransitionError::NotRequesting));
    assert_eq!(
        r.fail(ORDINARY, images),
        Err(TransitionError::NotRequesting)
    );
    assert_eq!(
        r.after_fold(FoldResult::Folded).unwrap(),
        Action::ResetAndRetry(Retry::ReassembleAfterFold)
    );
    assert_eq!(
        r.after_fold(FoldResult::Unavailable),
        Err(TransitionError::NoPendingFold)
    );
    assert_eq!(
        retry(&mut r, Failure::ContextOverflow, images),
        Retry::StripImages {
            count: 4,
            overflow: true
        }
    );
    assert_eq!(r.intent().unwrap().attempt, 1);
    assert_eq!(
        r.fail(Failure::ContextOverflow, images).unwrap(),
        exit(Exit::ContextTooLarge, Partial::PersistPartial)
    );
}

#[test]
fn unavailable_fold_strips_only_existing_images_and_knowledge_never_folds() {
    for has_body in [true, false] {
        let partial = if has_body {
            Partial::PersistPartial
        } else {
            Partial::RemoveBubble
        };
        let plain = Observed {
            has_body,
            ..observed()
        };
        let mut r = round();
        assert_eq!(
            r.fail(Failure::ContextOverflow, plain).unwrap(),
            Action::RequestMechanicalFold
        );
        assert_eq!(
            r.after_fold(FoldResult::Unavailable).unwrap(),
            exit(Exit::ContextTooLarge, partial)
        );
        let mut r = round();
        let images = Observed {
            image_count: 1,
            ..plain
        };
        assert_eq!(
            r.fail(Failure::ContextOverflow, images).unwrap(),
            Action::RequestMechanicalFold
        );
        assert_eq!(
            r.after_fold(FoldResult::Unavailable).unwrap(),
            Action::ResetAndRetry(Retry::StripImages {
                count: 1,
                overflow: true
            })
        );
        assert_eq!(
            r.fail(Failure::Other("image input"), images).unwrap(),
            exit(Exit::ModelError, partial)
        );
        let knowledge = Observed {
            has_knowledge_sources: true,
            ..images
        };
        assert_eq!(
            round().fail(Failure::ContextOverflow, knowledge).unwrap(),
            exit(Exit::KnowledgeTooLarge, partial)
        );
    }
}

#[test]
fn vision_fallback_only_for_exact_markers_and_images_present() {
    let images = Observed {
        image_count: 2,
        ..observed()
    };
    for text in [
        "do not support image",
        "Does Not Support Image",
        "IMAGE INPUT",
        "supports image",
        "image not supported",
        "不支持图片",
        "不支持图像",
        "图片输入",
        "图像输入",
    ] {
        let mut r = round();
        assert_eq!(
            retry(&mut r, Failure::Other(text), images),
            Retry::StripImages {
                count: 2,
                overflow: false
            }
        );
        assert_eq!(
            r.fail(Failure::Other(text), images).unwrap(),
            exit(Exit::ModelError, Partial::PersistPartial)
        );
        assert_eq!(
            round().fail(Failure::Other(text), observed()).unwrap(),
            exit(Exit::ModelError, Partial::PersistPartial)
        );
    }
    assert_eq!(
        round()
            .fail(Failure::Other("invalid parameter"), images)
            .unwrap(),
        exit(Exit::ModelError, Partial::PersistPartial)
    );
}

#[test]
fn local_callback_failure_never_replays_and_cancellation_preserves_partial() {
    for has_body in [true, false] {
        let stopped = Observed {
            active: false,
            has_body,
            ..observed()
        };
        for failure in [Failure::Cancelled, ORDINARY, TRANSIENT] {
            let partial = if has_body {
                Partial::PersistCancelledOrRemove
            } else {
                Partial::RemoveBubble
            };
            assert_eq!(
                round().fail(failure, stopped).unwrap(),
                exit(Exit::Cancelled, partial)
            );
        }
        let partial = if has_body {
            Partial::PersistPartial
        } else {
            Partial::RemoveBubble
        };
        assert_eq!(
            round()
                .fail(
                    Failure::LocalStreamHandling,
                    Observed {
                        has_body,
                        ..observed()
                    }
                )
                .unwrap(),
            exit(Exit::LocalStreamHandling, partial)
        );
    }
}

#[test]
fn cancellation_during_specialized_catches_or_fold_does_not_retry() {
    for error in [
        RATE,
        QUOTA,
        Failure::InvalidOutputTokens,
        Failure::ContextOverflow,
        Failure::EmptyResponse,
    ] {
        assert_eq!(
            round()
                .fail(
                    error,
                    Observed {
                        active: false,
                        ..observed()
                    }
                )
                .unwrap(),
            exit(Exit::Cancelled, Partial::Unchanged)
        );
    }
    let mut r = round();
    assert_eq!(
        r.fail(Failure::ContextOverflow, observed()).unwrap(),
        Action::RequestMechanicalFold
    );
    assert_eq!(
        r.after_fold(FoldResult::Cancelled).unwrap(),
        exit(Exit::Cancelled, Partial::Unchanged)
    );
    assert!(r.intent().is_none());
}

#[test]
fn success_records_original_estimate_once_and_rejects_late_errors() {
    let mut r = round();
    assert!(retry(&mut r, TRANSIENT, observed()).counts_stream_retry());
    assert!(!retry(&mut r, Failure::InvalidOutputTokens, observed()).counts_stream_retry());
    assert_eq!(r.succeed(), Ok(12_000));
    assert_eq!(r.intent(), None);
    assert_eq!(r.succeed(), Err(TransitionError::NotRequesting));
    assert_eq!(
        r.fail(ORDINARY, observed()),
        Err(TransitionError::NotRequesting)
    );
}

#[test]
fn throws_are_not_returned_failures() {
    for reason in [
        Exit::Cancelled,
        Exit::RateLimitExceeded,
        Exit::InvalidOutputTokens,
        Exit::IoExceeded,
    ] {
        assert!(reason.propagates());
    }
    for reason in [
        Exit::LocalStreamHandling,
        Exit::QuotaExhausted,
        Exit::KnowledgeTooLarge,
        Exit::ContextTooLarge,
        Exit::EmptyResponse,
        Exit::ModelError,
    ] {
        assert!(!reason.propagates());
    }
}
