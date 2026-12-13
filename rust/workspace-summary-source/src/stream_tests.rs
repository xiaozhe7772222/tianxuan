use super::std::{vec, vec::Vec};
use super::*;
use crate::{Column, Scope, State};
use Action::{Cleanup as Clean, Flag, Move, Open, Time};

const AT: Moment = Moment {
    binding: 9,
    round: 1,
    now_ms: 10,
    state: State::Foreground,
};
const END: Moment = Moment { now_ms: 90, ..AT };
const DONE: Cleanup = Cleanup::Closed(END);

fn source() -> Source {
    Source::new(9).unwrap()
}
fn allow() -> Decision {
    Decision::Confirmed {
        binding: 9,
        round: 1,
        scope: Scope::SyntheticCounts,
        confirmed_ms: 10,
        expires_ms: 100,
    }
}
fn projection() -> Projection<'static> {
    Projection {
        schema: 57,
        columns: &[Column::CreatedAt, Column::OwnsDirectory],
    }
}
fn opened(moves: &[Advance], cleanup: Cleanup) -> Opening<'_> {
    Opening::Acquired {
        after: AT,
        projection: projection(),
        moves,
        cleanup,
    }
}
fn field(v: i64) -> Field {
    Field {
        before: AT,
        after: AT,
        receipt: Read::Value(Cell::Integer(v)),
    }
}
fn step(position: Position) -> Advance {
    Advance {
        before: AT,
        after: AT,
        position,
    }
}
fn row(t: i64, flag: i64) -> Advance {
    step(Position::Row {
        created_at: field(t),
        owns_directory: field(flag),
    })
}
fn eof() -> Advance {
    step(Position::Exhausted)
}
fn run(owner: &mut Source, opening: &Opening<'_>) -> (Result<Counts, Reject>, Vec<Action>) {
    let mut log = Audit::default();
    let result = owner.run(AT, allow(), opening, &mut log);
    (result, log.actions)
}
fn expected(rows: usize) -> Vec<Action> {
    let mut events = vec![Open];
    for _ in 0..rows {
        events.extend([Move, Time, Flag]);
    }
    events.extend([Move, Clean]);
    events
}

#[test]
fn no_open_on_refusal_and_no_cleanup_when_acquisition_never_succeeded() {
    let moves = [row(7, 1), eof()];
    let cursor = opened(&moves, DONE);
    for (at, decision, reason) in [
        (AT, Decision::Declined, Reject::NotAuthorized),
        (AT, Decision::Missing, Reject::NotAuthorized),
        (Moment { round: 2, ..AT }, allow(), Reject::WrongRound),
        (Moment { binding: 2, ..AT }, allow(), Reject::WrongBinding),
        (Moment { now_ms: 100, ..AT }, allow(), Reject::Expired),
        (
            Moment {
                state: State::Revoked,
                ..AT
            },
            allow(),
            Reject::Detached,
        ),
        (
            Moment {
                state: State::Cancelled,
                ..AT
            },
            allow(),
            Reject::Cancelled,
        ),
        (
            AT,
            Decision::Confirmed {
                binding: 9,
                round: 1,
                scope: Scope::SingleFile,
                confirmed_ms: 10,
                expires_ms: 99,
            },
            Reject::NotAuthorized,
        ),
    ] {
        let mut audit = Audit::default();
        assert_eq!(source().run(at, decision, &cursor, &mut audit), Err(reason));
        assert!(audit.actions.is_empty());
    }
    assert_eq!(
        run(&mut source(), &Opening::Unavailable(AT)),
        (Err(Reject::Failed), vec![Open])
    );
    let wrong = Opening::Acquired {
        after: AT,
        projection: Projection {
            schema: 57,
            columns: &[Column::OwnsDirectory, Column::CreatedAt],
        },
        moves: &moves,
        cleanup: DONE,
    };
    assert_eq!(
        run(&mut source(), &wrong),
        (Err(Reject::Projection), vec![Open, Clean])
    );
}

