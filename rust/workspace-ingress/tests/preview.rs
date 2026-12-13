use tianxuan_workspace_ingress::{
    preview::{Error, Moment, Preview, Visibility},
    Decision, Reject, Scope, Summary, MAX_WINDOW_MS,
};

const BINDING: u32 = 0x89ab_cdef;
const COUNTS: Summary = Summary {
    rows: 3,
    marked_owned: 2,
    adjacent_ties: 1,
};

fn session() -> Preview {
    Preview::new(BINDING).unwrap()
}

fn at(round: u16, now_ms: i64) -> Moment {
    Moment {
        binding: BINDING,
        round,
        now_ms,
        visibility: Visibility::Foreground,
    }
}

fn packet(round: u16) -> [u8; 52] {
    let mut data = *b"TXWI\x01\x01\x00\x39\x89\xab\xcd\xef\x00\x00\x00\x03\
        \x00\x03\x80\x00\x00\x00\x00\x00\x00\x00\x01\x00\
        \x00\x01\x00\x00\x00\x00\x00\x00\x00\x07\x00\x00\
        \x00\x02\x00\x00\x00\x00\x00\x00\x00\x07\x01\x00";
    data[12..14].copy_from_slice(&round.to_be_bytes());
    data
}

fn approve(round: u16, confirmed_ms: i64, expires_ms: i64, reviewed: &[u8]) -> Decision<'_> {
    Decision::Confirmed {
        binding: BINDING,
        round,
        confirmed_ms,
        expires_ms,
        reviewed,
        scope: Scope::SyntheticWorkspaceSummary,
    }
}

// The two byte buffers and their borrowed decision die before presentation.
fn submit(p: &mut Preview, round: u16, now_ms: i64) -> Result<(), Error> {
    let reviewed = packet(round);
    let payload = packet(round);
    p.submit(
        at(round, now_ms),
        approve(round, now_ms, now_ms + MAX_WINDOW_MS, &reviewed),
        &payload,
    )
}

#[test]
fn only_a_new_explicit_turn_can_follow_a_decline_and_reveal_once() {
    assert!(matches!(Preview::new(0), Err(Reject::WrongBinding)));
    let mut p = session();
    assert_eq!(submit(&mut p, 1, 1), Err(Error::Idle));
    assert_eq!(p.begin(at(2, 1)), Err(Reject::WrongRound.into()));
    p.begin(at(1, 1)).unwrap();
    assert_eq!(p.present(at(1, 2)), Err(Error::Pending));
    assert_eq!(p.begin(at(2, 2)), Err(Error::Busy));
    assert_eq!(
        p.submit(at(1, 3), Decision::Declined, &[]),
        Err(Reject::Declined.into())
    );
    assert_eq!(submit(&mut p, 1, 3), Err(Error::Idle));
    assert_eq!(p.present(at(1, 3)), Err(Error::Idle));
    assert_eq!(p.begin(at(1, 3)), Err(Reject::WrongRound.into()));
    p.begin(at(2, 4)).unwrap();
    submit(&mut p, 2, 5).unwrap();
    assert_eq!(p.begin(at(3, 5)), Err(Error::Busy));
    assert_eq!(p.present(at(2, 6)), Ok(COUNTS));
    assert_eq!(p.present(at(2, 6)), Err(Error::Idle));
    assert_eq!(submit(&mut p, 2, 6), Err(Error::Idle));
    p.begin(at(3, 6)).unwrap();
    assert_eq!(p.present(at(3, 6)), Err(Error::Pending));
}

#[test]
fn both_pending_and_queued_can_be_cancelled_but_cannot_be_replaced_by_a_duplicate() {
    let mut p = session();
    for round in 1..=4 {
        p.begin(at(round, 31)).unwrap();
        if round != 1 {
            submit(&mut p, round, 31).unwrap();
        }
        match round {
            1 | 2 => p.cancel(at(round, 31)).unwrap(),
            3 => assert_eq!(submit(&mut p, round, 31), Err(Error::ConflictingResponse)),
            _ => assert_eq!(
                p.submit(at(round, 31), Decision::Declined, &[]),
                Err(Error::ConflictingResponse)
            ),
        }
        assert_eq!(p.present(at(round, 31)), Err(Error::Idle));
    }
}

