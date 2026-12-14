//! Pure timing and cancellation trace for WorkspaceArchive.extract (v0.46.0).
//! No clocks, sleeps, callbacks, files, ZIP parsing, I/O, UI or transaction operations.
//! Events describe the old call sites; a progress sample never establishes integrity.
use crate::entries::{MAX_COMPRESSED_BYTES, MAX_ENTRIES, MAX_ENTRY_BYTES, MAX_TOTAL_BYTES};

pub const INTERVAL_NS: i64 = 80_000_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Event {
    /// Check activity *before* a read attempt. Supply Chunk or Eof separately:
    /// a cancellation can arrive while a read is in flight.
    PollRead,
    /// Positive count that passed the caller's checks, not actual bytes.
    Chunk(u32),
    Eof,
    PollBeforeVisit,
    PollEntry,
    /// Conventional empty normalized directory: counted, no per-entry callback.
    SkipPlaceholder,
    DirectoryDone,
    BeginFile,
    /// After successful EOF, close, exact byte count and CRC, including empty files.
    FileVerified,
    /// Force the final callback, before archive closure and wrapper validation.
    VisitEnded,
    /// First activity check after successful wrapper and child-list checks.
    PollAfterVisit,
    RequestCancellation,
    OperationCancelled,
    OperationFailed,
}

