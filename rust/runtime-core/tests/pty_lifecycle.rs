use std::num::NonZeroU64;
use tianxuan_runtime_core::pty::lifecycle::{
    Action, Binding, Child, Error, Io, IoResult, Launch, Lifecycle, Next, Opened, Ticket,
    Transport, Window, GRACE_MS, HOST_ACK_MS, INTERRUPT_BYTE, READER_JOIN_MS,
};

const ID: NonZeroU64 = NonZeroU64::MIN;
const OLD: NonZeroU64 = NonZeroU64::MAX;

fn native(id: NonZeroU64) -> Lifecycle {
    Launch::plan(id, Binding::Verified)
        .unwrap()
        .opened(Opened::Native(&[4, 123]))
        .unwrap()
}

fn script() -> Lifecycle {
    let launch = Launch::plan(ID, Binding::AbsentWithScriptFallback).unwrap();
    assert_eq!(launch.transport(), Transport::Script);
    launch.opened(Opened::Script).unwrap()
}

fn claim(s: &mut Lifecycle, now: u64, child: Child, expected: Action) -> Ticket {
    let Next::Claim { action, ticket } = s.advance(ID, now, child).unwrap() else {
        panic!("expected one claim for {expected:?}")
    };
    assert_eq!(action, expected);
    assert_eq!(
        s.advance(ID, now, child),
        Ok(Next::AwaitAcknowledgement(expected))
    );
    ticket
}

fn ack(s: &mut Lifecycle, now: u64, child: Child, expected: Action) {
    let token = claim(s, now, child, expected);
    s.confirm(token, now).unwrap();
    assert_eq!(s.confirm(token, now), Err(Error::StaleTicket));
}

fn close_quiescent(s: &mut Lifecycle, now: u64) {
    // A reused numeric PID reported as live cannot trigger a new stop after reaping.
    for action in [
        Action::ReleaseTransport,
        Action::FinishOutputAndScope,
        Action::CleanupMarker,
    ] {
        ack(s, now, Child::OwnedLive, action);
    }
    assert_eq!(s.advance(ID, now, Child::OwnedLive), Ok(Next::Closed));
    assert_eq!(s.request_close(ID), Ok(false));
    assert_eq!(s.begin_io(ID, Io::Read), Err(Error::Stopping));
}

#[test]
fn launch_is_preflight_only_and_native_pair_is_exact() {
    assert!(matches!(
        Launch::plan(ID, Binding::Unverified),
        Err(Error::UnverifiedBinding)
    ));
    for pair in [
        &[][..],
        &[4],
        &[4, 123, 2],
        &[-1, 123],
        &[4, -1],
        &[4, 0],
        &[4, 1],
    ] {
        let launch = Launch::plan(ID, Binding::Verified).unwrap();
        assert_eq!(launch.transport(), Transport::Native);
        assert!(matches!(
            launch.opened(Opened::Native(pair)),
            Err(Error::BadLaunchReply)
        ));
    }
    assert!(Launch::plan(ID, Binding::Verified)
        .unwrap()
        .opened(Opened::Native(&[0, 2]))
        .is_ok());
    assert!(matches!(
        Launch::plan(ID, Binding::Verified)
            .unwrap()
            .opened(Opened::Script),
        Err(Error::BadLaunchReply)
    ));
    assert!(matches!(
        Launch::plan(ID, Binding::AbsentWithScriptFallback)
            .unwrap()
            .opened(Opened::Native(&[4, 123])),
        Err(Error::BadLaunchReply)
    ));
}

#[test]
fn startup_defaults_are_distinct_from_later_resize_clamps() {
    assert_eq!(Window::initial(0, -1).unwrap().dimensions(), (80, 24));
    assert_eq!(Window::initial(1, 65535).unwrap().dimensions(), (1, 65535));
    assert_eq!(Window::initial(65536, 50), Err(Error::InvalidSize));
    assert_eq!(Window::initial(100, i32::MAX), Err(Error::InvalidSize));
    assert_eq!(Window::resized(i32::MIN, i32::MAX).dimensions(), (20, 200));
    let mut s = native(ID);
    let (token, normalized) = s
        .begin_io(
            ID,
            Io::Resize {
                columns: 1000,
                rows: 0,
            },
        )
        .unwrap();
    assert_eq!(
        normalized,
        Io::Resize {
            columns: 400,
            rows: 5
        }
    );
    assert_eq!(s.finish_io(token, 1), Err(Error::InvalidResult));
    assert_eq!(s.finish_io(token, -1), Ok(IoResult::Resized(false)));
    let (token, _) = s.begin_io(ID, normalized).unwrap();
    assert_eq!(s.finish_io(token, 0), Ok(IoResult::Resized(true)));
}

