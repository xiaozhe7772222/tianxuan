//! Read-only, by-name compatibility for synthetic harness_sessions rows and batch views.
//! No database handles, conversion to authority, UI defaults or I/O.
//! Borrow JVM UTF-16 units verbatim, including empty values and unpaired surrogates.
//! Values intentionally have no Debug implementation. See SESSION.md.

/// Declared *complete* source layout. Never infer absence from a partial projection.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// Exact exported layout for the stated Room version (27 through 57).
    Exported(i32),
    /// Intermediate schema 52 whose harness_sessions already has runMode.
    V52WithRunMode,
}

/// One already classified storage value. Unsupported storage is never coerced.
#[derive(Clone, Copy)]
pub enum Cell<'a> {
    Null,
    Text(&'a [u16]),
    Integer(i64),
    Other,
}

/// Stored(None) and Added(None) are observably different.
#[derive(PartialEq, Eq)]
pub enum Sourced<T> {
    Stored(T),
    /// Value determined solely by the specified version transition.
    Added(T),
}

/// The 14 version-57 columns; a historical mode or workspace grants nothing.
#[derive(PartialEq, Eq)]
pub struct Session<'a> {
    pub id: &'a [u16],
    pub title: &'a [u16],
    pub created_at: i64,
    pub updated_at: i64,
    pub model_id: Option<&'a [u16]>,
    pub model_variant: Sourced<Option<&'a [u16]>>,
    pub workspace: &'a [u16],
    pub project_type: &'a [u16],
    pub approval_mode: &'a [u16],
    pub run_mode: Sourced<&'a [u16]>,
    pub parent_session_id: Sourced<Option<&'a [u16]>>,
    pub is_seeded: Sourced<bool>,
    pub origin: Sourced<Option<&'a [u16]>>,
    pub delegation_depth: Sourced<Option<i32>>,
}

/// Only fixed column labels appear here, never supplied names or row values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapError {
    UnsupportedLayout,
    UnknownColumn,
    Unexpected(&'static str),
    Duplicate(&'static str),
    Missing(&'static str),
    NullRequired(&'static str),
    WrongStorage(&'static str),
    InvalidBoolean,
    DepthOutOfRange,
}

struct Slot<'a> {
    name: &'static str,
    since: i32,
    value: Cell<'a>,
    present: bool,
}

impl<'a> Slot<'a> {
    fn base(name: &'static str) -> Self {
        // Unused placeholder: every base column must be supplied, even when nullable.
        Self::added(name, 27, Cell::Null)
    }

    fn added(name: &'static str, since: i32, value: Cell<'a>) -> Self {
        Self {
            name,
            since,
            value,
            present: false,
        }
    }

    fn sourced<T>(&self, value: T) -> Sourced<T> {
        if self.present {
            Sourced::Stored(value)
        } else {
            Sourced::Added(value)
        }
    }

    fn optional_text(&self) -> Result<Option<&'a [u16]>, MapError> {
        match self.value {
            Cell::Null => Ok(None),
            Cell::Text(s) => Ok(Some(s)),
            _ => Err(MapError::WrongStorage(self.name)),
        }
    }

    fn text(&self) -> Result<&'a [u16], MapError> {
        self.optional_text()?
            .ok_or(MapError::NullRequired(self.name))
    }

    fn integer(&self) -> Result<i64, MapError> {
        match self.value {
            Cell::Integer(n) => Ok(n),
            Cell::Null => Err(MapError::NullRequired(self.name)),
            _ => Err(MapError::WrongStorage(self.name)),
        }
    }
}

/// Map a named, predecoded row. No implicit version upgrades, inferred permissions,
/// partial output, lossy coercion, or guessing a missing column from its Kotlin default.
pub fn map_session<'a>(
    layout: Layout,
    cells: &[(&str, Cell<'a>)],
) -> Result<Session<'a>, MapError> {
    let (version, run_mode_since) = match layout {
        Layout::Exported(v @ 27..=57) => (v, 53),
        Layout::V52WithRunMode => (52, 52),
        _ => return Err(MapError::UnsupportedLayout),
    };
    const BUILD: &[u16] = &[98, 117, 105, 108, 100]; // UTF-16 "build"
    let mut columns = [
        Slot::base("id"),
        Slot::base("title"),
        Slot::base("createdAt"),
        Slot::base("updatedAt"),
        Slot::base("modelId"),
        Slot::added("modelVariant", 39, Cell::Null),
        Slot::base("workspace"),
        Slot::base("projectType"),
        Slot::base("approvalMode"),
        Slot::added("runMode", run_mode_since, Cell::Text(BUILD)),
        Slot::added("parentSessionId", 57, Cell::Null),
        Slot::added("isSeeded", 57, Cell::Integer(0)),
        Slot::added("origin", 57, Cell::Null),
        Slot::added("delegationDepth", 57, Cell::Null),
    ];
    for &(name, value) in cells {
        let slot = columns
            .iter_mut()
            .find(|s| s.name == name)
            .ok_or(MapError::UnknownColumn)?;
        if version < slot.since {
            return Err(MapError::Unexpected(slot.name));
        }
        if slot.present {
            return Err(MapError::Duplicate(slot.name));
        }
        slot.value = value;
        slot.present = true;
    }
    for slot in &columns {
        if version >= slot.since && !slot.present {
            return Err(MapError::Missing(slot.name));
        }
    }
    let [id, title, created, updated, model, variant, workspace, project, approval, run, parent, seeded, origin, depth] =
        columns;
    let is_seeded = match seeded.integer()? {
        0 => false,
        1 => true,
        _ => return Err(MapError::InvalidBoolean),
    };
    let delegation_depth = match depth.value {
        Cell::Null => None,
        _ => Some(i32::try_from(depth.integer()?).map_err(|_| MapError::DepthOutOfRange)?),
    };
    Ok(Session {
        id: id.text()?,
        title: title.text()?,
        created_at: created.integer()?,
        updated_at: updated.integer()?,
        model_id: model.optional_text()?,
        model_variant: variant.sourced(variant.optional_text()?),
        workspace: workspace.text()?,
        project_type: project.text()?,
        approval_mode: approval.text()?,
        run_mode: run.sourced(run.text()?),
        parent_session_id: parent.sourced(parent.optional_text()?),
        is_seeded: seeded.sourced(is_seeded),
        origin: origin.sourced(origin.optional_text()?),
        delegation_depth: depth.sourced(delegation_depth),
    })
}

/// One supplied listAll batch. There is no SQL ordering contract or implicit filter.
pub fn list_all<'batch, 'text>(rows: &'batch [Session<'text>]) -> &'batch [Session<'text>] {
    rows
}

