//! Strict read-only preview envelope; NOT an Android C ABI or a grant.
//!
//! Bytes only correlate a callback to an existing local report. They cannot
//! assert app identity, set privileges, manufacture a report or extend its life.
//! The trusted host owns one Channel per app run / project / authority binding.

use crate::preview_report::{
    Capability, Check, Observation, Rejection, Report, Retired, Round, Route, Source,
};
use std::num::NonZeroU64;
use std::sync::Arc;

pub const LEN: usize = 32;
pub const VERSION: u8 = 1;
const MAGIC: [u8; 4] = *b"TXRP";
const OPENED: u8 = 1;
const COMMITTED: u8 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Malformed {
    Length,
    Magic,
    Version,
    UnknownFlags,
    Reserved,
    ZeroBinding,
    ZeroRound,
    ZeroDeadline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Lifecycle(Rejection),
    RoundExhausted,
    StaleCallback,
    NoLiveReport,
    Malformed(Malformed),
    BindingMismatch,
    RoundMismatch,
    DeadlineMismatch,
    EvidenceMismatch,
}

impl From<Rejection> for Error {
    fn from(value: Rejection) -> Self {
        Self::Lifecycle(value)
    }
}

/// Canonical, little-endian transport data. Successful decoding establishes
/// syntax only. No accessors convert its untrusted flags into capability claims.
#[derive(Debug, PartialEq, Eq)]
pub struct UntrustedFrame {
    binding: u64,
    round: u64,
    until_ms: u64,
    flags: u8,
}

impl UntrustedFrame {
    pub fn decode(input: &[u8]) -> Result<Self, Malformed> {
        let bytes: &[u8; LEN] = input.try_into().map_err(|_| Malformed::Length)?;
        if bytes[..4] != MAGIC {
            return Err(Malformed::Magic);
        }
        if bytes[4] != VERSION {
            return Err(Malformed::Version);
        }
        if bytes[5] & !(OPENED | COMMITTED) != 0 {
            return Err(Malformed::UnknownFlags);
        }
        if bytes[6] != 0 || bytes[7] != 0 {
            return Err(Malformed::Reserved);
        }
        let read = |start: usize| {
            let mut field = [0; 8];
            field.copy_from_slice(&bytes[start..start + 8]);
            u64::from_le_bytes(field)
        };
        let binding = read(8);
        let round = read(16);
        let until_ms = read(24);
        if binding == 0 {
            return Err(Malformed::ZeroBinding);
        }
        if round == 0 {
            return Err(Malformed::ZeroRound);
        }
        if until_ms == 0 {
            return Err(Malformed::ZeroDeadline);
        }
        Ok(Self {
            binding,
            round,
            until_ms,
            flags: bytes[5],
        })
    }

    pub fn encode(&self) -> [u8; LEN] {
        let mut bytes = [0; LEN];
        bytes[..4].copy_from_slice(&MAGIC);
        bytes[4] = VERSION;
        bytes[5] = self.flags;
        bytes[8..16].copy_from_slice(&self.binding.to_le_bytes());
        bytes[16..24].copy_from_slice(&self.round.to_le_bytes());
        bytes[24..32].copy_from_slice(&self.until_ms.to_le_bytes());
        bytes
    }

    /// A lossless numerical representation for a future pointer-free bridge.
    /// No bridge entry point is defined here. Never send u64 as a JS Number.
    pub fn words(&self) -> [u32; 8] {
        let bytes = self.encode();
        std::array::from_fn(|i| {
            let mut word = [0; 4];
            word.copy_from_slice(&bytes[i * 4..i * 4 + 4]);
            u32::from_le_bytes(word)
        })
    }

    pub fn from_words(words: [u32; 8]) -> Result<Self, Malformed> {
        let mut bytes = [0; LEN];
        for (chunk, word) in bytes.chunks_exact_mut(4).zip(words) {
            chunk.copy_from_slice(&word.to_le_bytes());
        }
        Self::decode(&bytes)
    }
}

fn observed_flags(report: &Report) -> u8 {
    let read = report.check(Capability::ProjectRead) == Check::Passed;
    let write = report.check(Capability::ProjectWrite) == Check::Passed;
    (u8::from(read) * OPENED) | (u8::from(write) * COMMITTED)
}

/// Opaque single-use local correlation. It never crosses the wire. A callback
/// belongs to the exact channel and round whose observed facts produced it.
///
/// ```compile_fail,E0382
/// use tianxuan_runtime_core::preview_wire::{Callback, Channel};
/// fn replay(c: &mut Channel, cb: Callback, data: &[u8]) {
///     let _ = c.accept(cb, data, 1);
///     let _ = c.accept(cb, data, 2);
/// }
/// ```
#[derive(Debug)]
#[must_use]
pub struct Callback(Arc<()>);