#[test]
fn previous_owner_and_late_callbacks_neither_spend_nor_reveal_the_live_turn() {
    for queued in [false, true] {
        let mut p = session();
        p.begin(at(1, 2)).unwrap();
        p.cancel(at(1, 3)).unwrap();
        p.begin(at(2, 4)).unwrap();
        if queued {
            submit(&mut p, 2, 5).unwrap();
        }
        for (binding, round, error) in [
            (BINDING, 0, Reject::WrongRound),
            (BINDING, 1, Reject::WrongRound),
            (BINDING, 3, Reject::WrongRound),
            (BINDING, u16::MAX, Reject::WrongRound),
            (BINDING - 1, 2, Reject::WrongBinding),
            (0, 2, Reject::WrongBinding),
        ] {
            let old = || Moment {
                binding,
                ..at(round, 6)
            };
            assert_eq!(p.present(old()), Err(error.into()));
            assert_eq!(p.cancel(old()), Err(error.into()));
            assert_eq!(p.submit(old(), Decision::Declined, &[]), Err(error.into()));
            assert_eq!(
                p.submit(old(), approve(round, 5, 10, &packet(round)), &packet(round)),
                Err(error.into())
            );
        }
        if !queued {
            submit(&mut p, 2, 7).unwrap();
        }
        assert_eq!(p.present(at(2, 8)), Ok(COUNTS));
    }
}

#[test]
fn current_foreground_loss_wins_even_when_the_callback_has_wrong_ids() {
    for phase in 0..3 {
        for action in 0..4 {
            for (visibility, error) in [
                (Visibility::Inactive, Reject::Inactive),
                (Visibility::Revoked, Reject::Revoked),
                (Visibility::Replaced, Reject::Inactive),
            ] {
                let mut p = session();
                if phase >= 1 {
                    p.begin(at(1, 1)).unwrap();
                }
                if phase == 2 {
                    submit(&mut p, 1, 2).unwrap();
                }
                let event = Moment {
                    binding: 1,
                    visibility,
                    ..at(900, 3)
                };
                let result = match action {
                    0 => p.begin(event),
                    1 => p.submit(event, Decision::Missing, &[]),
                    2 => p.present(event).map(|_| ()),
                    _ => p.cancel(event),
                };
                assert_eq!(result, Err(error.into()));
                assert_eq!(p.present(at(1, 3)), Err(Reject::Closed.into()));
                assert_eq!(submit(&mut p, 1, 3), Err(Reject::Closed.into()));
                assert_eq!(p.begin(at(2, 3)), Err(Reject::Closed.into()));
            }
        }
    }
    // A transient loss and refocus between two samples still kills the old binding.
    for queued in [false, true] {
        let mut p = session();
        p.begin(at(1, 1)).unwrap();
        if queued {
            submit(&mut p, 1, 1).unwrap();
        }
        p.detach();
        p.detach();
        assert_eq!(p.present(at(1, 2)), Err(Reject::Closed.into()));
        assert_eq!(submit(&mut p, 1, 2), Err(Reject::Closed.into()));
    }
}

#[test]
fn late_revocation_or_inactivity_is_terminal_even_after_the_deadline() {
    for queued in [false, true] {
        for (decision, error) in [
            (Decision::Revoked, Reject::Revoked),
            (Decision::Inactive, Reject::Inactive),
        ] {
            let mut p = session();
            p.begin(at(1, 0)).unwrap();
            if queued {
                submit(&mut p, 1, 2).unwrap();
            }
            assert_eq!(
                p.submit(at(1, MAX_WINDOW_MS), decision, &[]),
                Err(error.into())
            );
            assert_eq!(p.begin(at(2, MAX_WINDOW_MS)), Err(Reject::Closed.into()));
        }
    }
}

