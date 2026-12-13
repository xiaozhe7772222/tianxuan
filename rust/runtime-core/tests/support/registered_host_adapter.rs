//! Tests-only bridge from an owner's current observations and borrowed, already
//! approved read-only handles to the receipt gate. No path lookup or grant.
//! The caller supplies all scope decisions and current-entry metadata.

use std::fs::Metadata;
use std::io::{self, ErrorKind};
use std::num::NonZeroU64;
use std::os::unix::fs::{FileExt, MetadataExt};
use tianxuan_runtime_core::chroot_probe::{
    gated_receipt::{Error, Gate, Read},
    Access, Handles, ObjectId, Registration, MAX_OS_RELEASE_BYTES,
};
use tianxuan_runtime_core::registered_target::{Generation, Object, Pair, Revision, Snapshot};

pub(super) struct Current {
    pub root: io::Result<Metadata>,
    pub release: io::Result<Metadata>,
}

/// The trusted owner only supplies Current while these handles are in scope.
/// Without it no descriptor is inspected. The gate checks the typed facts.
pub(super) struct Frame<'a> {
    pub generation: &'a Generation,
    pub serial: NonZeroU64,
    pub at_ms: u64,
    pub selection: Option<Registration<'a>>,
    pub access: Access<'a>,
    pub current: Option<Current>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stage {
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
    let Some(inode) = NonZeroU64::new(meta.ino()) else {
        return (Object::Unverified, None);
    };
    let id = ObjectId {
        device: meta.dev(),
        inode,
    };
    if meta.is_dir() {
        (Object::Directory(id), None)
    } else if meta.is_file() {
        (
            Object::File(id),
            Some(Revision {
                bytes: meta.len(),
                modified: (meta.mtime(), meta.mtime_nsec()),
                changed: (meta.ctime(), meta.ctime_nsec()),
            }),
        )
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
        if let Some(entries) = self.current {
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
pub(super) struct Reader<'r, 'f> {
    gate: Gate<'r>,
    held: Handles<'f>,
    closed: Option<Error>,
    reads: usize,
}

impl<'r, 'f> Reader<'r, 'f> {
    pub(super) fn bind(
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

    pub(super) fn read_calls(&self) -> usize {
        self.reads
    }

    pub(super) fn refresh<'a>(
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

        // Exactly one bounded positional read. Never use a path or advance the
        // caller's cursor. A short read is not a valid prefix.
        let mut data = [0; MAX_OS_RELEASE_BYTES];
        let size = before.revision.and_then(|r| usize::try_from(r.bytes).ok());
        let read = match size.and_then(|n| data.get_mut(..n)) {
            Some(buf) => {
                self.reads += 1;
                match self.held.os_release.read_at(buf, 0) {
                    Ok(n) if n == buf.len() => Read::Bytes(buf),
                    _ => Read::Unreadable,
                }
            }
            None => Read::Unreadable,
        };
        let (after, when) = observe(Stage::AfterRead).sample(&self.held);
        self.gate
            .accept(request.observed(after, when, read), delivery_ms())
    }

    pub(super) fn current<'a>(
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
}
