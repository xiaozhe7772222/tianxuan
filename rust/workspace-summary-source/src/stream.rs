//! Authorized synthetic cursor actions, not a provider implementation.
//!
//! All observations are supplied by the test owner. The model has no
//! callback, file, database, network, clock, or permission API. A future
//! adapter must serialize work and observe actual loss even between calls.
use super::{Cell, Counts, Decision, Moment, Projection, Reject, Source, Tally};

/// A field read failed, or returned a raw storage class (including NULL).
#[derive(Clone, Copy)]
pub enum Read {
    Value(Cell),
    Failed,
}

/// Fresh observations immediately before and after one simulated read.
#[derive(Clone, Copy)]
pub struct Field {
    pub before: Moment,
    pub after: Moment,
    pub receipt: Read,
}

#[derive(Clone, Copy)]
pub enum Position {
    Row {
        created_at: Field,
        owns_directory: Field,
    },
    /// Extra position with no field reads. Only meaningful beyond 256 rows.
    HasMore,
    Exhausted,
    Failed,
}

/// Fresh observations on both sides of one move, including the EOF move.
#[derive(Clone, Copy)]
pub struct Advance {
    pub before: Moment,
    pub after: Moment,
    pub position: Position,
}

/// The final observation follows the single unconditional cleanup attempt.
/// Missing means no reliable closure receipt. Cleanup must not need consent.
#[derive(Clone, Copy)]
pub enum Cleanup {
    Closed(Moment),
    Failed(Moment),
    Missing,
}

/// Only Acquired transfers a simulated cleanup obligation. An unavailable
/// open means the opener has retained no resource, even on partial failure.
pub enum Opening<'a> {
    Unavailable(Moment),
    Acquired {
        after: Moment,
        projection: Projection<'a>,
        moves: &'a [Advance],
        cleanup: Cleanup,
    },
}

impl Source {
    /// Validate the turn before simulated open. Recheck before and after
    /// each advance and each individual field. Do not retry, drain or read
    /// after any failure. Never release results until cleanup is confirmed.
    pub fn scan_stream(
        &mut self,
        start: Moment,
        decision: Decision,
        opening: &Opening<'_>,
    ) -> Result<Counts, Reject> {
        self.run(start, decision, opening, &mut Audit::default())
    }

    fn run(
        &mut self,
        start: Moment,
        decision: Decision,
        opening: &Opening<'_>,
        audit: &mut Audit,
    ) -> Result<Counts, Reject> {
        let until = self.authorize(start, decision)?;
        audit.mark(Action::Open);
        match opening {
            Opening::Unavailable(at) => {
                self.current(*at, until)?;
                Err(Reject::Failed)
            }
            Opening::Acquired {
                after,
                projection,
                moves,
                cleanup,
            } => {
                // Do NOT use ? here: cleanup is obligatory even if the
                // very first observation after simulated open is invalid.
                let scan = self.walk(*after, projection, moves, until, audit);
                audit.mark(Action::Cleanup);
                let closed = self.finish(*cleanup, until);
                let tally = scan?;
                closed?;
                Ok(tally.counts)
            }
        }
    }

    fn walk(
        &mut self,
        after: Moment,
        projection: &Projection<'_>,
        moves: &[Advance],
        until: i64,
        audit: &mut Audit,
    ) -> Result<Tally, Reject> {
        self.current(after, until)?;
        projection.validate()?;
        let mut tally = Tally::new();
        let mut remaining = moves.iter();
        while let Some(next) = remaining.next() {
            self.current(next.before, until)?;
            audit.mark(Action::Move);
            self.current(next.after, until)?;
            match &next.position {
                Position::Failed => return Err(Reject::Failed),
                Position::Exhausted => {
                    return if remaining.len() == 0 {
                        Ok(tally)
                    } else {
                        Err(Reject::Sequence)
                    };
                }
                Position::HasMore => {
                    tally.room()?;
                    return Err(Reject::Sequence);
                }
                Position::Row {
                    created_at,
                    owns_directory,
                } => {
                    // Position 257 is never a request for either cell.
                    tally.room()?;
                    let time = self.field(created_at, until, Action::Time, audit)?;
                    if !matches!(time, Cell::Integer(_)) {
                        return Err(Reject::InvalidCell);
                    }
                    let flag = self.field(owns_directory, until, Action::Flag, audit)?;
                    // Same pair validation and signed ordering as scan().
                    tally.record([time, flag])?;
                }
            }
        }
        Err(Reject::Incomplete)
    }

    fn field(
        &mut self,
        field: &Field,
        until: i64,
        action: Action,
        audit: &mut Audit,
    ) -> Result<Cell, Reject> {
        self.current(field.before, until)?;
        audit.mark(action);
        self.current(field.after, until)?;
        match field.receipt {
            Read::Value(value) => Ok(value),
            Read::Failed => Err(Reject::Failed),
        }
    }

    fn finish(&mut self, cleanup: Cleanup, until: i64) -> Result<(), Reject> {
        let at = match cleanup {
            Cleanup::Closed(at) | Cleanup::Failed(at) => at,
            Cleanup::Missing => {
                self.detach();
                return Err(Reject::Incomplete);
            }
        };
        // Observe the source even after a read failure. An unmatched,
        // failed or missing cleanup cannot establish resource disposition.
        let result = self.current(at, until);
        if matches!(cleanup, Cleanup::Failed(_))
            || matches!(result, Err(Reject::WrongBinding | Reject::WrongRound))
        {
            self.detach();
        }
        result?;
        match cleanup {
            Cleanup::Closed(_) => Ok(()),
            _ => Err(Reject::Failed),
        }
    }
}

// Private action names only. Release builds have neither an event buffer
// nor a public observer, callback or per-row diagnostic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Open,
    Move,
    Time,
    Flag,
    Cleanup,
}

#[cfg(test)]
extern crate std;

#[derive(Default)]
struct Audit {
    #[cfg(test)]
    actions: std::vec::Vec<Action>,
}

impl Audit {
    fn mark(&mut self, _action: Action) {
        #[cfg(test)]
        self.actions.push(_action);
    }
}

#[cfg(test)]
#[path = "stream_tests.rs"]
mod tests;
