//! Deterministic compatibility summary of untrusted historical records.
//! This value has no provider role and grants no permissions. No inference,
//! model replay, persistence, filesystem access or service calls.
use super::compact::{compact_iter, compact_threshold_for_v0460, primitive_value, PrimitiveError};
use super::signals::{collect_signals_v0460, Candidate, HistoricalRole, Position};
use super::stale::{project_for_usage_v0460, tool_call_details_v0460, Projection, ToolCallDetails};
use crate::message::{
    text::omit_generated_images_v0460, HarnessMessage, ToolArguments, ToolResult,
};
use crate::task::jvm_whitespace;
use std::{collections::HashMap, ops::Range};

pub const MAX_INCREMENTAL_SUMMARY_CHARS: usize = 8000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    FirstRequest,
    ToolStates,
    Failures,
    ConstraintCandidates,
    DecisionCandidates,
    FileCandidates,
    RecentRequests,
    UnresolvedCandidates,
    LastAssistant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallSource {
    Missing,
    Historical(usize),
    ExplicitMapping,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    User,
    Assistant,
    ToolState(CallSource),
    ToolFailure,
}

/// An emitted item, not a provenance claim for the legacy section label.
/// Empty items, labels and separators have no evidence span.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Evidence {
    pub section: Section,
    pub row: usize,
    pub origin: Origin,
    pub position: Option<Position>,
    pub output_units: Range<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArgumentField {
    Command,
    Path,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SummaryError {
    pub result_row: usize,
    pub field: ArgumentField,
    pub reason: PrimitiveError,
}

struct Item {
    row: usize,
    origin: Origin,
    position: Option<Position>,
    body: Vec<u16>,
}
impl Item {
    fn new(row: usize, origin: Origin, body: Vec<u16>) -> Self {
        Self {
            row,
            origin,
            body,
            position: None,
        }
    }
    fn nonblank(&self) -> bool {
        !self
            .body
            .iter()
            .all(|&u| char::from_u32(u32::from(u)).is_some_and(jvm_whitespace))
    }
}
impl From<Candidate> for Item {
    fn from(item: Candidate) -> Self {
        Self {
            row: item.row,
            origin: match item.role {
                HistoricalRole::User => Origin::User,
                HistoricalRole::Assistant => Origin::Assistant,
            },
            position: Some(item.position),
            body: item.text,
        }
    }
}

/// Intentionally no Debug, Display, serialization or conversion to API
/// messages. Historical classifications are not system or user instructions.
#[derive(Default)]
pub struct HistoricalSummary {
    units: Vec<u16>,
    evidence: Vec<Evidence>,
}
impl HistoricalSummary {
    pub fn untrusted_units(&self) -> &[u16] {
        &self.units
    }
    pub fn evidence(&self) -> &[Evidence] {
        &self.evidence
    }
    fn append(&mut self, text: &str) {
        self.units.extend(
            text.encode_utf16()
                .take(MAX_INCREMENTAL_SUMMARY_CHARS - self.units.len()),
        );
    }
    fn emit(&mut self, section: Section, item: &Item) {
        let start = self.units.len();
        self.units.extend(
            item.body
                .iter()
                .copied()
                .take(MAX_INCREMENTAL_SUMMARY_CHARS - start),
        );
        let end = self.units.len();
        if end > start {
            self.evidence.push(Evidence {
                section,
                row: item.row,
                origin: item.origin,
                position: item.position,
                output_units: start..end,
            });
        }
    }
    fn group<'a>(
        &mut self,
        section: Section,
        label: &str,
        mut items: impl Iterator<Item = &'a Item>,
    ) {
        let Some(first) = items.next() else { return };
        self.append(label);
        self.emit(section, first);
        for item in items {
            self.append(" | ");
            self.emit(section, item);
        }
        self.append("\n");
    }
}

fn flattened(units: impl Iterator<Item = u16>, max: usize) -> Vec<u16> {
    units
        .take(max)
        .map(|unit| if unit == 10 { 32 } else { unit })
        .collect()
}

fn state_text(
    units: impl Iterator<Item = u16> + Clone,
    name: &str,
    args: Option<&ToolArguments>,
    success: bool,
) -> Vec<u16> {
    if units
        .clone()
        .nth(compact_threshold_for_v0460(Some(name)))
        .is_some()
    {
        let body = compact_iter(Some(name), args, units, success);
        flattened(body.into_iter(), 720)
    } else {
        flattened(units, 720)
    }
}

fn argument(args: &ToolArguments, row: usize) -> Result<Vec<u16>, SummaryError> {
    for (key, field) in [
        ("command", ArgumentField::Command),
        ("path", ArgumentField::Path),
    ] {
        if let Some(value) = primitive_value(args, key).map_err(|reason| SummaryError {
            result_row: row,
            field,
            reason,
        })? {
            return Ok(value);
        }
    }
    Ok(Vec::new())
}

