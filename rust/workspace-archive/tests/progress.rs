use tianxuan_workspace_archive::progress::{
    Delivery, End, Event as E, Label, Point, Poll, Reaction as R, Step, Timeline, TraceError,
    INTERVAL_NS,
};

fn token(raw: &str) -> (E, i64, R) {
    let (action, response) = raw.split_once('!').unwrap_or((raw, ""));
    let reaction = match response {
        "" => R::Return,
        "x" => R::ThrowFailure,
        "k" => R::ThrowCancellation,
        "c" => R::RequestCancellation,
        _ => panic!("unknown reaction"),
    };
    let (op, time) = action.split_once('@').unwrap_or((action, "0"));
    let event = match op {
        "r" => E::PollRead,
        "e" => E::Eof,
        "o" => E::PollBeforeVisit,
        "n" => E::PollEntry,
        "p" => E::SkipPlaceholder,
        "d" => E::DirectoryDone,
        "f" => E::BeginFile,
        "v" => E::FileVerified,
        "z" => E::VisitEnded,
        "a" => E::PollAfterVisit,
        "x" => E::OperationFailed,
        "k" => E::OperationCancelled,
        "c" => E::RequestCancellation,
        _ => E::Chunk(op.strip_prefix('+').unwrap().parse().unwrap()),
    };
    (event, time.parse().unwrap(), reaction)
}

fn terminal(raw: &str) -> End {
    match raw {
        "passed" => End::PassedAfterVisitPoll,
        "cancel-input" => End::CancelledAt(Poll::InputRead),
        "cancel-visit" => End::CancelledAt(Poll::BeforeVisit),
        "cancel-entry" => End::CancelledAt(Poll::BeforeEntry),
        "cancel-member" => End::CancelledAt(Poll::MemberRead),
        "cancel-after" => End::CancelledAt(Poll::AfterVisit),
        "listener-cancel" => End::CallbackCancelled,
        "listener-fail" => End::CallbackFailed,
        "operation-cancel" => End::OperationCancelled,
        "operation-fail" => End::OperationFailed,
        _ => panic!("unknown end"),
    }
}

fn step(trace: &mut Timeline, raw: &str) -> Step {
    let (event, tick, effect) = token(raw);
    trace.apply(event, tick, effect).unwrap()
}

fn through(raw: &str) -> Timeline {
    let mut trace = Timeline::new(true);
    for event in raw.split(',').filter(|s| !s.is_empty()) {
        step(&mut trace, event);
    }
    trace
}

#[test]
fn pinned_kotlin_callback_traces_match_at_each_event() {
    let (mut rows, mut events, mut polls, mut clocks, mut calls, mut forced) = (0, 0, 0, 0, 0, 0);
    for line in include_str!("../evidence/progress.tsv").lines().skip(1) {
        let fields: Vec<_> = line.split('\t').collect();
        assert_eq!(fields.len(), 6);
        let enabled = fields[1] == "1";
        let mut trace = Timeline::new(enabled);
        let mut seen = vec![];
        let mut reads = 0;
        for (i, item) in fields[2].split(',').enumerate() {
            assert_eq!(trace.ended(), None, "{}", fields[0]);
            let result = step(&mut trace, item);
            events += 1;
            polls += usize::from(result.poll.is_some());
            assert_eq!(result.end, trace.ended());
            assert_eq!(result.report.is_some(), item.contains('@'));
            let Some(report) = result.report else {
                continue;
            };
            assert_eq!(report.delivery != Delivery::Disabled, enabled);
            if report.delivery != Delivery::Disabled {
                reads += 1;
            }
            let expected_point = match item.as_bytes()[0] {
                b'+' if report.entries == 0 => Point::InputBeforeWrite,
                b'+' => Point::MemberBeforeWrite,
                b'd' | b'v' => Point::EntryCompleted,
                b'z' => Point::ForcedFinal,
                _ => panic!("not a progress site"),
            };
            assert_eq!(report.point, expected_point);
            let Some(label) = report.callback_arguments() else {
                assert_ne!(report.delivery, Delivery::Called);
                continue;
            };
            assert_eq!(report.delivery, Delivery::Called);
            if report.point == Point::ForcedFinal {
                forced += 1;
            }
            let (entries, bytes) = match label {
                Label::Reading { compressed } => (0, compressed),
                Label::Processed { entries, extracted } => (entries, extracted),
            };
            seen.push(format!("{}:{entries}:{bytes}", i + 1));
        }
        rows += 1;
        clocks += reads;
        calls += seen.len();
        assert_eq!(reads, fields[3].parse::<usize>().unwrap());
        if seen.is_empty() {
            assert_eq!(fields[4], "-");
        } else {
            assert_eq!(seen.join(","), fields[4], "{}", fields[0]);
        }
        assert_eq!(trace.ended(), Some(terminal(fields[5])), "{}", fields[0]);
        assert_eq!(
            trace.apply(E::VisitEnded, 0, R::Return),
            Err(TraceError::AlreadyEnded)
        );
    }
    assert_eq!(
        (rows, events, polls, clocks, calls, forced),
        (136, 1630, 847, 462, 420, 79)
    );
}