#[test]
fn verify_before_and_after_every_action_and_stop_exactly_there() {
    let all = expected(256);
    let mut total = 0;
    for (loss, reason) in [
        (
            Moment {
                state: State::Revoked,
                ..AT
            },
            Reject::Detached,
        ),
        (
            Moment {
                state: State::Inactive,
                ..AT
            },
            Reject::Detached,
        ),
        (
            Moment {
                state: State::Cancelled,
                ..AT
            },
            Reject::Cancelled,
        ),
        (Moment { now_ms: 100, ..AT }, Reject::Expired),
        (Moment { now_ms: 9, ..AT }, Reject::Clock),
        (Moment { round: 2, ..AT }, Reject::WrongRound),
        (Moment { binding: 11, ..AT }, Reject::WrongBinding),
    ] {
        let mut moves = vec![row(-3, 1); 256];
        moves.push(eof());
        let close = Cleanup::Closed(Moment { now_ms: 101, ..AT });
        let mut check = |receipt: Opening<'_>, before_cleanup: usize| {
            let (result, actions) = run(&mut source(), &receipt);
            assert_eq!(result, Err(reason));
            assert_eq!(actions.last(), Some(&Clean));
            assert_eq!(&actions[..actions.len() - 1], &all[..before_cleanup]);
            total += 1;
        };
        check(
            Opening::Acquired {
                after: loss,
                projection: projection(),
                moves: &moves,
                cleanup: close,
            },
            1,
        );
        for i in 0..256 {
            for (point, performed) in [0usize, 1, 1, 2, 2, 3].into_iter().enumerate() {
                let mut p = row(-3, 1);
                let Position::Row {
                    created_at,
                    owns_directory,
                } = &mut p.position
                else {
                    unreachable!()
                };
                *match point {
                    0 => &mut p.before,
                    1 => &mut p.after,
                    2 => &mut created_at.before,
                    3 => &mut created_at.after,
                    4 => &mut owns_directory.before,
                    _ => &mut owns_directory.after,
                } = loss;
                moves[i] = p;
                check(opened(&moves, close), 1 + 3 * i + performed);
            }
            moves[i] = row(-3, 1);
        }
        moves[256].before = loss;
        check(opened(&moves, close), 1 + 3 * 256);
        moves[256] = Advance {
            after: loss,
            ..eof()
        };
        check(opened(&moves, close), 2 + 3 * 256);
        moves[256] = eof();
        check(opened(&moves, Cleanup::Closed(loss)), 2 + 3 * 256);
    }
    assert_eq!(total, 10_780);
}

#[test]
fn position_257_is_not_a_field_read_even_if_cells_are_present() {
    let mut moves = vec![row(3, 0); 256];
    moves.push(eof());
    assert_eq!(
        run(&mut source(), &opened(&moves, DONE)),
        (
            Ok(Counts {
                rows: 256,
                marked_owned: 0,
                adjacent_ties: 255
            }),
            expected(256)
        )
    );
    for extra in [step(Position::HasMore), row(-1, 42), row(3, 0)] {
        moves[256] = extra;
        assert_eq!(
            run(&mut source(), &opened(&moves, DONE)),
            (Err(Reject::TooManyRows), expected(256))
        );
    }
}

#[test]
fn field_errors_skip_remaining_actions_and_eof_never_drains_a_tail() {
    let pair = |left, right| {
        step(Position::Row {
            created_at: left,
            owns_directory: right,
        })
    };
    let failed = Field {
        receipt: Read::Failed,
        ..field(0)
    };
    let null = Field {
        receipt: Read::Value(Cell::Null),
        ..field(0)
    };
    let second = [Open, Move, Time, Flag, Move];
    for (fault, reason, fields) in [
        (step(Position::Failed), Reject::Failed, 0),
        (step(Position::HasMore), Reject::Sequence, 0),
        (eof(), Reject::Sequence, 0),
        (pair(failed, field(1)), Reject::Failed, 1),
        (pair(null, failed), Reject::InvalidCell, 1),
        (pair(field(1), failed), Reject::Failed, 2),
        (pair(field(1), null), Reject::InvalidCell, 2),
        (row(0, 5), Reject::InvalidCell, 2),
        (row(0, 1), Reject::OutOfOrder, 2),
    ] {
        let moves = [row(1, 1), fault, row(2, 1), eof()];
        let mut expected = second.to_vec();
        expected.extend_from_slice(&[Time, Flag][..fields]);
        expected.push(Clean);
        assert_eq!(
            run(&mut source(), &opened(&moves, DONE)),
            (Err(reason), expected)
        );
    }
    for n in 0..=256 {
        let missing = vec![row(8, 0); n];
        let mut prefix = expected(n);
        prefix.remove(prefix.len() - 2);
        assert_eq!(
            run(&mut source(), &opened(&missing, DONE)),
            (Err(Reject::Incomplete), prefix)
        );
    }
}

