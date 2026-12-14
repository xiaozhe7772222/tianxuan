//! Local A200–217 estimates only. No image access, encoding, provider,
//! prompt building, storage, compression, message output or execution.
use super::{
    assembler::Observation,
    fold::Layers,
    ordinary::OrdinaryInput,
    window::{window_parts, WindowPreview, WindowStop},
};
use crate::{
    context::{
        folding::FoldingLine,
        giant::{truncate_projected_v0460, FitError, UserProjection},
        tokens::{estimate_utf16_v0460, Estimate},
    },
    message::HarnessMessage,
};

/// A193 rows plus the summary layer observed on that same return.
/// No new recall map is needed: A212 still charges the value from A139.
#[derive(Clone, Copy)]
pub struct ReturnedWindow<'a> {
    pub rows: &'a [HarnessMessage],
    pub summary: Observation<&'a [u16]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RetainedStop {
    Window(WindowStop),
    SummaryUnread,
    SummaryFailed,
    SummaryCancelled,
    UserFit(FitError),
}

/// Counts refer to rows, not images. One row can have both changes.
/// No budget guarantee: this is a local estimate; preserve wrap flags.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct BudgetImpact {
    pub fitted_tokens: i32,
    pub summary_tokens: i32,
    pub overhead: Estimate,
    pub limit: Estimate,
    pub changed_rows: usize,
    pub shortened_rows: usize,
    pub omitted_image_rows: usize,
    pub projection_wrapped: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[must_use]
#[non_exhaustive]
pub struct RetainedPreview {
    pub window: WindowPreview,
    /// A200 is skipped entirely when compaction is disabled.
    pub impact: Option<BudgetImpact>,
}

fn estimate(units: &[u16]) -> i32 {
    estimate_utf16_v0460(units.iter().copied())
}

/// Reuse the fitted layer and exact projected window once. Do not guess
/// the returned summary from a cut, row count or unchanged transcript.
/// End before A219; any temporary user or tool overlays stay internal.
pub fn preview_retained(
    input: OrdinaryInput<'_>,
    layers: Layers<'_>,
    returned: Observation<ReturnedWindow<'_>>,
) -> Result<RetainedPreview, RetainedStop> {
    retained_parts(input, layers, returned).map(|(report, _)| report)
}

// Carry the exact old-result and user overlays privately into A219.
// Do not recreate them from counts or re-encode their UTF-16 bodies.
pub(super) fn retained_parts<'m>(
    input: OrdinaryInput<'m>,
    layers: Layers<'_>,
    returned: Observation<ReturnedWindow<'m>>,
) -> Result<(RetainedPreview, UserProjection<'m>), RetainedStop> {
    use Observation::*;
    let (rows, next_summary) = match returned {
        Unread => (Unread, None),
        Failed => (Failed, None),
        Cancelled => (Cancelled, None),
        Value(v) => (Value(v.rows), Some(v.summary)),
    };
    let (window, parts) = window_parts(input, layers, rows).map_err(RetainedStop::Window)?;
    let inputs = window.before.ordinary.prepared().pre_fold;
    if !inputs.compaction_enabled {
        let report = RetainedPreview {
            window,
            impact: None,
        };
        return Ok((report, UserProjection::unchanged(parts.projected)));
    }
    // Only Unread on a skipped branch and Value on a taken branch
    // can pass R48. Never substitute the old layer on an error.
    let summary = match next_summary {
        None => parts.initial_summary,
        Some(Value(layer)) => layer,
        Some(Unread) => return Err(RetainedStop::SummaryUnread),
        Some(Failed) => return Err(RetainedStop::SummaryFailed),
        Some(Cancelled) => return Err(RetainedStop::SummaryCancelled),
    };
    let fitted_tokens = estimate(parts.fitted.units());
    let summary_tokens = estimate(summary);
    let (subtotal, first) = fitted_tokens.overflowing_add(summary_tokens);
    let (tokens, second) = subtotal.overflowing_add(window.before.recall_tokens);
    let overhead = Estimate {
        tokens,
        arithmetic_wrapped: first || second,
    };
    let limit = FoldingLine {
        budget: inputs.budget_tokens,
        ratio_percent: inputs.folding_ratio_percent,
        system_tokens: tokens,
        reserve_tokens: inputs.compaction_reserve_tokens,
        tool_schema_reserve_tokens: inputs.tool_schema_reserve_tokens,
    }
    .limit_v0460();
    let planned =
        truncate_projected_v0460(parts.projected, limit.tokens).map_err(RetainedStop::UserFit)?;
    let mut impact = BudgetImpact {
        fitted_tokens,
        summary_tokens,
        overhead,
        limit,
        changed_rows: 0,
        shortened_rows: 0,
        omitted_image_rows: 0,
        projection_wrapped: planned.arithmetic_wrapped,
    };
    for (_, change) in planned.changes() {
        impact.changed_rows += 1;
        impact.shortened_rows += usize::from(change.body_shortened);
        impact.omitted_image_rows += usize::from(change.images_omitted);
    }
    let report = RetainedPreview {
        window,
        impact: Some(impact),
    };
    Ok((report, planned))
}
