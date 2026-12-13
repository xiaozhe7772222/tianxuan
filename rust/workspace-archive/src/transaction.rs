//! Pure v0.46.0 local-ZIP transaction journal. Events are *successful* host receipts,
//! never instructions to operate on a path. Cleanup traces describe the original
//! attempt order, not confirmed deletions, permission to delete or a recovery script.
//! No I/O, archive parsing, Android API, user identifiers, names, paths or credentials.
use crate::entries::MAX_ENTRIES;

/// Classify the exception that actually escaped, not a pending cancellation request.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Failure {
    RethrowCancellation,
    AndroidIo,
}

/// Distinguish the observed throwable from its public AppResult classification.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Thrown {
    CancellationException,
    InvalidArgument,
    InvalidState,
    IoException,
    Other,
}

impl Thrown {
    pub const fn classify(self) -> Failure {
        match self {
            Self::CancellationException => Failure::RethrowCancellation,
            Self::InvalidArgument | Self::InvalidState | Self::IoException | Self::Other => {
                Failure::AndroidIo
            }
        }
    }
}

/// Symbolic attempts only. Indexes are zero-based receipt ordinals within one operation.
/// A production executor would still have to check resource identity and ownership.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Cleanup {
    MarkerTempFinally,
    PromotedChild(usize),
    ProjectMarker,
    ImportStage,
    CreatedDirectoryOnlyIfEmpty(usize),
    RequestRemovalOfNewDocument,
    ExportTemp,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CleanupErrorPolicy {
    SuppressOnPrimary,
    MayReplacePrimary,
    IgnoreRequestFailure,
}

impl Cleanup {
    pub const fn error_policy(self) -> CleanupErrorPolicy {
        match self {
            Self::MarkerTempFinally | Self::ExportTemp => CleanupErrorPolicy::MayReplacePrimary,
            Self::RequestRemovalOfNewDocument => CleanupErrorPolicy::IgnoreRequestFailure,
            Self::PromotedChild(_)
            | Self::ProjectMarker
            | Self::ImportStage
            | Self::CreatedDirectoryOnlyIfEmpty(_) => CleanupErrorPolicy::SuppressOnPrimary,
        }
    }
}

/// Only a proven absent, canonical, internal registration may be replaced.
/// A live, shared, noncanonical or uncertain association belongs in Blocked.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PriorAlias {
    Free,
    MissingCanonicalPrivate,
    Blocked,
}

/// Facts reported by the host for an existing alias. Uncertain checks must not be true.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AliasProbe {
    pub inside_private_root: bool,
    pub canonical_equals_absolute: bool,
    pub absence_confirmed_without_following_links: bool,
}

