//! Read-only conflict review for an already existing, ordinary private directory.
//! Compare two historical checks, never grant a request or produce mutation commands.
//! No raw paths, registry handles, filesystem operations or user data sources.
use crate::transaction::{AliasProbe, PriorAlias};
use crate::{Field, MetadataProbe, ProjectType, SelectedName};
use std::collections::{btree_map::Entry, BTreeMap};

/// Synthetic relationship of a stored path to the same, existing private target.
/// A canonical lookup failure is NOT evidence of absence or path inequality.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RegisteredPath {
    SameCanonicalTarget,
    OtherPrivate {
        canonical_equals_absolute: bool,
        absent_confirmed_without_following_links: bool,
    },
    OutsidePrivate,
    CanonicalLookupFailed,
}

/// All four legacy Room columns. Dates and ownership are intentionally not
/// consulted by these conflict predicates and are never inherited by the review.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RegisteredRow<'a> {
    pub name: &'a str,
    pub path: RegisteredPath,
    pub created_at_ms: i64,
    pub owns_directory: bool,
}

#[derive(Clone, Copy)]
pub enum Marker<'a> {
    Absent,
    /// A marker object exists but did not yield a trusted bounded field probe.
    Unavailable,
    Probe(&'a MetadataProbe),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OtherContents {
    None,
    Present,
    ListingUnavailable,
}

/// Both routes concern a pre-existing directory strictly below the private root.
/// An alias resolving inside that root is distinct from an exact canonical request.
/// Count project metadata, unlink and staging names separately from other entries.
#[derive(Clone, Copy)]
pub struct ExistingPrivateTarget<'a> {
    pub canonical_equals_requested: bool,
    pub marker: Marker<'a>,
    pub unlink_marker: bool,
    pub staging_name: bool,
    pub other_contents: OtherContents,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TypeField {
    Missing,
    Empty,
    Unknown,
    Known(ProjectType),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AliasField {
    Missing,
    Invalid,
    SelectedName,
    OtherRegisteredName { row: usize },
    OtherName,
}

/// Why the selected name is already present in the registry.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NameRelation {
    SameDirectory,
    DifferentPrivate,
    ConfirmedMissingPrivate,
    OutsidePrivate,
    Unresolved,
}

/// Extra diagnostic information. Neither old check uses marker identity as authority.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Finding {
    RegisteredName { row: usize, relation: NameRelation },
    OtherAliasAtTarget { row: usize },
    UnresolvedOtherPath { row: usize },
    NonCanonicalRequest,
    UnlinkMarker,
    StagingName,
    OtherEntries,
    ListingUnavailable,
    UnavailableMarker,
    MarkerFields { name: AliasField, kind: TypeField },
}

/// Historical stopping points for createProject(EMPTY, blank templateId).
/// Reaching a check boundary is NOT a prediction of successful registration.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LinkBoundary {
    ExistingName,
    DirectoryAlreadyLinked,
    BeforeUnlinkMarkerCleanup,
}

/// Historical stopping points for local archive import into the same target.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ArchiveBoundary {
    ExistingName,
    ExistingNameLookupFailed,
    NonCanonicalTarget,
    DirectoryAlreadyLinked,
    EmptyDirectoryRequired,
    BeforeMaterialization,
}

