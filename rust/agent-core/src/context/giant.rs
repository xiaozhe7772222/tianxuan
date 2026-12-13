//! Retained-history projection for v0.46.0 oversized user messages.
//! No transcript edits, image access, history reads or provider actions.
use super::boundary::user_charge_v0460;
use super::stale::{project_for_usage_v0460, Projection};
use super::tokens::{estimate_text_v0460, estimate_utf16_v0460, Estimate};
use crate::message::HarnessMessage;
use std::cmp::Reverse;
use std::collections::BTreeMap;

const GIANT_THRESHOLD: i32 = 2_000;
const MIN_TARGET: i32 = 800;
const MARKER: &str =
    "\n\n[…… 消息过长已截断：完整原文保留在会话记录中，需要时可用 history_read 读取 ……]\n\n";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FitError {
    NotJvmLength,
    NegativePrefix,
}

// Keep signed JVM multiplication and truncating division. A negative
// String.take argument is an error, not a huge unsigned length.
fn head_length(kept: i32) -> Result<i32, FitError> {
    let head = kept.wrapping_mul(3) / 4;
    if head < 0 {
        Err(FitError::NegativePrefix)
    } else {
        Ok(head)
    }
}

fn fit_user_text(text: &[u16], target: i32) -> Result<Option<Vec<u16>>, FitError> {
    let len = i32::try_from(text.len()).map_err(|_| FitError::NotJvmLength)?;
    let marker: Vec<_> = MARKER.encode_utf16().collect();
    let min = marker.len() as i32 + 2;
    let mut kept = ((target as f32 * 1.5f32) as i32).max(min);
    for _ in 0..6 {
        if len <= kept {
            return Ok(None);
        }
        let head = head_length(kept)?;
        let tail = (kept - head) as usize;
        let prefix = &text[..head as usize];
        let suffix = &text[text.len() - tail..];
        let candidate = prefix.iter().chain(&marker).chain(suffix).copied();
        if estimate_utf16_v0460(candidate.clone()) <= target {
            return Ok(Some(candidate.collect()));
        }
        kept = head.max(min);
    }
    Ok(None)
}

/// Body only. Images are either retained as originally referenced, or all
/// omitted from this projected row. No image references are copied here.
pub struct UserChange {
    pub text: Vec<u16>,
    pub body_shortened: bool,
    pub images_omitted: bool,
}

pub struct UserProjection<'a> {
    base: Projection<'a>,
    changed: BTreeMap<usize, UserChange>,
    /// Absent if the original returned before the initial scan.
    pub original_total: Option<Estimate>,
    /// Absent if the original list was reused. The legacy image phase
    /// subtracts nominal savings without charging for the appended notice.
    pub nominal_overage: Option<i32>,
    pub arithmetic_wrapped: bool,
}

impl<'a> UserProjection<'a> {
    pub(super) fn unchanged(base: Projection<'a>) -> Self {
        Self {
            base,
            changed: BTreeMap::new(),
            original_total: None,
            nominal_overage: None,
            arithmetic_wrapped: false,
        }
    }

    pub fn base(&self) -> &Projection<'a> {
        &self.base
    }
    pub fn change_at(&self, index: usize) -> Option<&UserChange> {
        self.changed.get(&index)
    }
    pub fn changes(&self) -> impl ExactSizeIterator<Item = (usize, &UserChange)> {
        self.changed.iter().map(|(&i, change)| (i, change))
    }
    pub fn tokens_at_v0460(&self, index: usize) -> Option<Estimate> {
        let Some(change) = self.change_at(index) else {
            return self.base.tokens_at_v0460(index);
        };
        let HarnessMessage::UserMessage(user) = self.base.original().get(index)? else {
            return None;
        };
        let image_count = if change.images_omitted {
            0
        } else {
            user.image_urls.len()
        };
        Some(user_charge_v0460(
            estimate_utf16_v0460(change.text.iter().copied()),
            image_count,
        ))
    }
}

/// For an input with no earlier tool-result overlays.
pub fn truncate_oversized_user_messages_v0460(
    messages: &[HarnessMessage],
    limit: i32,
) -> Result<UserProjection<'_>, FitError> {
    truncate_projected_v0460(project_for_usage_v0460(messages, false), limit)
}

