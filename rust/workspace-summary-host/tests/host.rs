use tianxuan_workspace_summary_host::{
    BuiltinHost, DisplayError, Error, Moment, Reject, Summary, Visibility,
};

const ID: u32 = 0xfedc_ba98;
const COUNTS: Summary = Summary {
    rows: 3,
    marked_owned: 2,
    adjacent_ties: 1,
};

fn at(round: u16, now_ms: i64) -> Moment {
    Moment {
        binding: ID,
        round,
        now_ms,
        visibility: Visibility::Foreground,
    }
}

fn host() -> BuiltinHost {
    BuiltinHost::new(ID).unwrap()
}

fn blocked(reason: Reject) -> DisplayError {
    DisplayError::Gate(Error::Rejected(reason))
}

#[test]
fn only_an_explicit_click_then_a_fresh_presentation_can_reveal_counts() {
    assert!(matches!(BuiltinHost::new(0), Err(Reject::WrongBinding)));
    let mut h = host();
    assert_eq!(h.on_builtin_click(at(1, 1)), Err(Error::Idle));
    assert_eq!(h.present(at(1, 1)), Err(DisplayError::Gate(Error::Idle)));
    h.offer(at(1, 2)).unwrap();
    assert_eq!(h.present(at(1, 2)), Err(DisplayError::Gate(Error::Pending)));
    assert_eq!(h.offer(at(2, 3)), Err(Error::Busy));
    assert_eq!(h.on_builtin_click(at(1, 4)), Ok(()));
    assert_eq!(h.present(at(1, 5)), Ok(COUNTS));
    assert_eq!(h.present(at(1, 5)), Err(DisplayError::Gate(Error::Idle)));
    assert_eq!(h.offer(at(1, 6)), Err(Error::Rejected(Reject::WrongRound)));
    h.offer(at(2, 7)).unwrap();
    // The previous successful click is not permission for the next prompt.
    assert_eq!(h.present(at(2, 7)), Err(DisplayError::Gate(Error::Pending)));
}

#[test]
fn stale_actions_are_not_relabelled_as_the_active_offers_click() {
    let mut h = host();
    h.offer(at(1, 1)).unwrap();
    h.cancel(at(1, 1)).unwrap();
    h.offer(at(2, 2)).unwrap();
    for (binding, round, error) in [
        (ID, 1, Reject::WrongRound),
        (ID, 3, Reject::WrongRound),
        (ID, u16::MAX, Reject::WrongRound),
        (1, 2, Reject::WrongBinding),
    ] {
        let stale = || Moment {
            binding,
            ..at(round, 3)
        };
        assert_eq!(h.on_builtin_click(stale()), Err(Error::Rejected(error)));
        assert_eq!(h.cancel(stale()), Err(Error::Rejected(error)));
        assert_eq!(h.present(stale()), Err(blocked(error)));
        assert_eq!(h.present(at(2, 3)), Err(DisplayError::Gate(Error::Pending)));
    }
    h.on_builtin_click(at(2, 4)).unwrap();
    assert_eq!(h.present(at(1, 4)), Err(blocked(Reject::WrongRound)));
    assert_eq!(h.present(at(2, 5)), Ok(COUNTS));
}

#[test]
fn cancellation_and_conflicts_consume_only_the_affected_turn() {
    let mut h = host();
    for round in 1..=3 {
        h.offer(at(round, 5)).unwrap();
        if round != 1 {
            h.on_builtin_click(at(round, 5)).unwrap();
        }
        if round == 3 {
            assert_eq!(
                h.on_builtin_click(at(round, 5)),
                Err(Error::ConflictingResponse)
            );
        } else {
            h.cancel(at(round, 5)).unwrap();
        }
        assert_eq!(h.on_builtin_click(at(round, 5)), Err(Error::Idle));
        assert_eq!(
            h.present(at(round, 5)),
            Err(DisplayError::Gate(Error::Idle))
        );
    }
    h.offer(at(4, 6)).unwrap();
    h.on_builtin_click(at(4, 7)).unwrap();
    assert_eq!(h.present(at(4, 8)), Ok(COUNTS));
}