enum Delivery {
    Empty,
    Waiting(Arc<()>),
    Accepted,
}

/// Keeps the local authority and the callback identity separate from packet
/// data. The host assigns a fresh, non-identifying binding tag per app run,
/// fixture instance and authority epoch. A tag is not secret or sufficient.
pub struct Channel {
    source: Source,
    binding: NonZeroU64,
    round: u64,
    until_ms: u64,
    delivery: Delivery,
}

impl Channel {
    pub fn new(binding: NonZeroU64) -> Self {
        Self {
            source: Source::default(),
            binding,
            round: 0,
            until_ms: 0,
            delivery: Delivery::Empty,
        }
    }

    /// Start observing an already-scoped operation. No operation is launched.
    /// Supersede the current callback before checking the replacement window.
    pub fn begin(&mut self, now_ms: u64, until_ms: u64) -> Result<Round, Error> {
        self.delivery = Delivery::Empty;
        let token = self.source.begin(now_ms, until_ms)?;
        self.round = self.round.checked_add(1).ok_or(Error::RoundExhausted)?;
        self.until_ms = until_ms;
        Ok(token)
    }

    /// Only a real, current local observation can originate a packet. The
    /// ordinary route must be independently confirmed by the trusted owner.
    pub fn publish(
        &mut self,
        observation: Observation,
        route: Route,
        now_ms: u64,
    ) -> Result<(Callback, [u8; LEN]), Error> {
        self.source.publish(observation, route, now_ms)?;
        let report = self.source.current(now_ms)?.ok_or(Error::NoLiveReport)?;
        let frame = UntrustedFrame {
            binding: self.binding.get(),
            round: self.round,
            until_ms: self.until_ms,
            flags: observed_flags(report),
        };
        let id = Arc::new(());
        self.delivery = Delivery::Waiting(Arc::clone(&id));
        Ok((Callback(id), frame.encode()))
    }

    /// Compare transport data with the local round before exposing its existing
    /// report. A matching callback is spent even on malformed data. A foreign
    /// one is discarded before it can change a valid pending delivery or clock.
    pub fn accept(&mut self, callback: Callback, input: &[u8], now_ms: u64) -> Result<(), Error> {
        if !matches!(&self.delivery, Delivery::Waiting(id) if Arc::ptr_eq(id, &callback.0)) {
            return Err(Error::StaleCallback);
        }
        self.delivery = Delivery::Empty;
        let report = self.source.current(now_ms)?.ok_or(Error::NoLiveReport)?;
        let frame = UntrustedFrame::decode(input).map_err(Error::Malformed)?;
        if frame.binding != self.binding.get() {
            return Err(Error::BindingMismatch);
        }
        if frame.round != self.round {
            return Err(Error::RoundMismatch);
        }
        if frame.until_ms != self.until_ms {
            return Err(Error::DeadlineMismatch);
        }
        if frame.flags != observed_flags(report) {
            return Err(Error::EvidenceMismatch);
        }
        self.delivery = Delivery::Accepted;
        Ok(())
    }

    /// Return only the local report, never an object populated from bytes.
    /// Recheck the trusted clock on every display. Clear the UI on None/error.
    pub fn current(&mut self, now_ms: u64) -> Result<Option<&Report>, Error> {
        let found = self.source.current(now_ms);
        if !matches!(found, Ok(Some(_))) {
            self.delivery = Delivery::Empty;
        }
        let report = found?;
        Ok(if matches!(self.delivery, Delivery::Accepted) {
            report
        } else {
            None
        })
    }

    pub fn retire(&mut self, reason: Retired) {
        self.delivery = Delivery::Empty;
        self.source.retire(reason);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_numbers_cannot_wrap_or_continue_to_deliver() {
        let mut c = Channel::new(NonZeroU64::MIN);
        c.round = u64::MAX - 1;
        let observation = c.begin(0, 10).unwrap().observed(
            crate::preview_report::ReadEvent::Unobserved,
            crate::preview_report::WriteEvent::Unobserved,
        );
        let (cb, bytes) = c
            .publish(observation, Route::ConfirmedOrdinaryApplication, 0)
            .unwrap();
        assert_eq!(bytes[16..24], u64::MAX.to_le_bytes());
        assert_eq!(c.begin(1, 10).unwrap_err(), Error::RoundExhausted);
        assert_eq!(c.accept(cb, &bytes, 2), Err(Error::StaleCallback));
        assert_eq!(c.current(2), Ok(None));
        assert_eq!(c.begin(3, 10).unwrap_err(), Error::RoundExhausted);
    }
}
