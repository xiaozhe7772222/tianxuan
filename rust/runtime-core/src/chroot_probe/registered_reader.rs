//! Synchronous Linux/Android adapter for one registered release ID.
//!
//! The trusted owner already holds both read-only handles, validates containment
//! and source in the current namespace, and serializes changes during each
//! observation. No path, FD number, arbitrary bytes, receipt or command input.
//! This module cannot authenticate the owner, grant access or enter a guest.
//! A valid receipt says nothing about other runtime or directory attributes.

use super::{
    gated_receipt::{Error, Gate, Read},
    unix::{object_id, read_once, revision},
    Access, Handles, Registration, ReleaseSource, MAX_OS_RELEASE_BYTES,
};
use crate::registered_target::{Generation, Object, Pair, Revision, Snapshot, Stop};
use std::fs::Metadata;
use std::io::{self, ErrorKind};
use std::num::NonZeroU64;
use std::os::unix::fs::MetadataExt;

/// Independent, fresh metadata for the two selected entries, never copied
/// from the retained handles. Do not follow unverified links. The source is
/// the actual entry the owner observed, not a default from the registration.
pub struct Current {
    pub source: ReleaseSource,
    pub root: io::Result<Metadata>,
    pub release: io::Result<Metadata>,
}

/// The owner provides a strictly increasing serial and a monotonic timestamp
/// in the deadline's clock domain. Supply no current entries if scope, source
/// or provenance is uncertain. The adapter neither discovers nor grants them.
pub struct Frame<'a> {
    pub generation: &'a Generation,
    pub serial: NonZeroU64,
    pub at_ms: u64,
    pub selection: Option<Registration<'a>>,
    pub access: Access<'a>,
    pub current: Option<Current>,
}

/// Each stage requires a new independent observation, even at equal times.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Begin,
    BeforeRead,
    AfterRead,
}

fn identify(result: io::Result<Metadata>) -> (Object, Option<Revision>) {
    let meta = match result {
        Ok(meta) => meta,
        Err(e) if e.kind() == ErrorKind::NotFound => return (Object::Missing, None),
        Err(_) => return (Object::Unverified, None),
    };
    if meta.nlink() == 0 {
        return (Object::Missing, None);
    }
    if meta.is_symlink() {
        return (Object::Indirect, None);
    }
    let Some(id) = object_id(&meta) else {
        return (Object::Unverified, None);
    };
    if meta.is_dir() {
        (Object::Directory(id), None)
    } else if meta.is_file() {
        (Object::File(id), Some(revision(&meta)))
    } else {
        (Object::Other, None)
    }
}

impl<'a> Frame<'a> {
    fn sample(self, held: &Handles<'_>) -> (Snapshot<'a>, u64) {
        let unknown = Pair {
            retained: Object::Unverified,
            selected: Object::Unverified,
        };
        let mut snapshot = Snapshot {
            generation: self.generation,
            serial: self.serial,
            selection: self.selection,
            access: self.access,
            rootfs: unknown,
            release: unknown,
            revision: None,
        };
        // Do not inspect held handles for absent or contradictory scope.
        // Gate independently checks the registration, generation, epoch,
        // serial, deadline, objects and version before any content read.
        let entries = self.current.filter(|entries| {
            matches!(self.access, Access::RegisteredChrootRead { registration, .. }
                if self.selection == Some(registration)
                    && registration.source() == entries.source)
        });
        if let Some(entries) = entries {
            snapshot.rootfs = Pair {
                retained: identify(held.directory.metadata()).0,
                selected: identify(entries.root).0,
            };
            let (retained, before) = identify(held.os_release.metadata());
            let (selected, current) = identify(entries.release);
            snapshot.release = Pair { retained, selected };
            if retained == selected && before == current {
                snapshot.revision = before;
            }
        }
        (snapshot, self.at_ms)
    }
}