fn state(
    row: usize,
    result: &ToolResult,
    replacement: Option<&[u16]>,
    details: &ToolCallDetails<'_>,
    indices: Option<&HashMap<&str, usize>>,
) -> Result<Item, SummaryError> {
    let id = result.tool_call_id.as_str();
    let (name, args, source) = match details.get(id) {
        None => ("tool", None, CallSource::Missing),
        Some(&(name, args)) => {
            let source = indices
                .and_then(|m| m.get(id))
                .copied()
                .map_or(CallSource::ExplicitMapping, CallSource::Historical);
            (name, Some(args), source)
        }
    };
    let output = match replacement {
        Some(s) => state_text(s.iter().copied(), name, args, result.success),
        None => state_text(result.output.encode_utf16(), name, args, result.success),
    };
    let hint = match args {
        Some(a) => argument(a, row)?,
        None => Vec::new(),
    };
    let status = if result.success {
        ":成功 "
    } else {
        ":失败 "
    };
    let body = name
        .encode_utf16()
        .chain(status.encode_utf16())
        .chain(hint.into_iter().take(480))
        .chain([32])
        .chain(output)
        .take(MAX_INCREMENTAL_SUMMARY_CHARS)
        .collect();
    Ok(Item::new(row, Origin::ToolState(source), body))
}

pub fn build_history_summary_v0460(
    messages: &[HarnessMessage],
) -> Result<HistoricalSummary, SummaryError> {
    let view = project_for_usage_v0460(messages, false);
    projected_prefix_v0460(&view, messages.len())
}

pub fn build_with_details_v0460(
    messages: &[HarnessMessage],
    details: &ToolCallDetails<'_>,
) -> Result<HistoricalSummary, SummaryError> {
    let view = project_for_usage_v0460(messages, false);
    compose(&view, messages, details, None)
}

/// Equivalent to summarizing messages.take(keep_from) *after* the prior
/// stale-output pass. Call names and arguments are re-indexed on this prefix
/// alone; a later duplicate outside the prefix must not change this lookup.
pub fn projected_prefix_v0460(
    view: &Projection<'_>,
    keep_from: usize,
) -> Result<HistoricalSummary, SummaryError> {
    let messages = &view.original()[..keep_from.min(view.original().len())];
    let details = tool_call_details_v0460(messages);
    let indices = messages
        .iter()
        .enumerate()
        .filter_map(|(i, m)| match m {
            HarnessMessage::ToolCall(c) => Some((c.id.as_str(), i)),
            _ => None,
        })
        .collect();
    compose(view, messages, &details, Some(&indices))
}

fn compose(
    view: &Projection<'_>,
    messages: &[HarnessMessage],
    details: &ToolCallDetails<'_>,
    indices: Option<&HashMap<&str, usize>>,
) -> Result<HistoricalSummary, SummaryError> {
    use HarnessMessage::*;
    let mut summary = HistoricalSummary::default();
    if messages.is_empty() {
        return Ok(summary);
    }
    let requests = messages.iter().enumerate().filter_map(|(i, m)| match m {
        UserMessage(u) => Some((i, u.text.as_str())),
        _ => None,
    });
    let first = requests
        .clone()
        .next()
        .map(|(i, t)| Item::new(i, Origin::User, flattened(t.encode_utf16(), 240)));
    let recent: Vec<_> = requests
        .rev()
        .take(8)
        .map(|(i, t)| Item::new(i, Origin::User, flattened(t.encode_utf16(), 320)))
        .collect();
    let results = messages
        .iter()
        .enumerate()
        .rev()
        .filter_map(|(i, m)| match m {
            ToolResult(r) => Some((i, r)),
            _ => None,
        });
    // Eager last-24 mapping is observable on invalid command/path types,
    // even if the 8,000-unit output cap would hide a particular item.
    let selected: Vec<_> = results.clone().take(24).collect();
    let mut states = Vec::new();
    for (i, r) in selected.into_iter().rev() {
        states.push(state(i, r, view.replacement_at(i), details, indices)?);
    }
    let last = messages
        .iter()
        .enumerate()
        .rev()
        .find_map(|(i, m)| match m {
            AssistantText(a) => Some(Item::new(
                i,
                Origin::Assistant,
                flattened(omit_generated_images_v0460(&a.text).encode_utf16(), 600),
            )),
            _ => None,
        });
    let labels = collect_signals_v0460(messages);
    let failures: Vec<_> = results
        .filter(|(_, r)| !r.success)
        .take(12)
        .map(|(i, r)| {
            let text = match view.replacement_at(i) {
                Some(s) => flattened(s.iter().copied(), 480),
                None => flattened(r.output.encode_utf16(), 480),
            };
            Item::new(i, Origin::ToolFailure, text)
        })
        .collect();
    summary.append(&format!(
        "[早期历史摘要，共折叠 {} 条消息]\n",
        messages.len()
    ));
    summary.group(
        Section::FirstRequest,
        "初始目标：",
        first.iter().filter(|m| m.nonblank()),
    );
    summary.group(
        Section::ToolStates,
        "关键工具状态（新→旧）：",
        states.iter().rev(),
    );
    summary.group(
        Section::Failures,
        "失败根因线索（新→旧）：",
        failures.iter(),
    );
    for (section, label, items) in [
        (
            Section::ConstraintCandidates,
            "用户硬约束：",
            labels.constraints,
        ),
        (Section::DecisionCandidates, "关键决定：", labels.decisions),
        (Section::FileCandidates, "涉及文件：", labels.files),
    ] {
        let items: Vec<_> = items.into_iter().map(Item::from).collect();
        summary.group(section, label, items.iter());
    }
    summary.group(
        Section::RecentRequests,
        "近期用户要求（新→旧）：",
        recent.iter(),
    );
    summary.group(
        Section::UnresolvedCandidates,
        "未解决事项：",
        recent.iter().take(4).rev(),
    );
    if let Some(item) = last.filter(Item::nonblank) {
        summary.append("最近阶段结论：");
        summary.emit(Section::LastAssistant, &item);
    }
    Ok(summary)
}