/// Call only on the caller-selected retained slice. Does not choose a fold,
/// create a summary or modify the persisted user text.
pub fn truncate_projected_v0460(
    base: Projection<'_>,
    limit: i32,
) -> Result<UserProjection<'_>, FitError> {
    let messages = base.original();
    let mut result = UserProjection::unchanged(base);
    if limit <= 0 || messages.is_empty() {
        return Ok(result);
    }
    let mut total = Estimate::default();
    let mut candidates = Vec::new();
    for (index, row) in messages.iter().enumerate() {
        let cost = result.base.row_charge(index, row);
        total.arithmetic_wrapped |= cost.arithmetic_wrapped;
        total.add(cost.tokens);
        if let HarnessMessage::UserMessage(user) = row {
            if cost.tokens > GIANT_THRESHOLD {
                candidates.push((cost.tokens, index, user));
            }
        }
    }
    result.original_total = Some(total);
    result.arithmetic_wrapped = total.arithmetic_wrapped;
    if total.tokens <= limit {
        return Ok(result);
    }
    let mut overage = total.tokens - limit;
    // Kotlin sortedByDescending is stable; image charges contribute to this
    // ranking, but not the per-user text target below.
    candidates.sort_by_key(|(cost, _, _)| Reverse(*cost));
    for (_, index, user) in candidates {
        if overage <= 0 {
            break;
        }
        let old = estimate_text_v0460(&user.text);
        let target = (old - overage).max(MIN_TARGET);
        let text: Vec<_> = user.text.encode_utf16().collect();
        let Some(fitted) = fit_user_text(&text, target)? else {
            continue;
        };
        let new = estimate_utf16_v0460(fitted.iter().copied());
        if new >= old {
            continue;
        }
        overage -= old - new;
        result.changed.insert(
            index,
            UserChange {
                text: fitted,
                body_shortened: true,
                images_omitted: false,
            },
        );
    }
    // The fallback visits all users oldest first, including those that did
    // not meet the giant threshold and those whose body was already fitted.
    for (index, row) in messages.iter().enumerate() {
        if overage <= 0 {
            break;
        }
        let HarnessMessage::UserMessage(user) = row else {
            continue;
        };
        let count = user.image_urls.len();
        if count == 0 {
            continue;
        }
        let saved = user_charge_v0460(0, count);
        let change = result.changed.entry(index).or_insert_with(|| UserChange {
            text: user.text.encode_utf16().collect(),
            body_shortened: false,
            images_omitted: false,
        });
        change.images_omitted = true;
        change.text.extend(
            format!("\n\n[…… 本消息携带的 {count} 张图片因上下文预算已从模型上下文省略 ……]")
                .encode_utf16(),
        );
        let (next, wrapped) = overage.overflowing_sub(saved.tokens);
        overage = next;
        result.arithmetic_wrapped |= saved.arithmetic_wrapped || wrapped;
    }
    result.nominal_overage = Some(overage);
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    #[test]
    fn private_six_attempt_helper_matches_720_jvm_cases_even_below_the_callers_floor() {
        let mut patterns = vec![];
        let mut targets = vec![];
        let mut count = 0;
        for source in include_str!("../../tests/fixtures/giant.tsv").lines() {
            let row: Vec<_> = source.split('\t').collect();
            match row[0] {
                "pattern" => patterns.push(serde_json::from_str::<String>(row[2]).unwrap()),
                "target" => targets = row[1..].iter().map(|n| n.parse::<i32>().unwrap()).collect(),
                "fit" => {
                    let pattern = &patterns[row[1].parse::<usize>().unwrap()];
                    let text: Vec<_> = pattern
                        .repeat(row[2].parse().unwrap())
                        .encode_utf16()
                        .collect();
                    let mut digest = Sha256::new();
                    for (i, &target) in targets.iter().enumerate() {
                        let cell = if let Some(units) = fit_user_text(&text, target).unwrap() {
                            digest.update(format!("{}:", units.len()));
                            digest.update(
                                units
                                    .iter()
                                    .flat_map(|u| u.to_be_bytes())
                                    .collect::<Vec<_>>(),
                            );
                            format!(
                                "{}:{}",
                                units.len(),
                                estimate_utf16_v0460(units.iter().copied())
                            )
                        } else {
                            "-".into()
                        };
                        assert_eq!(cell, row[3 + i]);
                        count += 1;
                    }
                    assert_eq!(format!("{:x}", digest.finalize()), row[3 + targets.len()]);
                }
                _ => {}
            }
        }
        assert_eq!((patterns.len(), targets.len(), count), (8, 15, 720));
    }

    #[test]
    fn multiplication_overflow_does_not_become_an_unbounded_unsigned_take() {
        assert_eq!(head_length(1200), Ok(900));
        assert_eq!(head_length(800_000_000), Err(FitError::NegativePrefix));
        assert_eq!(head_length(1_500_000_000), Ok(51_258_176));
    }
}
