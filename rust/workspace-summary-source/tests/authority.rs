use tianxuan_workspace_summary_source::{
    Cell::Integer, Column, Counts, Decision, Moment, Observation, Projection, Reject, Scope,
    Source, State, Step,
};

const START: Moment = Moment {
    binding: 4,
    round: 1,
    now_ms: 1_000,
    state: State::Foreground,
};
const EMPTY: Result<Counts, Reject> = Ok(Counts {
    rows: 0,
    marked_owned: 0,
    adjacent_ties: 0,
});

fn pair() -> Projection<'static> {
    Projection {
        schema: 57,
        columns: &[Column::CreatedAt, Column::OwnsDirectory],
    }
}
fn grant(at: Moment, scope: Scope, confirmed_ms: i64, expires_ms: i64) -> Decision {
    Decision::Confirmed {
        binding: at.binding,
        round: at.round,
        scope,
        confirmed_ms,
        expires_ms,
    }
}
fn allow(at: Moment) -> Decision {
    grant(
        at,
        Scope::SyntheticCounts,
        at.now_ms,
        at.now_ms.saturating_add(60_000),
    )
}
fn empty(at: Moment) -> [Observation; 2] {
    [Step::Exhausted, Step::Closed].map(|step| Observation { at, step })
}
fn clean(source: &mut Source, at: Moment) -> Result<Counts, Reject> {
    source.scan(at, allow(at), pair(), &empty(at))
}
fn new() -> Source {
    Source::new(START.binding).unwrap()
}
fn later(round: u16) -> Moment {
    Moment {
        round,
        now_ms: 70_001,
        ..START
    }
}

#[test]
fn no_authority_from_identity_alone_or_a_different_purpose() {
    assert_eq!(Source::new(0).err(), Some(Reject::WrongBinding));
    for decision in [
        Decision::Missing,
        Decision::Declined,
        grant(START, Scope::SingleFile, 1_000, 1_001),
        grant(START, Scope::Other, 1_000, 1_001),
        allow(Moment {
            binding: 8,
            ..START
        }),
        allow(Moment { round: 0, ..START }),
        allow(Moment { round: 2, ..START }),
    ] {
        let mut source = new();
        // Even an invalid projection and injected failure are not examined first.
        let malformed = Projection {
            schema: 0,
            columns: &[],
        };
        let trace = [Observation {
            at: START,
            step: Step::Failed,
        }];
        assert_eq!(
            source.scan(START, decision, malformed, &trace),
            Err(Reject::NotAuthorized)
        );
        assert_eq!(clean(&mut source, START), Err(Reject::WrongRound));
        assert_eq!(clean(&mut source, later(2)), EMPTY);
    }
}

#[test]
fn nonnegative_elapsed_window_is_half_open_bounded_and_overflow_safe() {
    for (now, confirmed, until, result) in [
        (0, 0, 1, EMPTY),
        (59_999, 0, 60_000, EMPTY),
        (60_000, 0, 60_000, Err(Reject::Expired)),
        (60_001, 0, 60_000, Err(Reject::Expired)),
        (0, 0, 60_001, Err(Reject::InvalidWindow)),
        (1, -1, 2, Err(Reject::InvalidWindow)),
        (1, i64::MIN, i64::MAX, Err(Reject::InvalidWindow)),
        (1, 0, i64::MIN, Err(Reject::InvalidWindow)),
        (1, 0, i64::MAX, Err(Reject::InvalidWindow)),
        (1, 2, 4, Err(Reject::InvalidWindow)),
        (1, 1, 1, Err(Reject::InvalidWindow)),
        (2, 2, 1, Err(Reject::InvalidWindow)),
        (i64::MAX - 1, i64::MAX - 60_000, i64::MAX, EMPTY),
        (i64::MAX, i64::MAX - 1, i64::MAX, Err(Reject::Expired)),
        (i64::MAX, i64::MAX, i64::MAX, Err(Reject::InvalidWindow)),
        (-1, 0, 1, Err(Reject::Clock)),
    ] {
        let at = Moment {
            now_ms: now,
            ..START
        };
        assert_eq!(
            new().scan(
                at,
                grant(at, Scope::SyntheticCounts, confirmed, until),
                pair(),
                &empty(at)
            ),
            result
        );
    }
    let mut source = new();
    assert_eq!(clean(&mut source, START), EMPTY);
    let second = Moment {
        round: 2,
        now_ms: 1_001,
        ..START
    };
    assert_eq!(
        source.scan(
            second,
            grant(second, Scope::SyntheticCounts, 999, 2_000),
            pair(),
            &empty(second)
        ),
        Err(Reject::InvalidWindow)
    );
}

