//! Bounded, in-process, live-only telemetry. Neither a durable queue nor an
//! authorization mechanism. A slow subscriber may miss the oldest observations.
use crate::event::Event;
use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::{Context, Poll, Waker};

pub const CAPACITY: usize = 256;

#[derive(Default)]
struct State {
    events: VecDeque<Arc<Event>>,
    readers: HashMap<usize, Cursor>,
}

struct Cursor {
    position: usize,
    waiter: Option<Waker>,
}

impl State {
    /// Indices are offsets from the shared front, not wall-clock timestamps.
    fn trim(&mut self) {
        let consumed = self
            .readers
            .values()
            .map(|cursor| cursor.position)
            .min()
            .unwrap_or(self.events.len());
        if consumed != 0 {
            self.events.drain(..consumed);
            for reader in self.readers.values_mut() {
                reader.position -= consumed;
            }
        }
    }

    fn read(&mut self, id: usize) -> Option<Arc<Event>> {
        let cursor = self.readers.get_mut(&id)?;
        let event = self.events.get(cursor.position)?.clone();
        cursor.position += 1;
        self.trim();
        Some(event)
    }
}

#[derive(Clone, Default)]
pub struct EventBus {
    state: Arc<Mutex<State>>,
}

impl EventBus {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// A subscription starts at the current tail even if another subscriber
    /// still has a backlog. Ownership of the subscription controls its lifetime.
    pub fn subscribe(&self) -> Subscription {
        let mut state = self.lock();
        let id = (0..=state.readers.len())
            .find(|id| !state.readers.contains_key(id))
            .expect("one more candidate than occupied reader IDs");
        let position = state.events.len();
        state.readers.insert(
            id,
            Cursor {
                position,
                waiter: None,
            },
        );
        Subscription {
            bus: self.clone(),
            id,
        }
    }

    /// Publish once for all current subscribers. Never wait for queue space.
    pub fn emit(&self, event: Event) {
        let waiters: Vec<_> = {
            let mut state = self.lock();
            if state.readers.is_empty() {
                return;
            }
            if state.events.len() == CAPACITY {
                state.events.pop_front();
                for reader in state.readers.values_mut() {
                    reader.position = reader.position.saturating_sub(1);
                }
            }
            state.events.push_back(Arc::new(event));
            state
                .readers
                .values_mut()
                .filter_map(|reader| reader.waiter.take())
                .collect()
        };
        // A waker is external code. It may subscribe, publish or cancel immediately.
        for waiter in waiters {
            waiter.wake();
        }
    }
}

pub struct Subscription {
    bus: EventBus,
    id: usize,
}

impl Subscription {
    pub fn try_recv(&mut self) -> Option<Arc<Event>> {
        self.bus.lock().read(self.id)
    }

    /// Dropping a pending receive removes its waker without consuming a value.
    pub fn recv(&mut self) -> Receive<'_> {
        Receive(self)
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        let removed = {
            let mut state = self.bus.lock();
            let removed = state.readers.remove(&self.id);
            state.trim();
            removed
        };
        drop(removed);
    }
}

#[must_use = "receive must be polled or awaited"]
pub struct Receive<'a>(&'a mut Subscription);

impl Future for Receive<'_> {
    type Output = Arc<Event>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let next = cx.waker().clone();
        let id = self.0.id;
        let mut state = self.0.bus.lock();
        if let Some(event) = state.read(id) {
            return Poll::Ready(event);
        }
        // The empty check and registration share a lock so a publish cannot
        // occur in the gap. Replace wakers if the executor moves this future.
        let reader = state.readers.get_mut(&id).expect("live subscription");
        let previous = reader.waiter.replace(next);
        drop(state);
        drop(previous);
        Poll::Pending
    }
}

impl Drop for Receive<'_> {
    fn drop(&mut self) {
        let waiter = {
            let mut state = self.0.bus.lock();
            state
                .readers
                .get_mut(&self.0.id)
                .and_then(|r| r.waiter.take())
        };
        drop(waiter);
    }
}
