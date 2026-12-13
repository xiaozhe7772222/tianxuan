//! Read-only v0.46.0 history retention decisions. No history edit, summary,
//! protocol validation, provider request, or tool execution occurs here.
use super::folding::{FoldingLine, Retention};
use super::tokens::{estimate_text_v0460, Estimate, ESTIMATED_IMAGE_TOKENS};
use crate::message::{text::omit_generated_images_v0460, HarnessMessage};
use std::collections::HashMap;

pub(super) fn user_charge_v0460(text_tokens: i32, image_count: usize) -> Estimate {
    let mut sum = Estimate::default();
    sum.add(text_tokens);
    let (images, wrapped) = (image_count as i32).overflowing_mul(ESTIMATED_IMAGE_TOKENS);
    sum.arithmetic_wrapped |= wrapped || image_count > i32::MAX as usize;
    sum.add(images);
    sum
}

/// Cost for history folding, not API framing or provider-reported usage.
/// Assistant text keeps think tags here, unlike the R24 API projection.
pub fn tokens_of_v0460(message: &HarnessMessage) -> Estimate {
    use HarnessMessage::*;
    let mut sum = Estimate::default();
    match message {
        CapabilityEvent(_) | ModelSwitchEvent(_) | SkillSuggestion(_) => {}
        UserMessage(m) => {
            return user_charge_v0460(estimate_text_v0460(&m.text), m.image_urls.len())
        }
        AssistantText(m) => {
            sum.add(estimate_text_v0460(&omit_generated_images_v0460(&m.text)));
            sum.add(estimate_text_v0460(m.reasoning.as_deref().unwrap_or("")));
        }
        ToolCall(m) => {
            sum.add(estimate_text_v0460(m.args.as_json()));
            sum.add(estimate_text_v0460(m.reasoning.as_deref().unwrap_or("")));
        }
        ToolResult(m) => sum.add(estimate_text_v0460(&m.output)),
    }
    sum
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Path {
    AtMostOne,
    NonPositiveBudget,
    NonPositiveLimit,
    Fits,
    AlignedTurn,
    SplitTurn,
}

/// Only keep_from is a legacy return value. Diagnostic fields do not imply
/// the retained suffix fits a budget, is valid, or is authorized to send.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Boundary {
    pub keep_from: usize,
    pub path: Path,
    pub cap_tightened: bool,
    pub limit: Option<i32>,
    pub kept_tokens: Option<i32>,
    pub arithmetic_wrapped: bool,
}

// Cache only suffixes actually reached by the legacy scans. No cost
// calculation is required for a non-positive limit or a singleton history.
struct Suffixes<'a, F> {
    charge_at: F,
    rows: &'a [HarnessMessage],
    newest_first: Vec<i32>,
    sum: Estimate,
}

impl<F: Fn(usize, &HarnessMessage) -> Estimate> Suffixes<'_, F> {
    fn cost(&mut self, from: usize) -> i32 {
        let count = self.rows.len() - from;
        while self.newest_first.len() < count {
            let index = self.rows.len() - 1 - self.newest_first.len();
            let charge = (self.charge_at)(index, &self.rows[index]);
            self.sum.arithmetic_wrapped |= charge.arithmetic_wrapped;
            self.sum.add(charge.tokens);
            self.newest_first.push(self.sum.tokens);
        }
        self.newest_first[count - 1]
    }

    fn first_over(&mut self, limit: i32) -> Option<usize> {
        (0..self.rows.len()).rev().find(|&i| self.cost(i) > limit)
    }
}

struct Alignment<'a> {
    rows: &'a [HarnessMessage],
    // indexOfLast scans the WHOLE transcript, even on duplicate call IDs.
    last_calls: HashMap<&'a str, usize>,
}

impl<'a> Alignment<'a> {
    fn new(rows: &'a [HarnessMessage]) -> Self {
        let mut last_calls = HashMap::new();
        for (index, row) in rows.iter().enumerate() {
            if let HarnessMessage::ToolCall(call) = row {
                last_calls.insert(call.id.as_str(), index);
            }
        }
        Self { rows, last_calls }
    }