#[test]
fn owner_loss_and_revocation_kill_both_waiting_and_queued_work() {
    for queued in [false, true] {
        for (visibility, reason) in [
            (Visibility::Inactive, Reject::Inactive),
            (Visibility::Revoked, Reject::Revoked),
            (Visibility::Replaced, Reject::Inactive),
        ] {
            let mut h = host();
            h.offer(at(1, 1)).unwrap();
            let event = Moment {
                visibility,
                binding: 1,
                ..at(2, 2)
            };
            if queued {
                h.on_builtin_click(at(1, 1)).unwrap();
                assert_eq!(h.present(event), Err(blocked(reason)));
            } else {
                assert_eq!(h.on_builtin_click(event), Err(Error::Rejected(reason)));
            }
            assert_eq!(h.present(at(1, 2)), Err(blocked(Reject::Closed)));
            assert_eq!(h.offer(at(2, 3)), Err(Error::Rejected(Reject::Closed)));
        }
        let mut h = host();
        h.offer(at(1, 1)).unwrap();
        if queued {
            h.on_builtin_click(at(1, 1)).unwrap();
        }
        h.detach();
        h.detach();
        assert_eq!(
            h.on_builtin_click(at(1, 1)),
            Err(Error::Rejected(Reject::Closed))
        );
        assert_eq!(h.present(at(1, 1)), Err(blocked(Reject::Closed)));
    }
}

#[test]
fn deadline_starts_at_the_offer_not_the_later_click() {
    for elapsed in [0, 1, 59_999, 60_000, 60_001] {
        let mut h = host();
        h.offer(at(1, 10)).unwrap();
        let click = h.on_builtin_click(at(1, 10 + elapsed));
        let reveal = h.present(at(1, 10 + elapsed));
        if elapsed < 60_000 {
            assert_eq!(click, Ok(()));
            assert_eq!(reveal, Ok(COUNTS));
        } else {
            assert_eq!(click, Err(Error::Rejected(Reject::OutsideWindow)));
            assert_eq!(reveal, Err(DisplayError::Gate(Error::Idle)));
        }
    }
    let mut h = host();
    h.offer(at(1, 10)).unwrap();
    h.on_builtin_click(at(1, 60_009)).unwrap();
    assert_eq!(
        h.present(at(1, 60_010)),
        Err(blocked(Reject::OutsideWindow))
    );
    h.offer(at(2, 60_010)).unwrap();
    h.on_builtin_click(at(2, 60_011)).unwrap();
    assert_eq!(h.present(at(2, 60_010)), Err(blocked(Reject::Clock)));
    assert_eq!(h.present(at(2, 60_012)), Err(blocked(Reject::Closed)));
    for last in [i64::MAX - 1, i64::MAX] {
        let mut h = host();
        h.offer(at(1, i64::MAX - 2)).unwrap();
        h.on_builtin_click(at(1, i64::MAX - 1)).unwrap();
        assert_eq!(
            h.present(at(1, last)),
            if last == i64::MAX {
                Err(blocked(Reject::OutsideWindow))
            } else {
                Ok(COUNTS)
            }
        );
    }
}

#[test]
fn overlapping_owner_sessions_never_share_an_offer_or_result() {
    let mut first = host();
    let mut second = BuiltinHost::new(ID - 1).unwrap();
    let own = || Moment {
        binding: ID - 1,
        ..at(1, 0)
    };
    first.offer(at(1, 0)).unwrap();
    second.offer(own()).unwrap();
    first.on_builtin_click(at(1, 0)).unwrap();
    assert_eq!(
        second.present(own()),
        Err(DisplayError::Gate(Error::Pending))
    );
    assert_eq!(
        second.on_builtin_click(at(1, 0)),
        Err(Error::Rejected(Reject::WrongBinding))
    );
    first.detach();
    second.on_builtin_click(own()).unwrap();
    assert_eq!(second.present(own()), Ok(COUNTS));
    assert_eq!(first.present(at(1, 0)), Err(blocked(Reject::Closed)));
}

#[test]
fn all_round_tags_rebind_the_fixture_including_high_bits_without_wrap() {
    let mut h = host();
    for round in 1..=u16::MAX {
        h.offer(at(round, 1)).unwrap();
        h.on_builtin_click(at(round, 1)).unwrap();
        assert_eq!(h.present(at(round, 1)), Ok(COUNTS));
    }
    for round in [0, 1, u16::MAX] {
        assert_eq!(
            h.offer(at(round, 1)),
            Err(Error::Rejected(Reject::Exhausted))
        );
    }
}
