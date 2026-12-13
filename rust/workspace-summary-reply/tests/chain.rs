//! Test-only end-to-end script. No live cursor, files, IPC or app hooks.
//! The one Dart literal is embedded at compile time, never read at runtime.
use std::fmt::Write;
use tianxuan_workspace_summary_reply::{encode, Counts, Frame, Reply, Window};
use tianxuan_workspace_summary_source::{
    stream::{Advance, Cleanup, Field, Opening, Position, Read},
    Cell, Column, Decision, Moment, Projection, Reject, Scope, Source, State,
};

const VECTORS: &str = include_str!("../dart/chain_vectors.dart");
const OWNERS: [u32; 4] = [0x89ab_cdef, 0x8000_0001, 1, u32::MAX];
const BASE_MS: i64 = 0x0102_0304_0506_0700;

#[derive(Clone, Copy)]
enum Command {
    Signed,
    BadFlag,
    Empty,
    NoConsent,
    ReadFailed,
    CancelledRead,
    Full,
    Overflow,
    BadFlagUnclosed,
    LateClose,
    FileScope,
    CloseFailed,
    Revoked,
    Distinct,
}
#[derive(Debug, PartialEq, Eq)]
enum Kept {
    Complete,
    Unavailable,
    Silent,
}

type Verdict = Result<Counts, Reject>;

// This script permits a generic unavailable result only for the three
// enumerated ordinary synthetic source failures with confirmed cleanup.
// A rejection alone never grants permission to reply. In particular,
// cleanup failure can be hidden behind an earlier primary source error.
fn packet(result: Verdict, cleanup: Cleanup, expected: Window) -> Option<Frame> {
    let Cleanup::Closed(at) = cleanup else {
        return None;
    };
    if !matches!(at.state, State::Foreground)
        || i64::from(at.binding) != expected.binding
        || i64::from(at.round) != expected.round
    {
        return None;
    }
    match result {
        Ok(_) | Err(Reject::InvalidCell | Reject::TooManyRows | Reject::Failed) => encode(
            Window {
                now_ms: at.now_ms,
                ..expected
            },
            Reply::from(result),
        )
        .ok(),
        Err(_) => None,
    }
}

fn execute(
    source: &mut Source,
    owner: u32,
    round: u16,
    command: Command,
) -> (Verdict, Option<Frame>) {
    use Command::*;
    let now = BASE_MS + i64::from(round) * 16;
    let at = Moment {
        binding: owner,
        round,
        now_ms: now,
        state: State::Foreground,
    };
    let expected = Window {
        binding: i64::from(owner),
        round: i64::from(round),
        confirmed_ms: now,
        now_ms: now,
        expires_ms: now + 8,
    };
    let decision = if matches!(command, NoConsent) {
        Decision::Missing
    } else {
        Decision::Confirmed {
            binding: owner,
            round,
            scope: if matches!(command, FileScope) {
                Scope::SingleFile
            } else {
                Scope::SyntheticCounts
            },
            confirmed_ms: expected.confirmed_ms,
            expires_ms: expected.expires_ms,
        }
    };
    let step = |position| Advance {
        before: at,
        after: at,
        position,
    };
    let value = |n| Field {
        before: at,
        after: at,
        receipt: Read::Value(Cell::Integer(n)),
    };
    let row = |t, o| {
        step(Position::Row {
            created_at: value(t),
            owns_directory: value(o),
        })
    };
    let mut moves = vec![row(i64::MIN, 1), row(7, 0), row(7, 1)];
    let mut cleanup = Cleanup::Closed(at);
    match command {
        BadFlag | BadFlagUnclosed => {
            moves[1] = row(7, 2);
            if matches!(command, BadFlagUnclosed) {
                cleanup = Cleanup::Missing;
            }
        }
        Empty => moves.clear(),
        ReadFailed | CancelledRead => {
            let Position::Row { owns_directory, .. } = &mut moves[1].position else {
                unreachable!()
            };
            if matches!(command, ReadFailed) {
                owns_directory.receipt = Read::Failed;
            } else {
                owns_directory.before.state = State::Cancelled;
            }
        }
        Full | Overflow => {
            moves = vec![row(i64::MAX, 1); 256];
            if matches!(command, Overflow) {
                moves.push(step(Position::HasMore));
            }
        }
        LateClose => {
            cleanup = Cleanup::Closed(Moment {
                now_ms: expected.expires_ms,
                ..at
            })
        }
        CloseFailed => cleanup = Cleanup::Failed(at),
        Revoked => moves[1].after.state = State::Revoked,
        Distinct => moves = vec![row(i64::MIN, 0), row(i64::MAX, 0)],
        Signed | NoConsent | FileScope => {}
    }
    moves.push(step(Position::Exhausted));
    let opening = Opening::Acquired {
        after: at,
        projection: Projection {
            schema: 57,
            columns: &[Column::CreatedAt, Column::OwnsDirectory],
        },
        moves: &moves,
        cleanup,
    };
    let result = source.scan_stream(at, decision, &opening);
    (result, packet(result, cleanup, expected))
}

