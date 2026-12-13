//! The first ApiContextAssembler boundary: observations in, numeric folding
//! inputs and protocol metadata out. No credentials, I/O, history, runnable
//! requests, approval changes, run modes, callbacks or environment access.
use crate::context::{
    folding::{tool_schema_reserve, DEFAULT_FOLDING_RATIO_PERCENT},
    pre_fold, ModelWindow, Resolution, Source, DEFAULT_FALLBACK_TOKENS,
};
use crate::message::projector::ToolCallMode;

/// Only fields needed for this stage and the later projection scalars.
/// Neither identifier is echoed or kept in the returned records.
#[derive(Clone, Copy)]
pub struct ModelSlice<'a> {
    pub provider: &'a str,
    pub model: &'a str,
    pub tool_call_mode: ToolCallMode,
    pub context_tokens: Option<i32>,
    pub compaction_keep_recent_tokens: Option<i32>,
    pub compaction_reserve_tokens: Option<i32>,
    pub pure_chat_mode: bool,
    pub vision_enabled: bool,
}

impl<'a> ModelSlice<'a> {
    pub const fn new(provider: &'a str, model: &'a str) -> Self {
        Self {
            provider,
            model,
            tool_call_mode: ToolCallMode::Native,
            context_tokens: None,
            compaction_keep_recent_tokens: None,
            compaction_reserve_tokens: None,
            pure_chat_mode: false,
            vision_enabled: true,
        }
    }
}

