//! New preview-only workspace summary contract, not an Android permission
//! mechanism. A trusted host must supply its *own* explicit foreground
//! decision separately from the exact synthetic frame. A frame, binding,
//! single-file grant or self-test result cannot grant access.
//!
//! No paths, names, external IO, FFI, allocation or retained payload. The
//! only successful output is aggregate counts. Never use this to import,
//! register, open, mount, write, or authorize any workspace.
#![no_std]
#![forbid(unsafe_code)]

mod frame;
pub mod preview;
pub use frame::{FrameError, MAX_BYTES, MAX_RECORDS, SCHEMA, VERSION};

/// New v1 policy, not a timeout inherited from TianXuan v0.46.0.
pub const MAX_WINDOW_MS: i64 = 60_000;

/// Only the first scope can match. No implicit scope escalation.
pub enum Scope {
    SyntheticWorkspaceSummary,
    SingleFile,
    Other,
}

/// Input only, supplied by a trusted host, not decoded from the frame.
/// Constructing a variant is not proof that a real gesture occurred.
/// The approved slice is the exact immutable synthetic snapshot reviewed
/// for that action, not a fresh reference taken from an incoming message.
///
/// Deliberately not Copy, Clone, Debug, or serializable.
/// Confirmed must never be generated from an untrusted payload or ID.
///
/// ```compile_fail
/// use tianxuan_workspace_ingress::Decision;
/// let _ = format!("{:?}", Decision::Missing);
/// ```
pub enum Decision<'a> {
    Missing,
    Declined,
    Cancelled,
    Revoked,
    Inactive,
    Confirmed {
        binding: u32,
        round: u16,
        scope: Scope,
        confirmed_ms: i64,
        expires_ms: i64,
        reviewed: &'a [u8],
    },
}

/// The first three fields come from trusted host state, not the frame.
/// Times are nonnegative elapsed milliseconds from the same monotonic
/// clock. No evidence or bytes are saved after the call.
pub struct Delivery<'a> {
    pub binding: u32,
    pub round: u16,
    pub now_ms: i64,
    pub decision: Decision<'a>,
    pub payload: &'a [u8],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reject {
    Closed,
    WrongBinding,
    WrongRound,
    Exhausted,
    Clock,
    Missing,
    Declined,
    Cancelled,
    Revoked,
    Inactive,
    WrongScope,
    DecisionMismatch,
    InvalidWindow,
    OutsideWindow,
    TooLarge,
    Changed,
    Frame(FrameError),
}

/// Raw ownership bits are historical facts, never permission. A tie
/// counts one adjacent equal timestamp, not a duplicate registration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Summary {
    pub rows: u16,
    pub marked_owned: u16,
    pub adjacent_ties: u16,
}

/// One live host binding. The host must supply a fresh, never-reused
/// nonzero ID per attachment, serialize calls, and immediately detach on
/// revocation, loss of foreground or owner replacement. IDs are not secrets.
/// No global anti-replay claim is made across new instances or processes.
///
/// A receiver cannot be cloned to roll back its consumed round:
/// ```compile_fail
/// use tianxuan_workspace_ingress::Receiver;
/// let receiver = Receiver::new(1).unwrap();
/// let duplicate = receiver.clone();
/// ```
pub struct Receiver {
    binding: u32,
    last: u16,
    clock_ms: i64,
    closed: bool,
}

impl Receiver {
    pub fn new(binding: u32) -> Result<Self, Reject> {
        if binding == 0 {
            return Err(Reject::WrongBinding);
        }
        Ok(Self {
            binding,
            last: 0,
            clock_ms: 0,
            closed: false,
        })
    }

    /// Irreversible for this instance. There is no resume or token output.
    pub fn detach(&mut self) {
        self.closed = true;
    }

    /// One call for one host-controlled round. Only the exact next round
    /// of the current binding consumes a slot; then *all* outcomes consume
    /// it, including declines, expired decisions and invalid frames.
    pub fn ingest(&mut self, delivery: Delivery<'_>) -> Result<Summary, Reject> {
        let prior_ms = self.reserve(delivery.binding, delivery.round, delivery.now_ms)?;
        self.resolve(delivery.decision, delivery.payload, prior_ms)
            .map(|(summary, _)| summary)
    }

    // Each turn is consumed before any decision. The delayed variant
    // reserves it even when no payload ever arrives.
    fn reserve(&mut self, binding: u32, round: u16, now_ms: i64) -> Result<i64, Reject> {
        if self.closed {
            return Err(Reject::Closed);
        }
        if binding != self.binding {
            return Err(Reject::WrongBinding);
        }
        let expected = self.last.checked_add(1).ok_or(Reject::Exhausted)?;
        if round != expected {
            return Err(Reject::WrongRound);
        }
        self.last = round;
        let prior_ms = self.clock_ms;
        if now_ms < prior_ms {
            self.detach();
            return Err(Reject::Clock);
        }
        self.clock_ms = now_ms;
        Ok(prior_ms)
    }

    // Private, for a reserved turn only. The caller has sampled the current
    // monotonic clock. Return the validated expiry internally, never a grant.
    fn resolve(
        &mut self,
        decision: Decision<'_>,
        payload: &[u8],
        prior_ms: i64,
    ) -> Result<(Summary, i64), Reject> {
        let (binding, round, now_ms) = (self.binding, self.last, self.clock_ms);
        let (reviewed, expires_ms) = match decision {
            Decision::Missing => return Err(Reject::Missing),
            Decision::Declined => return Err(Reject::Declined),
            Decision::Cancelled => return Err(Reject::Cancelled),
            Decision::Revoked => {
                self.detach();
                return Err(Reject::Revoked);
            }
            Decision::Inactive => {
                self.detach();
                return Err(Reject::Inactive);
            }
            Decision::Confirmed {
                binding: owner,
                round: turn,
                scope,
                confirmed_ms,
                expires_ms,
                reviewed,
            } => {
                if owner != binding || turn != round {
                    return Err(Reject::DecisionMismatch);
                }
                if !matches!(scope, Scope::SyntheticWorkspaceSummary) {
                    return Err(Reject::WrongScope);
                }
                if confirmed_ms < 0
                    || expires_ms <= confirmed_ms
                    || expires_ms - confirmed_ms > MAX_WINDOW_MS
                {
                    return Err(Reject::InvalidWindow);
                }
                // Use the prior completed turn, or the delayed request start.
                // Equal ticks are legitimate on a millisecond clock.
                if confirmed_ms < prior_ms || now_ms < confirmed_ms || now_ms >= expires_ms {
                    return Err(Reject::OutsideWindow);
                }
                (reviewed, expires_ms)
            }
        };
        if payload.len() > MAX_BYTES || reviewed.len() > MAX_BYTES {
            return Err(Reject::TooLarge);
        }
        if reviewed != payload {
            return Err(Reject::Changed);
        }
        let summary = frame::validate(payload, binding, round).map_err(Reject::Frame)?;
        Ok((summary, expires_ms))
    }
}
