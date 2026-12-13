//! One immutable, synthetic summary. No real provider, Android permission,
//! FFI symbol, packet input, arbitrary ID, startup execution, or UI hook.
//!
//! A trusted owner must serialize these methods. An actual foreground
//! gesture and immediate invalidation on any loss remain host obligations.
//! A task-policy success or built-in replay result is never a click here.
#![no_std]
#![forbid(unsafe_code)]

use tianxuan_workspace_ingress::preview::Preview;
pub use tianxuan_workspace_ingress::{
    preview::{Error, Moment, Visibility},
    Reject, Summary,
};
use tianxuan_workspace_ingress::{Decision, Scope, MAX_WINDOW_MS, SCHEMA, VERSION};

/// Only the IDs of an accepted, still-unanswered prompt. Not permission.
#[derive(Clone, Copy)]
struct Offer {
    binding: u32,
    round: u16,
}

impl Offer {
    // Stable reviewer reference from the pinned "signed-tie" fixture.
    // Substitute only the *original offer's* identity. Never copy from
    // the delivered frame or accept bytes from the caller.
    fn reference(self) -> [u8; 52] {
        let mut bytes = *b"TXWI\x01\x01\x00\x39\x89\xab\xcd\xef\x00\x01\x00\x03\
            \x00\x03\x80\x00\x00\x00\x00\x00\x00\x00\x01\x00\
            \x00\x01\x00\x00\x00\x00\x00\x00\x00\x07\x00\x00\
            \x00\x02\x00\x00\x00\x00\x00\x00\x00\x07\x01\x00";
        bytes[8..12].copy_from_slice(&self.binding.to_be_bytes());
        bytes[12..14].copy_from_slice(&self.round.to_be_bytes());
        bytes
    }

    // Independent typed source. Three historical rows, not the file list,
    // not the five replay outcomes, and never any real registration.
    fn snapshot(self) -> [u8; 52] {
        const ROWS: [(u16, i64, bool); 3] = [(3, i64::MIN, true), (1, 7, false), (2, 7, true)];
        let mut bytes = [0u8; 52];
        bytes[..4].copy_from_slice(b"TXWI");
        bytes[4] = VERSION;
        bytes[5] = 1;
        bytes[6..8].copy_from_slice(&SCHEMA.to_be_bytes());
        bytes[8..12].copy_from_slice(&self.binding.to_be_bytes());
        bytes[12..14].copy_from_slice(&self.round.to_be_bytes());
        bytes[14..16].copy_from_slice(&3u16.to_be_bytes());
        for (chunk, (slot, time, owned)) in bytes[16..].chunks_exact_mut(12).zip(ROWS) {
            chunk[..2].copy_from_slice(&slot.to_be_bytes());
            chunk[2..10].copy_from_slice(&time.to_be_bytes());
            chunk[10] = u8::from(owned);
            // byte 11 remains zero (reserved)
        }
        bytes
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayError {
    Gate(Error),
    UnexpectedCounts,
}

fn checked(actual: Summary) -> Result<Summary, DisplayError> {
    match (actual.rows, actual.marked_owned, actual.adjacent_ties) {
        (3, 2, 1) => Ok(actual),
        _ => Err(DisplayError::UnexpectedCounts),
    }
}

/// Not cloneable or serializable. The private gate owns all consumption,
/// freshness, cancellation and visibility checks. No wire data is retained.
///
/// ```compile_fail
/// use tianxuan_workspace_summary_host::BuiltinHost;
/// let host = BuiltinHost::new(1).unwrap();
/// let copy = host.clone();
/// ```
///
/// ```compile_fail
/// use tianxuan_workspace_summary_host::{BuiltinHost, Moment};
/// fn inject(host: &mut BuiltinHost, at: Moment, outside: &[u8]) {
///     host.on_builtin_click(at, outside);
/// }
/// ```
pub struct BuiltinHost {
    gate: Preview,
    pending: Option<Offer>,
}

impl BuiltinHost {
    pub fn new(binding: u32) -> Result<Self, Reject> {
        Ok(Self {
            gate: Preview::new(binding)?,
            pending: None,
        })
    }

    /// Show the purpose first. Reserve a round without running the sample.
    pub fn offer(&mut self, at: Moment) -> Result<(), Error> {
        let offer = Offer {
            binding: at.binding,
            round: at.round,
        };
        let opened = self.gate.begin(at);
        self.observe(opened)?;
        self.pending = Some(offer);
        Ok(())
    }

    /// Only the trusted handler of an explicit, foreground click on this
    /// particular built-in snapshot may call this. It is not proof of a real
    /// Android gesture. No caller-controlled sample, grant or payload.
    pub fn on_builtin_click(&mut self, at: Moment) -> Result<(), Error> {
        self.click_with(at, Offer::snapshot)
    }

    fn click_with(
        &mut self,
        at: Moment,
        build: impl FnOnce(Offer) -> [u8; 52],
    ) -> Result<(), Error> {
        let Some(offer) = self.pending.filter(|offer| {
            offer.binding == at.binding
                && offer.round == at.round
                && matches!(at.visibility, Visibility::Foreground)
        }) else {
            // Preserve the gate's exact stale, duplicate and terminal
            // behavior, without creating any affirmative decision.
            let rejected = self.gate.submit(at, Decision::Missing, &[]);
            return self.observe(rejected);
        };
        self.pending = None;
        let reviewed = offer.reference();
        let decision = Decision::Confirmed {
            binding: offer.binding,
            round: offer.round,
            scope: Scope::SyntheticWorkspaceSummary,
            confirmed_ms: at.now_ms,
            expires_ms: at.now_ms.saturating_add(MAX_WINDOW_MS),
            reviewed: &reviewed,
        };
        let snapshot = build(offer);
        self.gate.submit(at, decision, &snapshot)
    }

    /// A separate, fresh host observation immediately before display.
    /// Never replace a missing or inconsistent result with the expected counts.
    pub fn present(&mut self, at: Moment) -> Result<Summary, DisplayError> {
        let result = self.gate.present(at);
        checked(self.observe(result).map_err(DisplayError::Gate)?)
    }

    /// Discard only the matching round, including any queued result.
    pub fn cancel(&mut self, at: Moment) -> Result<(), Error> {
        let cancelled = self.gate.cancel(at);
        self.observe(cancelled)?;
        self.pending = None;
        Ok(())
    }

    // The gate remains authoritative. A terminal or expired operation
    // must not leave even an inert offer for a later click to rebuild.
    fn observe<T>(&mut self, result: Result<T, Error>) -> Result<T, Error> {
        if matches!(
            &result,
            Err(Error::Rejected(
                Reject::Closed
                    | Reject::Clock
                    | Reject::Revoked
                    | Reject::Inactive
                    | Reject::OutsideWindow
            ))
        ) {
            self.pending = None;
        }
        result
    }

    /// Invoke immediately on loss, not just at the next callback.
    pub fn detach(&mut self) {
        self.pending = None;
        self.gate.detach();
    }
}

#[cfg(test)]
mod tests;
