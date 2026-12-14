use std::collections::HashSet;
use std::sync::{Arc, Barrier, Mutex};
use tianxuan_agent_core::{
    provider_http::{Api, Classification, ErrorResponse, Kind},
    provider_pool::{Next, PoolError, Rotation, Scheduler, Slot},
};

const POOL: [&str; 2] = ["fixture-A", "fixture-B"];
fn limit(after: Option<&str>) -> Classification {
    ErrorResponse {
        api: Api::Chat,
        streaming: true,
        status: 429,
        body: "{}",
        retry_after: after,
        now_epoch_seconds: 0,
    }
    .classify_v0460(|_| None)
    .unwrap()
}
fn select(index: usize) -> Next {
    Next::Selected(Slot::Configured(index))
}
fn single(s: &mut Scheduler, keys: &[&str], rpm: i32, at: i64) -> Next {
    let mut r = Rotation::new(keys, None, rpm);
    let action = r.poll(s, at, true).unwrap();
    if matches!(action, Next::Selected(_)) {
        r.finish().unwrap();
    }
    action
}

#[test]
fn independently_generated_selections_and_shortest_waits_across_overlapping_pools() {
    let mut scheduler = Scheduler::default();
    let mut rows = 0;
    let mut waits = 0;
    for line in include_str!("fixtures/pool.tsv").lines().skip(1) {
        let p: Vec<_> = line.split('\t').collect();
        let keys: Vec<_> = p[1]
            .chars()
            .map(|c| match c {
                'A' => "fixture-A",
                'B' => "fixture-B",
                'C' => "fixture-C",
                _ => unreachable!(),
            })
            .collect();
        let action = single(
            &mut scheduler,
            &keys,
            p[2].parse().unwrap(),
            p[0].parse().unwrap(),
        );
        if p[3] == "-" {
            waits += 1;
            assert_eq!(action, Next::WaitMs(p[4].parse().unwrap()), "{line}");
        } else {
            assert_eq!(p[4], "0");
            assert_eq!(action, select(p[3].parse().unwrap()), "{line}");
        }
        rows += 1;
    }
    assert_eq!(rows, 135);
    assert!(waits > 0);
}

#[test]
fn trim_filter_distinct_preserves_first_slot_and_separate_ordered_cursors() {
    let mut s = Scheduler::default();
    let input = [
        " \u{001c} ",
        "  fixture-A\u{00a0}",
        "fixture-A",
        "fixture-B",
    ];
    assert_eq!(single(&mut s, &input, 0, 1000), select(1));
    assert_eq!(single(&mut s, &POOL, 0, 1000), select(1));
    assert_eq!(single(&mut s, &input, 0, 1000), select(1));
    assert_eq!(single(&mut s, &[POOL[1], POOL[0]], 0, 1000), select(0));
    assert_eq!(single(&mut s, &input, 0, 1000), select(3));
    let mut different = Scheduler::default();
    assert_eq!(single(&mut different, &POOL, 0, 1000), select(0));
}

#[test]
fn legacy_fallback_only_applies_before_list_normalization_anonymous_never_rotates() {
    let mut s = Scheduler::default();
    let mut legacy = Rotation::new(&[], Some(" fixture-A "), 1);
    assert_eq!(
        legacy.poll(&mut s, 1000, true),
        Ok(Next::Selected(Slot::Legacy))
    );
    legacy.finish().unwrap();
    assert_eq!(
        single(&mut s, &["fixture-A"], 1, 1001),
        Next::WaitMs(59_999)
    );
    for (list, fallback) in [
        (&[][..], None),
        (&[][..], Some("  ")),
        (&[" "][..], Some("fixture-B")),
    ] {
        let mut r = Rotation::new(list, fallback, 1);
        assert_eq!(
            r.poll(&mut s, 1000, true),
            Ok(Next::Selected(Slot::Anonymous))
        );
        assert_eq!(
            r.rate_limited(&mut s, 1000, limit(None)),
            Ok(Some(limit(None)))
        );
        assert_eq!(r.poll(&mut s, 1001, true), Err(PoolError::Closed));
    }
    assert_eq!(single(&mut s, &["fixture-B"], 1, 1001), select(0));
}

