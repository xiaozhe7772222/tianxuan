//! Per-process RPM and cooldown accounting. Polling returns an opaque slot, not
//! a credential. The host owns the immutable profile and all cancellable I/O.
use crate::provider_http::{Classification, Kind};
use crate::task::jvm_whitespace;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet, VecDeque};

const WINDOW_MS: i64 = 60_000;
const DEFAULT_COOLDOWN_SECONDS: i64 = 60;
const MAX_COOLDOWN_SECONDS: i64 = 300;
type Fingerprint = [u8; 32];

#[derive(Default)]
struct KeyState {
    request_times: VecDeque<i64>,
    cooldown_until: i64,
}

/// One shared instance per provider client. Hold a lock only while updating
/// this structure, never while a request or a wait is in progress.
#[derive(Default)]
pub struct Scheduler {
    states: HashMap<Fingerprint, KeyState>,
    // An ordered tuple of fixed-width binary digests is equivalent to the
    // upstream delimited tuple of their lowercase hexadecimal encodings.
    cursors: HashMap<Vec<Fingerprint>, usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Slot {
    /// Index in the ORIGINAL, unfiltered list. The host trims its selected value.
    Configured(usize),
    Legacy,
    Anonymous,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    Selected(Slot),
    WaitMs(i64),
    ReturnLastLimit(Classification),
    Unavailable,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PoolError {
    InFlight,
    Closed,
    NotSelected,
    NotRateLimit,
}

#[derive(Clone, Copy)]
enum Phase {
    Ready,
    InFlight(Option<Fingerprint>),
    Closed,
}

/// One outer request, not a persistent credential store. Never log or expose
/// fingerprints; no raw key is retained even between selection and completion.
pub struct Rotation {
    ordered: Vec<Fingerprint>,
    slots: Vec<Slot>,
    rpm_limit: i32,
    excluded: HashSet<Fingerprint>,
    last_limit: Option<Classification>,
    phase: Phase,
}

impl Rotation {
    pub fn new(configured: &[&str], legacy: Option<&str>, rpm_limit: i32) -> Self {
        let mut ordered = Vec::new();
        let mut slots = Vec::new();
        let mut seen = HashSet::new();
        // Fallback is decided BEFORE normalization, not after blank removal.
        // Temporary borrowed strings provide exact distinct() semantics.
        let candidates = legacy
            .into_iter()
            .filter(|_| configured.is_empty())
            .map(|raw| (raw, Slot::Legacy))
            .chain(
                configured
                    .iter()
                    .enumerate()
                    .map(|(i, &raw)| (raw, Slot::Configured(i))),
            );
        for (raw, slot) in candidates {
            let value = raw.trim_matches(jvm_whitespace);
            if !value.is_empty() && seen.insert(value) {
                ordered.push(Sha256::digest(value.as_bytes()).into());
                slots.push(slot);
            }
        }
        Self {
            ordered,
            slots,
            rpm_limit,
            excluded: HashSet::new(),
            last_limit: None,
            phase: Phase::Ready,
        }
    }

    /// The host polls after any cancellable wait. No new slot may be selected
    /// until the previous request has returned. Anonymous also checks active.
    pub fn poll(
        &mut self,
        scheduler: &mut Scheduler,
        now_ms: i64,
        active: bool,
    ) -> Result<Next, PoolError> {
        match self.phase {
            Phase::Closed => return Err(PoolError::Closed),
            Phase::InFlight(_) => return Err(PoolError::InFlight),
            Phase::Ready => {}
        }
        if !active {
            self.phase = Phase::Closed;
            return Ok(Next::Cancelled);
        }
        let count = self.ordered.len();
        if count == 0 {
            self.phase = Phase::InFlight(None);
            return Ok(Next::Selected(Slot::Anonymous));
        }
        let start = scheduler.cursors.get(&self.ordered).copied().unwrap_or(0) % count;
        let mut shortest = i64::MAX;
        for offset in 0..count {
            let index = (start + offset) % count;
            let id = self.ordered[index];
            if self.excluded.contains(&id) {
                continue;
            }
            let state = scheduler.states.entry(id).or_default();
            if state.cooldown_until > now_ms {
                shortest = shortest.min(state.cooldown_until.wrapping_sub(now_ms));
                continue;
            }
            let cutoff = now_ms.wrapping_sub(WINDOW_MS);
            while state.request_times.front().is_some_and(|at| *at <= cutoff) {
                state.request_times.pop_front();
            }
            if self.rpm_limit <= 0 || state.request_times.len() < self.rpm_limit as usize {
                state.request_times.push_back(now_ms);
                let next = (index + 1) % count;
                if let Some(cursor) = scheduler.cursors.get_mut(&self.ordered) {
                    *cursor = next;
                } else {
                    scheduler.cursors.insert(self.ordered.clone(), next);
                }
                self.phase = Phase::InFlight(Some(id));
                return Ok(Next::Selected(self.slots[index]));
            }
            if let Some(first) = state.request_times.front() {
                shortest = shortest.min(first.wrapping_add(WINDOW_MS).wrapping_sub(now_ms));
            }
        }
        if shortest != i64::MAX {
            return Ok(Next::WaitMs(shortest.max(1)));
        }
        self.phase = Phase::Closed;
        Ok(self
            .last_limit
            .map_or(Next::Unavailable, Next::ReturnLastLimit))
    }

    /// The original wrapper rotates on any structured 429, including quota
    /// exhaustion. The outer runner sees only the final error. For an
    /// anonymous attempt, return the error immediately without another poll.
    pub fn rate_limited(
        &mut self,
        scheduler: &mut Scheduler,
        now_ms: i64,
        error: Classification,
    ) -> Result<Option<Classification>, PoolError> {
        if error.status != 429 || !matches!(error.kind, Kind::RateLimit { .. }) {
            return Err(PoolError::NotRateLimit);
        }
        let Phase::InFlight(selected) = self.phase else {
            return Err(PoolError::NotSelected);
        };
        let Some(id) = selected else {
            self.phase = Phase::Closed;
            return Ok(Some(error));
        };
        let millis = error
            .retry_after_seconds
            .unwrap_or(DEFAULT_COOLDOWN_SECONDS)
            .clamp(1, MAX_COOLDOWN_SECONDS)
            * 1000;
        let state = scheduler.states.entry(id).or_default();
        state.cooldown_until = state.cooldown_until.max(now_ms.wrapping_add(millis));
        self.excluded.insert(id);
        self.last_limit = Some(error);
        self.phase = Phase::Ready;
        Ok(None)
    }

    /// Called for success or any error other than a structured 429.
    pub fn finish(&mut self) -> Result<(), PoolError> {
        if !matches!(self.phase, Phase::InFlight(_)) {
            return Err(PoolError::NotSelected);
        }
        self.phase = Phase::Closed;
        Ok(())
    }

    /// Closing this local state is not the transport's socket cancellation.
    pub fn cancel(&mut self) {
        self.phase = Phase::Closed;
    }
}