#[test]
fn native_and_script_reads_have_different_units_and_limits() {
    for (mut s, max) in [(native(ID), 8192), (script(), 4096)] {
        let (read, _) = s.begin_io(ID, Io::Read).unwrap();
        assert_eq!(s.begin_io(ID, Io::Read), Err(Error::Busy));
        assert_eq!(s.finish_io(read, max + 1), Err(Error::InvalidResult));
        assert_eq!(s.reader_stopped(ID), Err(Error::Busy));
        assert_eq!(s.finish_io(read, max), Ok(IoResult::Read(max as u32)));
        let (next, _) = s.begin_io(ID, Io::Read).unwrap();
        assert_eq!(s.finish_io(read, 0), Err(Error::StaleTicket));
        assert_eq!(s.finish_io(next, 0), Ok(IoResult::NoProgress));
    }
}

#[test]
fn no_fixed_8k_write_limit_or_silent_overcount() {
    let mut s = native(ID);
    for bytes in [0, 1u32 << 31, u32::MAX] {
        assert_eq!(s.begin_io(ID, Io::Write { bytes }), Err(Error::InvalidSize));
    }
    let (write, _) = s
        .begin_io(
            ID,
            Io::Write {
                bytes: i32::MAX as u32,
            },
        )
        .unwrap();
    assert_eq!(s.begin_io(ID, Io::Interrupt), Err(Error::Busy));
    assert_eq!(
        s.finish_io(write, i32::MAX - 10),
        Ok(IoResult::Written {
            accepted: (i32::MAX - 10) as u32,
            remaining: 10,
            may_continue: true
        })
    );
    let (next, _) = s.begin_io(ID, Io::Write { bytes: 10 }).unwrap();
    assert_eq!(s.finish_io(next, 11), Err(Error::InvalidResult));
    assert_eq!(
        s.finish_io(next, 10),
        Ok(IoResult::Written {
            accepted: 10,
            remaining: 0,
            may_continue: false
        })
    );
    for count in [0, -1] {
        let (write, _) = s.begin_io(ID, Io::Write { bytes: 1 }).unwrap();
        assert_eq!(s.finish_io(write, count), Ok(IoResult::WriteStopped));
    }
}

#[test]
fn interrupt_is_one_control_byte_not_a_process_signal() {
    assert_eq!(INTERRUPT_BYTE, 3);
    let mut s = script();
    let (t, _) = s.begin_io(ID, Io::Interrupt).unwrap();
    assert_eq!(s.finish_io(t, 2), Err(Error::InvalidResult));
    assert_eq!(
        s.finish_io(t, 1),
        Ok(IoResult::Written {
            accepted: 1,
            remaining: 0,
            may_continue: false
        })
    );
    assert_eq!(s.advance(ID, 0, Child::OwnedLive), Ok(Next::Idle));
}

#[test]
fn stale_completion_cannot_release_a_reused_descriptor_or_session() {
    let mut a = native(OLD);
    let mut b = native(ID);
    let (stale, _) = a.begin_io(OLD, Io::Read).unwrap();
    let (active, _) = b.begin_io(ID, Io::Read).unwrap();
    assert_eq!(b.finish_io(stale, -1), Err(Error::WrongGeneration));
    assert_eq!(b.request_close(OLD), Err(Error::WrongGeneration));
    assert_eq!(b.begin_io(OLD, Io::Read), Err(Error::WrongGeneration));
    assert_eq!(b.reader_stopped(OLD), Err(Error::WrongGeneration));
    assert_eq!(
        b.advance(OLD, u64::MAX, Child::OwnedExited),
        Err(Error::WrongGeneration)
    );
    assert_eq!(b.confirm(stale, u64::MAX), Err(Error::WrongGeneration));
    assert_eq!(b.finish_io(active, 5), Ok(IoResult::Read(5)));
    assert_eq!(b.advance(ID, 1, Child::OwnedLive), Ok(Next::Idle));
}

#[test]
fn natural_eof_is_not_child_exit_or_reader_join() {
    let mut s = native(ID);
    let (r, _) = s.begin_io(ID, Io::Read).unwrap();
    assert_eq!(s.finish_io(r, -1), Ok(IoResult::End));
    assert_eq!(s.advance(ID, 0, Child::OwnedLive), Ok(Next::Idle));
    assert_eq!(s.begin_io(ID, Io::Read), Err(Error::Stopping));
    assert_eq!(s.begin_io(ID, Io::Interrupt), Err(Error::Stopping));
    ack(&mut s, 1, Child::OwnedExited, Action::ConfirmReap);
    assert_eq!(
        s.advance(ID, 1, Child::OwnedExited),
        Ok(Next::DrainReaderAndControls {
            remaining_ms: READER_JOIN_MS
        })
    );
    s.reader_stopped(ID).unwrap();
    close_quiescent(&mut s, 1);
}