#[test]
fn rolling_window_prunes_at_exact_deadline_and_unlimited_requests_still_count() {
    let mut s = Scheduler::default();
    for index in [0, 1] {
        assert_eq!(single(&mut s, &POOL, 1, 1000), select(index));
    }
    assert_eq!(single(&mut s, &POOL, 1, 1000), Next::WaitMs(60_000));
    assert_eq!(single(&mut s, &POOL, 1, 60_999), Next::WaitMs(1));
    assert_eq!(single(&mut s, &POOL, 1, 61_000), select(0));
    assert_eq!(single(&mut s, &POOL, -1, 61_000), select(1));
    assert_eq!(single(&mut s, &POOL, 0, 61_001), select(0));
    assert_eq!(single(&mut s, &[POOL[0]], 2, 61_002), Next::WaitMs(59_998));
    assert_eq!(single(&mut s, &[POOL[0]], 2, 121_000), select(0));
}

#[test]
fn a_429_excludes_current_slot_until_this_request_finishes_even_after_cooldown() {
    let mut s = Scheduler::default();
    let mut r = Rotation::new(&POOL, None, 0);
    assert_eq!(r.poll(&mut s, 1000, true), Ok(select(0)));
    let first = limit(Some("2"));
    assert_eq!(
        first.kind,
        Kind::RateLimit {
            quota_exhausted: true
        }
    );
    assert_eq!(r.rate_limited(&mut s, 1000, first), Ok(None));
    assert_eq!(single(&mut s, &[POOL[0]], 0, 2999), Next::WaitMs(1));
    assert_eq!(single(&mut s, &[POOL[0]], 0, 3000), select(0));
    assert_eq!(r.poll(&mut s, 4000, true), Ok(select(1)));
    let last = limit(Some("10"));
    assert_eq!(r.rate_limited(&mut s, 4000, last), Ok(None));
    assert_eq!(
        r.poll(&mut s, 20_000, true),
        Ok(Next::ReturnLastLimit(last))
    );
    assert_eq!(r.poll(&mut s, 20_001, true), Err(PoolError::Closed));
}

#[test]
fn cooldown_clamps_defaults_and_cannot_be_shortened_by_a_late_result() {
    for (seconds, expected) in [
        (None, 60_000),
        (Some(0), 1_000),
        (Some(-1), 1_000),
        (Some(1), 1_000),
        (Some(300), 300_000),
        (Some(i64::MAX), 300_000),
    ] {
        let mut s = Scheduler::default();
        let mut r = Rotation::new(&[POOL[0]], None, 0);
        assert_eq!(r.poll(&mut s, 1000, true), Ok(select(0)));
        let mut error = limit(None);
        error.retry_after_seconds = seconds;
        assert_eq!(r.rate_limited(&mut s, 1000, error), Ok(None));
        assert_eq!(single(&mut s, &[POOL[0]], 0, 1000), Next::WaitMs(expected));
        assert_eq!(single(&mut s, &[POOL[0]], 0, 1000 + expected), select(0));
    }
    let mut s = Scheduler::default();
    let mut a = Rotation::new(&[POOL[0]], None, 0);
    let mut b = Rotation::new(&[POOL[0]], None, 0);
    assert_eq!(a.poll(&mut s, 1000, true), Ok(select(0)));
    assert_eq!(b.poll(&mut s, 1000, true), Ok(select(0)));
    assert_eq!(a.rate_limited(&mut s, 1010, limit(Some("50"))), Ok(None));
    assert_eq!(b.rate_limited(&mut s, 1020, limit(Some("1"))), Ok(None));
    assert_eq!(single(&mut s, &[POOL[0]], 0, 1030), Next::WaitMs(49_980));
}

