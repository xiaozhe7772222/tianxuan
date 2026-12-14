//! Synthetic listProjects lines 157–171. No actual reads, writes, locks,
//! directory creation, permissions or runtime integration.
//! Only observations bound to a successful, distinct second read can
//! produce a display. An empty result is not a substitute for failure.
use crate::{
    first_read::{review_discovery, Failure, FirstRead, RootListing},
    guest_display::Canonical,
    list::{list_after_read, ListError, Listed},
    observe::{BatchError, Row},
    project::Entity,
    receipts::{self, review_receipts, Column, Event, Pair, SecondRead, Visit},
};

/// Independent projection observations, keyed to the four original columns
/// at each second-read ordinal. Provide Some with zero rows for a successful
/// empty read, never for an interrupted or missing read.
#[derive(Clone, Copy)]
pub struct After<'a> {
    pub rows: &'a [Row<'a>],
    pub word_boundaries: &'a [Option<&'a [usize]>],
}

#[derive(Clone, Copy)]
pub struct Input<'a> {
    pub first: FirstRead<'a>,
    pub root: Canonical<'a>,
    pub listing: RootListing<'a>,
    /// Already observed events, not callbacks or work to perform.
    pub receipts: &'a [Event<'a>],
    pub after: Option<After<'a>>,
}

/// Historical uncaught exception boundaries. A candidate failure includes
/// the throwing visit as the last entry of Report::visits.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Stopped {
    FirstRead,
    RootCanonical,
    RootListing,
    Candidate,
    SecondRead,
    OuterDirectory { row: usize },
}

pub struct Report<'a> {
    /// Retain the reached prefix even when the second read or projection
    /// failed. Method returns do not prove durable changes or rollback.
    pub visits: Vec<Visit>,
    /// Contains only the second read's display, never a fallback list.
    pub display: Result<Listed<'a>, Stopped>,
}

/// Synthetic input inconsistencies are not historical throws or hidden rows.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Invalid {
    First(Failure),
    ReceiptsBeforeDiscovery,
    Receipts(receipts::Invalid),
    AfterWithoutRead,
    MissingAfter,
    RowCount { read: usize, observed: usize },
    Mismatch { row: usize, column: Column },
    Projection(ListError),
}

fn interrupted(
    after: Option<After<'_>>,
    visits: Vec<Visit>,
    stopped: Stopped,
) -> Result<Report<'_>, Invalid> {
    if after.is_some() {
        return Err(Invalid::AfterWithoutRead);
    }
    Ok(Report {
        visits,
        display: Err(stopped),
    })
}

// Do not match by name or canonical path, ignore creation time, adopt
// ownership, or reorder equivalent-looking rows. Even rows that would be
// filtered later must match before any projection evidence is consumed.
fn bind(read: &[Entity<'_>], rows: &[Row<'_>]) -> Result<(), Invalid> {
    if read.len() != rows.len() {
        return Err(Invalid::RowCount {
            read: read.len(),
            observed: rows.len(),
        });
    }
    for (row, (old, evidence)) in read.iter().zip(rows).enumerate() {
        let later = evidence.entity;
        let column = if old.name != later.name {
            Column::Name
        } else if old.path != later.path {
            Column::Path
        } else if old.created_at_ms != later.created_at_ms {
            Column::CreatedAt
        } else if old.owns_directory != later.owns_directory {
            Column::OwnsDirectory
        } else {
            continue;
        };
        return Err(Invalid::Mismatch { row, column });
    }
    Ok(())
}

/// Validate one complete synthetic invocation. The outer Result rejects
/// corrupt evidence. For a coherent history the inner Result distinguishes
/// actual interruption from a successful display, even an empty one.
pub fn replay_list(input: Input<'_>) -> Result<Report<'_>, Invalid> {
    let review = match review_discovery(input.first, input.root, input.listing) {
        Ok(review) => review,
        Err(reason) => {
            let stopped = match reason {
                Failure::ReadThrew => Stopped::FirstRead,
                Failure::RootCanonicalThrew => Stopped::RootCanonical,
                Failure::ListingThrew => Stopped::RootListing,
                Failure::InvalidCanonical { .. }
                | Failure::InvalidRoot
                | Failure::InvalidSnapshot(_) => {
                    return Err(Invalid::First(reason));
                }
            };
            if !input.receipts.is_empty() {
                return Err(Invalid::ReceiptsBeforeDiscovery);
            }
            return interrupted(input.after, Vec::new(), stopped);
        }
    };
    let Canonical::Key(root) = input.root else {
        // A successful discovery necessarily observed the canonical root.
        return Err(Invalid::First(Failure::InvalidRoot));
    };
    let pairs: Vec<_> = review.candidates.iter().map(Pair::from).collect();
    let history = review_receipts(root, &pairs, input.receipts).map_err(Invalid::Receipts)?;
    let visits = history.visits;
    let read = match history.second {
        SecondRead::NotReached => return interrupted(input.after, visits, Stopped::Candidate),
        SecondRead::Threw => return interrupted(input.after, visits, Stopped::SecondRead),
        SecondRead::Returned(rows) => rows,
    };
    let after = input.after.ok_or(Invalid::MissingAfter)?;
    bind(read, after.rows)?;
    let display = match list_after_read(after.rows, after.word_boundaries) {
        Ok(listed) => Ok(listed),
        Err(ListError::Batch(BatchError::DirectoryThrew { row })) => {
            Err(Stopped::OuterDirectory { row })
        }
        Err(other) => return Err(Invalid::Projection(other)),
    };
    Ok(Report { visits, display })
}
