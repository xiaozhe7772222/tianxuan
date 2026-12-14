//! Pure suffix of listProjects, after the second read and lock release.
//! No discovery, registration, IO or authority. This is not observeProjects.
use crate::{
    observe::{convert_rows, project_rows, Batch, BatchError, Decision, Display, Row},
    order::{sorted_rows, Name, SortError},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ListError {
    /// Includes an outer directory exception or invalid synthetic observations.
    Batch(BatchError),
    /// A nonempty context slice must correspond to all original ordinals.
    ContextCount { rows: usize, contexts: usize },
    /// Missing or malformed contextual evidence, not a caught row exception.
    Order(SortError),
}

pub struct Listed<'a> {
    conversion_order: Vec<usize>,
    batch: Batch<'a>,
}

impl<'a> Listed<'a> {
    /// All retained source ordinals in actual visitation order, including
    /// rows that later returned null or threw. No conversions are retried.
    pub fn conversion_order(&self) -> &[usize] {
        &self.conversion_order
    }

    /// Diagnostics remain indexed by the original second-read ordinal.
    pub fn decisions(&self) -> &[Decision] {
        self.batch.decisions()
    }

    /// Successful seven-field conversions in stable comparison order.
    pub fn displayed(&self) -> &[Display<'a>] {
        self.batch.displayed()
    }
}

/// Apply lines 169–171 to one supplied synthetic second-read batch.
/// Do not synthesize that read from an earlier snapshot and discoveries.
/// Keys derive only from the original Entity.name, never from a marker,
/// directory, package label or caller-supplied replacement spelling.
///
/// Supply an empty slice if no word boundaries are available, otherwise
/// one optional observation per original row. A compared name containing
/// capital sigma needs the explicit word boundaries described by Name.
/// Entity names must be representable as str; never repair broken input
/// with replacement characters to make it sortable.
pub fn list_after_read<'a>(
    rows: &[Row<'a>],
    word_boundaries: &[Option<&[usize]>],
) -> Result<Listed<'a>, ListError> {
    let projection = project_rows(rows).map_err(ListError::Batch)?;
    if !word_boundaries.is_empty() && word_boundaries.len() != rows.len() {
        return Err(ListError::ContextCount {
            rows: rows.len(),
            contexts: word_boundaries.len(),
        });
    }
    let conversion_order = {
        let originals: Vec<Vec<_>> = rows
            .iter()
            .map(|row| row.entity.name.encode_utf16().collect())
            .collect();
        let names: Vec<_> = originals
            .iter()
            .enumerate()
            .map(|(row, original)| Name {
                original,
                word_boundaries: word_boundaries.get(row).copied().flatten(),
            })
            .collect();
        sorted_rows(&projection, &names).map_err(ListError::Order)?
    };
    // Sort before mapNotNull. Sorting already-displayed records would
    // lose exception order and incorrectly bypass missing evidence.
    let batch = convert_rows(rows, &projection, conversion_order.iter().copied())
        .map_err(ListError::Batch)?;
    Ok(Listed {
        conversion_order,
        batch,
    })
}
