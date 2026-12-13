use tianxuan_runtime_core::preview_report::{
    Capability::{self, *},
    Check::{self, *},
    Observation, ReadEvent, Rejection, Report, Retired, Route, Source, WriteEvent,
};

const ORDINARY: Route = Route::ConfirmedOrdinaryApplication;
const OPEN: ReadEvent = ReadEvent::FixtureDocumentOpened;
const COMMIT: WriteEvent = WriteEvent::UserEditCommitted;
const NO_READ: ReadEvent = ReadEvent::Unobserved;
const NO_WRITE: WriteEvent = WriteEvent::Unobserved;
const NEVER_CHECKED: [Capability; 5] = [Root, Shizuku, Chroot, Proot, Pty];

fn snapshot(source: &mut Source, now: u64) -> &Report {
    source.current(now).unwrap().unwrap()
}

fn assert_checks(report: &Report, read: Check, write: Check) {
    assert_eq!(report.check(ProjectRead), read);
    assert_eq!(report.check(ProjectWrite), write);
    for capability in NEVER_CHECKED {
        assert_eq!(report.check(capability), NotChecked);
    }
}

fn sample(source: &mut Source, now: u64, until: u64) -> Observation {
    source.begin(now, until).unwrap().observed(OPEN, COMMIT)
}

fn ready() -> Source {
    let mut source = Source::default();
    let observation = sample(&mut source, 10, 20);
    source.publish(observation, ORDINARY, 11).unwrap();
    source
}

#[test]
fn cold_start_pending_and_unconfirmed_have_no_panel_snapshot() {
    let mut source = Source::default();
    assert_eq!(source.current(0), Ok(None));
    let observation = sample(&mut source, 0, 10);
    assert_eq!(source.current(1), Ok(None));
    assert_eq!(
        source.publish(observation, Route::Unconfirmed, 2),
        Err(Rejection::UnconfirmedRoute)
    );
    assert_eq!(source.current(2), Ok(None));
}

#[test]
fn fifty_route_open_and_commit_combinations_are_independent() {
    let mut count = 0;
    for route in [Route::Unconfirmed, ORDINARY] {
        for read in [
            NO_READ,
            ReadEvent::DirectoryListed,
            ReadEvent::CachedBuffer,
            ReadEvent::OpenNotEstablished,
            OPEN,
        ] {
            for write in [
                NO_WRITE,
                WriteEvent::FixtureSeeded,
                WriteEvent::UnchangedBuffer,
                WriteEvent::CommitNotEstablished,
                COMMIT,
            ] {
                let mut source = Source::default();
                let observation = source.begin(0, 2).unwrap().observed(read, write);
                let result = source.publish(observation, route, 1);
                if route == Route::Unconfirmed {
                    assert_eq!(result, Err(Rejection::UnconfirmedRoute));
                    assert_eq!(source.current(1), Ok(None));
                } else {
                    result.unwrap();
                    assert_checks(
                        snapshot(&mut source, 1),
                        if read == OPEN { Passed } else { NotChecked },
                        if write == COMMIT { Passed } else { NotChecked },
                    );
                }
                count += 1;
            }
        }
    }
    assert_eq!(count, 50);
}

#[test]
fn only_four_display_shapes_match_the_independent_ui8_fixture() {
    let mut actual = String::new();
    for (read, write) in [
        (NO_READ, NO_WRITE),
        (OPEN, NO_WRITE),
        (NO_READ, COMMIT),
        (OPEN, COMMIT),
    ] {
        let mut source = Source::default();
        let observation = source.begin(1, 100).unwrap().observed(read, write);
        source.publish(observation, ORDINARY, 2).unwrap();
        actual.push_str(&snapshot(&mut source, 2).ui8_json());
        actual.push('\n');
    }
    assert_eq!(actual, include_str!("fixtures/preview-ordinary-ui8.ndjson"));
}