/// One observeAll emission, not a subscription. Return references, leaving input untouched.
/// Equal updates keep the supplied order locally; the legacy DAO has no secondary key
/// and may supply a different tie order on another read.
pub fn observe_all<'batch, 'text>(rows: &'batch [Session<'text>]) -> Vec<&'batch Session<'text>> {
    let mut ordered: Vec<_> = list_all(rows).iter().collect();
    ordered.sort_by_key(|row| std::cmp::Reverse(row.updated_at));
    ordered
}

/// The DAO's nullable [start, end) bounds apply to creation, never last update.
/// Refuse a count that cannot fit the declared Kotlin Int rather than narrowing it.
pub fn count_in_range(
    rows: &[Session<'_>],
    start: Option<i64>,
    end: Option<i64>,
) -> Result<i32, std::num::TryFromIntError> {
    let matches = list_all(rows)
        .iter()
        .filter(|row| {
            start.is_none_or(|lower| row.created_at >= lower)
                && end.is_none_or(|upper| row.created_at < upper)
        })
        .count();
    dao_count(matches)
}

fn dao_count(total: usize) -> Result<i32, std::num::TryFromIntError> {
    total.try_into()
}

/// The four fields selected by the legacy findLineage query, including provenance.
/// No title, session id, mode, clock or workspace. Metadata does not grant authority.
pub struct Lineage<'batch, 'text> {
    pub parent_session_id: &'batch Sourced<Option<&'text [u16]>>,
    pub is_seeded: &'batch Sourced<bool>,
    pub origin: &'batch Sourced<Option<&'text [u16]>>,
    pub delegation_depth: &'batch Sourced<Option<i32>>,
}

/// Exact id match on a batch with the source table's unique primary key.
/// A matching row with empty lineage is still Some; only absence is None.
pub fn find_lineage<'batch, 'text>(
    rows: &'batch [Session<'text>],
    id: &[u16],
) -> Option<Lineage<'batch, 'text>> {
    rows.iter().find(|row| row.id == id).map(|row| Lineage {
        parent_session_id: &row.parent_session_id,
        is_seeded: &row.is_seeded,
        origin: &row.origin,
        delegation_depth: &row.delegation_depth,
    })
}

/// Direct parent equality only, independent of whether a parent row exists.
/// Stable ties are local to the synthetic input, not an additional database key.
pub fn find_children<'batch, 'text>(
    rows: &'batch [Session<'text>],
    parent_id: &[u16],
) -> Vec<&'batch Session<'text>> {
    let mut children: Vec<_> = rows
        .iter()
        .filter(|row| match &row.parent_session_id {
            Sourced::Stored(value) | Sourced::Added(value) => *value == Some(parent_id),
        })
        .collect();
    children.sort_by_key(|row| row.created_at);
    children
}

/// DAO findById: no default row or fallback id. Input assumes the unique primary key.
pub fn find_by_id<'batch, 'text>(
    rows: &'batch [Session<'text>],
    id: &[u16],
) -> Option<&'batch Session<'text>> {
    rows.iter().find(|row| row.id == id)
}

/// Choose only the id from a supplied successful first observeAll batch.
/// Preserve that batch's order; neither missing emissions nor read errors are empty batches.
/// This selection does not create, load, resume or authorize a session.
pub fn restore_candidate<'text>(
    first_batch: &[&Session<'text>],
    preferred_id: &[u16],
) -> Option<&'text [u16]> {
    first_batch
        .iter()
        .find(|row| row.id == preferred_id)
        .or_else(|| first_batch.first())
        .map(|row| row.id)
}

#[cfg(test)]
mod tests {
    use super::dao_count;

    #[test]
    fn refuse_counts_outside_kotlin_int_without_allocating_giant_batches() {
        assert_eq!(dao_count(i32::MAX as usize), Ok(i32::MAX));
        assert!(dao_count(i32::MAX as usize + 1).is_err());
    }
}
