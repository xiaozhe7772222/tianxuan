//! Read-only context estimates for the v0.46.0 panel. Not a tokenizer,
//! provider usage, billing, a hard limit, or permission to send a request.
//! No historical text, role, tool or action is returned.
use super::{
    boundary::select_by_cost,
    folding::{FoldingLine, DEFAULT_FOLDING_RATIO_PERCENT},
    schema::TOOL_SCHEMA_RESERVE_TOKENS,
    stale::{project_for_usage_v0460, Projection},
    summary::{projected_prefix_v0460, SummaryError},
    tokens::{estimate_utf16_v0460, Estimate},
};
use crate::message::HarnessMessage;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UsageInputs {
    pub budget: i32,
    /// Folding overhead, not necessarily the sum of the six display fields.
    pub system_tokens: i32,
    pub compaction_enabled: bool,
    pub system_prompt_tokens: i32,
    pub tool_definition_tokens: i32,
    pub rules_tokens: i32,
    pub skills_tokens: i32,
    pub mcp_tokens: i32,
    pub subagent_tokens: i32,
    pub folding_ratio_percent: i32,
    pub tool_schema_reserve_tokens: i32,
}
impl UsageInputs {
    pub const fn new(budget: i32, system_tokens: i32, compaction_enabled: bool) -> Self {
        Self {
            budget,
            system_tokens,
            compaction_enabled,
            system_prompt_tokens: 0,
            tool_definition_tokens: 0,
            rules_tokens: 0,
            skills_tokens: 0,
            mcp_tokens: 0,
            subagent_tokens: 0,
            folding_ratio_percent: DEFAULT_FOLDING_RATIO_PERCENT,
            tool_schema_reserve_tokens: TOOL_SCHEMA_RESERVE_TOKENS,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ContextUsageBreakdown {
    pub system_prompt_tokens: i32,
    pub tool_definition_tokens: i32,
    pub rules_tokens: i32,
    pub skills_tokens: i32,
    pub mcp_tokens: i32,
    pub subagent_tokens: i32,
    /// Estimate of the newly folded prefix, not the prior summary layer.
    pub summarized_tokens: i32,
    /// Unlike the top-level field, this includes retained tool costs.
    pub conversation_tokens: i32,
}
impl ContextUsageBreakdown {
    pub fn total_tokens_v0460(self) -> Estimate {
        let mut total = Estimate::default();
        for value in [
            self.system_prompt_tokens,
            self.tool_definition_tokens,
            self.rules_tokens,
            self.skills_tokens,
            self.mcp_tokens,
            self.subagent_tokens,
            self.summarized_tokens,
            self.conversation_tokens,
        ] {
            total.add(value);
        }
        total
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EffectiveContextUsage {
    pub keep_from_index: usize,
    /// Only retained user and assistant rows.
    pub conversation_tokens: i32,
    /// Only retained tool calls and results; excludes tool definitions.
    pub tool_tokens: i32,
    pub total_tokens: i32,
    pub breakdown: ContextUsageBreakdown,
    // The following three diagnostics are not legacy DTO fields.
    pub arithmetic_wrapped: bool,
    pub used_total_fallback: bool,
    pub system_prompt_inferred: bool,
}

impl EffectiveContextUsage {
    /// Match the standalone Kotlin DTO constructor without a breakdown.
    /// This does not infer missing components or validate the four numbers.
    pub fn new(
        keep_from_index: usize,
        conversation_tokens: i32,
        tool_tokens: i32,
        total_tokens: i32,
    ) -> Self {
        Self {
            keep_from_index,
            conversation_tokens,
            tool_tokens,
            total_tokens,
            breakdown: ContextUsageBreakdown::default(),
            arithmetic_wrapped: false,
            used_total_fallback: false,
            system_prompt_inferred: false,
        }
    }
}

/// Evaluate the supplied rows as-is. The legacy function does not perform
/// stale-result projection on its own; the caller can provide it below.
pub fn estimate_effective_usage_v0460(
    messages: &[HarnessMessage],
    inputs: UsageInputs,
) -> Result<EffectiveContextUsage, SummaryError> {
    estimate_projected_usage_v0460(&project_for_usage_v0460(messages, false), inputs)
}

/// Use a single view consistently for boundary selection, prefix summary and
/// suffix costs. The transient summary remains untrusted; only its cost escapes.
pub fn estimate_projected_usage_v0460(
    view: &Projection<'_>,
    inputs: UsageInputs,
) -> Result<EffectiveContextUsage, SummaryError> {
    let mut wrapped = false;
    let rows = view.original();
    let keep_from_index = if inputs.compaction_enabled {
        let line = FoldingLine {
            ratio_percent: inputs.folding_ratio_percent,
            system_tokens: inputs.system_tokens,
            tool_schema_reserve_tokens: inputs.tool_schema_reserve_tokens,
            ..FoldingLine::new(inputs.budget)
        };
        let boundary = select_by_cost(rows, line, 0, |index, row| view.row_charge(index, row));
        wrapped |= boundary.arithmetic_wrapped;
        boundary.keep_from
    } else {
        0
    };
    let summarized_tokens = if keep_from_index > 0 {
        let history = projected_prefix_v0460(view, keep_from_index)?;
        estimate_utf16_v0460(history.untrusted_units().iter().copied())
    } else {
        0
    };

    let mut conversation = Estimate::default();
    let mut tool = Estimate::default();
    for (index, row) in rows.iter().enumerate().skip(keep_from_index) {
        use HarnessMessage::*;
        let category = match row {
            CapabilityEvent(_) | ModelSwitchEvent(_) | SkillSuggestion(_) => continue,
            UserMessage(_) | AssistantText(_) => &mut conversation,
            ToolCall(_) | ToolResult(_) => &mut tool,
        };
        let cost = view.row_charge(index, row);
        wrapped |= cost.arithmetic_wrapped;
        category.add(cost.tokens);
    }
    let mut retained = conversation;
    retained.add(tool.tokens);
    wrapped |= retained.arithmetic_wrapped || tool.arithmetic_wrapped;

    let system_prompt_inferred = inputs.system_tokens > 0
        && [
            inputs.system_prompt_tokens,
            inputs.tool_definition_tokens,
            inputs.rules_tokens,
            inputs.skills_tokens,
            inputs.mcp_tokens,
            inputs.subagent_tokens,
        ] == [0; 6];
    let breakdown = ContextUsageBreakdown {
        system_prompt_tokens: if system_prompt_inferred {
            inputs.system_tokens
        } else {
            inputs.system_prompt_tokens
        },
        tool_definition_tokens: inputs.tool_definition_tokens,
        rules_tokens: inputs.rules_tokens,
        skills_tokens: inputs.skills_tokens,
        mcp_tokens: inputs.mcp_tokens,
        subagent_tokens: inputs.subagent_tokens,
        summarized_tokens,
        conversation_tokens: retained.tokens,
    };
    let mut total = breakdown.total_tokens_v0460();
    let used_total_fallback = total.tokens <= 0;
    if used_total_fallback {
        // Preserve both the Int wrap diagnostic and the source addition order.
        total.tokens = inputs.system_tokens;
        total.add(conversation.tokens);
        total.add(tool.tokens);
        total.add(summarized_tokens);
    }
    Ok(EffectiveContextUsage {
        keep_from_index,
        conversation_tokens: conversation.tokens,
        tool_tokens: tool.tokens,
        total_tokens: total.tokens,
        breakdown,
        arithmetic_wrapped: wrapped || total.arithmetic_wrapped,
        used_total_fallback,
        system_prompt_inferred,
    })
}