#[test]
fn signed_jvm_clock_sentinel_and_inclusive_threshold_match_wide_integer_math() {
    assert_eq!(INTERVAL_NS, 80_000_000);
    let ticks = [
        i64::MIN,
        i64::MIN + 1,
        -80_000_000,
        -1,
        0,
        1,
        79_999_999,
        80_000_000,
        80_000_001,
        i64::MAX - 80_000_000,
        i64::MAX - 1,
        i64::MAX,
    ];
    for first in ticks {
        for next in ticks {
            let mut t = through("r");
            let call = t
                .apply(E::Chunk(1), first, R::Return)
                .unwrap()
                .report
                .unwrap();
            assert_eq!(call.delivery, Delivery::Called);
            for e in [E::PollRead, E::Eof, E::PollBeforeVisit, E::PollEntry] {
                t.apply(e, 0, R::Return).unwrap();
            }
            let diff = (i128::from(next) - i128::from(first)).rem_euclid(1i128 << 64);
            let should_call = first == 0 || (80_000_000..(1i128 << 63)).contains(&diff);
            let report = t
                .apply(E::DirectoryDone, next, R::Return)
                .unwrap()
                .report
                .unwrap();
            assert_eq!(report.delivery == Delivery::Called, should_call);
            let last = t
                .apply(E::VisitEnded, next, R::Return)
                .unwrap()
                .report
                .unwrap();
            assert_eq!(last.delivery, Delivery::Called);
            assert_eq!(
                last.callback_arguments(),
                Some(Label::Processed {
                    entries: 1,
                    extracted: 0
                })
            );
        }
    }
}

#[test]
fn one_clock_spans_phases_placeholders_files_and_forced_duplicates() {
    let mut t = through("r,+800@1,r,e,o,n,p,n,f,r");
    let read = step(&mut t, "+4@80000000!k").report.unwrap();
    assert_eq!(read.delivery, Delivery::Throttled);
    assert_eq!((read.entries, read.bytes), (2, 4));
    assert_eq!(t.ended(), None);
    assert_eq!(step(&mut t, "r").poll, Some(Poll::MemberRead));
    step(&mut t, "e");
    let verified = step(&mut t, "v@80000001").report.unwrap();
    let forced = step(&mut t, "z@80000001").report.unwrap();
    assert_eq!(
        verified.callback_arguments(),
        Some(Label::Processed {
            entries: 2,
            extracted: 4
        })
    );
    assert_eq!(verified.callback_arguments(), forced.callback_arguments());
    assert_eq!(forced.point, Point::ForcedFinal);
    // Force is not a success signal: a subsequent archive or wrapper check can fail.
    assert_eq!(step(&mut t, "x").end, Some(End::OperationFailed));
}

#[test]
fn requesting_cancellation_does_not_throw_at_an_unpolled_callback_or_during_a_read() {
    let mut t = through("r,c");
    let result = step(&mut t, "+8@1");
    assert_eq!(result.report.unwrap().delivery, Delivery::Called);
    assert_eq!(result.end, None);
    assert_eq!(
        step(&mut t, "r").end,
        Some(End::CancelledAt(Poll::InputRead))
    );
    let mut t = through("r,+5@1,r,e,o,n,d@80000001!c");
    assert_eq!(
        step(&mut t, "z@80000002").report.unwrap().delivery,
        Delivery::Called
    );
    assert_eq!(
        step(&mut t, "a").end,
        Some(End::CancelledAt(Poll::AfterVisit))
    );
    let mut t = through("r,+5@1,r,e,o,n,d@80000001!c");
    assert_eq!(step(&mut t, "z@80000002!x").end, Some(End::CallbackFailed));
    let t = through("r,+8@1!k");
    assert_eq!(t.ended(), Some(End::CallbackCancelled));
}

#[test]
fn progress_before_write_or_crc_is_neither_verified_nor_reissued_as_completion() {
    for suffix in ["x", "r,e,x", "r,e,k"] {
        let mut t = through("r,+3@1,r,e,o,n,f,r");
        let report = step(&mut t, "+1@80000001").report.unwrap();
        assert_eq!(report.point, Point::MemberBeforeWrite);
        assert_eq!(
            report.callback_arguments(),
            Some(Label::Processed {
                entries: 1,
                extracted: 1
            })
        );
        for e in suffix.split(',') {
            assert!(step(&mut t, e).report.is_none());
        }
        assert_eq!(
            t.ended(),
            Some(if suffix.ends_with('k') {
                End::OperationCancelled
            } else {
                End::OperationFailed
            })
        );
        assert_eq!(
            t.apply(E::VisitEnded, 0, R::Return),
            Err(TraceError::AlreadyEnded)
        );
    }
}

