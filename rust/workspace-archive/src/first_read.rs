//! listProjects lines 157–161 only: supplied first read -> discovery candidates.
//! No actual filesystem, database, name recheck, write or second read.
//! A candidate (even with no conflicting observation) never grants access.
use std::collections::{btree_map::Entry, BTreeMap};

use crate::{
    discovery::{discover, Candidate, Item, SnapshotError},
    guest_display::Canonical,
    project::Entity,
    projection::canonical_shape,
};

#[derive(Clone, Copy)]
pub struct Existing<'a> {
    /// The stored path is opaque. Never use it as a fallback canonical key.
    pub entity: Entity<'a>,
    pub canonical: Canonical<'a>,
}

#[derive(Clone, Copy)]
pub enum FirstRead<'a> {
    Rows(&'a [Existing<'a>]),
    Threw,
}

#[derive(Clone, Copy)]
pub enum RootListing<'a> {
    /// All entries of a synthetic tree, relative to the observed canonical root.
    Entries(&'a [Item<'a>]),
    Null,
    Threw,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Scope {
    Descendant,
    RootItself,
    Outside,
    /// This lookup alone failed. Its original name still occupies a slot.
    Unresolved,
}

/// First-occurrence ordinals only. A duplicate name would violate the Room
/// primary key; expose its old set behavior without choosing a winning row.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Reservation {
    pub scope: Scope,
    pub same_name_as: Option<usize>,
    pub same_canonical_as: Option<usize>,
}

#[derive(Debug, Eq, PartialEq)]
pub struct Review<'a> {
    /// In original row order, not discovery order.
    pub reservations: Vec<Reservation>,
    pub unique_names: usize,
    /// All successful distinct keys, including the root and external keys.
    pub unique_canonical: usize,
    /// Only these distinct keys can affect a relative candidate comparison.
    pub unique_descendants: usize,
    /// Null produces an empty result but is not an observed empty directory.
    pub root_listed: bool,
    /// In legacy discovery order. Never treat this as a write plan.
    pub candidates: Vec<Candidate<'a>>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Failure {
    ReadThrew,
    InvalidCanonical { row: usize },
    RootCanonicalThrew,
    InvalidRoot,
    ListingThrew,
    InvalidSnapshot(SnapshotError),
}

fn reserve<'a>(seen: &mut BTreeMap<&'a str, usize>, value: &'a str, row: usize) -> Option<usize> {
    match seen.entry(value) {
        Entry::Occupied(entry) => Some(*entry.get()),
        Entry::Vacant(entry) => {
            entry.insert(row);
            None
        }
    }
}

// The original set contains full absolute strings. For a candidate *below*
// the root, only a strict descendant can equal it or start with candidate+"/".
// Preserve case, literal backslashes and whitespace; do not normalize.
fn relative<'a>(root: &str, key: &'a str) -> Option<&'a str> {
    if root == key {
        return None;
    }
    if root == "/" {
        key.strip_prefix('/')
    } else {
        key.strip_prefix(root)?.strip_prefix('/')
    }
}

/// Reproduce the first-read comparison with independent synthetic directory
/// observations. A thrown canonicalPath on a stored row is caught. A thrown
/// root canonicalFile or root listFiles is not. No access follows from any
/// of these statuses, and no row inherits ownership from another name.
pub fn review_discovery<'a>(
    first: FirstRead<'_>,
    root: Canonical<'_>,
    listing: RootListing<'a>,
) -> Result<Review<'a>, Failure> {
    let FirstRead::Rows(rows) = first else {
        return Err(Failure::ReadThrew);
    };
    let mut known = BTreeMap::new();
    let mut names = BTreeMap::new();
    let mut reservations = Vec::with_capacity(rows.len());
    for (row, existing) in rows.iter().enumerate() {
        let same_canonical_as = match existing.canonical {
            Canonical::Threw => None,
            Canonical::Key(key) if canonical_shape(key) => reserve(&mut known, key, row),
            Canonical::Key(_) => return Err(Failure::InvalidCanonical { row }),
        };
        reservations.push(Reservation {
            scope: Scope::Unresolved,
            same_name_as: reserve(&mut names, existing.entity.name, row),
            same_canonical_as,
        });
    }
    let Canonical::Key(base) = root else {
        return Err(Failure::RootCanonicalThrew);
    };
    if !canonical_shape(base) {
        return Err(Failure::InvalidRoot);
    }
    let mut descendants = Vec::new();
    for (existing, entry) in rows.iter().zip(&mut reservations) {
        if let Canonical::Key(key) = existing.canonical {
            entry.scope = if key == base {
                Scope::RootItself
            } else if let Some(suffix) = relative(base, key) {
                if entry.same_canonical_as.is_none() {
                    descendants.push(suffix);
                }
                Scope::Descendant
            } else {
                Scope::Outside
            };
        }
    }
    let items = match listing {
        RootListing::Entries(items) => Some(items),
        RootListing::Null => None,
        RootListing::Threw => return Err(Failure::ListingThrew),
    };
    let reserved: Vec<_> = names.keys().copied().collect();
    let candidates = discover(items, &descendants, &reserved).map_err(Failure::InvalidSnapshot)?;
    Ok(Review {
        reservations,
        unique_names: names.len(),
        unique_canonical: known.len(),
        unique_descendants: descendants.len(),
        root_listed: items.is_some(),
        candidates,
    })
}
