use tianxuan_workspace_summary_source::{
    stream::{Advance, Cleanup, Closure, Field, Opening, Position, Read},
    Cell, Column, Counts, Decision, Moment, Projection, Reject, Scope, Source, State,
};

const AT: Moment = Moment {
    binding: 7,
    round: 1,
    now_ms: 11,
    state: State::Foreground,
};
const LAST: Moment = Moment { now_ms: 19, ..AT };
const DONE: Cleanup = Cleanup::Closed(LAST);

fn allow(at: Moment) -> Decision {
    Decision::Confirmed {
        binding: at.binding,
        round: at.round,
        scope: Scope::SyntheticCounts,
        confirmed_ms: at.now_ms,
        expires_ms: at.now_ms + 9,
    }
}
fn source() -> Source {
    Source::new(AT.binding).unwrap()
}
fn step(position: Position) -> Advance {
    Advance {
        before: AT,
        after: AT,
        position,
    }
}
fn eof() -> Advance {
    step(Position::Exhausted)
}
fn row(time: i64, flag: i64) -> Advance {
    let read = |n| Field {
        before: AT,
        after: AT,
        receipt: Read::Value(Cell::Integer(n)),
    };
    step(Position::Row {
        created_at: read(time),
        owns_directory: read(flag),
    })
}
fn open(moves: &[Advance], cleanup: Cleanup) -> Opening<'_> {
    Opening::Acquired {
        after: AT,
        projection: Projection {
            schema: 57,
            columns: &[Column::CreatedAt, Column::OwnsDirectory],
        },
        moves,
        cleanup,
    }
}
fn next_turn(owner: &mut Source) -> Result<Counts, Reject> {
    let at = Moment {
        round: 2,
        now_ms: 30,
        ..AT
    };
    let moves = [Advance {
        before: at,
        after: at,
        position: Position::Exhausted,
    }];
    let opening = Opening::Acquired {
        after: at,
        projection: Projection {
            schema: 57,
            columns: &[Column::CreatedAt, Column::OwnsDirectory],
        },
        moves: &moves,
        cleanup: Cleanup::Closed(at),
    };
    owner.scan_stream(at, allow(at), &opening)
}

#[test]
fn cross_scans_and_closes_preserve_first_diagnosis_and_legacy_next_turn() {
    use Closure::{Confirmed, Unconfirmed};
    use Reject::*;
    let mut excess = vec![row(0, 1); 256];
    excess.push(step(Position::HasMore));
    let zero = Counts {
        rows: 0,
        marked_owned: 0,
        adjacent_ties: 0,
    };
    let one = Counts {
        rows: 1,
        marked_owned: 1,
        adjacent_ties: 0,
    };
    // Third entry is the independent list of synthetic candidates, not
    // a deduction from whether the closing state happens to be verified.
    let readings = [
        (vec![eof()], Ok(zero), true),
        (vec![row(i64::MIN, 1), eof()], Ok(one), true),
        (vec![row(7, 2), eof()], Err(InvalidCell), true),
        (vec![step(Position::Failed)], Err(Failed), true),
        (excess, Err(TooManyRows), true),
        (vec![], Err(Incomplete), false),
        (vec![row(6, 1), row(5, 0)], Err(OutOfOrder), false),
        (vec![eof(), eof()], Err(Sequence), false),
        (
            vec![Advance {
                before: Moment {
                    state: State::Cancelled,
                    ..AT
                },
                ..eof()
            }],
            Err(Cancelled),
            false,
        ),
        (
            vec![Advance {
                before: Moment { binding: 11, ..AT },
                ..eof()
            }],
            Err(WrongBinding),
            false,
        ),
        (
            vec![Advance {
                after: Moment { round: 2, ..AT },
                ..eof()
            }],
            Err(WrongRound),
            false,
        ),
    ];
    let past = Moment { now_ms: 20, ..AT };
    let lost = Moment {
        state: State::Revoked,
        ..LAST
    };
    // Third entry: was the original owner left permanently detached?
    let closing = [
        (DONE, Confirmed, false),
        (Cleanup::Missing, Unconfirmed(Incomplete), true),
        (Cleanup::Failed(LAST), Unconfirmed(Failed), true),
        (
            Cleanup::Closed(Moment { binding: 8, ..LAST }),
            Unconfirmed(WrongBinding),
            true,
        ),
        (
            Cleanup::Closed(Moment { round: 2, ..LAST }),
            Unconfirmed(WrongRound),
            true,
        ),
        (Cleanup::Closed(past), Unconfirmed(Expired), false),
        (
            Cleanup::Closed(Moment { now_ms: 10, ..AT }),
            Unconfirmed(Clock),
            true,
        ),
        (Cleanup::Closed(lost), Unconfirmed(Detached), true),
        (
            Cleanup::Closed(Moment {
                state: State::Inactive,
                ..LAST
            }),
            Unconfirmed(Detached),
            true,
        ),
        (
            Cleanup::Closed(Moment {
                state: State::Cancelled,
                ..LAST
            }),
            Unconfirmed(Cancelled),
            false,
        ),
        (Cleanup::Failed(past), Unconfirmed(Expired), true),
        (Cleanup::Failed(lost), Unconfirmed(Detached), true),
    ];
    let (mut total, mut retained) = (0, 0);
    for (steps, reading, admitted) in readings {
        for (close, closure, terminal) in closing {
            let input = open(&steps, close);
            let mut legacy = source();
            let mut current = source();
            let primary = legacy.scan_stream(AT, allow(AT), &input);
            let report = current.scan_report(AT, allow(AT), &input);
            let wanted = match (reading, closure) {
                (Ok(_), Unconfirmed(reason)) => Err(reason),
                _ => reading,
            };
            assert_eq!(primary, wanted);
            assert_eq!(report.first_error(), wanted.err());
            assert_eq!(report.closure(), closure);
            let survivor = report.retain();
            assert_eq!(
                survivor,
                (admitted && closure == Confirmed).then_some(reading)
            );
            retained += usize::from(survivor.is_some());
            let after = if terminal { Err(Detached) } else { Ok(zero) };
            assert_eq!(next_turn(&mut legacy), after);
            assert_eq!(next_turn(&mut current), after);
            total += 1;
        }
    }
    assert_eq!((total, retained), (132, 5));
}

