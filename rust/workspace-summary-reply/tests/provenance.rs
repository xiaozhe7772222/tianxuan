use tianxuan_workspace_summary_reply::{decode, encode, Counts, Reply, Window};
use tianxuan_workspace_summary_source::{
    stream::{Advance, Cleanup, Field, Opening, Position, Read},
    Cell, Column, Decision, Moment, Projection, Reject, Scope, Source, State,
};

const WINDOW: Window = Window {
    binding: 9,
    round: 1,
    confirmed_ms: 0,
    now_ms: 4,
    expires_ms: 8,
};

#[test]
fn every_internal_failure_collapses_to_identical_unavailable_bytes() {
    use Reject::*;
    let all = [
        Detached,
        WrongBinding,
        WrongRound,
        NoMoreRounds,
        Clock,
        Cancelled,
        NotAuthorized,
        InvalidWindow,
        Expired,
        Projection,
        TooManyRows,
        InvalidCell,
        OutOfOrder,
        Failed,
        Incomplete,
        Sequence,
    ];
    let reference = encode(WINDOW, Reply::Unavailable).unwrap();
    assert_eq!(reference.bytes().len(), 22);
    for reason in all {
        let public = Reply::from(Err(reason));
        assert_eq!(public, Reply::Unavailable);
        let packet = encode(WINDOW, public).unwrap();
        assert_eq!(packet.bytes(), reference.bytes());
        assert_eq!(decode(WINDOW, packet.bytes()), Ok(Reply::Unavailable));
    }
}

#[test]
fn source_fixture_never_serializes_rows_or_substitutes_counts_after_failed_cleanup() {
    let at = Moment {
        binding: 9,
        round: 1,
        now_ms: 4,
        state: State::Foreground,
    };
    let cell = |n| Field {
        before: at,
        after: at,
        receipt: Read::Value(Cell::Integer(n)),
    };
    let row = |t, f| Advance {
        before: at,
        after: at,
        position: Position::Row {
            created_at: cell(t),
            owns_directory: cell(f),
        },
    };
    let eof = Advance {
        before: at,
        after: at,
        position: Position::Exhausted,
    };
    let from_source = |moves: &[Advance], cleanup| {
        let request = Decision::Confirmed {
            binding: 9,
            round: 1,
            scope: Scope::SyntheticCounts,
            confirmed_ms: 0,
            expires_ms: 8,
        };
        let cursor = Opening::Acquired {
            after: at,
            projection: Projection {
                schema: 57,
                columns: &[Column::CreatedAt, Column::OwnsDirectory],
            },
            moves,
            cleanup,
        };
        let result = Source::new(9).unwrap().scan_stream(at, request, &cursor);
        encode(WINDOW, Reply::from(result)).unwrap()
    };
    let one = [row(i64::MIN, 1), row(7, 0), row(7, 1), eof];
    let other = [row(5, 0), row(5, 1), row(i64::MAX, 1), eof];
    let first = from_source(&one, Cleanup::Closed(at));
    assert_eq!(
        first.bytes(),
        from_source(&other, Cleanup::Closed(at)).bytes()
    );
    assert_eq!(
        decode(WINDOW, first.bytes()),
        Ok(Reply::Complete(Counts {
            rows: 3,
            marked_owned: 2,
            adjacent_ties: 1
        }))
    );
    let unavailable = encode(WINDOW, Reply::Unavailable).unwrap();
    for cleanup in [Cleanup::Missing, Cleanup::Failed(at)] {
        assert_eq!(from_source(&one, cleanup).bytes(), unavailable.bytes());
    }
    let empty = from_source(&[eof], Cleanup::Closed(at));
    assert_ne!(empty.bytes(), unavailable.bytes());
    assert_eq!(
        decode(WINDOW, empty.bytes()),
        Ok(Reply::Complete(Counts {
            rows: 0,
            marked_owned: 0,
            adjacent_ties: 0
        }))
    );
}
