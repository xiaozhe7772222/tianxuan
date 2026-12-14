//! Local, non-authorizing display model for an ordinary-app preview fixture.
//!
//! The trusted owner creates one source per application run, workspace instance,
//! and authority binding. It supplies monotonic milliseconds and a strict cutoff,
//! observes existing operations, and retires the source on scope changes. Neither
//! this model nor its output proves provenance. No probing, I/O, clock or FFI.

use std::sync::Arc;

/// Affirm the current execution route independently of any file operation.
/// A preference, a library loading, and an external device check do not qualify.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    Unconfirmed,
    ConfirmedOrdinaryApplication,
}

/// Only the last variant records a successful fresh, in-scope document open.
/// Policy failures and failed operations are not general permission diagnoses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadEvent {
    Unobserved,
    DirectoryListed,
    CachedBuffer,
    OpenNotEstablished,
    FixtureDocumentOpened,
}

/// Only the last variant records a completed user edit in the current fixture.
/// Initial creation, clean editor saves and uncommitted attempts do not count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteEvent {
    Unobserved,
    FixtureSeeded,
    UnchangedBuffer,
    CommitNotEstablished,
    UserEditCommitted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Capability {
    Root,
    Shizuku,
    Chroot,
    Proot,
    ProjectRead,
    ProjectWrite,
    Pty,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Check {
    NotChecked,
    Passed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Retired {
    Restarted,
    ProjectChanged,
    AuthorityChanged,
    Revoked,
    Disposed,
    ClockRegressed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rejection {
    Retired(Retired),
    InvalidWindow,
    StaleRound,
    Expired,
    UnconfirmedRoute,
}

/// One private allocation per round. A still-live old handle cannot alias a
/// newer allocation, even on a new source with identical labels and ticks.
/// Neither a handle nor its result can be reconstructed from a number or JSON.
///
/// ```compile_fail,E0382
/// use tianxuan_runtime_core::preview_report::{Source,ReadEvent,WriteEvent};
/// let mut source = Source::default();
/// let round = source.begin(1,10).unwrap();
/// let _first = round.observed(ReadEvent::Unobserved,WriteEvent::Unobserved);
/// let _replay = round.observed(ReadEvent::Unobserved,WriteEvent::Unobserved);
/// ```
#[derive(Debug)]
#[must_use]
pub struct Round(Arc<()>);

/// Keep this result, not a detached pair of flags, with a delayed callback.
#[derive(Debug)]
#[must_use]
pub struct Observation {
    round: Round,
    read: ReadEvent,
    write: WriteEvent,
}

impl Round {
    /// Consume one round. Both facts must belong to that round and that fixture.
    /// Use Unobserved for the other dimension, never a previous round's value.
    pub fn observed(self, read: ReadEvent, write: WriteEvent) -> Observation {
        Observation {
            round: self,
            read,
            write,
        }
    }
}

/// A borrowed, display-only snapshot. A current ordinary route is required
/// even if the caller observed both file operations.
///
/// ```compile_fail,E0499
/// use tianxuan_runtime_core::preview_report::{Source,Retired};
/// fn retain_after_retirement(source: &mut Source) {
///     let report = source.current(1).unwrap().unwrap();
///     source.retire(Retired::Revoked);
///     let _expired = report.ui8_json();
/// }
/// ```
#[derive(Debug, PartialEq, Eq)]
pub struct Report {
    opened: bool,
    committed: bool,
}

impl Report {
    pub fn check(&self, capability: Capability) -> Check {
        match capability {
            Capability::ProjectRead if self.opened => Check::Passed,
            Capability::ProjectWrite if self.committed => Check::Passed,
            _ => Check::NotChecked,
        }
    }

    /// Illustrates the seven named UI-8 fields. No receipt input, clock value,
    /// path, labels, credential, logs or native authority leave this model.
    /// Never cache or replay the string. It is not accepted back by Source.
    pub fn ui8_json(&self) -> String {
        let label = |cap| match self.check(cap) {
            Check::NotChecked => "notChecked",
            Check::Passed => "passed",
        };
        format!(
            concat!(
                r#"{{"preferredPrivilege":null,"effectivePrivilege":"application","#,
                r#""privilegeStatus":"active","reportedBackend":null,"observedAt":null,"#,
                r#""expired":false,"checks":{{"root":"notChecked","shizuku":"notChecked","#,
                r#""chroot":"notChecked","proot":"notChecked","projectRead":"{}","#,
                r#""projectWrite":"{}","pty":"notChecked"}}}}"#,
            ),
            label(Capability::ProjectRead),
            label(Capability::ProjectWrite),
        )
    }
}

#[derive(Default)]
enum State {
    #[default]
    Empty,
    Pending {
        id: Arc<()>,
        until: u64,
    },
    Ready {
        report: Report,
        until: u64,
    },
    Closed(Retired),
}

/// No cache is restored on construction. The source never starts a refresh,
/// file access or permission check. Callers must discard old UI values when
/// starting a new round, reaching its cutoff or retiring this source.
#[derive(Default)]
pub struct Source {
    state: State,
    last_ms: u64,
}

impl Source {
    fn tick(&mut self, now_ms: u64) -> Result<(), Rejection> {
        if let State::Closed(reason) = self.state {
            return Err(Rejection::Retired(reason));
        }
        if now_ms < self.last_ms {
            self.retire(Retired::ClockRegressed);
            return Err(Rejection::Retired(Retired::ClockRegressed));
        }
        self.last_ms = now_ms;
        Ok(())
    }

    /// Start an observation, not an operation. A newer round supersedes
    /// previous results and pending callbacks, including on invalid windows.
    /// Times use one trusted monotonic domain; until_ms is exclusive.
    pub fn begin(&mut self, now_ms: u64, until_ms: u64) -> Result<Round, Rejection> {
        self.tick(now_ms)?;
        self.state = State::Empty;
        if until_ms <= now_ms {
            return Err(Rejection::InvalidWindow);
        }
        let id = Arc::new(());
        self.state = State::Pending {
            id: Arc::clone(&id),
            until: until_ms,
        };
        Ok(Round(id))
    }

    /// Accept only the latest round issued by this live source. An unrelated
    /// observation cannot even advance or rewind the source's clock.
    pub fn publish(
        &mut self,
        observation: Observation,
        route: Route,
        now_ms: u64,
    ) -> Result<(), Rejection> {
        let until = match &self.state {
            State::Closed(reason) => return Err(Rejection::Retired(*reason)),
            State::Pending { id, until } if Arc::ptr_eq(id, &observation.round.0) => *until,
            _ => return Err(Rejection::StaleRound),
        };
        self.tick(now_ms)?;
        self.state = State::Empty;
        if now_ms >= until {
            return Err(Rejection::Expired);
        }
        if route != Route::ConfirmedOrdinaryApplication {
            return Err(Rejection::UnconfirmedRoute);
        }
        let report = Report {
            opened: observation.read == ReadEvent::FixtureDocumentOpened,
            committed: observation.write == WriteEvent::UserEditCommitted,
        };
        self.state = State::Ready { report, until };
        Ok(())
    }

    /// Recheck freshness on every display. No wall-clock timestamp is inferred
    /// from monotonic time. None means clear the report, not "denied".
    pub fn current(&mut self, now_ms: u64) -> Result<Option<&Report>, Rejection> {
        self.tick(now_ms)?;
        if matches!(self.state, State::Pending { until, .. } | State::Ready { until, .. } if now_ms >= until)
        {
            self.state = State::Empty;
        }
        match &self.state {
            State::Ready { report, .. } => Ok(Some(report)),
            _ => Ok(None),
        }
    }

    /// Terminal, idempotent invalidation. Rebinding needs a fresh source and
    /// new observation. The first reason remains stable across teardown calls.
    pub fn retire(&mut self, reason: Retired) {
        if !matches!(self.state, State::Closed(_)) {
            self.state = State::Closed(reason);
        }
    }
}
