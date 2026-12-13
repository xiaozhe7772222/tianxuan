//! One synthetic, read-only accounting path, stopping before A174.
//! The three layers must be explicit even when the old branch would not
//! sum them. No prompt builder, retrieval, compression, storage, message
//! construction, tool execution or provider call. Never return text.
use super::{
    assembler::Observation,
    ordinary::{preview_ordinary, OrdinaryInput, OrdinaryPreview, Stop},
    recall::Disposition,
};
use crate::{
    context::{
        boundary::Boundary,
        pre_fold::plan_v0460,
        prompt::{fit_system_prompt_v0460, FitError, FitPath, PromptFit},
        stale::Projection,
        tokens::Estimate,
    },
    task::jvm_whitespace,
};

/// Caller-supplied snapshots only. An observed empty slice is distinct
/// from an unobserved layer. Preserve UTF-16 units and map insertion order.
/// A values-only slice cannot authenticate keys or identify a session.
#[derive(Clone, Copy)]
pub struct Layers<'a> {
    pub raw_system: Observation<&'a [u16]>,
    pub ordered_recall: Observation<&'a [&'a str]>,
    pub summary: Observation<&'a [u16]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    RawSystem,
    OrderedRecall,
    Summary,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FoldStop {
    Earlier(Stop),
    Unread(Layer),
    Failed(Layer),
    Cancelled(Layer),
    NonemptyPureSystem,
    MissingReportedRecall,
    BlankReportedAppend,
    Fit(FitError),
}

/// Numeric estimates and static provenance only. A nonzero index is a
/// historical decision, never permission to compact, persist or dispatch.
/// Wrapped arithmetic is not a reliable estimate or a safe resource cap.
#[derive(Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
#[must_use]
pub struct FoldPreview {
    pub ordinary: OrdinaryPreview,
    pub fit: FitPath,
    pub fitted_units: usize,
    pub recall_tokens: i32,
    pub system_tokens: Option<Estimate>,
    pub replacement_count: usize,
    pub boundary: Option<Boundary>,
}
impl FoldPreview {
    pub fn keep_from(&self) -> usize {
        self.boundary.map_or(0, |b| b.keep_from)
    }
}

fn require<T>(input: Observation<T>, layer: Layer) -> Result<T, FoldStop> {
    match input {
        Observation::Value(value) => Ok(value),
        Observation::Unread => Err(FoldStop::Unread(layer)),
        Observation::Failed => Err(FoldStop::Failed(layer)),
        Observation::Cancelled => Err(FoldStop::Cancelled(layer)),
    }
}

/// A95 observes membership, not whether the stored value is empty.
/// A107–109 only adds a previously missing key after a nonblank block
/// and a true return. Kotlin adds this new key at the end of the map.
fn check_values(disposition: Disposition, values: &[&str]) -> Result<(), FoldStop> {
    match disposition {
        Disposition::ExistingKey | Disposition::AppendReturnedTrue if values.is_empty() => {
            Err(FoldStop::MissingReportedRecall)
        }
        Disposition::AppendReturnedTrue
            if values.last().is_some_and(|s| s.chars().all(jvm_whitespace)) =>
        {
            Err(FoldStop::BlankReportedAppend)
        }
        _ => Ok(()),
    }
}

/// Use exactly the message slice classified by R46. Do not substitute
/// a second history after gating or silently assume a zero-cost layer.
/// Additional checks concern the supplied trace, not real persistence.
pub fn preview_fold(input: OrdinaryInput<'_>, layers: Layers<'_>) -> Result<FoldPreview, FoldStop> {
    fold_parts(input, layers).map(|parts| parts.report)
}

// Private to the session pipeline. The numeric public preview never yields
// these borrowed rows, fitted units or sparse overlays.
pub(super) struct FoldParts<'m, 'l> {
    pub report: FoldPreview,
    pub projected: Projection<'m>,
    pub fitted: PromptFit<'l>,
    pub initial_summary: &'l [u16],
}
pub(super) fn fold_parts<'m, 'l>(
    input: OrdinaryInput<'m>,
    layers: Layers<'l>,
) -> Result<FoldParts<'m, 'l>, FoldStop> {
    let messages = input.messages;
    let ordinary = preview_ordinary(input).map_err(FoldStop::Earlier)?;
    let raw = require(layers.raw_system, Layer::RawSystem)?;
    if ordinary.prepared().pure_chat_mode && !raw.is_empty() {
        return Err(FoldStop::NonemptyPureSystem);
    }
    let recall = require(layers.ordered_recall, Layer::OrderedRecall)?;
    check_values(ordinary.recall(), recall)?;
    let summary = require(layers.summary, Layer::Summary)?;
    let inputs = ordinary.prepared().pre_fold;
    let fitted = fit_system_prompt_v0460(raw, inputs.budget_tokens).map_err(FoldStop::Fit)?;
    let plan = plan_v0460(messages, inputs, fitted.units(), summary, recall);
    let replacement_count = plan.projection.replacements().len();
    let report = FoldPreview {
        ordinary,
        fit: fitted.path,
        fitted_units: fitted.units().len(),
        recall_tokens: plan.recall_tokens,
        system_tokens: plan.system_tokens,
        replacement_count,
        boundary: plan.boundary,
    };
    Ok(FoldParts {
        report,
        projected: plan.projection,
        fitted,
        initial_summary: summary,
    })
}
