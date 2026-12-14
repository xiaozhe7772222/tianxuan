//! In-memory v0.46.0 history thresholds. A computed boundary does not modify,
//! summarize, delete, or send anything and does not grant a larger quota.
use super::schema::TOOL_SCHEMA_RESERVE_TOKENS;
use super::tokens::Estimate;
use crate::message::projector::ToolCallMode;

pub const RESERVED_OUTPUT_TOKENS: i32 = 8192;
pub const DEFAULT_FOLDING_RATIO_PERCENT: i32 = 100;
pub const MIN_FOLDING_RATIO_PERCENT: i32 = 10;
pub const MAX_FOLDING_RATIO_PERCENT: i32 = 100;
pub const DEFAULT_SYSTEM_PROMPT_TOKENS: i32 = 576;
pub const DEFAULT_NATIVE_TOOL_TOKENS: i32 = 3600;
pub const DEFAULT_RULES_TOKENS: i32 = 1400;
pub const DEFAULT_SUBAGENT_TOKENS: i32 = 1100;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Retention {
    Ratio(i32),
    Tokens(i32),
}

impl Default for Retention {
    fn default() -> Self {
        Self::Ratio(DEFAULT_FOLDING_RATIO_PERCENT)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolvedRetention {
    pub ratio_percent: i32,
    pub keep_recent_tokens: i32,
}

fn safe_ratio(ratio: i32) -> i32 {
    ratio.clamp(MIN_FOLDING_RATIO_PERCENT, MAX_FOLDING_RATIO_PERCENT)
}

impl Retention {
    pub fn resolve(self) -> ResolvedRetention {
        match self {
            Self::Ratio(ratio) => ResolvedRetention {
                ratio_percent: safe_ratio(ratio),
                keep_recent_tokens: 0,
            },
            Self::Tokens(n) => ResolvedRetention {
                ratio_percent: DEFAULT_FOLDING_RATIO_PERCENT,
                keep_recent_tokens: n.max(0),
            },
        }
    }
}

/// This is the folding RESERVE. It differs from the separate provider charge
/// in R27: JSON_TEXT still reserves space because schema text may be inline.
pub const fn tool_schema_reserve(pure_chat: bool, tool_disabled: bool) -> i32 {
    if pure_chat || tool_disabled {
        0
    } else {
        TOOL_SCHEMA_RESERVE_TOKENS
    }
}

pub fn estimate_reserved_prompt_v0460(
    pure_chat: bool,
    tool_disabled: bool,
    skills: i32,
    mcp: i32,
    summary: i32,
) -> Estimate {
    let mut output = Estimate::default();
    if !pure_chat {
        output.add(DEFAULT_SYSTEM_PROMPT_TOKENS);
        output.add(DEFAULT_RULES_TOKENS);
        if !tool_disabled {
            output.add(DEFAULT_SUBAGENT_TOKENS);
        }
        output.add(skills);
        output.add(mcp);
    }
    output.add(summary);
    output
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FoldingLine {
    pub budget: i32,
    pub ratio_percent: i32,
    pub system_tokens: i32,
    pub reserve_tokens: Option<i32>,
    pub tool_schema_reserve_tokens: i32,
}

impl FoldingLine {
    pub const fn new(budget: i32) -> Self {
        Self {
            budget,
            ratio_percent: DEFAULT_FOLDING_RATIO_PERCENT,
            system_tokens: 0,
            reserve_tokens: None,
            tool_schema_reserve_tokens: TOOL_SCHEMA_RESERVE_TOKENS,
        }
    }

    pub fn for_mode(mut self, pure_chat: bool, mode: ToolCallMode) -> Self {
        self.tool_schema_reserve_tokens =
            tool_schema_reserve(pure_chat, mode == ToolCallMode::Disabled);
        self
    }

    /// A non-positive result is meaningful: the legacy engine then uses
    /// minimal retention. Only a UI preview should clamp the result to zero.
    pub fn limit_v0460(self) -> Estimate {
        if self.budget <= 0 {
            return Estimate::default();
        }
        let scaled = i64::from(self.budget) * i64::from(safe_ratio(self.ratio_percent)) / 100;
        let mut result = Estimate {
            tokens: scaled as i32,
            arithmetic_wrapped: false,
        };
        for amount in [
            self.system_tokens.max(0),
            // Unlike the other two deductions the explicit override is NOT clamped.
            self.reserve_tokens.unwrap_or(RESERVED_OUTPUT_TOKENS),
            self.tool_schema_reserve_tokens.max(0),
        ] {
            let (tokens, wrapped) = result.tokens.overflowing_sub(amount);
            result.tokens = tokens;
            result.arithmetic_wrapped |= wrapped;
        }
        result
    }
}
