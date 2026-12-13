use tianxuan_workspace_summary_source::{
    Cell::{self, Integer},
    Column::{self, CreatedAt, Other, OwnsDirectory},
    Counts, Decision, Moment, Observation, Projection, Reject, Scope, Source, State, Step,
};

const AT: Moment = Moment {
    binding: 9,
    round: 1,
    now_ms: 10,
    state: State::Foreground,
};

fn event(step: Step) -> Observation {
    Observation { at: AT, step }
}
fn row(t: i64, flag: i64) -> Observation {
    event(Step::Row([Integer(t), Integer(flag)]))
}
fn finish() -> [Observation; 2] {
    [event(Step::Exhausted), event(Step::Closed)]
}

fn scan(input: &[Observation], schema: i64, columns: &[Column]) -> Result<Counts, Reject> {
    Source::new(9).unwrap().scan(
        AT,
        Decision::Confirmed {
            binding: 9,
            round: 1,
            scope: Scope::SyntheticCounts,
            confirmed_ms: 9,
            expires_ms: 20,
        },
        Projection { schema, columns },
        input,
    )
}

fn evaluate(input: &[Observation]) -> Result<Counts, Reject> {
    scan(input, 57, &[CreatedAt, OwnsDirectory])
}

fn counts(n: usize, positive: usize, ties: usize) -> Result<Counts, Reject> {
    Ok(Counts {
        rows: n.try_into().unwrap(),
        marked_owned: positive.try_into().unwrap(),
        adjacent_ties: ties.try_into().unwrap(),
    })
}

#[test]
fn source_side_signed_fixture_and_tie_permutation_do_not_imply_fixed_output() {
    let [eof, closed] = finish();
    for pair in [[row(7, 0), row(7, 1)], [row(7, 1), row(7, 0)]] {
        assert_eq!(
            evaluate(&[row(i64::MIN, 1), pair[0], pair[1], eof, closed]),
            counts(3, 2, 1)
        );
    }
    assert_eq!(evaluate(&finish()), counts(0, 0, 0));
    assert_eq!(
        evaluate(&[row(i64::MIN, 0), row(i64::MAX, 0), eof, closed]),
        counts(2, 0, 0)
    );
    assert_eq!(
        evaluate(&[row(i64::MAX, 0), row(i64::MIN, 1), eof, closed]),
        Err(Reject::OutOfOrder)
    );
    assert_eq!(
        evaluate(&[row(0, 1), row(0, 1), row(0, 1), eof, closed]),
        counts(3, 3, 2)
    );
}

#[test]
fn only_the_complete_terminal_language_passes_all_short_sequences() {
    let alphabet = [
        row(1, 1),
        event(Step::HasMore),
        event(Step::Exhausted),
        event(Step::Closed),
        event(Step::Failed),
    ];
    let mut total = 0;
    let mut accepted = 0;
    for len in 0..=6 {
        for mut code in 0..5usize.pow(len) {
            let mut trace = Vec::new();
            let mut digits = Vec::new();
            for _ in 0..len {
                let index = code % 5;
                code /= 5;
                trace.push(alphabet[index]);
                digits.push(index);
            }
            let n = trace.len().saturating_sub(2);
            let expected = digits.ends_with(&[2, 3]) && digits[..n].iter().all(|i| *i == 0);
            if expected {
                assert_eq!(evaluate(&trace), counts(n, n, n.saturating_sub(1)));
                accepted += 1;
            } else {
                assert!(evaluate(&trace).is_err(), "digits={digits:?}");
            }
            total += 1;
        }
    }
    assert_eq!((total, accepted), (19_531, 5));
}

#[test]
fn compare_with_independent_sort_and_distinct_oracle_for_signed_rows() {
    let mut total = 0;
    let mut ordered = 0;
    // Every word of length 0..=6 over four signed times x two integer flags.
    for len in 0..=6 {
        for mut code in 0..8usize.pow(len) {
            let mut original = Vec::new();
            let mut trace = Vec::new();
            let mut flags = 0;
            for _ in 0..len {
                let time = [i64::MIN, -1, 0, i64::MAX][code % 4];
                let bit = (code >> 2) & 1;
                flags += bit;
                original.push(time);
                trace.push(row(time, bit as i64));
                code >>= 3;
            }
            trace.extend(finish());
            let mut sorted = original.clone();
            sorted.sort_unstable();
            if sorted == original {
                sorted.dedup();
                let n = original.len();
                assert_eq!(evaluate(&trace), counts(n, flags, n - sorted.len()));
                ordered += 1;
            } else {
                assert_eq!(evaluate(&trace), Err(Reject::OutOfOrder));
            }
            total += 1;
        }
    }
    // Sum binomial(n + 3, 3) * 2^n over n = 0..6.
    assert_eq!((total, ordered), (299_593, 7_937));
}