#[test]
fn cooldown_is_checked_before_rpm_and_the_next_poll_rechecks_window() {
    let mut s = Scheduler::default();
    let mut original = Rotation::new(&[POOL[0]], None, 1);
    assert_eq!(original.poll(&mut s, 1000, true), Ok(select(0)));
    assert_eq!(
        original.rate_limited(&mut s, 1000, limit(Some("2"))),
        Ok(None)
    );
    let mut r = Rotation::new(&[POOL[0]], None, 1);
    assert_eq!(r.poll(&mut s, 1001, true), Ok(Next::WaitMs(1_999)));
    assert_eq!(r.poll(&mut s, 3000, true), Ok(Next::WaitMs(58_000)));
    assert_eq!(r.poll(&mut s, 61_000, true), Ok(select(0)));
}

#[test]
fn stopped_before_attempt_after_429_or_during_wait_never_reserves_a_fresh_slot() {
    let mut s = Scheduler::default();
    for list in [&POOL[..], &[][..]] {
        let mut r = Rotation::new(list, None, 1);
        assert_eq!(r.poll(&mut s, 1, false), Ok(Next::Cancelled));
        assert_eq!(r.poll(&mut s, 1, true), Err(PoolError::Closed));
    }
    let mut r = Rotation::new(&POOL, None, 1);
    assert_eq!(r.poll(&mut s, 1, true), Ok(select(0)));
    assert_eq!(r.rate_limited(&mut s, 1, limit(None)), Ok(None));
    assert_eq!(r.poll(&mut s, 2, false), Ok(Next::Cancelled));
    assert_eq!(single(&mut s, &POOL, 1, 3), select(1));
    let mut waiting = Rotation::new(&POOL, None, 1);
    assert_eq!(waiting.poll(&mut s, 4, true), Ok(Next::WaitMs(59_997)));
    assert_eq!(waiting.poll(&mut s, 60_001, false), Ok(Next::Cancelled));
    assert_eq!(single(&mut s, &POOL, 1, 60_001), select(0));
}

#[test]
fn duplicate_selection_wrong_status_and_late_429_do_not_create_extra_attempts() {
    let mut s = Scheduler::default();
    let mut r = Rotation::new(&POOL, None, 1);
    assert_eq!(r.finish(), Err(PoolError::NotSelected));
    assert_eq!(
        r.rate_limited(&mut s, 1, limit(None)),
        Err(PoolError::NotSelected)
    );
    assert_eq!(r.poll(&mut s, 1, true), Ok(select(0)));
    assert_eq!(r.poll(&mut s, 1, true), Err(PoolError::InFlight));
    let mut wrong = limit(None);
    wrong.status = 503;
    assert_eq!(
        r.rate_limited(&mut s, 2, wrong),
        Err(PoolError::NotRateLimit)
    );
    r.cancel();
    assert_eq!(
        r.rate_limited(&mut s, 2, limit(None)),
        Err(PoolError::NotSelected)
    );
    assert_eq!(r.poll(&mut s, 3, true), Err(PoolError::Closed));
    assert_eq!(single(&mut s, &POOL, 1, 4), select(1));
}

#[test]
fn synchronized_first_use_reserves_each_slot_at_most_once() {
    let shared = Arc::new(Mutex::new(Scheduler::default()));
    let barrier = Arc::new(Barrier::new(16));
    let jobs: Vec<_> = (0..16)
        .map(|_| {
            let scheduler = shared.clone();
            let gate = barrier.clone();
            std::thread::spawn(move || {
                gate.wait();
                single(&mut scheduler.lock().unwrap(), &POOL, 1, 4000)
            })
        })
        .collect();
    let mut used = HashSet::new();
    let mut blocked = 0;
    for job in jobs {
        match job.join().unwrap() {
            Next::Selected(slot) => assert!(used.insert(slot)),
            Next::WaitMs(60_000) => blocked += 1,
            other => panic!("unexpected selection {other:?}"),
        }
    }
    assert_eq!(used.len(), 2);
    assert_eq!(blocked, 14);
}