#[test]
fn bad_cleanup_is_not_hidden_by_success_or_by_an_earlier_read_failure() {
    for (close, reason) in [
        (Cleanup::Missing, Reject::Incomplete),
        (Cleanup::Failed(END), Reject::Failed),
        (
            Cleanup::Closed(Moment { round: 2, ..END }),
            Reject::WrongRound,
        ),
        (
            Cleanup::Closed(Moment { binding: 11, ..END }),
            Reject::WrongBinding,
        ),
        (
            Cleanup::Closed(Moment {
                state: State::Revoked,
                ..END
            }),
            Reject::Detached,
        ),
    ] {
        for invalid in [false, true] {
            let mut owner = source();
            let moves = [row(1, if invalid { 2 } else { 1 }), eof()];
            let (result, log) = run(&mut owner, &opened(&moves, close));
            assert_eq!(
                result,
                Err(if invalid { Reject::InvalidCell } else { reason })
            );
            let mut actions = expected(1);
            if invalid {
                actions.remove(4);
            }
            assert_eq!(log, actions);
            assert_eq!(
                run(&mut owner, &opened(&[eof()], DONE)),
                (Err(Reject::Detached), vec![])
            );
        }
    }
}

#[test]
fn ordinary_and_guarded_paths_cannot_reuse_each_others_turn_or_extend_deadlines() {
    use crate::{Observation, Step};
    let snapshot = [Step::Exhausted, Step::Closed].map(|step| Observation { at: AT, step });
    let mut a = source();
    assert!(a.scan(AT, allow(), projection(), &snapshot).is_ok());
    assert_eq!(
        run(&mut a, &opened(&[eof()], DONE)),
        (Err(Reject::WrongRound), vec![])
    );
    let mut b = source();
    assert!(run(&mut b, &opened(&[eof()], Cleanup::Closed(AT)))
        .0
        .is_ok());
    assert_eq!(
        b.scan(AT, allow(), projection(), &snapshot),
        Err(Reject::WrongRound)
    );
    let mut c = source();
    let late = [Advance {
        before: Moment { now_ms: 99, ..AT },
        after: Moment { now_ms: 100, ..AT },
        ..eof()
    }];
    assert_eq!(
        run(
            &mut c,
            &opened(&late, Cleanup::Closed(Moment { now_ms: 100, ..AT }))
        ),
        (Err(Reject::Expired), vec![Open, Move, Clean])
    );
}

#[test]
fn cancelled_read_still_closes_and_only_a_fresh_decision_can_follow() {
    let mut owner = source();
    let mut first = row(1, 1);
    first.after.state = State::Cancelled;
    assert_eq!(
        run(&mut owner, &opened(&[first, eof()], DONE)),
        (Err(Reject::Cancelled), vec![Open, Move, Clean])
    );
    let at = Moment {
        round: 2,
        now_ms: 90,
        ..AT
    };
    let positions = [Advance {
        before: at,
        after: at,
        position: Position::Exhausted,
    }];
    let cursor = Opening::Acquired {
        after: at,
        projection: projection(),
        moves: &positions,
        cleanup: Cleanup::Closed(at),
    };
    let mut audit = Audit::default();
    let stale = Moment { round: 1, ..at };
    assert_eq!(
        owner.run(stale, allow(), &cursor, &mut audit),
        Err(Reject::WrongRound)
    );
    assert!(audit.actions.is_empty());
    let fresh = Decision::Confirmed {
        binding: 9,
        round: 2,
        scope: Scope::SyntheticCounts,
        confirmed_ms: 90,
        expires_ms: 91,
    };
    assert_eq!(
        owner.run(at, fresh, &cursor, &mut audit),
        Ok(Counts {
            rows: 0,
            marked_owned: 0,
            adjacent_ties: 0
        })
    );
    assert_eq!(audit.actions, expected(0));
}