struct Run {
    tape: String,
    tally: [usize; 3],
    frames: Vec<Vec<u8>>,
}

fn replay(skip: Option<usize>) -> Run {
    use Command::*;
    use Kept::*;
    use Reject::*;
    let good = |rows, marked_owned, adjacent_ties| {
        Ok(Counts {
            rows,
            marked_owned,
            adjacent_ties,
        })
    };
    // Explicit attempt numbers are independent of binding and round.
    let script = [
        (1, 0, 1, Signed, good(3, 2, 1), Complete),
        (2, 0, 2, BadFlag, Err(InvalidCell), Unavailable),
        (3, 0, 2, Signed, Err(WrongRound), Silent),
        (4, 0, 2, Signed, Err(WrongRound), Silent),
        (5, 0, 3, Empty, good(0, 0, 0), Complete),
        (6, 0, 4, NoConsent, Err(NotAuthorized), Silent),
        (7, 0, 5, ReadFailed, Err(Failed), Unavailable),
        (8, 0, 6, CancelledRead, Err(Cancelled), Silent),
        (9, 0, 7, Full, good(256, 256, 255), Complete),
        (10, 0, 8, Overflow, Err(TooManyRows), Unavailable),
        (11, 0, 9, BadFlagUnclosed, Err(InvalidCell), Silent),
        (12, 0, 10, Signed, Err(Detached), Silent),
        (13, 1, 1, LateClose, Err(Expired), Silent),
        (14, 1, 2, FileScope, Err(NotAuthorized), Silent),
        (15, 1, 3, CloseFailed, Err(Failed), Silent),
        (16, 1, 4, Signed, Err(Detached), Silent),
        (17, 2, 1, Revoked, Err(Detached), Silent),
        (18, 3, 1, Distinct, good(2, 0, 0), Complete),
    ];
    let mut owners = OWNERS.map(|id| Source::new(id).unwrap());
    let mut tape=String::from("// Synthetic, test-only. A dash retains an attempt with no reply.\nconst syntheticTrace = '''\n");
    let mut tally = [0; 3];
    let mut frames = Vec::new();
    for (i, (n, index, round, action, want, wire)) in script.into_iter().enumerate() {
        assert_eq!(i + 1, n);
        if skip == Some(n) {
            continue;
        }
        let id = OWNERS[index];
        let (raw, frame) = execute(&mut owners[index], id, round, action);
        assert_eq!(raw, want, "source action {n}");
        let disposition = match frame.as_ref().map(|frame| frame.bytes().len()) {
            Some(28) => {
                tally[0] += 1;
                Complete
            }
            Some(22) => {
                tally[1] += 1;
                Unavailable
            }
            None => {
                tally[2] += 1;
                Silent
            }
            other => panic!("unexpected frame length {other:?}"),
        };
        assert_eq!(disposition, wire, "wire action {n}");
        write!(&mut tape, "{n:02} {id:08x} {round:04x} ").unwrap();
        if let Some(frame) = frame {
            frames.push(frame.bytes().to_vec());
            for b in frame.bytes() {
                write!(&mut tape, "{b:02x}").unwrap();
            }
        } else {
            tape.push('-');
        }
        tape.push('\n');
    }
    tape.push_str("''';\n");
    Run {
        tape,
        tally,
        frames,
    }
}

#[test]
fn every_attempt_including_both_identical_rejections_matches_the_dart_literal() {
    let actual = replay(None);
    assert_eq!(actual.tally, [4, 3, 11]);
    assert_eq!(actual.tape, VECTORS);
    println!("TXSR-CHAIN 18 4 3 11");
}

#[test]
fn losing_either_rejected_retry_is_invisible_in_all_seven_wire_frames() {
    let complete = replay(None);
    let without_three = replay(Some(3));
    let without_four = replay(Some(4));
    assert_eq!(complete.frames.len(), 7);
    assert_eq!(complete.frames.iter().map(Vec::len).sum::<usize>(), 178);
    for changed in [&without_three, &without_four] {
        assert_eq!(changed.tally, [4, 3, 10]);
        assert_eq!(changed.frames, complete.frames);
        assert_ne!(changed.tape, VECTORS);
    }
    assert_ne!(without_three.tape, without_four.tape);
}

#[test]
fn the_primary_source_error_alone_cannot_decide_whether_any_reply_is_allowed() {
    use Command::*;
    for (ordinary, unconfirmed, reason) in [
        (BadFlag, BadFlagUnclosed, Reject::InvalidCell),
        (ReadFailed, CloseFailed, Reject::Failed),
    ] {
        let run = |command| execute(&mut Source::new(1).unwrap(), 1, 1, command);
        let (first, reported) = run(ordinary);
        let (second, suppressed) = run(unconfirmed);
        assert_eq!(first, Err(reason));
        assert_eq!(first, second);
        assert_eq!(Reply::from(first), Reply::Unavailable);
        assert_eq!(Reply::from(second), Reply::Unavailable);
        assert_eq!(reported.unwrap().bytes().len(), 22);
        assert!(suppressed.is_none());
    }
}
