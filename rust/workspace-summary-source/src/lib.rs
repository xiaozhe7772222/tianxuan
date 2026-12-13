//! Synthetic, source-local two-column cursor replay. No provider, database,
//! OS clock, transport, user data, authentication, or Android permission.
//!
//! Only an uninterrupted, ordered trace ending with both successful EOF
//! and successful closure yields counts. Validation does not perform reads
//! or close a resource. A future source must check actual authority *before*
//! reading, cancel in-flight work on loss and clean up on every exit.
#![no_std]
#![forbid(unsafe_code)]

pub mod stream;

pub const SCHEMA: i64 = 57;
/// New summary policy, not a database limit or historical timeout.
pub const MAX_ROWS: u16 = 256;
pub const MAX_WINDOW_MS: i64 = 60_000;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Column {
    CreatedAt,
    OwnsDirectory,
    Other,
}

/// Synthetic column metadata, not proof of database identity.
pub struct Projection<'a> {
    /// Compare without a narrowing cast; an integer with low bits 57 is not enough.
    pub schema: i64,
    pub columns: &'a [Column],
}

/// No content is needed for rejected storage classes. Never pre-convert
/// text, real numbers or nulls to "equivalent" integer values.
#[derive(Clone, Copy)]
pub enum Cell {
    Integer(i64),
    Null,
    Real,
    Text,
    Blob,
    Missing,
}

#[derive(Clone, Copy)]
pub enum Step {
    Row([Cell; 2]),
    /// A 257th position exists. Never fetch its column values.
    HasMore,
    Exhausted,
    Closed,
    Failed,
}

#[derive(Clone, Copy)]
pub enum State {
    Foreground,
    Cancelled,
    Inactive,
    Revoked,
}

/// A fresh source-side observation, never metadata decoded from a row.
#[derive(Clone, Copy)]
pub struct Moment {
    pub binding: u32,
    pub round: u16,
    pub now_ms: i64,
    pub state: State,
}

pub enum Scope {
    SyntheticCounts,
    SingleFile,
    Other,
}

/// Supplied separately from the simulated cursor by its trusted owner.
/// Not a permission token. Neither this enum nor a replay proves consent.
pub enum Decision {
    Missing,
    Declined,
    Confirmed {
        binding: u32,
        round: u16,
        scope: Scope,
        confirmed_ms: i64,
        expires_ms: i64,
    },
}

#[derive(Clone, Copy)]
pub struct Observation {
    pub at: Moment,
    pub step: Step,
}

/// Historical flags have no authority. A tie is an adjacent equal pair,
/// not a project duplicate, conflict, or relationship between directories.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counts {
    pub rows: u16,
    pub marked_owned: u16,
    pub adjacent_ties: u16,
}

/// Internal test diagnoses only. No row, scalar, index or partial result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reject {
    Detached,
    WrongBinding,
    WrongRound,
    NoMoreRounds,
    Clock,
    Cancelled,
    NotAuthorized,
    InvalidWindow,
    Expired,
    Projection,
    TooManyRows,
    InvalidCell,
    OutOfOrder,
    Failed,
    Incomplete,
    Sequence,
}

/// Serialize calls and never reuse an attachment ID across owners.
/// Only binding, consumed round, monotonic time and liveness survive a scan.
/// This does not provide cross-instance or cross-process replay protection.
///
/// ```compile_fail
/// use tianxuan_workspace_summary_source::Source;
/// let first = Source::new(1).unwrap();
/// let restored = first.clone();
/// ```
///
/// ```compile_fail
/// use tianxuan_workspace_summary_source::Observation;
/// fn log(raw: Observation) { let _ = format!("{raw:?}"); }
/// ```
pub struct Source {
    binding: u32,
    last: u16,
    clock_ms: i64,
    detached: bool,
}

impl Source {
    pub fn new(binding: u32) -> Result<Self, Reject> {
        if binding == 0 {
            return Err(Reject::WrongBinding);
        }
        Ok(Self {
            binding,
            last: 0,
            clock_ms: 0,
            detached: false,
        })
    }

    /// Call immediately on revocation, loss of focus/foreground or owner
    /// replacement, even if a trace has already failed and will not resume.
    pub fn detach(&mut self) {
        self.detached = true;
    }

