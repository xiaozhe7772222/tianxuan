//! Fit inert caller-supplied UTF-16 text to the legacy local estimate.
//! This is neither a prompt builder nor a provider / storage adapter.
use super::tokens::estimate_utf16_v0460;
use crate::task::jvm_whitespace;
use std::borrow::Cow;

const MAX_FRACTION: f64 = 0.60;
const MIN_TOKENS: i32 = 512;
const SUFFIX: &str = "\n\n[系统提示因上下文预算受限已截断；请优先遵守以上核心规则]";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FitPath {
    Blank,
    NonPositiveBudget,
    Fits,
    Clipped,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FitError {
    NotJvmLength,
    MidpointOverflow,
}

fn input_length(n: usize) -> Result<i32, FitError> {
    i32::try_from(n).map_err(|_| FitError::NotJvmLength)
}

fn midpoint(low: i32, high: i32) -> Result<i32, FitError> {
    Ok(low.checked_add(high).ok_or(FitError::MidpointOverflow)? / 2)
}

/// Deliberately no Debug: even a clipped prefix may include private text.
pub struct PromptFit<'a> {
    units: Cow<'a, [u16]>,
    pub path: FitPath,
    pub max_tokens: Option<i32>,
    pub retained_prefix: usize,
}

impl PromptFit<'_> {
    pub fn units(&self) -> &[u16] {
        &self.units
    }
}

/// Kotlin uses Double, truncates towards zero, then floors the allowance
/// at 512. A tiny positive budget can therefore be less than the allowance.
pub fn fit_system_prompt_v0460(prompt: &[u16], budget: i32) -> Result<PromptFit<'_>, FitError> {
    let length = input_length(prompt.len())?;
    let original = |path, max_tokens| PromptFit {
        units: Cow::Borrowed(prompt),
        path,
        max_tokens,
        retained_prefix: prompt.len(),
    };
    if prompt
        .iter()
        .all(|&unit| char::from_u32(u32::from(unit)).is_some_and(jvm_whitespace))
    {
        return Ok(original(FitPath::Blank, None));
    }
    if budget <= 0 {
        return Ok(original(FitPath::NonPositiveBudget, None));
    }
    let limit = ((f64::from(budget) * MAX_FRACTION) as i32).max(MIN_TOKENS);
    if estimate_utf16_v0460(prompt.iter().copied()) <= limit {
        return Ok(original(FitPath::Fits, Some(limit)));
    }
    let suffix: Vec<u16> = SUFFIX.encode_utf16().collect();
    let mut low = 0i32;
    let mut high = length;
    let mut retained = 0;
    while low <= high {
        // The JVM addition would wrap to a negative String.take count.
        // Report the invalid calculation rather than silently widening it.
        let mid = midpoint(low, high)?;
        let prefix = mid as usize;
        let candidate = prompt[..prefix].iter().chain(&suffix).copied();
        if estimate_utf16_v0460(candidate) <= limit {
            retained = prefix;
            low = mid + 1;
        } else {
            high = mid - 1;
        }
    }
    let mut units = Vec::with_capacity(retained + suffix.len());
    units.extend_from_slice(&prompt[..retained]);
    units.extend_from_slice(&suffix);
    Ok(PromptFit {
        units: Cow::Owned(units),
        path: FitPath::Clipped,
        max_tokens: Some(limit),
        retained_prefix: retained,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn impossible_jvm_sizes_and_invalid_midpoint_are_diagnosed_without_huge_allocations() {
        assert_eq!(input_length(i32::MAX as usize), Ok(i32::MAX));
        assert_eq!(
            input_length(i32::MAX as usize + 1),
            Err(FitError::NotJvmLength)
        );
        assert_eq!(midpoint(0, i32::MAX), Ok(i32::MAX / 2));
        assert_eq!(midpoint(1, i32::MAX), Err(FitError::MidpointOverflow));
    }
}
