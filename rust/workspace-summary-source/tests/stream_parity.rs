//! The ordinary suite checks the two public paths together. To compare
//! against the untouched checkpoint instead, rebind only the baseline alias
//! in a scratch copy as described in README.md.
use tianxuan_workspace_summary_source as baseline;
use tianxuan_workspace_summary_source as guarded;

type Verdict = Result<(u16, u16, u16), String>;

#[derive(Clone, Copy)]
enum Raw {
    Number(i64),
    Null,
    Text,
    Blob,
    Real,
    Missing,
}

#[derive(Clone, Copy)]
enum Event {
    Row(Raw, Raw),
    More,
    Eof,
    Error,
    FieldError,
}

#[derive(Clone, Copy)]
enum Finish {
    Success,
    Failed,
    Absent,
}

fn row(t: i64, b: i64) -> Event {
    Event::Row(Raw::Number(t), Raw::Number(b))
}

fn replay(script: &[Event], finish: Finish) -> Verdict {
    use baseline::*;
    fn cell(value: Raw) -> Cell {
        match value {
            Raw::Number(n) => Cell::Integer(n),
            Raw::Null => Cell::Null,
            Raw::Text => Cell::Text,
            Raw::Blob => Cell::Blob,
            Raw::Real => Cell::Real,
            Raw::Missing => Cell::Missing,
        }
    }
    let at = Moment {
        binding: 3,
        round: 1,
        now_ms: 1,
        state: State::Foreground,
    };
    let mut trace: Vec<_> = script
        .iter()
        .map(|item| {
            let step = match *item {
                Event::Row(left, right) => Step::Row([cell(left), cell(right)]),
                Event::More => Step::HasMore,
                Event::Eof => Step::Exhausted,
                Event::Error | Event::FieldError => Step::Failed,
            };
            Observation { at, step }
        })
        .collect();
    match finish {
        Finish::Success => trace.push(Observation {
            at,
            step: Step::Closed,
        }),
        Finish::Failed => trace.push(Observation {
            at,
            step: Step::Failed,
        }),
        Finish::Absent => {}
    }
    let decision = Decision::Confirmed {
        binding: 3,
        round: 1,
        scope: Scope::SyntheticCounts,
        confirmed_ms: 0,
        expires_ms: 10,
    };
    let projection = Projection {
        schema: 57,
        columns: &[Column::CreatedAt, Column::OwnsDirectory],
    };
    Source::new(3)
        .unwrap()
        .scan(at, decision, projection, &trace)
        .map(|v| (v.rows, v.marked_owned, v.adjacent_ties))
        .map_err(|e| format!("{e:?}"))
}

fn stream(script: &[Event], finish: Finish) -> Verdict {
    use guarded::{stream::*, *};
    const AT: Moment = Moment {
        binding: 3,
        round: 1,
        now_ms: 1,
        state: State::Foreground,
    };
    fn read(value: Raw) -> Field {
        let raw = match value {
            Raw::Number(n) => Cell::Integer(n),
            Raw::Null => Cell::Null,
            Raw::Text => Cell::Text,
            Raw::Blob => Cell::Blob,
            Raw::Real => Cell::Real,
            Raw::Missing => Cell::Missing,
        };
        Field {
            before: AT,
            after: AT,
            receipt: Read::Value(raw),
        }
    }
    let tape: Vec<_> = script
        .iter()
        .map(|item| {
            let position = match *item {
                Event::Row(a, b) => Position::Row {
                    created_at: read(a),
                    owns_directory: read(b),
                },
                Event::More => Position::HasMore,
                Event::Eof => Position::Exhausted,
                Event::Error => Position::Failed,
                Event::FieldError => Position::Row {
                    created_at: read(Raw::Number(0)),
                    owns_directory: Field {
                        before: AT,
                        after: AT,
                        receipt: Read::Failed,
                    },
                },
            };
            Advance {
                before: AT,
                after: AT,
                position,
            }
        })
        .collect();
    let cleanup = match finish {
        Finish::Success => Cleanup::Closed(AT),
        Finish::Failed => Cleanup::Failed(AT),
        Finish::Absent => Cleanup::Missing,
    };
    let cursor = Opening::Acquired {
        after: AT,
        projection: Projection {
            schema: 57,
            columns: &[Column::CreatedAt, Column::OwnsDirectory],
        },
        moves: &tape,
        cleanup,
    };
    let decision = Decision::Confirmed {
        binding: 3,
        round: 1,
        scope: Scope::SyntheticCounts,
        confirmed_ms: 0,
        expires_ms: 10,
    };
    Source::new(3)
        .unwrap()
        .scan_stream(AT, decision, &cursor)
        .map(|v| (v.rows, v.marked_owned, v.adjacent_ties))
        .map_err(|e| format!("{e:?}"))
}