/// The owner keeps one fixed pair alive. This synchronous adapter has no way
/// to import a ticket or a response from outside its own refresh.
pub struct Reader<'r, 'f> {
    gate: Gate<'r>,
    held: Handles<'f>,
    closed: Option<Error>,
    reads: usize,
}

impl<'r, 'f> Reader<'r, 'f> {
    /// Bind exactly one fresh generation to independently expected objects.
    /// The owner keeps the same preselected pair alive for this reader.
    pub fn bind(
        registration: Registration<'r>,
        generation: &Generation,
        held: Handles<'f>,
        baseline: Frame<'_>,
        until_ms: u64,
    ) -> Result<Self, Error> {
        let (snapshot, now) = baseline.sample(&held);
        let gate = Gate::bind(registration, generation, &snapshot, now, until_ms)?;
        Ok(Self {
            gate,
            held,
            closed: None,
            reads: 0,
        })
    }

    /// Saturating diagnostic count of bounded content-read attempts only.
    /// This is not evidence of a successful read or of kernel syscall counts.
    pub fn read_calls(&self) -> usize {
        self.reads
    }

    /// Clear prior display on entry. Ok means processed, not supported.
    /// The owner must recheck before display and stop on external changes.
    pub fn refresh<'a>(
        &mut self,
        mut observe: impl FnMut(Stage) -> Frame<'a>,
        delivery_ms: impl FnOnce() -> u64,
    ) -> Result<(), Error> {
        if let Some(reason) = self.closed {
            return Err(reason);
        }
        let result = self.attempt(&mut observe, delivery_ms);
        // No additional owner callbacks or reads after an invalidation.
        self.closed = result.err();
        result
    }

    fn attempt<'a>(
        &mut self,
        observe: &mut impl FnMut(Stage) -> Frame<'a>,
        delivery_ms: impl FnOnce() -> u64,
    ) -> Result<(), Error> {
        let (start, when) = observe(Stage::Begin).sample(&self.held);
        let request = self.gate.begin(&start, when)?;
        let (before, when) = observe(Stage::BeforeRead).sample(&self.held);
        self.gate.observe(&before, when)?;

        let mut data = [0; MAX_OS_RELEASE_BYTES];
        let read = if let Some(version) = before.revision {
            self.reads = self.reads.saturating_add(1);
            match read_once(self.held.os_release, version.bytes, &mut data) {
                Ok(bytes) => Read::Bytes(bytes),
                Err(_) => Read::Unreadable,
            }
        } else {
            // The gate normally rejects a missing revision before this point.
            Read::Unreadable
        };
        let (after, when) = observe(Stage::AfterRead).sample(&self.held);
        self.gate
            .accept(request.observed(after, when, read), delivery_ms())
    }

    /// Borrow only a freshly rechecked v1 receipt. Clear on None or error;
    /// never reuse a detached copy. Does not read file contents again.
    pub fn current<'a>(
        &mut self,
        inspect: impl FnOnce() -> Frame<'a>,
    ) -> Result<Option<&str>, Error> {
        if let Some(reason) = self.closed {
            return Err(reason);
        }
        let (snapshot, now) = inspect().sample(&self.held);
        let result = self.gate.current(&snapshot, now);
        if let Err(reason) = result {
            self.closed = Some(reason);
        }
        result
    }

    /// Retire this reader on any unobserved change, suspension or disposal.
    /// Does not change authority or close the owner's files.
    ///
    /// ```compile_fail,E0382
    /// use tianxuan_runtime_core::chroot_probe::registered_reader::Reader;
    /// use tianxuan_runtime_core::registered_target::Stop;
    /// fn reuse(mut reader: Reader<'_, '_>) {
    ///     reader.stop(Stop::Disposed);
    ///     let _ = reader.current(|| panic!());
    /// }
    /// ```
    pub fn stop(mut self, why: Stop) {
        self.gate.stop(why);
    }
}
