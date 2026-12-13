use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::task::{Context, Poll, Wake, Waker};
use std::thread;
use tianxuan_agent_core::event::{Event, Payload};
use tianxuan_agent_core::event_bus::{EventBus, Subscription, CAPACITY};

fn event(n: i64) -> Event {
    Event::new(
        "session",
        n,
        Payload::OperationStarted {
            operation_id: n.to_string(),
            lane_name: "main".into(),
        },
    )
}

fn drain(reader: &mut Subscription) -> Vec<i64> {
    std::iter::from_fn(|| reader.try_recv().map(|event| event.timestamp)).collect()
}

#[test]
fn no_subscribers_no_history_and_new_subscribers_skip_an_existing_backlog() {
    let bus = EventBus::default();
    bus.emit(event(0));
    let mut old = bus.subscribe();
    assert!(old.try_recv().is_none());
    bus.emit(event(1));
    let mut late = bus.subscribe();
    assert!(late.try_recv().is_none());
    bus.emit(event(2));
    assert_eq!(drain(&mut old), vec![1, 2]);
    assert_eq!(drain(&mut late), vec![2]);
    drop(old);
    drop(late);
    bus.emit(event(3));
    assert!(bus.subscribe().try_recv().is_none());
}

#[test]
fn exact_overflow_boundary_and_independent_fast_and_slow_readers() {
    assert_eq!(CAPACITY, 256);
    for published in [255, 256, 257, 1025] {
        let bus = EventBus::default();
        let mut fast = bus.subscribe();
        let mut slow = bus.subscribe();
        for n in 0..published {
            bus.emit(event(n));
            assert_eq!(fast.try_recv().unwrap().timestamp, n);
        }
        let expected: Vec<_> = ((published - 256).max(0)..published).collect();
        assert_eq!(drain(&mut slow), expected);
        assert!(fast.try_recv().is_none());
        bus.emit(event(-1));
        assert_eq!(drain(&mut slow), vec![-1]);
        assert_eq!(drain(&mut fast), vec![-1]);
    }
}

#[test]
fn dropping_a_stalled_subscriber_releases_its_history_and_a_reused_slot_starts_empty() {
    let bus = EventBus::default();
    let stalled = bus.subscribe();
    let mut active = bus.subscribe();
    bus.emit(event(1));
    let observed = active.try_recv().unwrap();
    let reference = Arc::downgrade(&observed);
    drop(observed);
    assert!(reference.upgrade().is_some());
    drop(stalled);
    assert!(reference.upgrade().is_none());
    bus.emit(event(2));
    let mut replacement = bus.subscribe();
    bus.emit(event(3));
    assert_eq!(drain(&mut active), vec![2, 3]);
    assert_eq!(drain(&mut replacement), vec![3]);
}

#[test]
fn multicast_retains_publish_order_not_clock_order_and_does_not_merge_equal_events() {
    let bus = EventBus::default();
    let mut one = bus.subscribe();
    let mut two = bus.clone().subscribe();
    for n in [8, 1, 1, 3] {
        bus.emit(event(n));
    }
    let a = one.try_recv().unwrap();
    let b = two.try_recv().unwrap();
    assert!(Arc::ptr_eq(&a, &b));
    assert_eq!(a.timestamp, 8);
    assert_eq!(drain(&mut one), vec![1, 1, 3]);
    assert_eq!(drain(&mut two), vec![1, 1, 3]);
}

#[derive(Default)]
struct Signal(AtomicUsize);
impl Wake for Signal {
    fn wake(self: Arc<Self>) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

#[test]
fn dropping_pending_receive_cancels_only_the_wait_and_does_not_eat_events() {
    let bus = EventBus::default();
    let mut reader = bus.subscribe();
    let signal = Arc::new(Signal::default());
    let waker = Waker::from(signal.clone());
    let mut context = Context::from_waker(&waker);
    {
        let mut receive = reader.recv();
        assert!(Pin::new(&mut receive).poll(&mut context).is_pending());
    }
    bus.emit(event(20));
    assert_eq!(signal.0.load(Ordering::SeqCst), 0);
    assert_eq!(drain(&mut reader), vec![20]);
}

#[test]
fn latest_waker_wins_and_an_arrival_between_wake_and_poll_is_not_lost() {
    let bus = EventBus::default();
    let mut reader = bus.subscribe();
    let first = Arc::new(Signal::default());
    let next = Arc::new(Signal::default());
    let first_waker = Waker::from(first.clone());
    let next_waker = Waker::from(next.clone());
    let mut context = Context::from_waker(&next_waker);
    {
        let mut receive = reader.recv();
        assert!(Pin::new(&mut receive)
            .poll(&mut Context::from_waker(&first_waker))
            .is_pending());
        assert!(Pin::new(&mut receive).poll(&mut context).is_pending());
        bus.emit(event(21));
        bus.emit(event(22));
        assert_eq!(first.0.load(Ordering::SeqCst), 0);
        assert_eq!(next.0.load(Ordering::SeqCst), 1);
        assert!(
            matches!(Pin::new(&mut receive).poll(&mut context), Poll::Ready(e) if e.timestamp == 21)
        );
    }
    assert_eq!(drain(&mut reader), vec![22]);
}

#[test]
fn independent_publishers_preserve_one_total_order_at_all_subscribers() {
    let bus = EventBus::default();
    let mut one = bus.subscribe();
    let mut two = bus.subscribe();
    let jobs: Vec<_> = (0..4)
        .map(|p| {
            let writer = bus.clone();
            thread::spawn(move || {
                for i in 0..64 {
                    writer.emit(event(64 * p + i));
                }
            })
        })
        .collect();
    for job in jobs {
        job.join().unwrap();
    }
    let first = drain(&mut one);
    assert_eq!(first, drain(&mut two));
    for p in 0..4 {
        let actual: Vec<_> = first.iter().copied().filter(|id| id / 64 == p).collect();
        assert_eq!(actual, (64 * p..64 * (p + 1)).collect::<Vec<_>>());
    }
}

#[test]
fn shared_ring_matches_separate_bounded_traces_through_subscriber_churn() {
    use std::collections::VecDeque;
    let bus = EventBus::default();
    let mut readers: Vec<Option<(Subscription, VecDeque<i64>)>> = (0..13).map(|_| None).collect();
    let mut seed = 73_u64;
    let mut sequence = 0_i64;
    for operation in 0..20_000 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        let index = ((seed >> 32) as usize) % readers.len();
        match (seed >> 24) % 9 {
            0 => readers[index] = None,
            1 => readers[index] = Some((bus.subscribe(), VecDeque::new())),
            2..=4 => {
                if let Some((subscription, expected)) = &mut readers[index] {
                    assert_eq!(
                        subscription.try_recv().map(|e| e.timestamp),
                        expected.pop_front()
                    );
                }
            }
            _ => {
                for _ in 0..if operation % 197 == 0 { 271 } else { 1 } {
                    sequence += 1;
                    bus.emit(event(sequence));
                    for (_, queue) in readers.iter_mut().flatten() {
                        if queue.len() == 256 {
                            queue.pop_front();
                        }
                        queue.push_back(sequence);
                    }
                }
            }
        }
    }
    for (reader, queue) in readers.iter_mut().flatten() {
        assert_eq!(drain(reader), queue.drain(..).collect::<Vec<_>>());
    }
}