#[test]
fn malformed_event_order_cannot_invent_progress_or_force_an_unfinished_visit() {
    let cases = [
        ("", "r"),
        ("r", "+e"),
        ("r,+5@1,r,e", "o"),
        ("r,+5@1,r,e,o", "n"),
        ("r,+5@1,r,e,o,n", "pdf"),
        ("r,+5@1,r,e,o,n,d@2", "nz"),
        ("r,+5@1,r,e,o,n,f", "r"),
        ("r,+5@1,r,e,o,n,f,r", "+e"),
        ("r,+5@1,r,e,o,n,f,r,e", "v"),
        ("r,+5@1,r,e,o,n,d@2,z@3", "a"),
    ];
    for (prefix, allowed) in cases {
        for symbol in "r+eonpdfvzacxk".chars() {
            let mut t = through(prefix);
            let (event, _, _) = token(&if symbol == '+' {
                "+1".into()
            } else {
                symbol.to_string()
            });
            let actual = t.apply(event, 5, R::Return);
            if allowed.contains(symbol) || "cxk".contains(symbol) {
                assert!(actual.is_ok(), "{prefix} {symbol}");
            } else {
                assert_eq!(actual, Err(TraceError::OutOfOrder), "{prefix} {symbol}");
                assert_eq!(t.ended(), None);
            }
        }
    }
}

#[test]
fn only_accepted_positive_count_events_are_representable() {
    let mut t = through("r");
    for n in [0, u32::MAX] {
        assert_eq!(
            t.apply(E::Chunk(n), 1, R::Return),
            Err(TraceError::CountOutOfRange)
        );
    }
    assert_eq!(step(&mut t, "+5@1").report.unwrap().bytes, 5);
    let mut empty = through("r,e,o");
    assert_eq!(
        empty.apply(E::PollEntry, 0, R::Return),
        Err(TraceError::CountOutOfRange)
    );
    let mut t = through("r,+1@1,r,e,o");
    for _ in 0..100_000 {
        t.apply(E::PollEntry, 0, R::Return).unwrap();
        t.apply(E::SkipPlaceholder, 0, R::Return).unwrap();
    }
    assert_eq!(
        t.apply(E::PollEntry, 0, R::Return),
        Err(TraceError::CountOutOfRange)
    );
    let report = step(&mut t, "z@2").report.unwrap();
    assert_eq!(
        report.callback_arguments(),
        Some(Label::Processed {
            entries: 100_000,
            extracted: 0
        })
    );
    assert_eq!(step(&mut t, "x").end, Some(End::OperationFailed));
}

#[test]
fn signed_long_progress_survives_both_four_gib_boundaries_without_payloads() {
    use tianxuan_workspace_archive::entries::{
        MAX_COMPRESSED_BYTES, MAX_ENTRY_BYTES, MAX_TOTAL_BYTES,
    };
    const BLOCK: u32 = 8192;
    let chunks = |timeline: &mut Timeline, count: u64| {
        assert_eq!(count % u64::from(BLOCK), 0);
        let mut last = None;
        for _ in 0..count / u64::from(BLOCK) {
            timeline.apply(E::PollRead, 0, R::Return).unwrap();
            // A synthetic zero tick keeps the Kotlin sentinel active.
            last = timeline
                .apply(E::Chunk(BLOCK), 0, R::Return)
                .unwrap()
                .report;
        }
        last.unwrap()
    };
    let mut t = Timeline::new(true);
    assert_eq!(
        chunks(&mut t, MAX_COMPRESSED_BYTES).callback_arguments(),
        Some(Label::Reading {
            compressed: 4_563_402_752
        })
    );
    step(&mut t, "r");
    assert_eq!(
        t.apply(E::Chunk(1), 0, R::Return),
        Err(TraceError::CountOutOfRange)
    );
    // Rejecting a malformed test event does not consume its pending read.
    step(&mut t, "e");
    step(&mut t, "o");
    for i in 1..=4 {
        step(&mut t, "n");
        step(&mut t, "f");
        let last = chunks(&mut t, MAX_ENTRY_BYTES);
        assert_eq!(
            last.callback_arguments(),
            Some(Label::Processed {
                entries: i,
                extracted: u64::from(i) * MAX_ENTRY_BYTES,
            })
        );
        step(&mut t, "r");
        assert_eq!(
            t.apply(E::Chunk(1), 0, R::Return),
            Err(TraceError::CountOutOfRange)
        );
        step(&mut t, "e");
        step(&mut t, "v@0");
    }
    step(&mut t, "n");
    step(&mut t, "f");
    step(&mut t, "r");
    assert_eq!(
        t.apply(E::Chunk(1), 0, R::Return),
        Err(TraceError::CountOutOfRange)
    );
    step(&mut t, "e");
    step(&mut t, "v@0");
    let final_call = step(&mut t, "z@1").report.unwrap();
    assert_eq!(
        final_call.callback_arguments(),
        Some(Label::Processed {
            entries: 5,
            extracted: MAX_TOTAL_BYTES
        })
    );
    assert_eq!(final_call.bytes, 4_294_967_296);
}
