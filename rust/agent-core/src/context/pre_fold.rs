//! Pure pre-fold decision for the ordinary history route only. All supplied
//! text is inert. No prompt generation, recall lookup, compaction, model,
//! persistence, knowledge turn, provider request or dispatch is performed.
use super::boundary::{select_by_cost, Boundary};
use super::folding::FoldingLine;
use super::stale::{project_for_usage_v0460, Projection};
use super::tokens::{estimate_utf16_v0460, Estimate};
use crate::message::HarnessMessage;

/// Already resolved by the caller. No preference or model reads here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Inputs {
    pub compaction_enabled: bool,
    pub budget_tokens: i32,
    pub folding_ratio_percent: i32,
    pub tool_schema_reserve_tokens: i32,
    pub compaction_keep_recent_tokens: Option<i32>,
    pub compaction_reserve_tokens: Option<i32>,
}

pub struct Decision<'a> {
    pub projection: Projection<'a>,
    pub recall_tokens: i32,
    /// The original skips both summation and selection when disabled.
    pub system_tokens: Option<Estimate>,
    pub boundary: Option<Boundary>,
}

impl Decision<'_> {
    pub fn keep_from(&self) -> usize {
        self.boundary.map_or(0, |report| report.keep_from)
    }
}

/// Inputs must already be the selected transcript, the *fitted* system text,
/// the prior summary layer, and recall-block values in insertion order.
/// No text outside the borrowed history is retained in the decision.
pub fn plan_v0460<'a>(
    messages: &'a [HarnessMessage],
    inputs: Inputs,
    fitted_system_prompt: &[u16],
    summary_layer: &[u16],
    recall_blocks: &[&str],
) -> Decision<'a> {
    // One estimate of the joined text. Summing estimates per block would
    // apply the minimum charge and rounding repeatedly.
    let joined = recall_blocks.iter().enumerate().flat_map(|(i, block)| {
        (i > 0)
            .then_some(10u16)
            .into_iter()
            .chain(block.encode_utf16())
    });
    let recall_tokens = estimate_utf16_v0460(joined);
    let projection = project_for_usage_v0460(messages, inputs.compaction_enabled);
    if !inputs.compaction_enabled {
        return Decision {
            projection,
            recall_tokens,
            system_tokens: None,
            boundary: None,
        };
    }
    let mut system = Estimate::default();
    system.add(estimate_utf16_v0460(fitted_system_prompt.iter().copied()));
    system.add(estimate_utf16_v0460(summary_layer.iter().copied()));
    system.add(recall_tokens);
    let line = FoldingLine {
        budget: inputs.budget_tokens,
        ratio_percent: inputs.folding_ratio_percent,
        system_tokens: system.tokens,
        reserve_tokens: inputs.compaction_reserve_tokens,
        tool_schema_reserve_tokens: inputs.tool_schema_reserve_tokens,
    };
    let mut boundary = select_by_cost(
        messages,
        line,
        inputs.compaction_keep_recent_tokens.unwrap_or(0),
        |index, row| projection.row_charge(index, row),
    );
    boundary.arithmetic_wrapped |= system.arithmetic_wrapped;
    Decision {
        projection,
        recall_tokens,
        system_tokens: Some(system),
        boundary: Some(boundary),
    }
}
