use tianxuan_workspace_ingress::{
    Decision, Delivery, FrameError, Receiver, Reject, Scope, Summary, MAX_BYTES, MAX_WINDOW_MS,
};

const EMPTY: Summary = Summary {
    rows: 0,
    marked_owned: 0,
    adjacent_ties: 0,
};
const BINDING: u32 = 0xf101_0203;
fn empty(round: u16) -> [u8; 16] {
    let mut header = *b"TXWI\x01\x01\x00\x39\xf1\x01\x02\x03\x00\x00\x00\x00";
    header[12..14].copy_from_slice(&round.to_be_bytes());
    header
}
fn explicit(round: u16, reviewed: &[u8]) -> Decision<'_> {
    Decision::Confirmed {
        binding: BINDING,
        round,
        scope: Scope::SyntheticWorkspaceSummary,
        confirmed_ms: 101,
        expires_ms: 200,
        reviewed,
    }
}
fn delivery(round: u16, payload: &[u8]) -> Delivery<'_> {
    Delivery {
        binding: BINDING,
        round,
        now_ms: 101,
        decision: explicit(round, payload),
        payload,
    }
}
fn receiver() -> Receiver {
    Receiver::new(BINDING).unwrap()
}

#[test]
fn no_decision_or_negative_decision_never_exposes_a_parser_result() {
    let oversize = [0; MAX_BYTES + 1];
    for payload in [&empty(1)[..], &[][..], &oversize[..]] {
        for (decision, error) in [
            (Decision::Missing, Reject::Missing),
            (Decision::Declined, Reject::Declined),
            (Decision::Cancelled, Reject::Cancelled),
            (Decision::Inactive, Reject::Inactive),
            (Decision::Revoked, Reject::Revoked),
        ] {
            let mut rx = receiver();
            assert_eq!(
                rx.ingest(Delivery {
                    decision,
                    ..delivery(1, payload)
                }),
                Err(error)
            );
            if matches!(error, Reject::Revoked | Reject::Inactive) {
                assert_eq!(rx.ingest(delivery(2, &empty(2))), Err(Reject::Closed));
            } else {
                assert_eq!(rx.ingest(delivery(1, &empty(1))), Err(Reject::WrongRound));
                assert_eq!(rx.ingest(delivery(2, &empty(2))), Ok(EMPTY));
            }
        }
    }
}

#[test]
fn a_different_scope_or_another_requests_decision_cannot_authorize_a_valid_frame() {
    let bytes = empty(1);
    for (binding, round, scope, error) in [
        (
            0,
            1,
            Scope::SyntheticWorkspaceSummary,
            Reject::DecisionMismatch,
        ),
        (
            BINDING - 1,
            1,
            Scope::SyntheticWorkspaceSummary,
            Reject::DecisionMismatch,
        ),
        (
            BINDING,
            0,
            Scope::SyntheticWorkspaceSummary,
            Reject::DecisionMismatch,
        ),
        (
            BINDING,
            2,
            Scope::SyntheticWorkspaceSummary,
            Reject::DecisionMismatch,
        ),
        (BINDING, 1, Scope::SingleFile, Reject::WrongScope),
        (BINDING, 1, Scope::Other, Reject::WrongScope),
    ] {
        let mut rx = receiver();
        let decision = Decision::Confirmed {
            binding,
            round,
            scope,
            confirmed_ms: 100,
            expires_ms: 200,
            reviewed: &bytes,
        };
        assert_eq!(
            rx.ingest(Delivery {
                decision,
                ..delivery(1, &bytes)
            }),
            Err(error)
        );
        assert_eq!(rx.ingest(delivery(1, &bytes)), Err(Reject::WrongRound));
    }
}