#[test]
fn old_checks_never_leak_into_a_new_round_or_an_unconfirmed_route() {
    let mut source = ready();
    assert_checks(snapshot(&mut source, 11), Passed, Passed);
    let round = source.begin(12, 30).unwrap();
    assert_eq!(source.current(12), Ok(None));
    source
        .publish(round.observed(NO_READ, COMMIT), ORDINARY, 13)
        .unwrap();
    assert_checks(snapshot(&mut source, 13), NotChecked, Passed);
    let next = source.begin(14, 30).unwrap();
    source
        .publish(next.observed(OPEN, NO_WRITE), ORDINARY, 14)
        .unwrap();
    assert_checks(snapshot(&mut source, 14), Passed, NotChecked);
    let unknown = sample(&mut source, 15, 30);
    assert_eq!(
        source.publish(unknown, Route::Unconfirmed, 16),
        Err(Rejection::UnconfirmedRoute)
    );
    assert_eq!(source.current(16), Ok(None));
}

#[test]
fn same_name_same_ticks_and_same_facts_do_not_join_two_fixture_instances() {
    let mut a = Source::default();
    let mut b = Source::default();
    let a_observation = sample(&mut a, 0, 10);
    let b_observation = sample(&mut b, 0, 10);
    assert_eq!(
        a.publish(b_observation, ORDINARY, 1),
        Err(Rejection::StaleRound)
    );
    assert_eq!(
        b.publish(a_observation, ORDINARY, 1),
        Err(Rejection::StaleRound)
    );
    assert_eq!(a.current(1), Ok(None));
    assert_eq!(b.current(1), Ok(None));
    let a_fresh = sample(&mut a, 2, 10);
    a.publish(a_fresh, ORDINARY, 3).unwrap();
    assert_checks(snapshot(&mut a, 3), Passed, Passed);
    assert_eq!(b.current(3), Ok(None));
}

#[test]
fn stale_timestamps_neither_rewind_nor_expire_the_current_scope() {
    for now in [0, u64::MAX] {
        let mut source = Source::default();
        let stale = sample(&mut source, 10, 12);
        let live = source.begin(11, 20).unwrap().observed(NO_READ, COMMIT);
        assert_eq!(
            source.publish(stale, ORDINARY, now),
            Err(Rejection::StaleRound)
        );
        source.publish(live, ORDINARY, 11).unwrap();
        assert_checks(snapshot(&mut source, 19), NotChecked, Passed);
    }
}

#[test]
fn all_720_arrival_orders_of_six_callbacks_publish_only_the_last_round() {
    fn visit(order: &mut [usize], index: usize, count: &mut usize) {
        if index < order.len() {
            for i in index..order.len() {
                order.swap(index, i);
                visit(order, index + 1, count);
                order.swap(index, i);
            }
            return;
        }
        let mut source = Source::default();
        let mut observations: Vec<_> = (0..order.len())
            .map(|i| {
                let read = if i == order.len() - 1 { OPEN } else { NO_READ };
                let write = if i == order.len() - 1 {
                    NO_WRITE
                } else {
                    COMMIT
                };
                Some(source.begin(1, 10).unwrap().observed(read, write))
            })
            .collect();
        let mut accepted = false;
        for &i in order.iter() {
            let result = source.publish(observations[i].take().unwrap(), ORDINARY, 2);
            if i == order.len() - 1 {
                assert!(!accepted);
                accepted = true;
                result.unwrap();
            } else {
                assert_eq!(result, Err(Rejection::StaleRound));
            }
            if accepted {
                assert_checks(snapshot(&mut source, 2), Passed, NotChecked);
            } else {
                assert_eq!(source.current(2), Ok(None));
            }
        }
        assert!(accepted);
        *count += 1;
    }
    let mut count = 0;
    visit(&mut [0, 1, 2, 3, 4, 5], 0, &mut count);
    assert_eq!(count, 720);
}