#[test]
fn approvals_never_predate_the_request_borrow_another_scope_or_accept_changed_bytes() {
    let reviewed = packet(1);
    let mut changed = reviewed;
    changed[26] ^= 1; // still structurally valid
    for (decision, data, error) in [
        (Decision::Missing, &reviewed, Reject::Missing),
        (Decision::Cancelled, &reviewed, Reject::Cancelled),
        (
            approve(1, 8, 20, &reviewed),
            &reviewed,
            Reject::OutsideWindow,
        ),
        (
            approve(1, 11, 20, &reviewed),
            &reviewed,
            Reject::OutsideWindow,
        ),
        (
            approve(1, 9, 10, &reviewed),
            &reviewed,
            Reject::OutsideWindow,
        ),
        (
            approve(1, 9, 60_010, &reviewed),
            &reviewed,
            Reject::InvalidWindow,
        ),
        (
            approve(2, 9, 20, &reviewed),
            &reviewed,
            Reject::DecisionMismatch,
        ),
        (approve(1, 9, 20, &reviewed), &changed, Reject::Changed),
        (
            Decision::Confirmed {
                binding: BINDING,
                round: 1,
                confirmed_ms: 9,
                expires_ms: 20,
                reviewed: &reviewed,
                scope: Scope::SingleFile,
            },
            &reviewed,
            Reject::WrongScope,
        ),
    ] {
        let mut p = session();
        p.begin(at(1, 9)).unwrap();
        assert_eq!(p.submit(at(1, 10), decision, data), Err(error.into()));
        assert_eq!(p.present(at(1, 10)), Err(Error::Idle));
        assert_eq!(p.begin(at(1, 10)), Err(Reject::WrongRound.into()));
        p.begin(at(2, 10)).unwrap();
        submit(&mut p, 2, 10).unwrap();
        assert_eq!(p.present(at(2, 10)), Ok(COUNTS));
    }
}

#[test]
fn both_deadlines_are_exclusive_and_cannot_be_refreshed_by_repeated_events() {
    // All millisecond offsets through one tick beyond the total request
    // lifetime. A fresh decision at reception cannot extend that lifetime.
    for elapsed in 0..=MAX_WINDOW_MS + 1 {
        let mut waiting = session();
        waiting.begin(at(1, 5)).unwrap();
        let mut queued = session();
        queued.begin(at(1, 5)).unwrap();
        submit(&mut queued, 1, 6).unwrap();
        let mut shorter = session();
        shorter.begin(at(1, 5)).unwrap();
        shorter
            .submit(at(1, 5), approve(1, 5, 37, &packet(1)), &packet(1))
            .unwrap();
        let deadline = Reject::OutsideWindow.into();
        let accepted = elapsed < MAX_WINDOW_MS;
        assert_eq!(
            submit(&mut waiting, 1, 5 + elapsed),
            if accepted { Ok(()) } else { Err(deadline) }
        );
        assert_eq!(
            waiting.present(at(1, 5 + elapsed)),
            if accepted {
                Ok(COUNTS)
            } else {
                Err(Error::Idle)
            }
        );
        assert_eq!(
            queued.present(at(1, (5 + elapsed).max(6))),
            if accepted { Ok(COUNTS) } else { Err(deadline) }
        );
        assert_eq!(
            shorter.present(at(1, 5 + elapsed)),
            if elapsed < 32 {
                Ok(COUNTS)
            } else {
                Err(deadline)
            }
        );
        for mut p in [waiting, queued, shorter] {
            assert_eq!(p.present(at(1, 6 + elapsed)), Err(Error::Idle));
        }
    }
    let mut p = session();
    p.begin(at(1, 0)).unwrap();
    assert_eq!(p.begin(at(1, MAX_WINDOW_MS - 1)), Err(Error::Busy));
    assert_eq!(
        p.begin(at(2, MAX_WINDOW_MS)),
        Err(Reject::OutsideWindow.into())
    );
    // Expiring an old turn never implicitly opens or consumes another one.
    assert_eq!(submit(&mut p, 2, MAX_WINDOW_MS), Err(Error::Idle));
    p.begin(at(2, MAX_WINDOW_MS)).unwrap();
    submit(&mut p, 2, MAX_WINDOW_MS).unwrap();
    assert_eq!(p.present(at(2, MAX_WINDOW_MS)), Ok(COUNTS));
}