/// Synthetic outcome only if the listener was actually invoked.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Reaction {
    #[default]
    Return,
    RequestCancellation,
    ThrowCancellation,
    ThrowFailure,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Poll {
    InputRead,
    BeforeVisit,
    BeforeEntry,
    MemberRead,
    AfterVisit,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Point {
    InputBeforeWrite,
    MemberBeforeWrite,
    EntryCompleted,
    ForcedFinal,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Delivery {
    /// No listener: original code returns before sampling the clock.
    Disabled,
    Throttled,
    /// The listener was called, even if it threw. Not evidence of rendering.
    Called,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Report {
    pub point: Point,
    pub entries: u32,
    pub bytes: u64,
    pub delivery: Delivery,
}

/// The view model's raw label arguments only; local archives have no percentage.
/// The host still owns locale-specific byte formatting and the progress-card lifetime.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Label {
    Reading { compressed: u64 },
    Processed { entries: u32, extracted: u64 },
}

impl Report {
    pub fn callback_arguments(self) -> Option<Label> {
        if self.delivery != Delivery::Called {
            return None;
        }
        Some(if self.entries == 0 {
            Label::Reading {
                compressed: self.bytes,
            }
        } else {
            Label::Processed {
                entries: self.entries,
                extracted: self.bytes,
            }
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum End {
    /// The trace ends before any move, cleanup or registration. Not import success.
    PassedAfterVisitPoll,
    CancelledAt(Poll),
    CallbackCancelled,
    CallbackFailed,
    OperationCancelled,
    OperationFailed,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Step {
    pub poll: Option<Poll>,
    /// Includes suppressed and disabled call sites for differential testing.
    pub report: Option<Report>,
    pub end: Option<End>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TraceError {
    AlreadyEnded,
    OutOfOrder,
    CountOutOfRange,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Phase {
    Input,
    InputPending,
    InputEnded,
    Entries,
    Entry,
    File,
    FilePending,
    Verify,
    Visited,
}

pub struct Timeline {
    listen: bool,
    last_at: i64,
    phase: Phase,
    compressed: u64,
    entries: u32,
    completed: u64,
    in_file: u64,
    cancellation_requested: bool,
    end: Option<End>,
}

impl Timeline {
    pub fn new(listener_enabled: bool) -> Self {
        Self {
            listen: listener_enabled,
            last_at: 0,
            phase: Phase::Input,
            compressed: 0,
            entries: 0,
            completed: 0,
            in_file: 0,
            cancellation_requested: false,
            end: None,
        }
    }

    pub const fn ended(&self) -> Option<End> {
        self.end
    }

    /// Supply a signed JVM nanoTime value only at progress sites. Other events
    /// ignore it. Reactions at disabled or throttled sites have no effect.
    /// A malformed synthetic trace returns TraceError, not an Android failure.
    pub fn apply(
        &mut self,
        event: Event,
        now_ns: i64,
        reaction: Reaction,
    ) -> Result<Step, TraceError> {
        use Event as E;
        use Phase as P;
        if self.end.is_some() {
            return Err(TraceError::AlreadyEnded);
        }
        let poll = match (self.phase, event) {
            (P::Input, E::PollRead) => Some(Poll::InputRead),
            (P::File, E::PollRead) => Some(Poll::MemberRead),
            (P::InputEnded, E::PollBeforeVisit) => Some(Poll::BeforeVisit),
            (P::Entries, E::PollEntry) => Some(Poll::BeforeEntry),
            (P::Visited, E::PollAfterVisit) => Some(Poll::AfterVisit),
            _ => None,
        };
        if let Some(at) = poll {
            if self.cancellation_requested {
                self.end = Some(End::CancelledAt(at));
                return Ok(Step {
                    poll,
                    report: None,
                    end: self.end,
                });
            }
        }
        let mut candidate = None;
        self.phase = match (self.phase, event) {
            (phase, E::RequestCancellation) => {
                self.cancellation_requested = true;
                phase
            }
            (phase, E::OperationCancelled) => {
                self.end = Some(End::OperationCancelled);
                phase
            }
            (phase, E::OperationFailed) => {
                self.end = Some(End::OperationFailed);
                phase
            }
            (P::Input, E::PollRead) => P::InputPending,
            (P::InputPending, E::Chunk(n)) => {
                self.compressed = accepted(self.compressed, n, MAX_COMPRESSED_BYTES)?;
                candidate = Some((Point::InputBeforeWrite, self.compressed));
                P::Input
            }
            (P::InputPending, E::Eof) => P::InputEnded,
            (P::InputEnded, E::PollBeforeVisit) => P::Entries,
            (P::Entries, E::PollEntry) => {
                if self.compressed == 0 || self.entries as usize >= MAX_ENTRIES {
                    return Err(TraceError::CountOutOfRange);
                }
                self.entries += 1;
                P::Entry
            }
            (P::Entry, E::SkipPlaceholder) => P::Entries,
            (P::Entry, E::DirectoryDone) => {
                candidate = Some((Point::EntryCompleted, self.completed));
                P::Entries
            }
            (P::Entry, E::BeginFile) => P::File,
            (P::File, E::PollRead) => P::FilePending,
            (P::FilePending, E::Chunk(n)) => {
                let maximum = MAX_ENTRY_BYTES.min(MAX_TOTAL_BYTES - self.completed);
                self.in_file = accepted(self.in_file, n, maximum)?;
                candidate = Some((Point::MemberBeforeWrite, self.completed + self.in_file));
                P::File
            }
            (P::FilePending, E::Eof) => P::Verify,
            (P::Verify, E::FileVerified) => {
                self.completed += self.in_file;
                self.in_file = 0;
                candidate = Some((Point::EntryCompleted, self.completed));
                P::Entries
            }
            (P::Entries, E::VisitEnded) if self.entries != 0 => {
                candidate = Some((Point::ForcedFinal, self.completed));
                P::Visited
            }
            (P::Visited, E::PollAfterVisit) => {
                self.end = Some(End::PassedAfterVisitPoll);
                P::Visited
            }
            _ => return Err(TraceError::OutOfOrder),
        };
        let report = candidate.map(|(point, bytes)| self.progress(point, bytes, now_ns, reaction));
        Ok(Step {
            poll,
            report,
            end: self.end,
        })
    }

    fn progress(&mut self, point: Point, bytes: u64, now: i64, reaction: Reaction) -> Report {
        let delivery = if !self.listen {
            Delivery::Disabled
        } else if point == Point::ForcedFinal
            || self.last_at == 0
            || now.wrapping_sub(self.last_at) >= INTERVAL_NS
        {
            // Kotlin Long subtraction wraps. Zero is a sentinel even if it
            // came from a real timestamp. Do not reset it between phases.
            self.last_at = now;
            match reaction {
                Reaction::Return => {}
                Reaction::RequestCancellation => self.cancellation_requested = true,
                Reaction::ThrowCancellation => self.end = Some(End::CallbackCancelled),
                Reaction::ThrowFailure => self.end = Some(End::CallbackFailed),
            }
            Delivery::Called
        } else {
            Delivery::Throttled
        };
        Report {
            point,
            entries: self.entries,
            bytes,
            delivery,
        }
    }
}

fn accepted(previous: u64, count: u32, limit: u64) -> Result<u64, TraceError> {
    if count == 0 || count > i32::MAX as u32 {
        return Err(TraceError::CountOutOfRange);
    }
    previous
        .checked_add(u64::from(count))
        .filter(|&n| n <= limit)
        .ok_or(TraceError::CountOutOfRange)
}
