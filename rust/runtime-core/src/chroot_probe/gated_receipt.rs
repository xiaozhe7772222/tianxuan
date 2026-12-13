//! One gated display of the already registered distribution ID. No I/O, FD,
//! path, shell, callback invocation, clock, grant or device probe. Only the
//! trusted owner may pair observations with a request. No receipt is accepted
//! as input. A matching ID is NOT evidence of runtime entry or permission.

use super::{verify_release, Denied, Registration, Report, MAX_OS_RELEASE_BYTES};
use crate::registered_target::{
    Closed, Compared, Fault, Generation, Guard, Pending, Rejected, Slot, Snapshot, Stop,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    InvalidTarget(Closed),
    StaleRound,
    Expired,
    ClockRegressed,
}

/// The trusted owner's complete, bounded observation of the registered file,
/// never an ID field from a form. Empty bytes and failure are different facts.
pub enum Read<'a> {
    Bytes(&'a [u8]),
    Unreadable,
}

/// This ticket neither performs nor authorizes a read.
#[derive(Debug)]
#[must_use]
pub struct Request(Pending);

/// One local response. No status, JSON, raw bytes or ticket can be extracted
/// from this type. In particular, it cannot be relabeled for another request.
///
/// ```compile_fail,E0382
/// use tianxuan_runtime_core::chroot_probe::gated_receipt::{Gate,Response};
/// fn replay(gate: &mut Gate<'_>, response: Response<'_>) {
///     let _ = gate.accept(response, 1);
///     let _ = gate.accept(response, 2);
/// }
/// ```
#[must_use]
pub struct Response<'a> {
    pending: Pending,
    after: Snapshot<'a>,
    observed_ms: u64,
    read: Read<'a>,
}

impl Request {
    /// Bind this callback to its own post-observation snapshot. Neither the
    /// snapshot nor the data can be substituted at delivery. No copy or parse.
    pub fn observed<'a>(
        self,
        after: Snapshot<'a>,
        observed_ms: u64,
        read: Read<'a>,
    ) -> Response<'a> {
        Response {
            pending: self.0,
            after,
            observed_ms,
            read,
        }
    }
}

struct Prepared {
    compared: Compared,
    json: String,
    matched: bool,
}

/// For one metadata-only notice, never a runtime capability or grant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdState {
    Unknown,
    Expired,
    Revoked,
    WrongSelection,
    Matched,
}

/// A borrowed display decision. No identity, receipt text, backend or action
/// is exposed. A copied state or code is not fresh evidence or valid input.
#[must_use]
pub struct IdPresentation<'g>(Result<Option<&'g Prepared>, Error>);

impl IdPresentation<'_> {
    pub fn scope(&self) -> &'static str {
        super::CAPABILITY
    }

    pub fn state(&self) -> IdState {
        match self.0 {
            Ok(Some(item)) if item.matched => IdState::Matched,
            Err(Error::Expired) => IdState::Expired,
            Err(Error::InvalidTarget(Closed::Revoked)) => IdState::Revoked,
            Err(Error::InvalidTarget(
                Closed::DifferentSelection
                | Closed::Stopped(Stop::TargetReplaced)
                | Closed::Object(Slot::SelectedRoot | Slot::SelectedRelease, Fault::DifferentObject),
            )) => IdState::WrongSelection,
            // Missing or denied content, grant drift and clock faults do not
            // establish a specific reason, user revocation or a selected ID.
            _ => IdState::Unknown,
        }
    }

    pub fn code(&self) -> &'static str {
        match self.state() {
            IdState::Unknown => "unknown",
            IdState::Expired => "expired",
            IdState::Revoked => "revoked",
            IdState::WrongSelection => "wrong_selection",
            IdState::Matched => "matched",
        }
    }
}

/// One generation and one exclusive deadline in trusted monotonic milliseconds.
/// Never reuse it to move a result across process, registration or authority
/// lifetimes. The caller clears old UI on begin, stop, expiry or invalidation.
pub struct Gate<'a> {
    guard: Guard<'a>,
    registration: Registration<'a>,
    last_ms: u64,
    until_ms: u64,
    ended: Option<Error>,
    prepared: Option<Prepared>,
}

impl<'a> Gate<'a> {
    pub fn bind(
        registration: Registration<'a>,
        generation: &Generation,
        baseline: &Snapshot<'_>,
        now_ms: u64,
        until_ms: u64,
    ) -> Result<Self, Error> {
        let guard =
            Guard::bind(registration, generation, baseline).map_err(Error::InvalidTarget)?;
        if now_ms >= until_ms {
            return Err(Error::Expired);
        }
        Ok(Self {
            guard,
            registration,
            last_ms: now_ms,
            until_ms,
            ended: None,
            prepared: None,
        })
    }

    fn invalidate(&mut self, reason: Error) -> Error {
        self.prepared = None;
        *self.ended.get_or_insert(reason)
    }

    fn tick(&mut self, now_ms: u64) -> Result<(), Error> {
        let why = if now_ms < self.last_ms {
            Error::ClockRegressed
        } else if now_ms >= self.until_ms {
            Error::Expired
        } else {
            self.last_ms = now_ms;
            return Ok(());
        };
        self.guard.stop(Stop::Expired);
        Err(self.invalidate(why))
    }