#[test]
fn monotonic_clock_high_water_and_overflow_are_checked_at_presentation_too() {
    let mut p = session();
    assert_eq!(p.begin(at(1, -1)), Err(Reject::Clock.into()));
    assert_eq!(p.begin(at(1, 0)), Err(Reject::Closed.into()));
    for queued in [false, true] {
        let mut p = session();
        p.begin(at(1, 1)).unwrap();
        if queued {
            submit(&mut p, 1, 1).unwrap();
        }
        assert_eq!(p.begin(at(1, 3)), Err(Error::Busy));
        assert_eq!(p.present(at(1, 2)), Err(Reject::Clock.into()));
        assert_eq!(p.begin(at(2, 4)), Err(Reject::Closed.into()));
    }
    let mut p = session();
    p.begin(at(1, 0)).unwrap();
    assert_eq!(p.present(at(1, 5)), Err(Error::Pending));
    assert_eq!(submit(&mut p, 1, 4), Err(Reject::Clock.into()));
    assert_eq!(p.present(at(1, 6)), Err(Reject::Closed.into()));
    for last in [i64::MAX - 1, i64::MAX] {
        let mut p = session();
        p.begin(at(1, i64::MAX - 2)).unwrap();
        p.submit(
            at(1, i64::MAX - 1),
            approve(1, i64::MAX - 1, i64::MAX, &packet(1)),
            &packet(1),
        )
        .unwrap();
        assert_eq!(
            p.present(at(1, last)),
            if last < i64::MAX {
                Ok(COUNTS)
            } else {
                Err(Reject::OutsideWindow.into())
            }
        );
    }
}

#[test]
fn exhausted_even_if_some_rounds_never_received_a_decision() {
    let mut p = session();
    for round in 1..=u16::MAX {
        p.begin(at(round, 1)).unwrap();
        match round % 4 {
            0 => p.cancel(at(round, 1)).unwrap(),
            1 => assert_eq!(
                p.submit(at(round, 1), Decision::Declined, &[]),
                Err(Reject::Declined.into())
            ),
            2 => {
                submit(&mut p, round, 1).unwrap();
                p.cancel(at(round, 1)).unwrap();
            }
            _ => {
                submit(&mut p, round, 1).unwrap();
                assert_eq!(p.present(at(round, 1)), Ok(COUNTS));
            }
        }
    }
    for round in [0, 1, u16::MAX] {
        assert_eq!(p.begin(at(round, 1)), Err(Reject::Exhausted.into()));
    }
}

