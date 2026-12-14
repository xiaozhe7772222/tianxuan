//! Pure consistency checks for ONE explicitly registered metadata target.
//! No I/O, paths, report ingestion, permission requests, grants or probes.
//! Matching supplied observations cannot authenticate their source or prove
//! containment, current readability, guest entry, or overall runtime health.

use crate::chroot_probe::{Access, ObjectId, Registration, MAX_OS_RELEASE_BYTES};
use std::{
    num::NonZeroU64,
    sync::{Arc, OnceLock},
};

/// The trusted owner uses a fresh allocation for each registration, target
/// lifetime or namespace. A same-name replacement must not inherit this value.
/// Only one matching bind attempt is accepted, even if that attempt fails.
#[derive(Default)]
pub struct Generation {
    id: Arc<()>,
    bound: OnceLock<()>,
}

/// Directory/File mean independently established, live, in-scope objects.
/// Unknown containment or liveness must be Unverified, not a guessed object ID.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Object {
    Unverified,
    Missing,
    Indirect,
    Other,
    Directory(ObjectId),
    File(ObjectId),
}

/// A retained object can stay alive after the selected entry was replaced.
/// The second observation must not be copied from the first or the registry.
#[derive(Clone, Copy)]
pub struct Pair {
    pub retained: Object,
    pub selected: Object,
}

/// Same five file metadata fields as the existing probe, not a content hash.
/// Time pairs are signed seconds, then nanoseconds within that second.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Revision {
    pub bytes: u64,
    pub modified: (i64, i64),
    pub changed: (i64, i64),
}

/// One independent, serialized host observation. Serial numbers increase for
/// the lifetime of a generation; they are not timestamps or authority tokens.
#[derive(Clone, Copy)]
pub struct Snapshot<'a> {
    pub generation: &'a Generation,
    pub serial: NonZeroU64,
    pub selection: Option<Registration<'a>>,
    pub access: Access<'a>,
    pub rootfs: Pair,
    pub release: Pair,
    /// None unless the host established a coherent release-file revision.
    /// In particular, never choose one side of conflicting observations.
    pub revision: Option<Revision>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    RetainedRoot,
    SelectedRoot,
    RetainedRelease,
    SelectedRelease,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    Unverified,
    Missing,
    Indirect,
    WrongKind,
    DifferentObject,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    Restarted,
    Unregistered,
    TargetReplaced,
    AuthorityChanged,
    NamespaceChanged,
    StorageCleanup,
    Expired,
    Disposed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Closed {
    Stopped(Stop),
    GenerationChanged,
    GenerationConsumed,
    ReplayedSnapshot,
    NoSelection,
    DifferentSelection,
    Checking,
    Denied,
    Revoked,
    OtherBackend,
    DifferentGrant,
    EpochChanged,
    Object(Slot, Fault),
    RevisionMissing,
    RevisionInvalid,
    RevisionChanged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rejected {
    Closed(Closed),
    StaleRound,
}

fn compare_object(slot: Slot, actual: Object, expected: Object) -> Result<(), Closed> {
    if actual == expected {
        return Ok(());
    }
    let fault = match (actual, expected) {
        (Object::Unverified, _) => Fault::Unverified,
        (Object::Missing, _) => Fault::Missing,
        (Object::Indirect, _) => Fault::Indirect,
        (Object::Directory(_), Object::Directory(_)) | (Object::File(_), Object::File(_)) => {
            Fault::DifferentObject
        }
        _ => Fault::WrongKind,
    };
    Err(Closed::Object(slot, fault))
}

impl Snapshot<'_> {
    fn compare(
        &self,
        expected: Registration<'_>,
        previous_epoch: Option<NonZeroU64>,
    ) -> Result<(NonZeroU64, Revision), Closed> {
        if self.selection.ok_or(Closed::NoSelection)? != expected {
            return Err(Closed::DifferentSelection);
        }
        let epoch = match self.access {
            Access::Checking => return Err(Closed::Checking),
            Access::Denied => return Err(Closed::Denied),
            Access::Revoked => return Err(Closed::Revoked),
            Access::OtherBackend => return Err(Closed::OtherBackend),
            Access::RegisteredChrootRead {
                registration,
                epoch,
            } => {
                if registration != expected {
                    return Err(Closed::DifferentGrant);
                }
                epoch
            }
        };
        if previous_epoch.is_some_and(|previous| previous != epoch) {
            return Err(Closed::EpochChanged);
        }
        let root = Object::Directory(expected.rootfs());
        let file = Object::File(expected.release());
        compare_object(Slot::RetainedRoot, self.rootfs.retained, root)?;
        compare_object(Slot::SelectedRoot, self.rootfs.selected, root)?;
        compare_object(Slot::RetainedRelease, self.release.retained, file)?;
        compare_object(Slot::SelectedRelease, self.release.selected, file)?;
        let revision = self.revision.ok_or(Closed::RevisionMissing)?;
        if revision.bytes > MAX_OS_RELEASE_BYTES as u64
            || !(0..1_000_000_000).contains(&revision.modified.1)
            || !(0..1_000_000_000).contains(&revision.changed.1)
        {
            return Err(Closed::RevisionInvalid);
        }
        Ok((epoch, revision))
    }
}