#[test]
fn natural_exit_can_drain_but_does_not_allow_new_input() {
    let mut s = native(ID);
    let reap = claim(&mut s, 100, Child::OwnedExited, Action::ConfirmReap);
    assert_eq!(s.begin_io(ID, Io::Write { bytes: 1 }), Err(Error::Stopping));
    s.confirm(reap, 100).unwrap();
    let (tail, _) = s.begin_io(ID, Io::Read).unwrap();
    assert_eq!(s.finish_io(tail, 13), Ok(IoResult::Read(13)));
    assert_eq!(
        s.advance(ID, 1100, Child::Unknown),
        Ok(Next::RecoveryRequired)
    );
    assert_eq!(s.begin_io(ID, Io::Read), Err(Error::Stopping));
    s.reader_stopped(ID).unwrap();
    close_quiescent(&mut s, 1101);
}

#[test]
fn graceful_stop_and_forced_stop_need_fresh_ownership() {
    for mut s in [native(ID), script()] {
        assert_eq!(s.request_close(ID), Ok(true));
        assert_eq!(s.request_close(ID), Ok(false));
        assert_eq!(s.advance(ID, 100, Child::Unknown), Ok(Next::CheckOwnership));
        let stop = claim(&mut s, 101, Child::OwnedLive, Action::RequestGracefulStop);
        s.confirm(stop, 200).unwrap();
        assert_eq!(
            s.advance(ID, 200 + GRACE_MS - 1, Child::OwnedLive),
            Ok(Next::Grace { remaining_ms: 1 })
        );
        assert_eq!(
            s.advance(ID, 200 + GRACE_MS, Child::Unknown),
            Ok(Next::CheckOwnership)
        );
        ack(&mut s, 700, Child::OwnedLive, Action::RequestForceStop);
        assert_eq!(s.advance(ID, 701, Child::OwnedLive), Ok(Next::AwaitExit));
        assert_eq!(
            s.advance(ID, 1700, Child::OwnedLive),
            Ok(Next::RecoveryRequired)
        );
        ack(&mut s, 1701, Child::OwnedExited, Action::ConfirmReap);
        s.reader_stopped(ID).unwrap();
        close_quiescent(&mut s, 1702);
    }
}

#[test]
fn exit_at_grace_deadline_skips_force_and_reaps_once() {
    let mut s = native(ID);
    s.request_close(ID).unwrap();
    ack(&mut s, 0, Child::OwnedLive, Action::RequestGracefulStop);
    ack(&mut s, GRACE_MS, Child::OwnedExited, Action::ConfirmReap);
    s.reader_stopped(ID).unwrap();
    close_quiescent(&mut s, GRACE_MS);
}

#[test]
fn reader_join_timeout_is_not_permission_to_reuse_a_descriptor() {
    let mut s = native(ID);
    let (r, _) = s.begin_io(ID, Io::Read).unwrap();
    let (w, _) = s.begin_io(ID, Io::Write { bytes: 123 }).unwrap();
    s.request_close(ID).unwrap();
    assert_eq!(s.begin_io(ID, Io::Read), Err(Error::Stopping));
    ack(&mut s, 0, Child::OwnedExited, Action::ConfirmReap);
    assert_eq!(
        s.advance(ID, READER_JOIN_MS - 1, Child::Unknown),
        Ok(Next::DrainReaderAndControls { remaining_ms: 1 })
    );
    assert_eq!(
        s.advance(ID, READER_JOIN_MS, Child::Unknown),
        Ok(Next::RecoveryRequired)
    );
    assert_eq!(s.reader_stopped(ID), Err(Error::Busy));
    assert_eq!(s.finish_io(r, -1), Ok(IoResult::End));
    s.reader_stopped(ID).unwrap();
    assert_eq!(
        s.advance(ID, READER_JOIN_MS + 1, Child::Unknown),
        Ok(Next::RecoveryRequired)
    );
    assert_eq!(
        s.finish_io(w, 10),
        Ok(IoResult::Written {
            accepted: 10,
            remaining: 113,
            may_continue: false
        })
    );
    assert_eq!(
        s.begin_io(ID, Io::Write { bytes: 113 }),
        Err(Error::Stopping)
    );
    close_quiescent(&mut s, READER_JOIN_MS + 2);
}