#[test]
fn every_row_count_every_ownership_count_and_every_tie_count_at_each_length() {
    let mut cases = 0;
    for n in 0..=256 {
        for marked in 0..=n {
            // All marginal values per length, not a Cartesian product.
            let ties = if marked == n { 0 } else { n - 1 - marked };
            let mut trace = Vec::new();
            for i in 0usize..n {
                trace.push(row(i.saturating_sub(ties) as i64, i64::from(i < marked)));
            }
            trace.extend(finish());
            assert_eq!(evaluate(&trace), counts(n, marked, ties));
            cases += 1;
        }
    }
    assert_eq!(cases, 33_153);
    let mut full = vec![row(i64::MAX, 1); 256];
    full.extend(finish());
    assert_eq!(evaluate(&full), counts(256, 256, 255));
}

#[test]
fn position_257_is_a_bound_check_not_a_truncated_success_or_a_column_read() {
    let mut trace = vec![row(1, 1); 256];
    for extra in [
        Step::HasMore,
        Step::Row([Cell::Missing, Cell::Null]),
        Step::Row([Integer(0), Integer(2)]),
        row(1, 0).step,
    ] {
        trace.push(event(extra));
        trace.extend(finish());
        assert_eq!(evaluate(&trace), Err(Reject::TooManyRows));
        trace.truncate(256);
    }
    assert_eq!(evaluate(&[event(Step::HasMore)]), Err(Reject::Sequence));
    assert_eq!(evaluate(&trace), Err(Reject::Incomplete));
    trace.push(event(Step::Exhausted));
    assert_eq!(evaluate(&trace), Err(Reject::Incomplete));
    trace.push(event(Step::Failed));
    assert_eq!(evaluate(&trace), Err(Reject::Failed));
}

#[test]
fn storage_class_flags_and_order_are_checked_at_every_position() {
    let mut trace = vec![row(1, 1); 256];
    trace.extend(finish());
    for index in 0..256 {
        for wrong in [
            Cell::Null,
            Cell::Real,
            Cell::Text,
            Cell::Blob,
            Cell::Missing,
        ] {
            for pair in [[wrong, Integer(1)], [Integer(1), wrong]] {
                trace[index] = event(Step::Row(pair));
                assert_eq!(evaluate(&trace), Err(Reject::InvalidCell));
            }
        }
        for flag in [i64::MIN, -1, 2, 256, 4_294_967_297, i64::MAX] {
            trace[index] = row(1, flag);
            assert_eq!(evaluate(&trace), Err(Reject::InvalidCell));
        }
        trace[index] = row(if index == 0 { 2 } else { 0 }, 0);
        assert_eq!(evaluate(&trace), Err(Reject::OutOfOrder));
        trace[index] = row(1, 1);
    }
}

#[test]
fn no_prefix_interruption_or_close_failure_can_return_counts() {
    let mut trace = vec![row(-1, 0); 256];
    trace.extend(finish());
    for i in 0..trace.len() {
        assert_eq!(evaluate(&trace[..i]), Err(Reject::Incomplete));
        let before = trace[i];
        trace[i] = event(Step::Failed);
        assert_eq!(evaluate(&trace), Err(Reject::Failed));
        trace[i] = before;
    }
    for trailing in [Step::Exhausted, Step::Closed, Step::Failed, row(1, 1).step] {
        trace.push(event(trailing));
        assert_eq!(evaluate(&trace), Err(Reject::Sequence));
        trace.pop();
    }
}

#[test]
fn only_schema_57_and_the_exact_ordered_projection_even_for_an_empty_cursor() {
    for schema in 0..=u16::MAX {
        let expected = if schema == 57 {
            counts(0, 0, 0)
        } else {
            Err(Reject::Projection)
        };
        assert_eq!(
            scan(&finish(), i64::from(schema), &[CreatedAt, OwnsDirectory]),
            expected
        );
    }
    for wrong in [
        i64::MIN,
        -65_536 + 57,
        65_536 + 57,
        4_294_967_296 + 57,
        i64::MAX,
    ] {
        assert_eq!(
            scan(&finish(), wrong, &[CreatedAt, OwnsDirectory]),
            Err(Reject::Projection)
        );
    }
    let mut accepted = 0;
    let mut total = 0;
    for width in 0..=4 {
        for mut code in 0..3usize.pow(width) {
            let mut columns = vec![];
            for _ in 0..width {
                columns.push([CreatedAt, OwnsDirectory, Other][code % 3]);
                code /= 3;
            }
            let result = scan(&finish(), 57, &columns);
            if columns == [CreatedAt, OwnsDirectory] {
                assert_eq!(result, counts(0, 0, 0));
                accepted += 1;
            } else {
                assert_eq!(result, Err(Reject::Projection));
            }
            total += 1;
        }
    }
    assert_eq!((total, accepted), (121, 1));
}
