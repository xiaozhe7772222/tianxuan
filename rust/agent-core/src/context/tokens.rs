//! Pure v0.46.0 token ESTIMATES, not a tokenizer, live usage, billing,
//! resource authorization or request construction. JVM Int wrapping is
//! reproduced and made explicit rather than treated as a safe budget.
use super::{jvm_letters::LETTER_OR_DIGIT, ModelWindow, MAX_CONTEXT_BUDGET};
use crate::message::text::starts_data_image;
use crate::task::jvm_whitespace;
use crate::transcript::ApiMessage;

pub const ESTIMATED_IMAGE_TOKENS: i32 = 1600;

fn is_letter_or_digit(unit: u16) -> bool {
    let index = LETTER_OR_DIGIT.partition_point(|&(_, end)| end < unit);
    LETTER_OR_DIGIT
        .get(index)
        .is_some_and(|&(start, _)| start <= unit)
}

/// Kotlin tests isBlank before iterating Char, then checks CJK before
/// whitespace. This matters for U+3000. A supplementary scalar contributes
/// two surrogate units to the punctuation bucket, just like Kotlin on JVM.
pub fn estimate_utf16_v0460(units: impl IntoIterator<Item = u16>) -> i32 {
    let mut cjk = 0i32;
    let mut letters = 0i32;
    let mut punctuation = 0i32;
    let mut blank = true;
    for unit in units {
        let whitespace = char::from_u32(u32::from(unit)).is_some_and(jvm_whitespace);
        blank &= whitespace;
        if matches!(unit, 0x2e80..=0x9fff | 0xac00..=0xd7af | 0xff00..=0xffef) {
            cjk = cjk.wrapping_add(1);
        } else if whitespace {
            continue;
        } else if is_letter_or_digit(unit) {
            letters = letters.wrapping_add(1);
        } else {
            punctuation = punctuation.wrapping_add(1);
        }
    }
    if blank {
        return 0;
    }
    let estimate = cjk as f32 / 1.8f32 + letters as f32 / 2.5f32 + punctuation as f32 / 2.8f32;
    (estimate as i32).max(1)
}

pub fn estimate_text_v0460(text: &str) -> i32 {
    estimate_utf16_v0460(text.encode_utf16())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Estimate {
    pub tokens: i32,
    pub arithmetic_wrapped: bool,
}

impl Estimate {
    pub(super) fn add(&mut self, n: i32) {
        let (value, wrapped) = self.tokens.overflowing_add(n);
        self.tokens = value;
        self.arithmetic_wrapped |= wrapped;
    }
}

/// Count input framing, text, reasoning, images, function name/arguments,
/// and a separately supplied schema estimate ONCE. Unmeasured fields include
/// role, image MIME, function type, and tool/result IDs.
pub fn estimate_api_messages_v0460(messages: &[ApiMessage], tool_schema_tokens: i32) -> Estimate {
    let mut sum = Estimate::default();
    sum.add(tool_schema_tokens.max(0));
    for m in messages {
        sum.add(4);
        for text in [m.content.as_deref(), m.reasoning_content.as_deref()]
            .into_iter()
            .flatten()
        {
            sum.add(estimate_text_v0460(text));
        }
        for image in &m.image_urls {
            let tokens = if starts_data_image(image) {
                (image.encode_utf16().count() as i32 / 3).max(ESTIMATED_IMAGE_TOKENS)
            } else {
                ESTIMATED_IMAGE_TOKENS
            };
            sum.add(tokens);
        }
        for call in m.tool_calls.iter().flatten() {
            sum.add(estimate_text_v0460(&call.function.name));
            sum.add(estimate_text_v0460(&call.function.arguments));
            sum.add(4);
        }
    }
    sum
}

pub fn normalize_output_tokens(configured: Option<i32>, provider_default: i32) -> i32 {
    configured
        .filter(|&n| n > 0)
        .unwrap_or(provider_default)
        .max(1)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutputBudget {
    pub requested: i32,
    /// None when the resolved context is absent or non-positive. The old
    /// implementation returns the normalized request without estimating.
    pub context: Option<i32>,
    pub input: Option<Estimate>,
    pub available: Option<i32>,
    pub effective: i32,
    /// A legacy arithmetic overflow is not a safe estimate or a valid cap.
    pub arithmetic_wrapped: bool,
}

pub fn output_budget_v0460(
    configured: Option<i32>,
    provider_default: i32,
    messages: &[ApiMessage],
    context_tokens: Option<i32>,
    window: ModelWindow<'_>,
    tool_schema_tokens: i32,
) -> OutputBudget {
    let requested = normalize_output_tokens(configured, provider_default);
    let context = window
        .resolve_context_window(context_tokens)
        .map(|r| r.tokens)
        .filter(|&n| n > 0)
        .map(|n| n.min(MAX_CONTEXT_BUDGET));
    let Some(size) = context else {
        return OutputBudget {
            requested,
            context,
            input: None,
            available: None,
            effective: requested,
            arithmetic_wrapped: false,
        };
    };
    let input = estimate_api_messages_v0460(messages, tool_schema_tokens);
    let (difference, wrapped) = size.overflowing_sub(input.tokens);
    let available = difference.max(1);
    OutputBudget {
        requested,
        context,
        input: Some(input),
        available: Some(available),
        effective: requested.min(available),
        arithmetic_wrapped: input.arithmetic_wrapped || wrapped,
    }
}