#[test]
fn uncertain_host_outcomes_never_replay_or_advance_without_ack() {
    let mut s = script();
    s.reader_stopped(ID).unwrap();
    let mut now = 0;
    for action in [
        Action::ConfirmReap,
        Action::ReleaseTransport,
        Action::FinishOutputAndScope,
        Action::CleanupMarker,
    ] {
        let token = claim(&mut s, now, Child::OwnedExited, action);
        assert_eq!(s.finish_io(token, 1), Err(Error::StaleTicket));
        now += HOST_ACK_MS;
        assert_eq!(
            s.advance(ID, now, Child::OwnedExited),
            Ok(Next::RecoveryRequired)
        );
        assert_eq!(s.confirm(token, now - 1), Err(Error::TimeReversed));
        s.confirm(token, now).unwrap();
    }
    assert_eq!(s.advance(ID, now, Child::Unknown), Ok(Next::Closed));
}

#[test]
fn time_near_the_integer_limit_cannot_skip_grace() {
    let mut s = native(ID);
    s.request_close(ID).unwrap();
    ack(
        &mut s,
        u64::MAX - 3,
        Child::OwnedLive,
        Action::RequestGracefulStop,
    );
    assert_eq!(s.advance(ID, 0, Child::OwnedLive), Err(Error::TimeReversed));
    assert_eq!(
        s.advance(ID, u64::MAX, Child::OwnedLive),
        Ok(Next::Grace {
            remaining_ms: GRACE_MS - 3
        })
    );
}

#[test]
fn all_120_orders_of_close_exit_read_join_and_control_completion_keep_release_last() {
    fn run(order: &[usize]) {
        let mut s = native(ID);
        let (r, _) = s.begin_io(ID, Io::Read).unwrap();
        let (c, _) = s
            .begin_io(
                ID,
                Io::Resize {
                    columns: 90,
                    rows: 30,
                },
            )
            .unwrap();
        let (mut exited, mut joined, mut read_done, mut control_done, mut join_requested) =
            (false, false, false, false, false);
        let (mut reap_count, mut release_count) = (0, 0);
        for (step, event) in order.iter().enumerate() {
            let now = step as u64;
            match event {
                0 => {
                    s.request_close(ID).unwrap();
                }
                1 => exited = true,
                2 => {
                    s.finish_io(r, -1).unwrap();
                    read_done = true;
                }
                3 => {
                    join_requested = true;
                    if !read_done {
                        assert_eq!(s.reader_stopped(ID), Err(Error::Busy));
                    }
                }
                4 => {
                    s.finish_io(c, 0).unwrap();
                    control_done = true;
                }
                _ => unreachable!(),
            }
            if join_requested && read_done && !joined {
                s.reader_stopped(ID).unwrap();
                joined = true;
            }
            let child = if exited {
                Child::OwnedExited
            } else {
                Child::OwnedLive
            };
            while let Next::Claim { action, ticket } = s.advance(ID, now, child).unwrap() {
                match action {
                    Action::RequestGracefulStop => assert!(!exited),
                    Action::RequestForceStop => panic!("grace has not elapsed"),
                    Action::ConfirmReap => {
                        assert!(exited);
                        reap_count += 1;
                    }
                    Action::ReleaseTransport => {
                        assert!(exited && joined && read_done && control_done && reap_count == 1);
                        release_count += 1;
                    }
                    Action::FinishOutputAndScope | Action::CleanupMarker => {
                        assert_eq!(release_count, 1)
                    }
                }
                s.confirm(ticket, now).unwrap();
            }
        }
        assert_eq!((reap_count, release_count), (1, 1));
        assert_eq!(s.advance(ID, 5, Child::OwnedLive), Ok(Next::Closed));
    }
    fn permute(items: &mut [usize; 5], i: usize) -> usize {
        if i == items.len() {
            run(items);
            return 1;
        }
        let mut n = 0;
        for j in i..items.len() {
            items.swap(i, j);
            n += permute(items, i + 1);
            items.swap(i, j);
        }
        n
    }
    assert_eq!(permute(&mut [0, 1, 2, 3, 4], 0), 120);
}

#[test]
fn exit_during_an_outstanding_stop_is_never_forgotten() {
    let mut s = native(ID);
    s.request_close(ID).unwrap();
    let stop = claim(&mut s, 0, Child::OwnedLive, Action::RequestGracefulStop);
    assert_eq!(
        s.advance(ID, 20, Child::OwnedExited),
        Ok(Next::AwaitAcknowledgement(Action::RequestGracefulStop))
    );
    s.confirm(stop, 30).unwrap();
    ack(&mut s, 700, Child::OwnedLive, Action::ConfirmReap);
    s.reader_stopped(ID).unwrap();
    close_quiescent(&mut s, 701);
}