impl PriorAlias {
    pub const fn from_probe(existing: Option<AliasProbe>) -> Self {
        match existing {
            None => Self::Free,
            Some(p)
                if p.inside_private_root
                    && p.canonical_equals_absolute
                    && p.absence_confirmed_without_following_links =>
            {
                Self::MissingCanonicalPrivate
            }
            Some(_) => Self::Blocked,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Target {
    Preexisting,
    New,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ImportPhase {
    Preparing,
    EmptyTarget,
    StagingInput,
    CheckingTree,
    TreeChecked,
    Promoting,
    Installed,
    WritingMarker,
    MarkerTemp,
    MarkerReplaced,
    AwaitingUpsert,
    Committed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ImportReceipt {
    CreatedDirectory,
    EmptyCanonicalTargetChecked,
    PrivateStageCreated,
    InputClosed,
    TreeValidated { promoted_roots: usize },
    StageOnlyTargetRechecked,
    ChildMovedWithoutReplacement { project_marker: bool },
    StageRemoved,
    CancellationCheckedAndCommitEntered,
    MarkerTempCreated,
    MarkerAtomicallyReplaced,
    MarkerFinallyReturned,
    RoomUpsertReturned,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Registration {
    pub owns_directory: bool,
    pub replaced_stale_alias: bool,
}

#[derive(Debug, Eq, PartialEq)]
pub struct ImportFailure {
    pub phase: ImportPhase,
    pub failure: Failure,
    /// Some means the upsert already returned. A failed readback does not undo it.
    pub committed: Option<Registration>,
    pub cleanup: Vec<Cleanup>,
    /// True only for a newly published marker whose writer's finally block threw
    /// before the manager could include it in installed.distinct().
    pub possible_unenlisted_marker: bool,
}

#[must_use = "finish or report the failure while the receipts are still available"]
pub struct Import {
    phase: ImportPhase,
    alias: PriorAlias,
    target: Target,
    created: usize,
    expected: usize,
    moved: usize,
    marker_at: Option<usize>,
}

impl Import {
    pub fn new(alias: PriorAlias, target: Target) -> Self {
        Self {
            phase: ImportPhase::Preparing,
            alias,
            target,
            created: 0,
            expected: 0,
            moved: 0,
            marker_at: None,
        }
    }

    pub const fn phase(&self) -> ImportPhase {
        self.phase
    }

    /// A cancellation request is not itself an exception inside withContext(NonCancellable).
    pub const fn masks_caller_cancellation(&self) -> bool {
        matches!(
            self.phase,
            ImportPhase::WritingMarker
                | ImportPhase::MarkerTemp
                | ImportPhase::MarkerReplaced
                | ImportPhase::AwaitingUpsert
        )
    }

    /// Report an operation only after it returns. Invalid transitions leave receipts
    /// unchanged, so a failed operation can still be accounted for with fail().
    pub fn record(&mut self, event: ImportReceipt) -> Result<(), ImportPhase> {
        use ImportPhase as P;
        use ImportReceipt as E;
        if self.alias == PriorAlias::Blocked {
            return Err(self.phase);
        }
        self.phase = match (self.phase, event) {
            (P::Preparing, E::CreatedDirectory) if self.target == Target::New => {
                self.created = self.created.checked_add(1).ok_or(self.phase)?;
                P::Preparing
            }
            (P::Preparing, E::EmptyCanonicalTargetChecked)
                if self.target == Target::Preexisting || self.created != 0 =>
            {
                P::EmptyTarget
            }
            (P::EmptyTarget, E::PrivateStageCreated) => P::StagingInput,
            (P::StagingInput, E::InputClosed) => P::CheckingTree,
            (P::CheckingTree, E::TreeValidated { promoted_roots })
                if promoted_roots <= MAX_ENTRIES =>
            {
                self.expected = promoted_roots;
                P::TreeChecked
            }
            (P::TreeChecked, E::StageOnlyTargetRechecked) => P::Promoting,
            (P::Promoting, E::ChildMovedWithoutReplacement { project_marker })
                if self.moved < self.expected && (!project_marker || self.marker_at.is_none()) =>
            {
                if project_marker {
                    self.marker_at = Some(self.moved);
                }
                self.moved += 1;
                P::Promoting
            }
            (P::Promoting, E::StageRemoved) if self.moved == self.expected => P::Installed,
            (P::Installed, E::CancellationCheckedAndCommitEntered) => P::WritingMarker,
            (P::WritingMarker, E::MarkerTempCreated) => P::MarkerTemp,
            (P::MarkerTemp, E::MarkerAtomicallyReplaced) => P::MarkerReplaced,
            (P::MarkerReplaced, E::MarkerFinallyReturned) => P::AwaitingUpsert,
            (P::AwaitingUpsert, E::RoomUpsertReturned) => P::Committed,
            _ => return Err(self.phase),
        };
        Ok(())
    }

    /// Only after successful readback of the committed project. No earlier phase confers ownership.
    pub fn readback_succeeded(self) -> Result<Registration, ImportPhase> {
        self.registration().ok_or(self.phase)
    }

    fn registration(&self) -> Option<Registration> {
        (self.phase == ImportPhase::Committed).then_some(Registration {
            owns_directory: self.target == Target::New,
            replaced_stale_alias: self.alias == PriorAlias::MissingCanonicalPrivate,
        })
    }

    fn child(&self, index: usize) -> Cleanup {
        if self.marker_at == Some(index) {
            Cleanup::ProjectMarker
        } else {
            Cleanup::PromotedChild(index)
        }
    }

    /// Describe cleanup attempts in source order, assuming no intervening cleanup exception.
    /// A stage-removal failure is reported *before* StageRemoved, so stage cleanup is retried.
    pub fn fail(self, thrown: Thrown) -> ImportFailure {
        use ImportPhase as P;
        let mut cleanup = Vec::new();
        match self.phase {
            P::Preparing | P::EmptyTarget | P::Committed => {}
            P::StagingInput | P::CheckingTree | P::TreeChecked | P::Promoting => {
                // WorkspaceArchive.extract owns the partial promotion until it returns.
                cleanup.extend((0..self.moved).rev().map(|i| self.child(i)));
                cleanup.push(Cleanup::ImportStage);
            }
            P::Installed
            | P::WritingMarker
            | P::MarkerTemp
            | P::MarkerReplaced
            | P::AwaitingUpsert => {
                // WorkspaceProjectIndex.writeMarker's finally precedes the outer catch.
                if self.phase == P::MarkerTemp {
                    cleanup.push(Cleanup::MarkerTempFinally);
                }
                // WorkspaceManager uses installed.distinct() in insertion order, not reversed.
                cleanup.extend((0..self.moved).map(|i| self.child(i)));
                if self.phase == P::AwaitingUpsert && self.marker_at.is_none() {
                    cleanup.push(Cleanup::ProjectMarker);
                }
            }
        }
        if self.phase != P::Committed {
            cleanup.extend(
                (0..self.created)
                    .rev()
                    .map(Cleanup::CreatedDirectoryOnlyIfEmpty),
            );
        }
        ImportFailure {
            phase: self.phase,
            failure: thrown.classify(),
            committed: self.registration(),
            cleanup,
            possible_unenlisted_marker: self.phase == P::MarkerReplaced && self.marker_at.is_none(),
        }
    }
}

/// Provider-document cleanup starts only after createDocument has returned a new URI.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ExportPhase {
    #[default]
    Preparing,
    SealingPrivateZip,
    ReadyToCreate,
    Publishing,
    Finalizing,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExportReceipt {
    PrivateTempCreated,
    PrivateZipVerified,
    NewDocumentCreated,
    PublishAndCloseReturned,
}

#[derive(Debug, Eq, PartialEq)]
pub struct ExportFailure {
    pub phase: ExportPhase,
    pub failure: Failure,
    pub cleanup: Vec<Cleanup>,
    /// A failure deleting the private stage can follow a successful publication.
    pub publication_already_returned: bool,
}

impl ExportPhase {
    pub fn record(&mut self, event: ExportReceipt) -> Result<(), Self> {
        use ExportReceipt as E;
        *self = match (*self, event) {
            (Self::Preparing, E::PrivateTempCreated) => Self::SealingPrivateZip,
            (Self::SealingPrivateZip, E::PrivateZipVerified) => Self::ReadyToCreate,
            (Self::ReadyToCreate, E::NewDocumentCreated) => Self::Publishing,
            (Self::Publishing, E::PublishAndCloseReturned) => Self::Finalizing,
            _ => return Err(*self),
        };
        Ok(())
    }

    /// Record that the final private-stage cleanup returned. The old code ignores
    /// the Boolean result of File.delete(), so this is not proof that the file vanished.
    pub fn cleanup_returned(self) -> Result<(), Self> {
        if self == Self::Finalizing {
            Ok(())
        } else {
            Err(self)
        }
    }

    /// Display-name lookup failure is a fallback, NOT a failed publication.
    /// In Finalizing, failure means staged.delete() itself threw; do not retry it here.
    pub fn fail(self, thrown: Thrown) -> ExportFailure {
        let cleanup = match self {
            Self::Preparing | Self::Finalizing => vec![],
            Self::SealingPrivateZip | Self::ReadyToCreate => vec![Cleanup::ExportTemp],
            Self::Publishing => vec![Cleanup::RequestRemovalOfNewDocument, Cleanup::ExportTemp],
        };
        ExportFailure {
            phase: self,
            failure: thrown.classify(),
            cleanup,
            publication_already_returned: self == Self::Finalizing,
        }
    }
}
