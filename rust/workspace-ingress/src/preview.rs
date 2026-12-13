//! Deferred presentation for the synthetic v1 summary only.
//!
//! The host must serialize transitions and call [`Preview::detach`] on
//! *every* loss of foreground, focus, ownership or permission, even between
//! callbacks. A fresh sample is required at the point of display. This is
//! not Android wiring, proof of a gesture, or permission to access data.
use crate::{Decision, Receiver, Reject, Summary, MAX_WINDOW_MS};

/// Trusted, current host observation, NOT a state captured by the callback.
/// Unknown focus or foreground must be reported as Inactive.
pub enum Visibility {
    Foreground,
    Inactive,
    Revoked,
    Replaced,
}

/// The host associates binding and round with the original request, never
/// with the untrusted frame. Sample time and visibility afresh on each call.
pub struct Moment {
    pub binding: u32,
    pub round: u16,
    pub now_ms: i64,
    pub visibility: Visibility,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Rejected(Reject),
    Busy,
    Idle,
    Pending,
    ConflictingResponse,
}

impl From<Reject> for Error {
    fn from(value: Reject) -> Self {
        Self::Rejected(value)
    }
}

enum Phase {
    Idle,
    Waiting { started_ms: i64 },
    Queued { until_ms: i64, counts: Summary },
}

/// One binding and at most one outstanding round. Never stores a decision,
/// a payload, or a reference to either. No public access to queued counts.
///
/// ```compile_fail
/// use tianxuan_workspace_ingress::preview::Preview;
/// let session = Preview::new(8).unwrap();
/// let duplicate = session.clone();
/// ```
///
/// ```compile_fail
/// use tianxuan_workspace_ingress::preview::Preview;
/// let session = Preview::new(8).unwrap();
/// let _ = format!("{session:?}");
/// ```
pub struct Preview {
    receiver: Receiver,
    phase: Phase,
}

impl Preview {
    pub fn new(binding: u32) -> Result<Self, Reject> {
        Ok(Self {
            receiver: Receiver::new(binding)?,
            phase: Phase::Idle,
        })
    }

    /// Discard everything, including any in-flight or queued result.
    /// Never reuse the binding for a replacement.
    pub fn detach(&mut self) {
        self.phase = Phase::Idle;
        self.receiver.detach();
    }

    /// Reserve the next round before asking. This alone authorizes nothing.
    pub fn begin(&mut self, at: Moment) -> Result<(), Error> {
        self.active(&at)?;
        if !matches!(self.phase, Phase::Idle) {
            // Report expiry separately. Never implicitly open another turn.
            self.timely(at.now_ms)?;
            return Err(Error::Busy);
        }
        self.receiver.reserve(at.binding, at.round, at.now_ms)?;
        self.phase = Phase::Waiting {
            started_ms: at.now_ms,
        };
        Ok(())
    }

    /// Consume a host-supplied decision and its independently delivered
    /// frame once. Success queues counts privately; it cannot display them.
    pub fn submit(
        &mut self,
        at: Moment,
        decision: Decision<'_>,
        payload: &[u8],
    ) -> Result<(), Error> {
        self.current(&at)?;
        match decision {
            Decision::Revoked => return self.stop(Reject::Revoked),
            Decision::Inactive => return self.stop(Reject::Inactive),
            _ => {}
        }
        self.timely(at.now_ms)?;
        let phase = core::mem::replace(&mut self.phase, Phase::Idle);
        let Phase::Waiting { started_ms } = phase else {
            // Even a second affirmative response does not refresh or replace
            // a queued result. Ambiguity discards both.
            return Err(Error::ConflictingResponse);
        };
        let (counts, expires_ms) = self.receiver.resolve(decision, payload, started_ms)?;
        let until_ms = expires_ms.min(started_ms.saturating_add(MAX_WINDOW_MS));
        self.phase = Phase::Queued { until_ms, counts };
        Ok(())
    }

    /// Only call synchronously at the foreground display point. The host
    /// must not buffer or replay the returned counts across lifecycle events.
    pub fn present(&mut self, at: Moment) -> Result<Summary, Error> {
        self.current(&at)?;
        self.timely(at.now_ms)?;
        let Phase::Queued { counts, .. } = self.phase else {
            return Err(Error::Pending);
        };
        self.phase = Phase::Idle;
        Ok(counts)
    }

    /// A user cancel discards a waiting or queued turn without closing the
    /// entire binding. Resume only with a fresh request and a new decision.
    pub fn cancel(&mut self, at: Moment) -> Result<(), Error> {
        self.current(&at)?;
        self.phase = Phase::Idle;
        Ok(())
    }

    fn stop<T>(&mut self, reason: Reject) -> Result<T, Error> {
        self.detach();
        Err(reason.into())
    }

    fn active(&mut self, at: &Moment) -> Result<(), Error> {
        if self.receiver.closed {
            return Err(Reject::Closed.into());
        }
        // Global loss outranks callback IDs: the observation describes
        // the current host, not the owner of a potentially stale callback.
        match at.visibility {
            Visibility::Revoked => return self.stop(Reject::Revoked),
            Visibility::Inactive | Visibility::Replaced => return self.stop(Reject::Inactive),
            Visibility::Foreground => {}
        }
        if self.receiver.binding != at.binding {
            return Err(Reject::WrongBinding.into());
        }
        // Sample the current host clock even for a busy or stale event on
        // this binding. No callback may supply its old capture timestamp.
        if at.now_ms < self.receiver.clock_ms {
            return self.stop(Reject::Clock);
        }
        self.receiver.clock_ms = at.now_ms;
        Ok(())
    }

    fn current(&mut self, at: &Moment) -> Result<(), Error> {
        self.active(at)?;
        if matches!(self.phase, Phase::Idle) {
            return Err(Error::Idle);
        }
        if at.round != self.receiver.last {
            return Err(Reject::WrongRound.into());
        }
        Ok(())
    }

    fn timely(&mut self, now_ms: i64) -> Result<(), Error> {
        let until_ms = match self.phase {
            Phase::Waiting { started_ms } => started_ms.saturating_add(MAX_WINDOW_MS),
            Phase::Queued { until_ms, .. } => until_ms,
            Phase::Idle => return Err(Error::Idle),
        };
        if now_ms >= until_ms {
            self.phase = Phase::Idle;
            return Err(Reject::OutsideWindow.into());
        }
        Ok(())
    }
}
