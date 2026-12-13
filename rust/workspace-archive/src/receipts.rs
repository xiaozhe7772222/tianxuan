//! Read-only audit of supplied listProjects history, lines 162–167.
//! Does not look up, emit, execute, retry or undo any registration.
//! A coherent synthetic trace proves neither ownership nor persisted state.
use crate::{
    discovery::{Candidate, DISCOVERY_DEPTH},
    project::Entity,
    projection::canonical_shape,
    SelectedName,
};
use std::collections::BTreeSet;

/// The two fields consumed from the ordered discovery map. No provenance token.
#[derive(Clone, Copy)]
pub struct Pair<'a> {
    pub name: &'a str,
    pub key: &'a str,
}

impl<'a> From<&'a Candidate<'_>> for Pair<'a> {
    fn from(c: &'a Candidate<'_>) -> Self {
        Self {
            name: &c.name,
            key: c.key,
        }
    }
}

#[derive(Clone, Copy)]
pub enum Observed<T> {
    Returned(T),
    Threw,
}

/// Past observations only. The entry passed to upsert is supplied by the
/// caller even if that call threw. No row is constructed by this audit.
#[derive(Clone, Copy)]
pub enum Event<'a> {
    FindByName {
        name: &'a str,
        result: Observed<Option<Entity<'a>>>,
    },
    LastModified {
        path: &'a str,
        result: Observed<i64>,
    },
    Upsert {
        row: Entity<'a>,
        result: Observed<()>,
    },
    SecondRead(Observed<&'a [Entity<'a>]>),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Visit {
    Found,
    UpsertReturned,
    FindThrew,
    LastModifiedThrew,
    /// Unknown effect, not a confirmed rollback or a successful return.
    UpsertThrew,
}

#[derive(Clone, Copy)]
pub enum SecondRead<'a> {
    NotReached,
    Threw,
    /// The independent observed rows, in exactly the supplied order.
    Returned(&'a [Entity<'a>]),
}

pub struct History<'a> {
    /// Prefix of input pairs in order, including the throwing pair if any.
    pub visits: Vec<Visit>,
    pub second: SecondRead<'a>,
}

impl History<'_> {
    /// Successful method returns only. An earlier return may have changed
    /// storage even when a later candidate or the second read failed.
    pub fn upserts_returned(&self) -> usize {
        self.visits
            .iter()
            .filter(|&&v| v == Visit::UpsertReturned)
            .count()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Column {
    Name,
    Path,
    CreatedAt,
    OwnsDirectory,
}

/// A malformed synthetic input is not a historical exception. All ordinals
/// are zero-based. These errors return no candidate, row or action.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Invalid {
    Root,
    Pair { index: usize },
    Truncated,
    WrongOrder { event: usize },
    Extra { event: usize },
    LookupName { event: usize },
    ModifiedPath { event: usize },
    Argument { event: usize, column: Column },
}

// Only structural input checks. This is not a second discovery pass and
// cannot establish that a candidate, path, root or receipt is genuine.
fn check_pairs(pairs: &[Pair<'_>]) -> Result<(), Invalid> {
    let mut names = BTreeSet::new();
    let mut keys = BTreeSet::new();
    for (index, &Pair { name, key }) in pairs.iter().enumerate() {
        if !SelectedName::parse(name).is_ok_and(|value| value.as_str() == name)
            || !names.insert(name)
            || key.contains('\0')
            || key.split('/').count() > DISCOVERY_DEPTH
            || key
                .split('/')
                .any(|part| part.is_empty() || part.starts_with('.') || part == "sdcard")
            || !keys.insert(key)
        {
            return Err(Invalid::Pair { index });
        }
    }
    for (index, pair) in pairs.iter().enumerate() {
        if pair
            .key
            .match_indices('/')
            .any(|(i, _)| keys.contains(&pair.key[..i]))
        {
            return Err(Invalid::Pair { index });
        }
    }
    Ok(())
}

fn same_key(root: &str, key: &str, observed: &str) -> bool {
    // Compare at the separator without creating an absolute path.
    let base = if root == "/" { "" } else { root };
    observed
        .strip_prefix(base)
        .and_then(|s| s.strip_prefix('/'))
        == Some(key)
}

struct Trace<'e, 'a> {
    events: &'e [Event<'a>],
    cursor: usize,
}

impl<'a> Trace<'_, 'a> {
    fn pop(&mut self) -> Result<(usize, Event<'a>), Invalid> {
        let pos = self.cursor;
        let &event = self.events.get(pos).ok_or(Invalid::Truncated)?;
        self.cursor += 1;
        Ok((pos, event))
    }

    fn visit(&mut self, root: &str, pair: Pair<'_>) -> Result<Visit, Invalid> {
        let (event, item) = self.pop()?;
        let Event::FindByName { name, result } = item else {
            return Err(Invalid::WrongOrder { event });
        };
        if name != pair.name {
            return Err(Invalid::LookupName { event });
        }
        match result {
            Observed::Threw => return Ok(Visit::FindThrew),
            Observed::Returned(Some(row)) => {
                // DAO equality check for synthetic input only. Old code
                // branches on non-null, not path, timestamp or ownership.
                if row.name != name {
                    return Err(Invalid::LookupName { event });
                }
                return Ok(Visit::Found);
            }
            Observed::Returned(None) => {}
        }
        let (event, item) = self.pop()?;
        let Event::LastModified { path, result } = item else {
            return Err(Invalid::WrongOrder { event });
        };
        if !same_key(root, pair.key, path) {
            return Err(Invalid::ModifiedPath { event });
        }
        let Observed::Returned(time) = result else {
            return Ok(Visit::LastModifiedThrew);
        };
        let (event, item) = self.pop()?;
        let Event::Upsert { row, result } = item else {
            return Err(Invalid::WrongOrder { event });
        };
        let column = if row.name != name {
            Column::Name
        } else if row.path != path {
            Column::Path
        } else if row.created_at_ms != time {
            Column::CreatedAt
        } else if row.owns_directory {
            Column::OwnsDirectory
        } else {
            return Ok(match result {
                Observed::Returned(()) => Visit::UpsertReturned,
                Observed::Threw => Visit::UpsertThrew,
            });
        };
        Err(Invalid::Argument { event, column })
    }
}

/// Validate a complete synthetic history. No event may follow a throw or
/// second read. Even zero candidates require one distinct second read.
/// Error cases never substitute the first read or inferred rows for it.
pub fn review_receipts<'a>(
    root: &str,
    pairs: &[Pair<'_>],
    events: &[Event<'a>],
) -> Result<History<'a>, Invalid> {
    if !canonical_shape(root) {
        return Err(Invalid::Root);
    }
    check_pairs(pairs)?;
    let mut trace = Trace { events, cursor: 0 };
    let mut visits = Vec::new();
    for &pair in pairs {
        let visit = trace.visit(root, pair)?;
        visits.push(visit);
        if !matches!(visit, Visit::Found | Visit::UpsertReturned) {
            if trace.cursor != events.len() {
                return Err(Invalid::Extra {
                    event: trace.cursor,
                });
            }
            return Ok(History {
                visits,
                second: SecondRead::NotReached,
            });
        }
    }
    let (event, item) = trace.pop()?;
    let Event::SecondRead(result) = item else {
        return Err(Invalid::WrongOrder { event });
    };
    if trace.cursor != events.len() {
        return Err(Invalid::Extra {
            event: trace.cursor,
        });
    }
    let second = match result {
        Observed::Threw => SecondRead::Threw,
        Observed::Returned(rows) => SecondRead::Returned(rows),
    };
    Ok(History { visits, second })
}