#[test]
fn approval_window_is_half_open_bounded_and_signed_overflow_safe() {
    assert_eq!(MAX_WINDOW_MS, 60_000);
    for (confirmed_ms, expires_ms, now_ms, expected) in [
        (0, 1, 0, Ok(EMPTY)),
        (1, 2, 1, Ok(EMPTY)),
        (100, 60_100, 60_099, Ok(EMPTY)),
        (100, 60_100, 60_100, Err(Reject::OutsideWindow)),
        (100, 200, 99, Err(Reject::OutsideWindow)),
        (100, 200, 201, Err(Reject::OutsideWindow)),
        (10, 10, 10, Err(Reject::InvalidWindow)),
        (11, 10, 10, Err(Reject::InvalidWindow)),
        (1, 60_002, 1, Err(Reject::InvalidWindow)),
        (-1, 1, 0, Err(Reject::InvalidWindow)),
        (i64::MIN, i64::MAX, 100, Err(Reject::InvalidWindow)),
        (0, i64::MAX, 100, Err(Reject::InvalidWindow)),
        (1, i64::MIN, 1, Err(Reject::InvalidWindow)),
        (i64::MAX - 1, i64::MAX, i64::MAX - 1, Ok(EMPTY)),
        (i64::MAX - 1, i64::MAX, i64::MAX, Err(Reject::OutsideWindow)),
    ] {
        let bytes = empty(1);
        let decision = Decision::Confirmed {
            binding: BINDING,
            round: 1,
            scope: Scope::SyntheticWorkspaceSummary,
            confirmed_ms,
            expires_ms,
            reviewed: &bytes,
        };
        let mut rx = receiver();
        assert_eq!(
            rx.ingest(Delivery {
                decision,
                now_ms,
                ..delivery(1, &bytes)
            }),
            expected
        );
        assert_eq!(rx.ingest(delivery(1, &bytes)), Err(Reject::WrongRound));
    }
}

#[test]
fn monotonic_clock_regression_or_detach_irreversibly_closes_that_instance() {
    let mut negative = receiver();
    assert_eq!(
        negative.ingest(Delivery {
            now_ms: -1,
            ..delivery(1, &empty(1))
        }),
        Err(Reject::Clock)
    );
    assert_eq!(negative.ingest(delivery(2, &empty(2))), Err(Reject::Closed));
    let mut rx = receiver();
    assert_eq!(rx.ingest(delivery(1, &empty(1))), Ok(EMPTY));
    assert_eq!(
        rx.ingest(Delivery {
            now_ms: 100,
            ..delivery(2, &empty(2))
        }),
        Err(Reject::Clock)
    );
    assert_eq!(rx.ingest(delivery(3, &empty(3))), Err(Reject::Closed));
    let mut closed = receiver();
    closed.detach();
    closed.detach();
    assert_eq!(closed.ingest(delivery(1, &empty(1))), Err(Reject::Closed));
}

#[test]
fn wrong_envelope_does_not_consume_but_bad_payload_consumes_the_correct_turn() {
    assert!(matches!(Receiver::new(0), Err(Reject::WrongBinding)));
    let mut rx = receiver();
    for binding in [0, 1, BINDING - 1, u32::MAX] {
        assert_eq!(
            rx.ingest(Delivery {
                binding,
                ..delivery(1, &empty(1))
            }),
            Err(Reject::WrongBinding)
        );
    }
    for round in [0, 2, u16::MAX] {
        assert_eq!(
            rx.ingest(delivery(round, &empty(round))),
            Err(Reject::WrongRound)
        );
    }
    assert_eq!(
        rx.ingest(delivery(1, &empty(2))),
        Err(Reject::Frame(FrameError::Context))
    );
    assert_eq!(rx.ingest(delivery(1, &empty(1))), Err(Reject::WrongRound));
    assert_eq!(rx.ingest(delivery(2, &empty(2))), Ok(EMPTY));
    assert_eq!(rx.ingest(delivery(2, &empty(2))), Err(Reject::WrongRound));
    assert_eq!(
        rx.ingest(delivery(3, &[])),
        Err(Reject::Frame(FrameError::Header))
    );
    assert_eq!(rx.ingest(delivery(3, &empty(3))), Err(Reject::WrongRound));
    assert_eq!(rx.ingest(delivery(4, &empty(4))), Ok(EMPTY));
}

