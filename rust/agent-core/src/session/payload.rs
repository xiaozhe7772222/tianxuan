//! A220 local Harness byte estimates only, after the no-media gate.
//! No API messages, request serialization, dispatch, storage or execution.
use super::{
    assembler::Observation,
    fold::Layers,
    no_media::{no_media_parts, NoMediaPreview, NoMediaStop},
    ordinary::OrdinaryInput,
    retained::ReturnedWindow,
};
use crate::context::{
    bytes::{ByteEstimate, REQUEST_BODY_HARD_LIMIT_BYTES},
    limit::enforce_projected_v0460,
    stale::tool_call_details_v0460,
};

/// No content, IDs, argument hints or edits escape the projection.
#[derive(Clone, Copy, PartialEq, Eq)]
#[must_use]
#[non_exhaustive]
pub struct PayloadPreview {
    pub before: NoMediaPreview,
    pub limit_bytes: i32,
    /// Both estimates are absent on the empty-window early return.
    pub initial: Option<ByteEstimate>,
    pub final_size: Option<ByteEstimate>,
    /// Distinct rows with edits, not the number of iterations.
    pub changed_rows: usize,
    pub shortening_steps: usize,
    /// Zero-based index of an attempted replacement that was not shorter.
    /// Absence does not imply the final estimate is below the limit.
    pub stalled_at: Option<usize>,
}

impl PayloadPreview {
    /// No verdict on missing or wrapped estimates. Even Some(false)
    /// is not proof about a serialized request or provider acceptance.
    pub fn estimated_overrun(&self) -> Option<bool> {
        let end = self.final_size?;
        if self.initial?.arithmetic_wrapped || end.arithmetic_wrapped {
            return None;
        }
        Some(end.bytes > self.limit_bytes)
    }
}

/// A220 runs even when token compaction is disabled. Use the exact
/// projected window and the original default, not a caller-chosen cap.
pub fn preview_payload(
    input: OrdinaryInput<'_>,
    layers: Layers<'_>,
    returned: Observation<ReturnedWindow<'_>>,
) -> Result<PayloadPreview, NoMediaStop> {
    let (before, view) = no_media_parts(input, layers, returned)?;
    // A250–253 reads only call rows, untouched by the stale and user
    // overlays. Resolve duplicates in the selected window, not the prefix.
    let details = tool_call_details_v0460(view.base().original());
    let plan = enforce_projected_v0460(&view, &details, REQUEST_BODY_HARD_LIMIT_BYTES);
    debug_assert_eq!(plan.image_groups_omitted, 0);
    let changed_rows = plan.changes().len();
    Ok(PayloadPreview {
        before,
        limit_bytes: plan.limit,
        initial: plan.initial,
        final_size: plan.final_size,
        changed_rows,
        shortening_steps: plan.shortened,
        stalled_at: plan.stalled_at,
    })
}