enum State {
    Idle,
    Tracking(Arc<()>),
    Closed(Closed),
}

/// A local, one-use callback identity. Drop it on failure or cancellation.
/// A detached report, JSON receipt, label or object number cannot replace it.
///
/// ```compile_fail,E0382
/// use tianxuan_runtime_core::registered_target::{Guard,Pending,Snapshot};
/// fn replay(g: &mut Guard<'_>, p: Pending, s: &Snapshot<'_>) {
///     let _ = g.finish(p, s);
///     let _ = g.finish(p, s);
/// }
/// ```
#[derive(Debug)]
#[must_use]
pub struct Pending(Arc<()>);

/// Correlation only. Recheck against a fresh snapshot before every use.
/// This does not contain, validate or confer a successful probe result.
#[derive(Debug)]
#[must_use]
pub struct Compared(Arc<()>);

/// One owner, one target lifetime. A mismatch closes this guard permanently.
/// A fresh guard requires a fresh independent baseline, never old callbacks.
pub struct Guard<'a> {
    registration: Registration<'a>,
    generation: Arc<()>,
    serial: NonZeroU64,
    epoch: NonZeroU64,
    revision: Revision,
    state: State,
}

impl<'a> Guard<'a> {
    pub fn bind(
        registration: Registration<'a>,
        generation: &Generation,
        now: &Snapshot<'_>,
    ) -> Result<Self, Closed> {
        if !Arc::ptr_eq(&generation.id, &now.generation.id) {
            return Err(Closed::GenerationChanged);
        }
        // Claim exactly once, even when this baseline is invalid. A restored
        // label or matching old snapshot cannot rebind a closed lifetime.
        generation
            .bound
            .set(())
            .map_err(|_| Closed::GenerationConsumed)?;
        let (epoch, revision) = now.compare(registration, None)?;
        Ok(Self {
            registration,
            generation: Arc::clone(&generation.id),
            serial: now.serial,
            epoch,
            revision,
            state: State::Idle,
        })
    }

    /// Feed observed changes even when no callback is pending. Never restore a
    /// retired instance by sending its former snapshot or a new grant.
    pub fn observe(&mut self, now: &Snapshot<'_>) -> Result<(), Closed> {
        if let State::Closed(reason) = self.state {
            return Err(reason);
        }
        let reason = if !Arc::ptr_eq(&self.generation, &now.generation.id) {
            Closed::GenerationChanged
        } else if now.serial <= self.serial {
            Closed::ReplayedSnapshot
        } else {
            match now.compare(self.registration, Some(self.epoch)) {
                Err(reason) => reason,
                Ok((_, revision)) if revision != self.revision => Closed::RevisionChanged,
                Ok(_) => {
                    self.serial = now.serial;
                    return Ok(());
                }
            }
        };
        self.state = State::Closed(reason);
        Err(reason)
    }

    /// Invalidate the previous comparison before accepting a new callback.
    pub fn begin(&mut self, now: &Snapshot<'_>) -> Result<Pending, Closed> {
        self.observe(now)?;
        let id = Arc::new(());
        self.state = State::Tracking(Arc::clone(&id));
        Ok(Pending(id))
    }

    fn check(&mut self, id: &Arc<()>, now: &Snapshot<'_>) -> Result<(), Rejected> {
        match &self.state {
            State::Closed(why) => Err(Rejected::Closed(*why)),
            State::Tracking(current) if Arc::ptr_eq(current, id) => {
                self.observe(now).map_err(Rejected::Closed)
            }
            _ => Err(Rejected::StaleRound),
        }
    }

    /// An unrelated or superseded callback cannot affect the live observation
    /// sequence. Independent host changes must also go through observe/stop.
    pub fn finish(&mut self, pending: Pending, now: &Snapshot<'_>) -> Result<Compared, Rejected> {
        self.check(&pending.0, now)?;
        Ok(Compared(pending.0))
    }

    pub fn recheck(&mut self, compared: &Compared, now: &Snapshot<'_>) -> Result<(), Rejected> {
        self.check(&compared.0, now)
    }

    /// Idempotent local invalidation, not an instruction to change the host.
    pub fn stop(&mut self, reason: Stop) {
        if !matches!(self.state, State::Closed(_)) {
            self.state = State::Closed(Closed::Stopped(reason));
        }
    }
}