#[test]
fn all_short_signed_words_have_the_same_counts_or_exact_rejection() {
    let mut n = 0;
    let mut accepted = 0;
    for width in 0..=6 {
        for mut code in 0..8usize.pow(width) {
            let mut data = Vec::new();
            for _ in 0..width {
                let time = [i64::MIN, -1, 0, i64::MAX][code % 4];
                data.push(row(time, ((code / 4) % 2) as i64));
                code /= 8;
            }
            data.push(Event::Eof);
            let reference = replay(&data, Finish::Success);
            assert_eq!(stream(&data, Finish::Success), reference);
            if reference.is_ok() {
                accepted += 1;
            }
            n += 1;
        }
    }
    assert_eq!((n, accepted), (299_593, 7_937));
}

#[test]
fn each_row_position_and_boundary_has_the_same_accepted_result_or_failure() {
    let mut cases = 0;
    let mut data = Vec::new();
    for size in 0..=256 {
        data.push(Event::Eof);
        assert_eq!(
            stream(&data, Finish::Success),
            replay(&data, Finish::Success)
        );
        cases += 1;
        data.pop();
        data.push(row((size / 3) as i64, (size % 2) as i64));
    }
    for overflow in [row(-10, 2), Event::More] {
        data[256] = overflow;
        data.push(Event::Eof);
        assert_eq!(
            stream(&data, Finish::Success),
            replay(&data, Finish::Success)
        );
        cases += 1;
        data.pop();
    }
    data[256] = Event::Eof;
    for index in 0..256 {
        let saved = data[index];
        let mut bad = vec![
            Event::Error,
            Event::FieldError,
            row(0, -1),
            row(0, 2),
            row(0, 4_294_967_297),
        ];
        for wrong in [Raw::Null, Raw::Text, Raw::Real, Raw::Blob, Raw::Missing] {
            bad.extend([
                Event::Row(wrong, Raw::Number(0)),
                Event::Row(Raw::Number(0), wrong),
            ]);
        }
        for change in bad {
            data[index] = change;
            let reference = replay(&data, Finish::Success);
            assert!(reference.is_err());
            assert_eq!(stream(&data, Finish::Success), reference);
            cases += 1;
        }
        data[index] = saved;
    }
    assert_eq!(cases, 4_099);
}

#[test]
fn contradictory_short_histories_cannot_open_a_success_that_replay_rejected() {
    // On multiple simultaneous faults, the first diagnosed error may
    // differ: the stream observes EOF before attempting cleanup. Compare
    // actual release vs non-release here, not a fictitious cause order.
    let alphabet = [
        row(3, 1),
        Event::More,
        Event::Eof,
        Event::Error,
        Event::FieldError,
    ];
    let mut total = 0;
    let mut released = 0;
    let mut differences = [0; 3];
    for width in 0..=6 {
        for mut code in 0..5usize.pow(width) {
            let mut data = Vec::new();
            for _ in 0..width {
                data.push(alphabet[code % 5]);
                code /= 5;
            }
            for finish in [Finish::Success, Finish::Failed, Finish::Absent] {
                let expected = replay(&data, finish);
                let actual = stream(&data, finish);
                if expected != actual {
                    let (Err(old), Err(new)) = (&expected, &actual) else {
                        panic!("release mismatch: {expected:?} vs {actual:?}");
                    };
                    match (old.as_str(), new.as_str()) {
                        ("Sequence", "Incomplete") => differences[0] += 1,
                        ("Failed", "Incomplete") => differences[1] += 1,
                        ("Failed", "Sequence") => differences[2] += 1,
                        pair => panic!("unexpected reason pair {pair:?}"),
                    }
                }
                if expected.is_ok() {
                    released += 1;
                }
                total += 1;
            }
        }
    }
    assert_eq!((total, released), (58_593, 6));
    assert_eq!(differences, [7, 7, 5_850]);
}