#[test]
fn every_retirement_reason_clears_live_results_and_blocks_pending_callbacks() {
    for reason in [
        Retired::Restarted,
        Retired::ProjectChanged,
        Retired::AuthorityChanged,
        Retired::Revoked,
        Retired::Disposed,
        Retired::ClockRegressed,
    ] {
        let mut active = ready();
        let mut pending = Source::default();
        let stale = sample(&mut pending, 10, 20);
        for source in [&mut active, &mut pending] {
            source.retire(reason);
            source.retire(Retired::Disposed);
            assert_eq!(source.current(12), Err(Rejection::Retired(reason)));
            assert_eq!(
                source.begin(12, 20).unwrap_err(),
                Rejection::Retired(reason)
            );
        }
        assert_eq!(
            pending.publish(stale, ORDINARY, 13),
            Err(Rejection::Retired(reason))
        );
    }
}

#[test]
fn a_fresh_application_run_cannot_replay_an_old_result_after_the_old_source_was_dropped() {
    let old = {
        let mut source = Source::default();
        sample(&mut source, 1, 100)
    };
    let mut restarted = Source::default();
    let fresh = restarted.begin(1, 100).unwrap().observed(NO_READ, NO_WRITE);
    assert_eq!(
        restarted.publish(old, ORDINARY, 2),
        Err(Rejection::StaleRound)
    );
    restarted.publish(fresh, ORDINARY, 3).unwrap();
    assert_checks(snapshot(&mut restarted, 3), NotChecked, NotChecked);
}

#[test]
fn exclusive_cutoff_applies_before_publish_and_on_every_view() {
    for now in [20, 21, u64::MAX] {
        let mut source = Source::default();
        let late = sample(&mut source, 10, 20);
        assert_eq!(source.publish(late, ORDINARY, now), Err(Rejection::Expired));
        assert_eq!(source.current(now), Ok(None));
        let mut source = ready();
        assert_checks(snapshot(&mut source, 19), Passed, Passed);
        assert_eq!(source.current(now), Ok(None));
    }
    let mut source = Source::default();
    let pending = sample(&mut source, 10, 20);
    assert_eq!(source.current(20), Ok(None));
    assert_eq!(
        source.publish(pending, ORDINARY, 20),
        Err(Rejection::StaleRound)
    );
    let next = source.begin(20, 21).unwrap().observed(NO_READ, NO_WRITE);
    source.publish(next, ORDINARY, 20).unwrap();
    assert_checks(snapshot(&mut source, 20), NotChecked, NotChecked);
}

#[test]
fn invalid_windows_never_preserve_evidence_or_wrap_timestamps() {
    for (now, until) in [(12, 12), (12, 11), (u64::MAX, 0), (u64::MAX, u64::MAX)] {
        let mut source = ready();
        assert_eq!(
            source.begin(now, until).unwrap_err(),
            Rejection::InvalidWindow
        );
        assert_eq!(source.current(now), Ok(None));
    }
    let mut source = Source::default();
    let last = sample(&mut source, u64::MAX - 1, u64::MAX);
    source.publish(last, ORDINARY, u64::MAX - 1).unwrap();
    assert_eq!(source.current(u64::MAX), Ok(None));
}

#[test]
fn monotonic_clock_regression_is_terminal_at_begin_publish_and_display() {
    let regressed = Rejection::Retired(Retired::ClockRegressed);
    let mut a = ready();
    assert_eq!(a.begin(10, 99).unwrap_err(), regressed);
    let mut b = Source::default();
    let pending = sample(&mut b, 10, 20);
    assert_eq!(b.publish(pending, ORDINARY, 9), Err(regressed));
    let mut c = ready();
    assert_eq!(c.current(10), Err(regressed));
    let mut d = ready();
    assert_eq!(d.current(20), Ok(None));
    assert_eq!(d.current(19), Err(regressed));
    for source in [&mut a, &mut b, &mut c, &mut d] {
        assert_eq!(source.current(20), Err(regressed));
        assert_eq!(source.begin(21, 22).unwrap_err(), regressed);
    }
}