    fn observe(&mut self, at: Moment) -> Result<(), Reject> {
        if self.detached || matches!(at.state, State::Inactive | State::Revoked) {
            self.detach();
            return Err(Reject::Detached);
        }
        if at.binding != self.binding {
            return Err(Reject::WrongBinding);
        }
        if at.now_ms < self.clock_ms {
            self.detach();
            return Err(Reject::Clock);
        }
        self.clock_ms = at.now_ms;
        Ok(())
    }

    fn authorize(&mut self, start: Moment, decision: Decision) -> Result<i64, Reject> {
        let prior_ms = self.clock_ms;
        self.observe(start)?;
        if self.last.checked_add(1).ok_or(Reject::NoMoreRounds)? != start.round {
            return Err(Reject::WrongRound);
        }
        self.last = start.round;
        if matches!(start.state, State::Cancelled) {
            return Err(Reject::Cancelled);
        }

        let Decision::Confirmed {
            binding,
            round,
            scope: Scope::SyntheticCounts,
            confirmed_ms,
            expires_ms,
        } = decision
        else {
            return Err(Reject::NotAuthorized);
        };
        if binding != start.binding || round != start.round {
            return Err(Reject::NotAuthorized);
        }
        if confirmed_ms < prior_ms
            || confirmed_ms > start.now_ms
            || expires_ms <= confirmed_ms
            || expires_ms - confirmed_ms > MAX_WINDOW_MS
        {
            return Err(Reject::InvalidWindow);
        }
        if start.now_ms >= expires_ms {
            return Err(Reject::Expired);
        }
        Ok(expires_ms)
    }

    fn current(&mut self, at: Moment, expires_ms: i64) -> Result<(), Reject> {
        self.observe(at)?;
        if at.round != self.last {
            return Err(Reject::WrongRound);
        }
        if matches!(at.state, State::Cancelled) {
            return Err(Reject::Cancelled);
        }
        if at.now_ms >= expires_ms {
            return Err(Reject::Expired);
        }
        Ok(())
    }

    /// One complete synthetic trace per source-local turn. A matching turn
    /// is consumed on every outcome. There is no public partial accumulator,
    /// fallback, automatic retry, or way to continue after a failed row.
    pub fn scan(
        &mut self,
        start: Moment,
        decision: Decision,
        projection: Projection<'_>,
        trace: &[Observation],
    ) -> Result<Counts, Reject> {
        let expires_ms = self.authorize(start, decision)?;
        projection.validate()?;
        let mut tally = Tally::new();
        let mut exhausted = false;
        let mut events = trace.iter();
        while let Some(event) = events.next() {
            self.current(event.at, expires_ms)?;
            match event.step {
                Step::Failed => return Err(Reject::Failed),
                Step::Row(cells) if !exhausted => tally.record(cells)?,
                Step::HasMore if !exhausted => {
                    tally.room()?;
                    return Err(Reject::Sequence);
                }
                Step::Exhausted if !exhausted => exhausted = true,
                Step::Closed if exhausted && events.len() == 0 => return Ok(tally.counts),
                _ => return Err(Reject::Sequence),
            }
        }
        Err(Reject::Incomplete)
    }
}

impl Projection<'_> {
    fn validate(&self) -> Result<(), Reject> {
        if self.schema != SCHEMA || self.columns != [Column::CreatedAt, Column::OwnsDirectory] {
            return Err(Reject::Projection);
        }
        Ok(())
    }
}

// Private to a single call; neither the source nor its caller can resume it.
struct Tally {
    counts: Counts,
    previous: Option<i64>,
}

impl Tally {
    fn new() -> Self {
        Self {
            counts: Counts {
                rows: 0,
                marked_owned: 0,
                adjacent_ties: 0,
            },
            previous: None,
        }
    }

    fn room(&self) -> Result<(), Reject> {
        if self.counts.rows >= MAX_ROWS {
            return Err(Reject::TooManyRows);
        }
        Ok(())
    }

    fn record(&mut self, cells: [Cell; 2]) -> Result<(), Reject> {
        self.room()?;
        let [Cell::Integer(time), Cell::Integer(flag @ 0..=1)] = cells else {
            return Err(Reject::InvalidCell);
        };
        if self.previous.is_some_and(|p| time < p) {
            return Err(Reject::OutOfOrder);
        }
        self.counts.rows += 1;
        self.counts.marked_owned += u16::from(flag == 1);
        self.counts.adjacent_ties += u16::from(self.previous == Some(time));
        self.previous = Some(time);
        Ok(())
    }
}
