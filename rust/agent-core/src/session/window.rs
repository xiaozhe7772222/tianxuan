//! Audit the v0.46.0 A174–199 branch without performing compaction.
//! A returned slice is an observation of A193's messages only. It is not
//! evidence of a new summary, a particular fallback, or a durable write.
use super::{
    assembler::Observation,
    fold::{fold_parts, FoldParts, FoldPreview, FoldStop, Layers},
    ordinary::OrdinaryInput,
};
use crate::{context::stale::project_for_usage_v0460, message::HarnessMessage};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowOrigin {
    Initial,
    ObservedReturn,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowStop {
    Prior(FoldStop),
    Unread,
    Failed,
    Cancelled,
    UnexpectedObservation,
}

/// Counts only. No returned rows, replay text, IDs or storage handles.
/// Some(n) counts the A190 prefix; it never constructs a replay request.
#[derive(Clone, Copy, PartialEq, Eq)]
#[must_use]
#[non_exhaustive]
pub struct WindowPreview {
    pub before: FoldPreview,
    pub origin: WindowOrigin,
    pub replay_prefix_rows: Option<usize>,
    pub window_rows: usize,
    pub window_replacements: usize,
}

/// A174 does not run at index zero: do not insert an unrelated snapshot.
/// For a positive index require the actually observed return, even if it
/// is empty or unchanged. Never infer it by slicing the first history.
/// Recompute only the projection count with the returned rows' own call
/// details, last user and protected result IDs (A193–198). Stop before A200.
pub fn preview_window(
    input: OrdinaryInput<'_>,
    layers: Layers<'_>,
    returned: Observation<&[HarnessMessage]>,
) -> Result<WindowPreview, WindowStop> {
    window_parts(input, layers, returned).map(|(report, _)| report)
}

pub(super) fn window_parts<'m, 'l>(
    input: OrdinaryInput<'m>,
    layers: Layers<'l>,
    returned: Observation<&'m [HarnessMessage]>,
) -> Result<(WindowPreview, FoldParts<'m, 'l>), WindowStop> {
    let original_count = input.messages.len();
    let mut parts = fold_parts(input, layers).map_err(WindowStop::Prior)?;
    let before = parts.report;
    let keep = before.keep_from();
    if keep == 0 {
        if !matches!(returned, Observation::Unread) {
            return Err(WindowStop::UnexpectedObservation);
        }
        let report = WindowPreview {
            before,
            origin: WindowOrigin::Initial,
            replay_prefix_rows: None,
            window_rows: original_count,
            window_replacements: before.replacement_count,
        };
        return Ok((report, parts));
    }
    let rows = match returned {
        Observation::Value(rows) => rows,
        Observation::Unread => return Err(WindowStop::Unread),
        Observation::Failed => return Err(WindowStop::Failed),
        Observation::Cancelled => return Err(WindowStop::Cancelled),
    };
    let enabled = before.ordinary.prepared().pre_fold.compaction_enabled;
    parts.projected = project_for_usage_v0460(rows, enabled);
    let window_replacements = parts.projected.replacements().len();
    let report = WindowPreview {
        before,
        origin: WindowOrigin::ObservedReturn,
        replay_prefix_rows: Some(keep.min(original_count)),
        window_rows: rows.len(),
        window_replacements,
    };
    Ok((report, parts))
}