    fn checked<T>(&mut self, target: Result<T, Rejected>, now_ms: u64) -> Result<T, Error> {
        if let Some(reason) = self.ended {
            return Err(reason);
        }
        // A foreign callback owns neither this clock nor this target.
        match target {
            Err(Rejected::StaleRound) => Err(Error::StaleRound),
            Err(Rejected::Closed(why)) => Err(self.invalidate(Error::InvalidTarget(why))),
            Ok(value) => {
                self.tick(now_ms)?;
                Ok(value)
            }
        }
    }

    /// Start a new comparison, invalidating the previous display immediately.
    /// On cancellation drop the request or response. Never replay old bytes.
    pub fn begin(&mut self, before: &Snapshot<'_>, now_ms: u64) -> Result<Request, Error> {
        self.prepared = None;
        let result = self.guard.begin(before).map_err(Rejected::Closed);
        self.checked(result, now_ms).map(Request)
    }

    /// A successful return means "processed", not "supported". A valid current
    /// target may yield a missing or denied receipt. No input bytes are retained.
    ///
    /// ```compile_fail,E0308
    /// use tianxuan_runtime_core::chroot_probe::{gated_receipt::Gate,Report};
    /// fn detached(gate: &mut Gate<'_>, old: Report<'_>) {
    ///     let _ = gate.accept(old, 1);
    /// }
    /// ```
    pub fn accept(&mut self, response: Response<'_>, delivered_ms: u64) -> Result<(), Error> {
        let target = self.guard.finish(response.pending, &response.after);
        let compared = self.checked(target, response.observed_ms)?;
        self.tick(delivered_ms)?;
        let Some(revision) = response.after.revision else {
            return Err(self.invalidate(Error::InvalidTarget(Closed::RevisionMissing)));
        };
        let report = match response.read {
            Read::Unreadable => Report::Denied(Denied::Unreadable),
            Read::Bytes(data) if data.len() > MAX_OS_RELEASE_BYTES => {
                Report::Denied(Denied::Oversized)
            }
            Read::Bytes(data) if data.len() as u64 != revision.bytes => {
                Report::Denied(Denied::Unreadable)
            }
            Read::Bytes(data) => verify_release(self.registration, data),
        };
        self.prepared = Some(Prepared {
            compared,
            json: report.receipt_json(),
            matched: matches!(report, Report::Supported(_)),
        });
        Ok(())
    }

    /// Feed independent host changes even when a request is pending or a stale
    /// callback was discarded. The gate cannot monitor host events on its own.
    pub fn observe(&mut self, sample: &Snapshot<'_>, now_ms: u64) -> Result<(), Error> {
        let result = self.guard.observe(sample).map_err(Rejected::Closed);
        self.checked(result, now_ms)
    }

    /// Recheck the current entry, held objects, epoch, revision, serial and time
    /// on every display. None means "clear", not a denial. A detached copy of
    /// this text carries no freshness, origin, or authority. Do not cache it.
    ///
    /// ```compile_fail,E0499
    /// use tianxuan_runtime_core::chroot_probe::gated_receipt::Gate;
    /// use tianxuan_runtime_core::registered_target::{Snapshot,Stop};
    /// fn use_after_stop(gate: &mut Gate<'_>, now: &Snapshot<'_>) {
    ///     let text = gate.current(now, 3).unwrap().unwrap();
    ///     gate.stop(Stop::Disposed);
    ///     let _ = text.len();
    /// }
    /// ```
    pub fn current(&mut self, now: &Snapshot<'_>, now_ms: u64) -> Result<Option<&str>, Error> {
        self.recheck(now, now_ms)
            .map(|entry| entry.map(|item| item.json.as_str()))
    }

    /// Alternative to current, not a second view of the same snapshot. Each
    /// call consumes a new serial. Drop the notice on refresh or host changes.
    /// The observation source must still be the trusted, current owner.
    ///
    /// ```compile_fail,E0499
    /// use tianxuan_runtime_core::chroot_probe::gated_receipt::Gate;
    /// use tianxuan_runtime_core::registered_target::{Snapshot,Stop};
    /// fn reuse(gate: &mut Gate<'_>, now: &Snapshot<'_>) {
    ///     let notice = gate.presentation(now, 12);
    ///     gate.stop(Stop::Disposed);
    ///     let _ = notice.state();
    /// }
    /// ```
    pub fn presentation(&mut self, now: &Snapshot<'_>, now_ms: u64) -> IdPresentation<'_> {
        IdPresentation(self.recheck(now, now_ms))
    }

    fn recheck(&mut self, now: &Snapshot<'_>, now_ms: u64) -> Result<Option<&Prepared>, Error> {
        let result = match &self.prepared {
            Some(item) => self.guard.recheck(&item.compared, now),
            None => self.guard.observe(now).map_err(Rejected::Closed),
        };
        self.checked(result, now_ms)?;
        Ok(self.prepared.as_ref())
    }

    pub fn stop(&mut self, reason: Stop) {
        self.guard.stop(reason);
        self.invalidate(match reason {
            Stop::Expired => Error::Expired,
            other => Error::InvalidTarget(Closed::Stopped(other)),
        });
    }
}