/// Unread is not an error fallback. Do not invent later values if an
/// earlier read was cancelled. A missing preference with a DataStore
/// default already emitted is Value(default), not Failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Observation<T> {
    Value(T),
    Failed,
    Cancelled,
    Unread,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PreferenceReads {
    pub compaction_enabled: Observation<bool>,
    pub folding_ratio_percent: Observation<i32>,
    pub context_budget_tokens: Observation<i32>,
}
impl PreferenceReads {
    pub const fn values(
        compaction_enabled: bool,
        folding_ratio_percent: i32,
        context_budget_tokens: i32,
    ) -> Self {
        Self {
            compaction_enabled: Observation::Value(compaction_enabled),
            folding_ratio_percent: Observation::Value(folding_ratio_percent),
            context_budget_tokens: Observation::Value(context_budget_tokens),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    CompactionEnabled,
    FoldingRatioPercent,
    ContextBudgetTokens,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputError {
    Cancelled(Setting),
    Unread(Setting),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Observed,
    FailureDefault,
    LegacyCancellationDefault,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadOrigins {
    pub compaction_enabled: Origin,
    pub folding_ratio_percent: Origin,
    pub context_budget_tokens: Origin,
}

/// Numeric/source audit only. Never treat a cancellation fallback as a
/// usable session. There is intentionally no conversion into Prepared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct LegacyInspection {
    pub compaction_enabled: bool,
    pub folding_ratio_percent: i32,
    pub budget: Resolution,
    pub tool_call_mode: ToolCallMode,
    pub tool_schema_reserve_tokens: i32,
    pub origins: ReadOrigins,
}

/// Inputs for an already selected ordinary history route. ToolCallMode
/// describes message shape only; it is not execution authorization. A host
/// still has to check cancellation and the separate knowledge-turn route.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Prepared {
    pub pre_fold: pre_fold::Inputs,
    pub budget_source: Source,
    pub tool_call_mode: ToolCallMode,
    pub pure_chat_mode: bool,
    pub vision_enabled: bool,
    pub origins: ReadOrigins,
}

#[derive(Clone, Copy)]
enum Policy {
    InspectLegacy,
    StopOnCancellation,
}

fn resolve<T>(
    observation: Observation<T>,
    key: Setting,
    default: T,
    policy: Policy,
) -> Result<(T, Origin), InputError> {
    match observation {
        Observation::Value(value) => Ok((value, Origin::Observed)),
        Observation::Failed => Ok((default, Origin::FailureDefault)),
        Observation::Cancelled => match policy {
            Policy::InspectLegacy => Ok((default, Origin::LegacyCancellationDefault)),
            Policy::StopOnCancellation => Err(InputError::Cancelled(key)),
        },
        Observation::Unread => Err(InputError::Unread(key)),
    }
}

fn inspect(
    model: ModelSlice<'_>,
    reads: PreferenceReads,
    policy: Policy,
) -> Result<LegacyInspection, InputError> {
    // Keep Kotlin's observation order. The global budget argument is
    // evaluated even when the model already declares a context window.
    let (enabled, compaction_enabled) = resolve(
        reads.compaction_enabled,
        Setting::CompactionEnabled,
        true,
        policy,
    )?;
    let (ratio, folding_ratio_percent) = resolve(
        reads.folding_ratio_percent,
        Setting::FoldingRatioPercent,
        DEFAULT_FOLDING_RATIO_PERCENT,
        policy,
    )?;
    let (fallback, context_budget_tokens) = resolve(
        reads.context_budget_tokens,
        Setting::ContextBudgetTokens,
        DEFAULT_FALLBACK_TOKENS,
        policy,
    )?;
    let window = ModelWindow {
        model_id: Some(model.model),
        provider_id: Some(model.provider),
    };
    let budget = window.clamped_budget(model.context_tokens, fallback);
    let mode = if model.pure_chat_mode {
        ToolCallMode::Disabled
    } else {
        model.tool_call_mode
    };
    Ok(LegacyInspection {
        compaction_enabled: enabled,
        folding_ratio_percent: ratio,
        budget,
        tool_call_mode: mode,
        tool_schema_reserve_tokens: tool_schema_reserve(
            model.pure_chat_mode,
            mode == ToolCallMode::Disabled,
        ),
        origins: ReadOrigins {
            compaction_enabled,
            folding_ratio_percent,
            context_budget_tokens,
        },
    })
}

/// Reproduce v0.46.0 lines 59–76 for comparison, including runCatching's
/// cancellation-to-default behavior. Not the entry point for integration.
pub fn inspect_preferences_v0460(
    model: ModelSlice<'_>,
    reads: PreferenceReads,
) -> Result<LegacyInspection, InputError> {
    inspect(model, reads, Policy::InspectLegacy)
}

/// Integration boundary. A cancelled or unobserved read stops preparation
/// before any folding inputs are returned. This intentionally differs from
/// the legacy cancellation behavior. A normal read failure keeps its default.
///
/// Only pass the resulting inputs to a caller-selected ordinary route.
/// This example has synthetic preferences and no external history.
///
/// ```
/// use tianxuan_agent_core::{
///     context::pre_fold,
///     session::assembler::{prepare_assembly, ModelSlice, PreferenceReads},
/// };
/// let model = ModelSlice::new("fixture", "unlisted");
/// let observations = PreferenceReads::values(true, 100, 15_000);
/// let prepared = prepare_assembly(model, observations).unwrap();
/// let decision = pre_fold::plan_v0460(&[], prepared.pre_fold, &[], &[], &[]);
/// assert_eq!(prepared.pre_fold.budget_tokens, 15_000);
/// assert_eq!(prepared.pre_fold.tool_schema_reserve_tokens, 6_700);
/// assert_eq!(decision.keep_from(), 0);
/// ```
pub fn prepare_assembly(
    model: ModelSlice<'_>,
    reads: PreferenceReads,
) -> Result<Prepared, InputError> {
    let checked = inspect(model, reads, Policy::StopOnCancellation)?;
    Ok(Prepared {
        pre_fold: pre_fold::Inputs {
            compaction_enabled: checked.compaction_enabled,
            budget_tokens: checked.budget.tokens,
            folding_ratio_percent: checked.folding_ratio_percent,
            tool_schema_reserve_tokens: checked.tool_schema_reserve_tokens,
            compaction_keep_recent_tokens: model.compaction_keep_recent_tokens,
            compaction_reserve_tokens: model.compaction_reserve_tokens,
        },
        budget_source: checked.budget.source,
        tool_call_mode: checked.tool_call_mode,
        pure_chat_mode: model.pure_chat_mode,
        vision_enabled: model.vision_enabled,
        origins: checked.origins,
    })
}