    fn close_pairs(&self, mut from: usize) -> usize {
        // The fixed point only moves left. A single backwards scan also
        // visits any newly exposed results, without rescanning old suffixes.
        let mut cursor = self.rows.len();
        while cursor > from {
            cursor -= 1;
            if let HarnessMessage::ToolResult(result) = &self.rows[cursor] {
                if let Some(&issuer) = self.last_calls.get(result.tool_call_id.as_str()) {
                    from = from.min(issuer);
                }
            }
        }
        from
    }

    fn user(&self, candidate: usize) -> usize {
        let index = candidate.min(self.rows.len() - 1);
        let user = |i: &usize| matches!(self.rows[*i], HarnessMessage::UserMessage(_));
        let start = (index..self.rows.len())
            .find(user)
            .or_else(|| (0..=index).rev().find(user))
            .unwrap_or(index);
        self.close_pairs(start)
    }

    fn split(&self, candidate: usize) -> usize {
        use HarnessMessage::*;
        let mut index = candidate.min(self.rows.len() - 1);
        while index > 0
            && !matches!(
                self.rows[index],
                UserMessage(_) | AssistantText(_) | ToolCall(_)
            )
        {
            index -= 1;
        }
        self.close_pairs(index)
    }

    fn minimal(&self) -> usize {
        let index = self
            .rows
            .iter()
            .rposition(|m| matches!(m, HarnessMessage::UserMessage(_)))
            .unwrap_or(self.rows.len() - 1);
        // Legacy caller invokes alignment again on minimalKeepFromIndex.
        self.user(self.user(index))
    }
}

pub fn compute_keep_from_v0460(
    messages: &[HarnessMessage],
    line: FoldingLine,
    keep_recent_tokens: i32,
) -> Boundary {
    select_by_cost(messages, line, keep_recent_tokens, |_, row| {
        tokens_of_v0460(row)
    })
}

// Share exactly one alignment, pairing and cap implementation for original
// rows and the sparse UTF-16 projection used before folding.
pub(super) fn select_by_cost(
    messages: &[HarnessMessage],
    line: FoldingLine,
    keep_recent_tokens: i32,
    charge_at: impl Fn(usize, &HarnessMessage) -> Estimate,
) -> Boundary {
    let n = messages.len();
    let mut report = Boundary {
        keep_from: 0,
        path: Path::AtMostOne,
        cap_tightened: false,
        limit: None,
        kept_tokens: None,
        arithmetic_wrapped: false,
    };
    if n <= 1 {
        return report;
    }
    if line.budget <= 0 {
        report.path = Path::NonPositiveBudget;
        report.keep_from = Alignment::new(messages).minimal();
        return report;
    }
    let charge = line.limit_v0460();
    let limit = charge.tokens;
    report.limit = Some(limit);
    report.arithmetic_wrapped = charge.arithmetic_wrapped;
    if limit <= 0 {
        report.path = Path::NonPositiveLimit;
        report.keep_from = Alignment::new(messages).minimal();
        return report;
    }
    let mut sums = Suffixes {
        charge_at,
        rows: messages,
        newest_first: Vec::new(),
        sum: Estimate::default(),
    };
    if let Some(index) = sums.first_over(limit) {
        let align = Alignment::new(messages);
        let candidate = (index + 1).min(n - 2);
        let mut from = align.user(candidate);
        report.path = Path::AlignedTurn;
        if sums.cost(from) > limit {
            let split = align.split(candidate);
            if split > 0 {
                report.path = Path::SplitTurn;
                from = split;
            }
        }
        if keep_recent_tokens > 0 && from > 0 {
            if let Some(index) = sums.first_over(keep_recent_tokens) {
                let tighter = align.split(index + 1).max(1).max(from);
                if sums.cost(tighter) <= limit {
                    report.cap_tightened = tighter > from;
                    from = tighter;
                }
            }
        }
        report.keep_from = from;
    } else {
        report.path = Path::Fits;
    }
    report.kept_tokens = Some(sums.cost(report.keep_from));
    report.arithmetic_wrapped |= sums.sum.arithmetic_wrapped;
    report
}

/// The typed overload chooses either ratio or recent-token cap. The lower
/// level entry point above also accepts both at once, like the original.
pub fn retain_v0460(
    messages: &[HarnessMessage],
    mut line: FoldingLine,
    retention: Retention,
) -> Boundary {
    let policy = retention.resolve();
    line.ratio_percent = policy.ratio_percent;
    compute_keep_from_v0460(messages, line, policy.keep_recent_tokens)
}
