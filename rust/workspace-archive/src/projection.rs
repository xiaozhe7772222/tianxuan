//! Pure projection of the old registered list before sorting or project conversion.
//! Inputs are synthetic observations, not directory handles. Outputs are stable
//! source-row ordinals only. No registry changes, grants, writes or deletion.
use std::collections::BTreeSet;
use std::ops::Bound::{Included, Unbounded};

/// The original File.isDirectory test precedes *two* canonicalPath lookups.
/// None means that specific lookup failed. Never substitute an alias, a raw
/// stored path, the other lookup's value or a discovery candidate for it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Observation<'a> {
    NotDirectory,
    Directory {
        collecting: Option<&'a str>,
        filtering: Option<&'a str>,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Pass {
    Collecting,
    Filtering,
}

/// An inconsistent synthetic observation is not a failed canonicalPath lookup.
/// Reject the whole projection rather than silently changing which rows survive.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InvalidObservation {
    pub row: usize,
    pub pass: Pass,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Visibility {
    NotDirectory,
    Ancestor,
    KeepUnresolved,
    KeepNoObservedDescendant,
}

impl Visibility {
    pub const fn retained(self) -> bool {
        matches!(self, Self::KeepUnresolved | Self::KeepNoObservedDescendant)
    }
}

/// Filtering the list never removes a stored record. A retained row still
/// needs the caller's separate checks and may fail later project conversion.
#[derive(Debug, Eq, PartialEq)]
pub struct Projection {
    decisions: Vec<Visibility>,
}

impl Projection {
    pub fn decisions(&self) -> &[Visibility] {
        &self.decisions
    }

    pub fn retained_rows(&self) -> impl Iterator<Item = usize> + '_ {
        self.decisions
            .iter()
            .enumerate()
            .filter_map(|(i, state)| state.retained().then_some(i))
    }
}

// These are synthetic, already-canonical, absolute Android-style keys. Do not
// trim, case fold, Unicode normalize, interpret backslashes or resolve links.
pub(crate) fn canonical_shape(key: &str) -> bool {
    key == "/"
        || (!key.contains('\0')
            && key
                .strip_prefix('/')
                .is_some_and(|relative| relative.split('/').all(|s| !matches!(s, "" | "." | ".."))))
}

/// Mirrors WorkspaceManager.dropParentDirectories, not listProjects in full.
/// Preserve input order and equal canonical aliases. Index only successful first
/// observations of live rows; evaluate each live row using its second observation.
pub fn project_registered(rows: &[Observation<'_>]) -> Result<Projection, InvalidObservation> {
    let mut known = BTreeSet::new();
    for (row, observation) in rows.iter().enumerate() {
        if let Observation::Directory {
            collecting: Some(key),
            ..
        } = *observation
        {
            if !canonical_shape(key) {
                return Err(InvalidObservation {
                    row,
                    pass: Pass::Collecting,
                });
            }
            known.insert(key);
        }
    }
    let mut decisions = Vec::with_capacity(rows.len());
    for (row, observation) in rows.iter().enumerate() {
        decisions.push(match *observation {
            Observation::NotDirectory => Visibility::NotDirectory,
            Observation::Directory {
                filtering: None, ..
            } => Visibility::KeepUnresolved,
            Observation::Directory {
                filtering: Some(key),
                ..
            } => {
                if !canonical_shape(key) {
                    return Err(InvalidObservation {
                        row,
                        pass: Pass::Filtering,
                    });
                }
                // The source literally appends File.separator, including when key
                // is "/". A strict prefix cannot be equal to the parent itself.
                let prefix = format!("{key}/");
                let descendant = known
                    .range::<str, _>((Included(prefix.as_str()), Unbounded))
                    .next()
                    .is_some_and(|other| other.starts_with(&prefix));
                if descendant {
                    Visibility::Ancestor
                } else {
                    Visibility::KeepNoObservedDescendant
                }
            }
        });
    }
    Ok(Projection { decisions })
}