#[derive(Debug, Eq, PartialEq)]
pub struct Review {
    /// All independent review points, including rows the old any() could skip.
    /// An empty list is not authorization or a replacement decision.
    pub findings: Vec<Finding>,
    pub legacy_link: LinkBoundary,
    pub legacy_archive: ArchiveBoundary,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DuplicatePrimaryKey {
    pub first: usize,
    pub repeated: usize,
}

fn relation(path: RegisteredPath) -> NameRelation {
    match path {
        RegisteredPath::SameCanonicalTarget => NameRelation::SameDirectory,
        RegisteredPath::OtherPrivate {
            canonical_equals_absolute,
            absent_confirmed_without_following_links,
        } => {
            let prior = PriorAlias::from_probe(Some(AliasProbe {
                inside_private_root: true,
                canonical_equals_absolute,
                absence_confirmed_without_following_links: absent_confirmed_without_following_links,
            }));
            if prior == PriorAlias::MissingCanonicalPrivate {
                NameRelation::ConfirmedMissingPrivate
            } else {
                NameRelation::DifferentPrivate
            }
        }
        RegisteredPath::OutsidePrivate => NameRelation::OutsidePrivate,
        RegisteredPath::CanonicalLookupFailed => NameRelation::Unresolved,
    }
}

fn marker_fields(probe: &MetadataProbe, selected: &str, names: &BTreeMap<&str, usize>) -> Finding {
    let kind = match probe.field(Field::Type) {
        None => TypeField::Missing,
        Some([]) => TypeField::Empty,
        Some(_) => probe
            .recognized_type()
            .map_or(TypeField::Unknown, TypeField::Known),
    };
    let name = match probe.field(Field::Name) {
        None => AliasField::Missing,
        Some(units) => match String::from_utf16(units) {
            Ok(value) if SelectedName::parse(&value).is_ok() => {
                if value == selected {
                    AliasField::SelectedName
                } else if let Some(&row) = names.get(value.as_str()) {
                    AliasField::OtherRegisteredName { row }
                } else {
                    AliasField::OtherName
                }
            }
            _ => AliasField::Invalid,
        },
    };
    Finding::MarkerFields { name, kind }
}

/// Compare a prevalidated user label with one stable synthetic Room snapshot.
/// Never treat a malformed duplicate name as a valid REPLACE or pick a winner.
/// Matching canonical paths under different names, by contrast, are observable.
pub fn review_existing(
    selected: SelectedName<'_>,
    target: ExistingPrivateTarget<'_>,
    registry: &[RegisteredRow<'_>],
) -> Result<Review, DuplicatePrimaryKey> {
    let mut names = BTreeMap::new();
    let mut findings = Vec::new();
    let mut claim = None;
    let mut duplicate = false;
    for (row, entry) in registry.iter().enumerate() {
        match names.entry(entry.name) {
            Entry::Occupied(existing) => {
                return Err(DuplicatePrimaryKey {
                    first: *existing.get(),
                    repeated: row,
                })
            }
            Entry::Vacant(slot) => {
                slot.insert(row);
            }
        }
        if entry.name == selected.as_str() {
            let relation = relation(entry.path);
            claim = Some(relation);
            findings.push(Finding::RegisteredName { row, relation });
        } else {
            match entry.path {
                RegisteredPath::SameCanonicalTarget => {
                    duplicate = true;
                    findings.push(Finding::OtherAliasAtTarget { row });
                }
                RegisteredPath::CanonicalLookupFailed => {
                    findings.push(Finding::UnresolvedOtherPath { row })
                }
                _ => {}
            }
        }
    }
    if !target.canonical_equals_requested {
        findings.push(Finding::NonCanonicalRequest);
    }
    if target.unlink_marker {
        findings.push(Finding::UnlinkMarker);
    }
    if target.staging_name {
        findings.push(Finding::StagingName);
    }
    match target.other_contents {
        OtherContents::None => {}
        OtherContents::Present => findings.push(Finding::OtherEntries),
        OtherContents::ListingUnavailable => findings.push(Finding::ListingUnavailable),
    }
    match target.marker {
        Marker::Absent => {}
        Marker::Unavailable => findings.push(Finding::UnavailableMarker),
        Marker::Probe(probe) => findings.push(marker_fields(probe, selected.as_str(), &names)),
    }

    let legacy_link = if claim.is_some() {
        LinkBoundary::ExistingName
    } else if duplicate {
        LinkBoundary::DirectoryAlreadyLinked
    } else {
        LinkBoundary::BeforeUnlinkMarkerCleanup
    };
    let legacy_archive = match claim {
        Some(NameRelation::Unresolved) => ArchiveBoundary::ExistingNameLookupFailed,
        Some(existing) if existing != NameRelation::ConfirmedMissingPrivate => {
            ArchiveBoundary::ExistingName
        }
        _ if !target.canonical_equals_requested => ArchiveBoundary::NonCanonicalTarget,
        _ if duplicate => ArchiveBoundary::DirectoryAlreadyLinked,
        _ if target.unlink_marker
            || target.staging_name
            || !matches!(target.marker, Marker::Absent)
            || target.other_contents != OtherContents::None =>
        {
            ArchiveBoundary::EmptyDirectoryRequired
        }
        _ => ArchiveBoundary::BeforeMaterialization,
    };
    Ok(Review {
        findings,
        legacy_link,
        legacy_archive,
    })
}
