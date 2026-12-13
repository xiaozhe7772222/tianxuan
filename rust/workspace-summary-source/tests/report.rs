//! Same primary errors as chain actions 02/11 and 07/15. Do not peek at
//! the original cleanup input when deciding whether a result can survive.
use tianxuan_workspace_summary_source::{
    stream::{Advance, Cleanup, Field, Opening, Position, Read},
    Cell, Column, Counts, Decision, Moment, Projection, Reject, Scope, Source, State,
};

const AT: Moment = Moment {
    binding: 1,
    round: 1,
    now_ms: 0x0102_0304_0506_0710,
    state: State::Foreground,
};

#[derive(Debug, PartialEq, Eq)]
struct Observed {
    first: Option<Reject>,
    retained: Option<Result<Counts, Reject>>,
}

fn observe(owner: &mut Source, decision: Decision, opening: &Opening<'_>) -> Observed {
    let report = owner.scan_report(AT, decision, opening);
    Observed {
        first: report.first_error(),
        retained: report.retain(),
    }
}

fn run(second: Read, cleanup: Cleanup) -> Observed {
    let field = |receipt| Field {
        before: AT,
        after: AT,
        receipt,
    };
    let row = |time, receipt| Advance {
        before: AT,
        after: AT,
        position: Position::Row {
            created_at: field(Read::Value(Cell::Integer(time))),
            owns_directory: field(receipt),
        },
    };
    let moves = [
        row(i64::MIN, Read::Value(Cell::Integer(1))),
        row(7, second),
        row(7, Read::Value(Cell::Integer(1))),
        Advance {
            before: AT,
            after: AT,
            position: Position::Exhausted,
        },
    ];
    let opening = Opening::Acquired {
        after: AT,
        projection: Projection {
            schema: 57,
            columns: &[Column::CreatedAt, Column::OwnsDirectory],
        },
        moves: &moves,
        cleanup,
    };
    let decision = Decision::Confirmed {
        binding: 1,
        round: 1,
        scope: Scope::SyntheticCounts,
        confirmed_ms: AT.now_ms,
        expires_ms: AT.now_ms + 8,
    };
    observe(&mut Source::new(1).unwrap(), decision, &opening)
}

#[test]
fn chain_02_and_11_same_invalid_cell_but_unconfirmed_cleanup_must_be_silent() {
    let bad = Read::Value(Cell::Integer(2));
    let ordinary = run(bad, Cleanup::Closed(AT));
    let missing = run(bad, Cleanup::Missing);
    assert_eq!(ordinary.first, Some(Reject::InvalidCell));
    assert_eq!(missing.first, ordinary.first);
    assert_eq!(ordinary.retained, Some(Err(Reject::InvalidCell)));
    assert_eq!(missing.retained, None);
}

#[test]
fn chain_07_and_15_same_failed_but_close_failure_must_be_silent() {
    let read = run(Read::Failed, Cleanup::Closed(AT));
    let close = run(Read::Value(Cell::Integer(0)), Cleanup::Failed(AT));
    assert_eq!(read.first, Some(Reject::Failed));
    assert_eq!(close.first, read.first);
    assert_eq!(read.retained, Some(Err(Reject::Failed)));
    assert_eq!(close.retained, None);
}
