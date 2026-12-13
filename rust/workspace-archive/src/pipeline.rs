//! Consume one local-archive import in order. The journal, stream verifier and
//! relocation set stay private until the corresponding host receipts succeed.
//! No I/O: the host must bind the central directory and byte streams to the same
//! sealed input and report all failures, closes, path checks and cancellations.
//!
//! A partially verified session has neither a relocation plan nor a raw journal.
//! ```compile_fail,E0599
//! use tianxuan_workspace_archive::pipeline::{Checking, Session};
//! fn premature(session: Session<Checking<'_>>) { let _ = session.plan(); }
//! ```
//! ```compile_fail,E0599
//! use tianxuan_workspace_archive::{pipeline::{Checking, Session}, transaction::ImportReceipt};
//! fn skip_crc(mut session: Session<Checking<'_>>) {
//!     session.record(ImportReceipt::TreeValidated { promoted_roots: 0 }).unwrap();
//! }
//! ```
//! Ignoring a failed EOF cannot resume the consumed session.
//! ```compile_fail,E0382
//! use tianxuan_workspace_archive::pipeline::{Checking, Session};
//! fn skip_failure(session: Session<Checking<'_>>) {
//!     let _ = session.end_file(0);
//!     let _ = session.archive_closed();
//! }
//! ```
//! Even complete checks do not replace a fresh stage-only destination check.
//! ```compile_fail,E0599
//! use tianxuan_workspace_archive::pipeline::{Checked, Session};
//! fn premature(session: Session<Checked>) { let _ = session.plan(); }
//! ```
use crate::entries::{zip_suffix, Entry, Plan, Rejected};
use crate::streams::{CompressedBytes, InputCounter, StreamError, Verifier};
use crate::transaction::{Import, ImportFailure, ImportPhase, ImportReceipt as Receipt, Thrown};
use crate::METADATA;
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Cause {
    Host(Thrown),
    Layout(Rejected),
    Stream(StreamError),
    InvalidReceipt,
    UnexpectedRoot,
}

/// No resumed operation or plan on error. Cleanup is symbolic; never blindly
/// execute it. Host errors refer to the exception actually observed.
#[derive(Debug, Eq, PartialEq)]
pub struct Halt {
    pub cause: Cause,
    pub rollback: ImportFailure,
}

fn halt(journal: Import, cause: Cause) -> Halt {
    let thrown = match cause {
        Cause::Host(actual) => actual,
        Cause::Layout(_) | Cause::Stream(_) => Thrown::InvalidArgument,
        Cause::InvalidReceipt | Cause::UnexpectedRoot => Thrown::InvalidState,
    };
    Halt {
        cause,
        rollback: journal.fail(thrown),
    }
}

#[must_use = "continue this session or report the host failure with abort()"]
pub struct Session<S> {
    journal: Import,
    state: S,
}

pub struct AwaitingStage<'a>(&'a str);
pub struct Receiving<'a>(&'a str, InputCounter);
pub struct Closed<'a>(&'a str, CompressedBytes);
pub struct Checking<'a>(Verifier<'a>);
pub struct Checked(Promotion);
pub struct Promotion {
    plan: Plan,
    remaining: BTreeSet<String>,
}

impl<S> Session<S> {
    pub fn abort(self, thrown: Thrown) -> Halt {
        halt(self.journal, Cause::Host(thrown))
    }

    fn note(mut self, event: Receipt) -> Result<Self, Halt> {
        if self.journal.record(event).is_err() {
            return Err(halt(self.journal, Cause::InvalidReceipt));
        }
        Ok(self)
    }

    fn with<T>(self, state: T) -> Session<T> {
        Session {
            journal: self.journal,
            state,
        }
    }
}

/// Take ownership of the journal just after the empty, canonical target check.
/// Reject the suffix before a private stage can exist, as in WorkspaceArchive.extract.
pub fn begin(journal: Import, file_name: &str) -> Result<Session<AwaitingStage<'_>>, Halt> {
    if journal.phase() != ImportPhase::EmptyTarget {
        return Err(halt(journal, Cause::InvalidReceipt));
    }
    if !zip_suffix(file_name) {
        return Err(halt(journal, Cause::Layout(Rejected::Extension)));
    }
    Ok(Session {
        journal,
        state: AwaitingStage(file_name),
    })
}

impl<'a> Session<AwaitingStage<'a>> {
    pub fn private_stage_created(self) -> Result<Session<Receiving<'a>>, Halt> {
        let session = self.note(Receipt::PrivateStageCreated)?;
        let name = session.state.0;
        Ok(session.with(Receiving(name, InputCounter::default())))
    }
}

impl<'a> Session<Receiving<'a>> {
    /// Positive read count before a private write, not a declared ZIP size.
    pub fn read(mut self, len: usize) -> Result<Self, Halt> {
        if let Err(error) = self.state.1.record_read(len) {
            return Err(halt(self.journal, Cause::Stream(error)));
        }
        Ok(self)
    }