#[test]
fn delayed_path_matches_every_fixed_v1_vector_and_never_presents_a_partial_error() {
    let mut total = 0;
    let mut accepted = 0;
    for line in include_str!("../evidence/frames.tsv").lines().skip(1) {
        let mut columns = line.split('\t');
        let id = columns.next().unwrap();
        let hex = columns.next().unwrap();
        let expected = columns.next().unwrap();
        let reviewed = if hex == "-" {
            vec![]
        } else {
            (0..hex.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
                .collect::<Vec<_>>()
        };
        let arrived = reviewed.clone();
        let mut p = session();
        p.begin(at(1, 1)).unwrap();
        let result = p.submit(at(1, 10), approve(1, 5, 20, &reviewed), &arrived);
        drop(reviewed);
        drop(arrived);
        let actual = match result {
            Ok(()) => {
                accepted += 1;
                let Summary {
                    rows,
                    marked_owned,
                    adjacent_ties,
                } = p.present(at(1, 19)).unwrap();
                format!("{rows}:{marked_owned}:{adjacent_ties}")
            }
            Err(Error::Rejected(Reject::Frame(error))) => format!("{error:?}"),
            Err(Error::Rejected(Reject::TooLarge)) => "TooLarge".into(),
            other => panic!("{id}: {other:?}"),
        };
        assert_eq!(actual, expected, "{id}");
        assert_eq!(p.present(at(1, 19)), Err(Error::Idle), "{id}");
        total += 1;
    }
    assert_eq!((total, accepted), (1562, 145));
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
enum Event {
    Ask,
    Confirm,
    Show,
    Cancel,
    Decline,
    Stale,
    Foreign,
    Inactive,
    Revoke,
    Replace,
    Detach,
    Corrupt,
    Expire,
}

// Independent history predicate rather than another copy of the state machine.
// One fixed owner and one turn: ignore pre-request callbacks, but never a
// global host loss. A presentation must follow exactly one valid response,
// with no competing result, earlier reveal or invalidation in between.
fn permitted(prefix: &[Event]) -> bool {
    use Event::*;
    if prefix
        .iter()
        .any(|e| matches!(e, Inactive | Revoke | Replace | Detach))
    {
        return false;
    }
    let Some(start) = prefix.iter().position(|e| *e == Ask) else {
        return false;
    };
    let open = &prefix[start + 1..];
    if open
        .iter()
        .any(|e| matches!(e, Cancel | Decline | Corrupt | Expire))
    {
        return false;
    }
    let Some(response) = open.iter().position(|e| *e == Confirm) else {
        return false;
    };
    !open[response + 1..]
        .iter()
        .any(|e| matches!(e, Confirm | Show))
}

#[test]
fn all_five_event_histories_over_thirteen_events_obey_the_release_predicate() {
    use Event::*;
    const EVENTS: [Event; 13] = [
        Ask, Confirm, Show, Cancel, Decline, Stale, Foreign, Inactive, Revoke, Replace, Detach,
        Corrupt, Expire,
    ];
    let mut eligible = 0;
    for code in 0..EVENTS.len().pow(5) {
        let trace: [Event; 5] =
            core::array::from_fn(|i| EVENTS[(code / EVENTS.len().pow(i as u32)) % EVENTS.len()]);
        let mut p = session();
        let mut now = 1;
        for (index, event) in trace.iter().copied().enumerate() {
            let here = at(1, now);
            match event {
                Ask => {
                    let _ = p.begin(here);
                }
                Confirm => {
                    let _ = submit(&mut p, 1, now);
                }
                Show => assert_eq!(
                    p.present(here).ok(),
                    permitted(&trace[..index]).then_some(COUNTS),
                    "{trace:?} at {index}"
                ),
                Cancel => {
                    let _ = p.cancel(here);
                }
                Decline => {
                    assert!(p.submit(here, Decision::Declined, &[]).is_err());
                }
                Stale => {
                    assert!(p.present(at(2, now)).is_err());
                }
                Foreign => {
                    assert!(p
                        .submit(
                            Moment { binding: 1, ..here },
                            approve(1, now, now + 1, &packet(1)),
                            &packet(1)
                        )
                        .is_err());
                }
                Inactive | Revoke | Replace => {
                    let visibility = match event {
                        Inactive => Visibility::Inactive,
                        Revoke => Visibility::Revoked,
                        _ => Visibility::Replaced,
                    };
                    assert!(p.present(Moment { visibility, ..here }).is_err());
                }
                Detach => p.detach(),
                Corrupt => {
                    assert!(p
                        .submit(here, approve(1, now, now + 1, &packet(1)), &[])
                        .is_err());
                }
                Expire => {
                    now += MAX_WINDOW_MS;
                    assert!(p.present(at(1, now)).is_err());
                }
            }
        }
        let observed = p.present(at(1, now)).ok();
        assert_eq!(observed, permitted(&trace).then_some(COUNTS), "{trace:?}");
        eligible += usize::from(observed.is_some());
        assert!(p.present(at(1, now)).is_err());
    }
    // Count combinations analytically: i free events before Ask (8 options),
    // j before Confirm (4), k afterward (3), i+j+k=3.
    assert_eq!(eligible, 1431);
}

#[test]
fn replacement_uses_a_fresh_binding_even_when_round_numbers_restart() {
    let mut old = session();
    old.begin(at(1, 1)).unwrap();
    submit(&mut old, 1, 1).unwrap();
    old.detach();

    let owner = BINDING + 1;
    let mut new = Preview::new(owner).unwrap();
    let event = |round| Moment {
        binding: owner,
        ..at(round, 2)
    };
    new.begin(event(1)).unwrap();
    assert_eq!(old.present(at(1, 2)), Err(Reject::Closed.into()));
    assert_eq!(new.present(at(1, 2)), Err(Reject::WrongBinding.into()));
    // Relabelling the old decision with the new callback ID is also denied.
    assert_eq!(
        new.submit(event(1), approve(1, 2, 3, &packet(1)), &packet(1)),
        Err(Reject::DecisionMismatch.into())
    );
    assert_eq!(new.present(event(1)), Err(Error::Idle));

    let action = |round, reviewed| Decision::Confirmed {
        binding: owner,
        round,
        confirmed_ms: 2,
        expires_ms: 3,
        scope: Scope::SyntheticWorkspaceSummary,
        reviewed,
    };
    new.begin(event(2)).unwrap();
    let old_frame = packet(2);
    assert_eq!(
        new.submit(event(2), action(2, &old_frame), &packet(2)),
        Err(Reject::Frame(tianxuan_workspace_ingress::FrameError::Context).into())
    );
    assert_eq!(new.present(event(2)), Err(Error::Idle));

    new.begin(event(3)).unwrap();
    let mut current = packet(3);
    current[8..12].copy_from_slice(&owner.to_be_bytes());
    let independent = current;
    new.submit(event(3), action(3, &current), &independent)
        .unwrap();
    assert_eq!(new.present(event(3)), Ok(COUNTS));
}
