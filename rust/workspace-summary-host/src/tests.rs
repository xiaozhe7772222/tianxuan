use super::*;
use tianxuan_workspace_ingress::{Delivery, Receiver};

const BINDING: u32 = 0x89ab_cdef;

fn at(round: u16) -> Moment {
    Moment {
        binding: BINDING,
        round,
        now_ms: 3,
        visibility: Visibility::Foreground,
    }
}

#[test]
fn independent_encoding_and_reference_match_pinned_signed_tie() {
    let row = include_str!("../../workspace-ingress/evidence/frames.tsv")
        .lines()
        .find(|line| line.starts_with("signed-tie\t"))
        .unwrap();
    let mut columns = row.split('\t');
    assert_eq!(columns.next(), Some("signed-tie"));
    let hex = columns.next().unwrap();
    assert_eq!(columns.next(), Some("3:2:1"));
    assert_eq!(columns.next(), None);
    assert_eq!(hex.len(), 104);
    let offer = Offer {
        binding: BINDING,
        round: 1,
    };
    let reference = offer.reference();
    let snapshot = offer.snapshot();
    for i in 0..52 {
        let expected = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap();
        assert_eq!((reference[i], snapshot[i]), (expected, expected));
    }
    for binding in [1, u32::MAX, 0x8000_0000] {
        for round in [1, u16::MAX, 0x8000] {
            let other = Offer { binding, round };
            let encoded = other.snapshot();
            assert_eq!(other.reference(), encoded);
            assert_eq!(encoded[..8], reference[..8]);
            assert_eq!(encoded[14..], reference[14..]);
            assert_eq!(encoded[8..12], binding.to_be_bytes());
            assert_eq!(encoded[12..14], round.to_be_bytes());
        }
    }
}

#[test]
fn every_changed_bit_including_structurally_valid_mutations_is_rejected() {
    let mut syntactically_valid = 0;
    let original = Offer {
        binding: BINDING,
        round: 1,
    }
    .snapshot();
    for bit in 0..(52 * 8) {
        let mut changed = original;
        changed[bit / 8] ^= 1u8 << (bit % 8);
        // Compare with a different hypothetical approval of the *changed*
        // frame to count which mutations pass structural checks alone.
        let reviewed = changed;
        let result = Receiver::new(BINDING).unwrap().ingest(Delivery {
            binding: BINDING,
            round: 1,
            now_ms: 3,
            payload: &changed,
            decision: Decision::Confirmed {
                binding: BINDING,
                round: 1,
                scope: Scope::SyntheticWorkspaceSummary,
                confirmed_ms: 3,
                expires_ms: 4,
                reviewed: &reviewed,
            },
        });
        syntactically_valid += usize::from(result.is_ok());
        let mut host = BuiltinHost::new(BINDING).unwrap();
        host.offer(at(1)).unwrap();
        assert_eq!(
            host.click_with(at(1), |_| changed),
            Err(Error::Rejected(Reject::Changed))
        );
        assert_eq!(host.present(at(1)), Err(DisplayError::Gate(Error::Idle)));
        assert_eq!(host.on_builtin_click(at(1)), Err(Error::Idle));
        // Failure of the changed turn cannot replace or poison the next one.
        host.offer(at(2)).unwrap();
        host.on_builtin_click(at(2)).unwrap();
        assert_eq!(host.present(at(2)).unwrap().rows, 3);
    }
    // Three ownership bits; 64 ways to alter the first (MIN) timestamp,
    // 4 non-increasing changes to the second 7, and 60 non-decreasing
    // changes to the final 7. These still cannot replace the approved frame.
    assert_eq!(syntactically_valid, 131);
}

#[test]
fn each_counter_must_match_independently_no_default_or_saturation() {
    let exact = Summary {
        rows: 3,
        marked_owned: 2,
        adjacent_ties: 1,
    };
    for value in 0..=u16::MAX {
        for (actual, required) in [
            (
                Summary {
                    rows: value,
                    ..exact
                },
                3,
            ),
            (
                Summary {
                    marked_owned: value,
                    ..exact
                },
                2,
            ),
            (
                Summary {
                    adjacent_ties: value,
                    ..exact
                },
                1,
            ),
        ] {
            assert_eq!(
                checked(actual),
                if value == required {
                    Ok(exact)
                } else {
                    Err(DisplayError::UnexpectedCounts)
                }
            );
        }
    }
}

#[test]
fn absent_stale_covered_and_cancelled_actions_never_even_build_the_frame() {
    let never = |_: Offer| -> [u8; 52] { panic!("unexpected build") };
    let mut host = BuiltinHost::new(BINDING).unwrap();
    assert_eq!(host.click_with(at(1), never), Err(Error::Idle));
    host.offer(at(1)).unwrap();
    assert_eq!(
        host.click_with(at(2), never),
        Err(Error::Rejected(Reject::WrongRound))
    );
    assert_eq!(
        host.click_with(
            Moment {
                binding: 9,
                ..at(1)
            },
            never
        ),
        Err(Error::Rejected(Reject::WrongBinding))
    );
    host.cancel(at(1)).unwrap();
    assert_eq!(host.click_with(at(1), never), Err(Error::Idle));
    host.offer(at(2)).unwrap();
    assert_eq!(
        host.click_with(
            Moment {
                visibility: Visibility::Inactive,
                ..at(2)
            },
            never
        ),
        Err(Error::Rejected(Reject::Inactive))
    );
    assert_eq!(
        host.click_with(at(2), never),
        Err(Error::Rejected(Reject::Closed))
    );
}