    /// Report only after EOF and successful output and input close. A close
    /// failure goes to abort(), even if the final byte count was correct.
    pub fn input_closed(self) -> Result<Session<Closed<'a>>, Halt> {
        let Session {
            journal,
            state: Receiving(name, counter),
        } = self.note(Receipt::InputClosed)?;
        match counter.finish() {
            Ok(count) => Ok(Session {
                journal,
                state: Closed(name, count),
            }),
            Err(error) => Err(halt(journal, Cause::Stream(error))),
        }
    }
}

impl Session<Closed<'_>> {
    pub fn compressed_bytes(&self) -> u64 {
        self.state.1.get()
    }

    /// Use the same sealed input. A malformed container, invalid encoding or
    /// incomplete central directory is a host failure, never an empty archive.
    pub fn central_directory<'a>(
        self,
        comment: Option<&str>,
        entries: &'a [Entry<'a>],
    ) -> Result<Session<Checking<'a>>, Halt> {
        match Verifier::new(self.state.0, self.state.1, comment, entries) {
            Ok(verifier) => Ok(self.with(Checking(verifier))),
            Err(error) => Err(halt(self.journal, Cause::Layout(error))),
        }
    }
}

impl Session<Checking<'_>> {
    pub fn next_file(&self) -> Option<usize> {
        self.state.0.next_file()
    }

    pub fn verified_bytes(&self) -> u64 {
        self.state.0.verified_bytes()
    }

    pub fn push(mut self, index: usize, bytes: &[u8]) -> Result<Self, Halt> {
        if let Err(error) = self.state.0.push(index, bytes) {
            return Err(halt(self.journal, Cause::Stream(error)));
        }
        Ok(self)
    }

    /// Successful file EOF and closure, including zero-byte and filtered files.
    pub fn end_file(mut self, index: usize) -> Result<Self, Halt> {
        if let Err(error) = self.state.0.end_file(index) {
            return Err(halt(self.journal, Cause::Stream(error)));
        }
        Ok(self)
    }

    /// Report successful archive close and checks of the staged tree. No entry
    /// count or promotion receipt can be supplied by the caller in this state.
    pub fn archive_closed(self) -> Result<Session<Checked>, Halt> {
        let Session {
            journal,
            state: Checking(verifier),
        } = self;
        let plan = match verifier.finish() {
            Ok(plan) => plan,
            Err(error) => return Err(halt(journal, Cause::Stream(error))),
        };
        let mut remaining = BTreeSet::new();
        for path in plan
            .members
            .iter()
            .filter_map(|m| m.relative_path.as_deref())
        {
            let root = path.split_once('/').map_or(path, |(root, _)| root);
            if !remaining.contains(root) {
                remaining.insert(root.to_owned());
            }
        }
        let promoted_roots = remaining.len();
        Session {
            journal,
            state: Checked(Promotion { plan, remaining }),
        }
        .note(Receipt::TreeValidated { promoted_roots })
    }
}

impl Session<Checked> {
    /// Require the host's fresh target and cancellation checks before exposing
    /// even the checked plan. A changed target must call abort() instead.
    pub fn stage_only_target_rechecked(self) -> Result<Session<Promotion>, Halt> {
        let Session {
            journal,
            state: Checked(state),
        } = self.note(Receipt::StageOnlyTargetRechecked)?;
        Ok(Session { journal, state })
    }
}

impl Session<Promotion> {
    /// Descriptive layout, not authority to write. The host remains responsible
    /// for real path containment, links, no-replace moves and cancellation.
    pub fn plan(&self) -> &Plan {
        &self.state.plan
    }

    /// Distinct direct children, not central-directory members. Enumeration
    /// order here is not the Android file listing or rollback order.
    pub fn remaining_roots(&self) -> impl ExactSizeIterator<Item = &str> {
        self.state.remaining.iter().map(String::as_str)
    }

    /// Report each successful no-replace move exactly once, in actual host order.
    /// Never infer cleanup responsibility for unknown or failed moves.
    pub fn moved_without_replacement(mut self, root: &str) -> Result<Self, Halt> {
        if !self.state.remaining.remove(root) {
            return Err(halt(self.journal, Cause::UnexpectedRoot));
        }
        self.note(Receipt::ChildMovedWithoutReplacement {
            project_marker: root == METADATA,
        })
    }

    /// Return the installed journal only after all moves and stage removal.
    /// Registration still needs the manager's cancellation check, fresh marker,
    /// upsert and successful readback; this method performs none of them.
    pub fn stage_removed(self) -> Result<Import, Halt> {
        if !self.state.remaining.is_empty() {
            return Err(halt(self.journal, Cause::InvalidReceipt));
        }
        Ok(self.note(Receipt::StageRemoved)?.journal)
    }
}
