//! Single synthetic WorkspaceEntity -> historical seven-field display.
//! No discovery, registry, sorting, permissions, files, mounts or mutations.
//! A visible row is not proof it can be opened or modified.
use crate::{
    detection::{self, Check},
    entries::is_staging,
    guest_display::{self, Canonical},
    package_label, size, ProjectType, UNLINKED,
};

/// Mirrors all four columns. The stored spelling is opaque, not a path
/// to resolve. created_at_ms is not part of the historical display.
#[derive(Clone, Copy)]
pub struct Entity<'a> {
    pub name: &'a str,
    pub path: &'a str,
    pub created_at_ms: i64,
    pub owns_directory: bool,
}

/// The initial File.list() is not the later type or size listing.
#[derive(Clone, Copy)]
pub enum InitialNames<'a> {
    Returned(&'a [&'a str]),
    Null,
    Threw,
}

/// Independent observations in source order. Do not manufacture one
/// observation from another; filesystem state could differ between calls.
#[derive(Clone, Copy)]
pub struct Snapshot<'a> {
    pub initially_directory: Check,
    pub initial_names: InitialNames<'a>,
    pub type_inputs: detection::Observations<'a>,
    pub label_inputs: package_label::Inputs<'a>,
    pub directory: Canonical<'a>,
    pub internal_root: Canonical<'a>,
    pub shared_root: Canonical<'a>,
    pub size_nodes: &'a [size::Node],
    pub size_root_is_file: Check,
}

/// Exactly the seven legacy display fields. Name and path retain the stored
/// spelling; the guest label comes from an independent canonical observation.
/// owns_directory is a historical bit only, not permission. size_bytes can
/// wrap. package_name preserves untrusted, potentially malformed UTF-16.
#[derive(Clone, Copy)]
pub struct Fields<'a> {
    pub name: &'a str,
    pub path: &'a str,
    pub linux_path: guest_display::GuestLabel<'a>,
    pub size_bytes: i64,
    pub owns_directory: bool,
    pub project_type: ProjectType,
    pub package_name: &'a [u16],
}

/// Extra evidence, never part of a registration or authorization decision.
/// The old conversion does not reject an unlink marker or a stored spelling
/// that differs from the observed directory. Keep those facts visible.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Review {
    pub unlink_observed: bool,
    pub stored_spelling_differs: bool,
    pub type_basis: detection::Basis,
    pub label_status: package_label::Status,
    /// Separate the historical signed sum from the mathematical observed
    /// sum, unavailable listings, and link exclusions. Neither is a quota.
    pub estimate: size::Size,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Hidden {
    NotDirectory,
    ListingUnavailable,
    PendingImport { index: usize },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Failure {
    DirectoryThrew,
    ListingThrew,
    /// Inconsistent synthetic input, not a legacy lookup exception.
    InvalidDirectName {
        index: usize,
    },
    Type(detection::Query),
    Guest(guest_display::Error),
    Size(size::Error),
}

#[derive(Clone, Copy)]
pub enum Conversion<'a> {
    /// The original method returned null, not an exception or deletion.
    Hidden(Hidden),
    Display {
        fields: Fields<'a>,
        review: Review,
    },
}

/// No partially converted row is exposed if a later query throws. The
/// caller's decision to suppress errors in a particular list is separate.
pub fn project_from_entity<'a>(
    entity: Entity<'a>,
    snapshot: &Snapshot<'a>,
) -> Result<Conversion<'a>, Failure> {
    match snapshot.initially_directory {
        Check::No => return Ok(Conversion::Hidden(Hidden::NotDirectory)),
        Check::Threw => return Err(Failure::DirectoryThrew),
        Check::Yes => {}
    }
    let names = match snapshot.initial_names {
        InitialNames::Returned(names) => names,
        InitialNames::Null => return Ok(Conversion::Hidden(Hidden::ListingUnavailable)),
        InitialNames::Threw => return Err(Failure::ListingThrew),
    };
    let mut unlink_observed = false;
    for (index, &name) in names.iter().enumerate() {
        if matches!(name, "" | "." | "..") || name.contains(['/', '\0']) {
            return Err(Failure::InvalidDirectName { index });
        }
        if is_staging(name) {
            return Ok(Conversion::Hidden(Hidden::PendingImport { index }));
        }
        unlink_observed |= name == UNLINKED;
    }

    let detected = detection::detect_project_type(&snapshot.type_inputs).map_err(Failure::Type)?;
    let label = package_label::extract_package_name(detected.kind, &snapshot.label_inputs);
    let guest = guest_display::linux_path_for(
        snapshot.directory,
        snapshot.internal_root,
        snapshot.shared_root,
    )
    .map_err(Failure::Guest)?;
    let estimate =
        size::size_of(snapshot.size_nodes, snapshot.size_root_is_file).map_err(Failure::Size)?;
    Ok(Conversion::Display {
        fields: Fields {
            name: entity.name,
            path: entity.path,
            linux_path: guest,
            size_bytes: estimate.legacy_bytes,
            owns_directory: entity.owns_directory,
            project_type: detected.kind,
            package_name: label.as_utf16(),
        },
        review: Review {
            unlink_observed,
            stored_spelling_differs: snapshot.directory != Canonical::Key(entity.path),
            type_basis: detected.basis,
            label_status: label.status(),
            estimate,
        },
    })
}