#[test]
fn reviewed_bytes_must_be_exact_even_if_the_new_frame_would_also_be_valid() {
    let mut original = empty(1).to_vec();
    original[15] = 1;
    original.extend_from_slice(&[0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    let mut valid_changes = 0;
    for bit in 0..original.len() * 8 {
        let mut altered = original.clone();
        altered[bit / 8] ^= 1 << (bit % 8);
        valid_changes += usize::from(receiver().ingest(delivery(1, &altered)).is_ok());
        let mut rx = receiver();
        assert_eq!(
            rx.ingest(Delivery {
                decision: explicit(1, &original),
                ..delivery(1, &altered)
            }),
            Err(Reject::Changed)
        );
        assert_eq!(rx.ingest(delivery(1, &original)), Err(Reject::WrongRound));
    }
    assert_eq!(valid_changes, 65); // all timestamp bits and the Boolean low bit
    let oversize = [0; MAX_BYTES + 1];
    for (reviewed, payload) in [
        (&oversize[..], &original[..]),
        (&original[..], &oversize[..]),
    ] {
        assert_eq!(
            receiver().ingest(Delivery {
                decision: explicit(1, reviewed),
                ..delivery(1, payload)
            }),
            Err(Reject::TooLarge)
        );
    }
}

#[test]
fn all_65535_rounds_then_no_wrap_or_replay() {
    let mut rx = receiver();
    for round in 1..=u16::MAX {
        assert_eq!(rx.ingest(delivery(round, &empty(round))), Ok(EMPTY));
    }
    for round in [0, 1, u16::MAX] {
        assert_eq!(
            rx.ingest(delivery(round, &empty(round))),
            Err(Reject::Exhausted)
        );
    }
}

#[test]
fn preview_sequence_decline_then_new_gesture_then_changed_or_late_delivery() {
    fn prepared(round: u16) -> Vec<u8> {
        let mut bytes = empty(round).to_vec();
        bytes[15] = 3;
        for (slot, time, owned) in [(3, i64::MIN, 1), (1, 7, 0), (2, 7, 1)] {
            bytes.extend([0, slot]);
            bytes.extend(time.to_be_bytes());
            bytes.extend([owned, 0]);
        }
        bytes
    }
    let mut rx = receiver();
    let first = prepared(1);
    assert_eq!(
        rx.ingest(Delivery {
            decision: Decision::Declined,
            ..delivery(1, &first)
        }),
        Err(Reject::Declined)
    );
    let reviewed = prepared(2);
    let actual = prepared(2);
    let accepted = rx.ingest(Delivery {
        decision: explicit(2, &reviewed),
        ..delivery(2, &actual)
    });
    assert_eq!(
        accepted,
        Ok(Summary {
            rows: 3,
            marked_owned: 2,
            adjacent_ties: 1
        })
    );
    assert_eq!(rx.ingest(delivery(2, &actual)), Err(Reject::WrongRound));
    let reviewed = prepared(3);
    let mut changed = prepared(3);
    changed[26] ^= 1;
    assert_eq!(
        rx.ingest(Delivery {
            decision: explicit(3, &reviewed),
            ..delivery(3, &changed)
        }),
        Err(Reject::Changed)
    );
    let reviewed = prepared(4);
    assert_eq!(
        rx.ingest(Delivery {
            decision: Decision::Missing,
            ..delivery(4, &reviewed)
        }),
        Err(Reject::Missing)
    );
    rx.detach();
    assert_eq!(rx.ingest(delivery(5, &prepared(5))), Err(Reject::Closed));
}

#[test]
fn a_stale_confirmation_cannot_be_relabelled_as_the_next_round() {
    let mut rx = receiver();
    assert_eq!(rx.ingest(delivery(1, &empty(1))), Ok(EMPTY));
    let bytes = empty(2);
    let stale = Decision::Confirmed {
        binding: BINDING,
        round: 2,
        scope: Scope::SyntheticWorkspaceSummary,
        confirmed_ms: 100,
        expires_ms: 200,
        reviewed: &bytes,
    };
    assert_eq!(
        rx.ingest(Delivery {
            decision: stale,
            ..delivery(2, &bytes)
        }),
        Err(Reject::OutsideWindow)
    );
    assert_eq!(rx.ingest(delivery(3, &empty(3))), Ok(EMPTY));
}