#[test]
fn no_cleanup_obligation_is_not_a_verified_close() {
    let moves = [eof()];
    let input = open(&moves, DONE);
    for (decision, opening, want) in [
        (Decision::Missing, &input, Reject::NotAuthorized),
        (Decision::Declined, &input, Reject::NotAuthorized),
        (allow(AT), &Opening::Unavailable(AT), Reject::Failed),
        (
            allow(AT),
            &Opening::Unavailable(Moment { now_ms: 20, ..AT }),
            Reject::Expired,
        ),
    ] {
        let report = source().scan_report(AT, decision, opening);
        assert_eq!(report.closure(), Closure::NotAcquired);
        assert_eq!(report.first_error(), Some(want));
        assert_eq!(report.retain(), None);
    }
}

#[test]
fn a_verified_close_does_not_turn_bad_projection_into_a_candidate() {
    let bad = Opening::Acquired {
        after: AT,
        projection: Projection {
            schema: 56,
            columns: &[],
        },
        moves: &[eof()],
        cleanup: DONE,
    };
    let report = source().scan_report(AT, allow(AT), &bad);
    assert_eq!(report.closure(), Closure::Confirmed);
    assert_eq!(report.first_error(), Some(Reject::Projection));
    assert_eq!(report.retain(), None);
}

#[test]
fn an_early_clock_or_owner_loss_cannot_be_repaired_by_a_later_closed_label() {
    for (at, want) in [
        (Moment { now_ms: 10, ..AT }, Reject::Clock),
        (
            Moment {
                state: State::Revoked,
                ..AT
            },
            Reject::Detached,
        ),
    ] {
        let mut owner = source();
        let moves = [Advance {
            before: at,
            ..eof()
        }];
        let report = owner.scan_report(AT, allow(AT), &open(&moves, DONE));
        assert_eq!(report.first_error(), Some(want));
        assert_eq!(report.closure(), Closure::Unconfirmed(Reject::Detached));
        assert_eq!(report.retain(), None);
        assert_eq!(next_turn(&mut owner), Err(Reject::Detached));
    }
}

#[test]
fn report_and_original_api_share_one_round_without_a_second_scan() {
    let moves = [row(7, 1), eof()];
    let cursor = open(&moves, Cleanup::Closed(AT));
    let mut a = source();
    let result = a.scan_report(AT, allow(AT), &cursor);
    assert_eq!(result.first_error(), None);
    assert_eq!(
        result.retain(),
        Some(Ok(Counts {
            rows: 1,
            marked_owned: 1,
            adjacent_ties: 0
        }))
    );
    assert_eq!(
        a.scan_stream(AT, allow(AT), &cursor),
        Err(Reject::WrongRound)
    );
    let mut b = source();
    assert!(b.scan_stream(AT, allow(AT), &cursor).is_ok());
    let repeated = b.scan_report(AT, allow(AT), &cursor);
    assert_eq!(repeated.first_error(), Some(Reject::WrongRound));
    assert_eq!(repeated.closure(), Closure::NotAcquired);
    assert_eq!(repeated.retain(), None);
}
