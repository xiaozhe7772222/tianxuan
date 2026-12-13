//! One already-emitted list from observeProjects, not listProjects.
//! Pure synthetic observations only. No IO, Flow, discovery, sorting,
//! writes, permissions or registration. Ordinals refer to this batch only.
use crate::{
    guest_display,
    project::{project_from_entity, Conversion, Entity, Failure, Fields, Hidden, Review, Snapshot},
    projection::{project_registered, InvalidObservation, Observation, Projection, Visibility},
    size,
};

/// The outer isDirectory test is outside both layers of runCatching.
/// A thrown check here prevents *any* row conversion in this emission.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Initial<'a> {
    DirectoryThrew,
    Observed(Observation<'a>),
}

#[derive(Clone, Copy)]
pub struct Row<'a> {
    pub entity: Entity<'a>,
    pub initial: Initial<'a>,
    /// Independent later observations, consulted only for retained rows.
    pub conversion: Snapshot<'a>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BatchError {
    DirectoryThrew {
        row: usize,
    },
    /// A malformed synthetic key is not an unavailable canonical path.
    InvalidProjection(InvalidObservation),
    /// Do not pass input corruption off as a suppressed legacy exception.
    InvalidConversion {
        row: usize,
        reason: Failure,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Outcome {
    Filtered,
    ReturnedNull(Hidden),
    Suppressed(Failure),
    Displayed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Decision {
    pub visibility: Visibility,
    pub outcome: Outcome,
}

/// Only the seven fields correspond to a historical WorkspaceProject.
/// Neither an original row number nor a display label grants access.
#[derive(Clone, Copy)]
pub struct Display<'a> {
    pub row: usize,
    pub fields: Fields<'a>,
    pub review: Review,
}

pub struct Batch<'a> {
    decisions: Vec<Decision>,
    displayed: Vec<Display<'a>>,
}

impl<'a> Batch<'a> {
    /// Diagnostics in input order, including rows absent from the result.
    pub fn decisions(&self) -> &[Decision] {
        &self.decisions
    }

    /// Same order and multiplicity as the old mapNotNull output.
    pub fn displayed(&self) -> &[Display<'a>] {
        &self.displayed
    }
}

// Exhaustive by design: if a new failure is introduced, explicitly decide
// whether the legacy projection could catch it. No registry call occurs here.
fn is_legacy_exception(reason: Failure) -> bool {
    use guest_display::Error as Guest;
    use size::Error as Size;
    match reason {
        Failure::DirectoryThrew
        | Failure::ListingThrew
        | Failure::Type(_)
        | Failure::Guest(Guest::CanonicalLookupThrew(_) | Guest::OutsideBothRoots)
        | Failure::Size(Size::Threw { .. }) => true,
        Failure::InvalidDirectName { .. }
        | Failure::Guest(Guest::InvalidObservation(_) | Guest::RegistrationLookupThrew)
        | Failure::Size(
            Size::EmptySnapshot | Size::InvalidParent { .. } | Size::InvalidLength { .. },
        ) => false,
    }
}

/// Complete both filter passes before converting any row. A child can
/// suppress its parent even if its own conversion later fails or returns
/// null. Never restore the parent, coalesce aliases, or re-sort DAO order.
pub fn observe_batch<'a>(rows: &[Row<'a>]) -> Result<Batch<'a>, BatchError> {
    let projection = project_rows(rows)?;
    convert_rows(rows, &projection, projection.retained_rows())
}

// The outer directory and two canonical passes are identical in both
// legacy paths. They must finish before ordering or per-row conversion.
pub(crate) fn project_rows(rows: &[Row<'_>]) -> Result<Projection, BatchError> {
    let mut initial = Vec::with_capacity(rows.len());
    for (row, item) in rows.iter().enumerate() {
        match item.initial {
            Initial::DirectoryThrew => return Err(BatchError::DirectoryThrew { row }),
            Initial::Observed(observation) => initial.push(observation),
        }
    }
    project_registered(&initial).map_err(BatchError::InvalidProjection)
}

// Only called with the retained ordinals of this exact projection, in
// source order (observe) or stable lowercase-key order (list). Preserve
// diagnostic indexing even when the actual conversion order differs.
pub(crate) fn convert_rows<'a>(
    rows: &[Row<'a>],
    projection: &Projection,
    ordinals: impl IntoIterator<Item = usize>,
) -> Result<Batch<'a>, BatchError> {
    let mut decisions: Vec<_> = projection
        .decisions()
        .iter()
        .map(|&visibility| Decision {
            visibility,
            outcome: Outcome::Filtered,
        })
        .collect();
    let mut displayed = Vec::new();
    for row in ordinals {
        let item = &rows[row];
        debug_assert!(decisions[row].visibility.retained());
        debug_assert_eq!(decisions[row].outcome, Outcome::Filtered);
        decisions[row].outcome = match project_from_entity(item.entity, &item.conversion) {
            Ok(Conversion::Display { fields, review }) => {
                displayed.push(Display {
                    row,
                    fields,
                    review,
                });
                Outcome::Displayed
            }
            Ok(Conversion::Hidden(reason)) => Outcome::ReturnedNull(reason),
            Err(reason) if is_legacy_exception(reason) => Outcome::Suppressed(reason),
            Err(reason) => return Err(BatchError::InvalidConversion { row, reason }),
        };
    }
    debug_assert!(decisions
        .iter()
        .all(|d| d.visibility.retained() == (d.outcome != Outcome::Filtered)));
    Ok(Batch {
        decisions,
        displayed,
    })
}
