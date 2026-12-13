//! Display-only comparison of v0.46.0 WorkspaceManager guest labels and
//! shared-storage UI hints. Synthetic observations, never path handles.
//! A label or hint proves neither registration nor access, ownership or mounts.
use crate::projection::canonical_shape;

// The literal used by the old shared-root fallback. Not a path to open.
const SHARED_ROOT_SPELLING: &str = "/storage/emulated/0";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Canonical<'a> {
    /// Already-observed absolute key, not an instruction to canonicalize.
    Key(&'a str),
    Threw,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Query {
    Directory,
    InternalRoot,
    SharedRoot,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    /// A malformed input claiming successful canonicalization is not a lookup failure.
    InvalidObservation(Query),
    CanonicalLookupThrew(Query),
    OutsideBothRoots,
    RegistrationLookupThrew,
}

impl<'a> Canonical<'a> {
    fn observed(self, query: Query) -> Result<Option<&'a str>, Error> {
        match self {
            Self::Threw => Ok(None),
            Self::Key(key) if canonical_shape(key) => Ok(Some(key)),
            Self::Key(_) => Err(Error::InvalidObservation(query)),
        }
    }

    fn required(self, query: Query) -> Result<&'a str, Error> {
        self.observed(query)?
            .ok_or(Error::CanonicalLookupThrew(query))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Space {
    Internal,
    Shared,
}

/// A historical presentation value only. It is not a validated destination
/// and does not qualify a row for WebChat, a file operation or a terminal.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GuestLabel<'a> {
    space: Space,
    suffix: &'a str,
}

impl GuestLabel<'_> {
    pub const fn space(self) -> Space {
        self.space
    }

    /// The old formatter can display a space root. A root is not a project.
    pub const fn is_root(self) -> bool {
        self.suffix.is_empty()
    }

    pub fn display_text(self) -> String {
        let prefix = match self.space {
            Space::Internal => "/workspace",
            Space::Shared => "/sdcard",
        };
        format!("{prefix}{}", self.suffix)
    }
}

// Literal equality or root + slash, including the historical "//" edge for
// root "/". Never canonicalize or sanitize a failed lookup's raw fallback.
fn suffix<'a>(key: &'a str, root: &str) -> Option<&'a str> {
    key.strip_prefix(root)
        .filter(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// Reproduce linuxPathFor. All three lookups happen in order before any
/// selection. An internal match wins even if the shared root is more specific.
pub fn linux_path_for<'a>(
    directory: Canonical<'a>,
    internal: Canonical<'_>,
    shared: Canonical<'_>,
) -> Result<GuestLabel<'a>, Error> {
    let key = directory.required(Query::Directory)?;
    let private = internal.required(Query::InternalRoot)?;
    let shared_key = shared.required(Query::SharedRoot)?;
    for (space, root) in [(Space::Internal, private), (Space::Shared, shared_key)] {
        if let Some(suffix) = suffix(key, root) {
            return Ok(GuestLabel { space, suffix });
        }
    }
    Err(Error::OutsideBothRoots)
}

/// Synthetic result of an independent findByName call, not a credential.
/// The stored spelling can differ from the canonical observation. It must
/// never be substituted into linux_path_for on lookup failure.
#[derive(Clone, Copy)]
pub enum Registration<'a> {
    Missing,
    Threw,
    Found {
        stored: &'a str,
        canonical: Canonical<'a>,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Fallback {
    StoredSpelling,
    SharedRootSpelling,
    BothSpellings,
}

/// Not a private/shared authorization decision. A miss does not identify a
/// private project; a positive legacy hint may come solely from raw text.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StorageHint {
    ReservedName,
    MissingRegistration,
    CanonicalInsideShared,
    CanonicalOutsideShared,
    Unresolved {
        fallback: Fallback,
        legacy_match: bool,
    },
}

impl StorageHint {
    /// The historical Boolean consumed by the UI, not an access check.
    pub const fn legacy_indicator(self) -> bool {
        match self {
            Self::ReservedName | Self::CanonicalInsideShared => true,
            Self::MissingRegistration | Self::CanonicalOutsideShared => false,
            Self::Unresolved { legacy_match, .. } => legacy_match,
        }
    }

    /// None if no comparison of two canonical observations was possible.
    pub const fn observed_shared_membership(self) -> Option<bool> {
        match self {
            Self::CanonicalInsideShared => Some(true),
            Self::CanonicalOutsideShared => Some(false),
            _ => None,
        }
    }
}

/// Reproduce usesSharedStorage separately. The exact reserved name bypasses
/// the registry; neither a name nor a guest path is parsed to infer a row.
/// Directory and shared root may each fail independently. Preserve only the
/// Boolean and its uncertainty, never the raw spelling in the output.
pub fn uses_shared_storage(
    name: &str,
    registration: Registration<'_>,
    shared: Canonical<'_>,
) -> Result<StorageHint, Error> {
    if name == "sdcard" {
        return Ok(StorageHint::ReservedName);
    }
    let (stored, canonical) = match registration {
        Registration::Missing => return Ok(StorageHint::MissingRegistration),
        Registration::Threw => return Err(Error::RegistrationLookupThrew),
        Registration::Found { stored, canonical } => (stored, canonical),
    };
    let directory = canonical.observed(Query::Directory)?;
    let root = shared.observed(Query::SharedRoot)?;
    let legacy_match = suffix(
        directory.unwrap_or(stored),
        root.unwrap_or(SHARED_ROOT_SPELLING),
    )
    .is_some();
    let fallback = match (directory, root) {
        (Some(_), Some(_)) => {
            return Ok(if legacy_match {
                StorageHint::CanonicalInsideShared
            } else {
                StorageHint::CanonicalOutsideShared
            })
        }
        (None, Some(_)) => Fallback::StoredSpelling,
        (Some(_), None) => Fallback::SharedRootSpelling,
        (None, None) => Fallback::BothSpellings,
    };
    Ok(StorageHint::Unresolved {
        fallback,
        legacy_match,
    })
}