#[test]
fn each_lifecycle_edge_is_checked_before_start_at_every_row_at_eof_and_at_close() {
    let mut trace = vec![
        Observation {
            at: START,
            step: Step::Row([Integer(8), Integer(1)])
        };
        256
    ];
    trace.extend(empty(START));
    let mut total = 0;
    for (change, reason, terminal) in [
        (
            Moment {
                state: State::Cancelled,
                ..START
            },
            Reject::Cancelled,
            false,
        ),
        (
            Moment {
                state: State::Inactive,
                ..START
            },
            Reject::Detached,
            true,
        ),
        (
            Moment {
                state: State::Revoked,
                ..START
            },
            Reject::Detached,
            true,
        ),
        (
            Moment {
                now_ms: 61_000,
                ..START
            },
            Reject::Expired,
            false,
        ),
        (
            Moment {
                binding: 44,
                ..START
            },
            Reject::WrongBinding,
            false,
        ),
        (Moment { round: 11, ..START }, Reject::WrongRound, false),
    ] {
        for place in 0..=trace.len() {
            let mut source = new();
            let mut at = START;
            if place == 0 {
                at = change;
            } else {
                trace[place - 1].at = change;
            }
            assert_eq!(source.scan(at, allow(START), pair(), &trace), Err(reason));
            if place != 0 {
                trace[place - 1].at = START;
            }
            let ignored_start =
                place == 0 && matches!(reason, Reject::WrongBinding | Reject::WrongRound);
            if terminal {
                assert_eq!(clean(&mut source, later(2)), Err(Reject::Detached));
            } else if ignored_start {
                assert_eq!(clean(&mut source, later(1)), EMPTY);
            } else {
                assert_eq!(clean(&mut source, later(1)), Err(Reject::WrongRound));
                assert_eq!(clean(&mut source, later(2)), EMPTY);
            }
            total += 1;
        }
    }
    assert_eq!(total, 1_554);
}

#[test]
fn losing_the_owner_beats_stale_routing_and_regression_ends_one_binding_only() {
    for state in [State::Inactive, State::Revoked] {
        let mut source = new();
        let stale = Moment {
            binding: 0,
            round: 0,
            state,
            ..START
        };
        assert_eq!(clean(&mut source, stale), Err(Reject::Detached));
        assert_eq!(clean(&mut source, START), Err(Reject::Detached));
    }
    let mut source = new();
    source.detach();
    assert_eq!(clean(&mut source, START), Err(Reject::Detached));
    let mut other = Source::new(5).unwrap();
    let mut trace = vec![
        Observation {
            at: START,
            step: Step::Row([Integer(2), Integer(0)])
        };
        256
    ];
    trace.extend(empty(START));
    for place in 0..trace.len() {
        let mut source = new();
        trace[place].at.now_ms = 999;
        assert_eq!(
            source.scan(START, allow(START), pair(), &trace),
            Err(Reject::Clock)
        );
        assert_eq!(clean(&mut source, later(2)), Err(Reject::Detached));
        trace[place].at = START;
    }
    assert_eq!(
        clean(
            &mut other,
            Moment {
                binding: 5,
                ..START
            }
        ),
        EMPTY
    );
}

#[test]
fn terminal_observation_not_the_initial_tick_decides_timeliness() {
    let mut source = new();
    let mut trace = empty(START);
    trace[0].at.now_ms = 60_998;
    trace[1].at.now_ms = 60_999;
    assert_eq!(source.scan(START, allow(START), pair(), &trace), EMPTY);
    let mut after = new();
    trace[1].at.now_ms = 61_000;
    assert_eq!(
        after.scan(START, allow(START), pair(), &trace),
        Err(Reject::Expired)
    );
    let mut rollback = new();
    trace[1].at.now_ms = 60_997;
    assert_eq!(
        rollback.scan(START, allow(START), pair(), &trace),
        Err(Reject::Clock)
    );
    assert_eq!(clean(&mut rollback, later(2)), Err(Reject::Detached));
}

#[test]
fn any_failed_scan_discards_prior_rows_and_consumes_its_round() {
    let first = Observation {
        at: START,
        step: Step::Row([Integer(30), Integer(1)]),
    };
    for second in [
        Step::Failed,
        Step::Closed,
        Step::Exhausted,
        Step::Row([Integer(29), Integer(1)]),
        Step::Row([Integer(31), Integer(-1)]),
    ] {
        let mut source = new();
        let bad = [
            first,
            Observation {
                at: START,
                step: second,
            },
        ];
        assert!(source.scan(START, allow(START), pair(), &bad).is_err());
        assert_eq!(clean(&mut source, START), Err(Reject::WrongRound));
        assert_eq!(clean(&mut source, later(2)), EMPTY);
    }
    let mut source = new();
    let mut too_many = vec![first; 256];
    too_many.push(Observation {
        at: START,
        step: Step::HasMore,
    });
    assert_eq!(
        source.scan(START, allow(START), pair(), &too_many),
        Err(Reject::TooManyRows)
    );
    assert_eq!(clean(&mut source, START), Err(Reject::WrongRound));
    assert_eq!(clean(&mut source, later(2)), EMPTY);
    let mut other = new();
    assert_eq!(
        other.scan(
            START,
            allow(START),
            Projection {
                schema: 56,
                columns: &[]
            },
            &[]
        ),
        Err(Reject::Projection)
    );
    assert_eq!(clean(&mut other, START), Err(Reject::WrongRound));
    assert_eq!(clean(&mut other, later(2)), EMPTY);
}

#[test]
fn no_replay_no_skipping_and_no_wrapping_65535_turns() {
    let mut source = new();
    assert_eq!(clean(&mut source, later(0)), Err(Reject::WrongRound));
    assert_eq!(clean(&mut source, later(2)), Err(Reject::WrongRound));
    for round in 1..=u16::MAX {
        assert_eq!(clean(&mut source, later(round)), EMPTY);
        if round < u16::MAX {
            assert_eq!(clean(&mut source, later(round)), Err(Reject::WrongRound));
        }
    }
    for round in [0, 1, u16::MAX] {
        assert_eq!(clean(&mut source, later(round)), Err(Reject::NoMoreRounds));
    }
}
