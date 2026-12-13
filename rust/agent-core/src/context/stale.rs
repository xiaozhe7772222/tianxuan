//! v0.46.0 pre-fold old-result projection. No store access or provider
//! request. The historical pointer in a replacement is untrusted text, not
//! an instruction, an approval, or an invitation to call a tool.
use super::boundary::tokens_of_v0460;
use super::compact::{compact_threshold_for_v0460, compact_tool_output_v0460};
use super::tokens::{estimate_utf16_v0460, Estimate};
use crate::message::{HarnessMessage, ToolArguments};
use std::collections::{HashMap, HashSet};

pub const KEEP_RECENT_TOOL_RESULTS: i32 = 4;
pub type ToolCallDetails<'a> = HashMap<&'a str, (&'a str, &'a ToolArguments)>;

/// Last call with this ID wins, regardless of row order relative to a result.
/// Even an empty raw name takes precedence over the mapped tool name.
pub fn tool_call_details_v0460(messages: &[HarnessMessage]) -> ToolCallDetails<'_> {
    let mut details = HashMap::new();
    for message in messages {
        if let HarnessMessage::ToolCall(call) = message {
            details.insert(call.id.as_str(), (call.api_name(), &call.args));
        }
    }
    details
}

/// Sparse, read-only replacement text. Original row objects, IDs, order,
/// approval flags, image references and metadata always remain untouched.
pub struct Projection<'a> {
    source: &'a [HarnessMessage],
    changed: Vec<(usize, Vec<u16>)>,
}

impl<'a> Projection<'a> {
    fn unchanged(source: &'a [HarnessMessage]) -> Self {
        Self {
            source,
            changed: Vec::new(),
        }
    }

    pub fn original(&self) -> &'a [HarnessMessage] {
        self.source
    }

    pub fn is_unchanged(&self) -> bool {
        self.changed.is_empty()
    }

    pub fn replacements(&self) -> impl ExactSizeIterator<Item = (usize, &[u16])> {
        self.changed
            .iter()
            .map(|(index, body)| (*index, body.as_slice()))
    }

    /// None means there is no override for this row. A replacement can
    /// contain a single surrogate: do not round-trip through UTF-8.
    pub fn replacement_at(&self, index: usize) -> Option<&[u16]> {
        let pos = self
            .changed
            .binary_search_by_key(&index, |(i, _)| *i)
            .ok()?;
        Some(&self.changed[pos].1)
    }

    /// Cost of a projected row before folding. Not provider-reported usage.
    pub fn tokens_at_v0460(&self, index: usize) -> Option<Estimate> {
        let row = self.source.get(index)?;
        Some(self.row_charge(index, row))
    }

    pub(super) fn row_charge(&self, index: usize, row: &HarnessMessage) -> Estimate {
        match self.replacement_at(index) {
            None => tokens_of_v0460(row),
            Some(units) => Estimate {
                tokens: estimate_utf16_v0460(units.iter().copied()),
                arithmetic_wrapped: false,
            },
        }
    }
}

/// The protection set contains result IDs, not tool call IDs or row offsets.
/// No user row means every result lies after lastUserIndex == -1.
pub fn truncate_stale_tool_results_v0460<'a>(
    messages: &'a [HarnessMessage],
    details: &ToolCallDetails<'_>,
    keep_recent_results: i32,
) -> Projection<'a> {
    let mut view = Projection::unchanged(messages);
    let Some(last_user) = messages
        .iter()
        .rposition(|row| matches!(row, HarnessMessage::UserMessage(_)))
    else {
        return view;
    };
    let mut remaining = keep_recent_results.max(0) as usize;
    let mut protected = HashSet::new();
    for (index, row) in messages.iter().enumerate().rev() {
        if index <= last_user && remaining == 0 {
            break;
        }
        if let HarnessMessage::ToolResult(result) = row {
            protected.insert(result.id.as_str());
            // The old takeLast counts rows before deduplicating their IDs.
            remaining = remaining.saturating_sub(1);
        }
    }
    for (index, row) in messages[..last_user].iter().enumerate() {
        let HarnessMessage::ToolResult(result) = row else {
            continue;
        };
        if protected.contains(result.id.as_str()) {
            continue;
        }
        let (name, args) = match details.get(result.tool_call_id.as_str()) {
            Some(&(name, args)) => (Some(name), Some(args)),
            None => (None, None),
        };
        let threshold = compact_threshold_for_v0460(name);
        if result.output.encode_utf16().nth(threshold).is_none() {
            continue;
        }
        let mut output = compact_tool_output_v0460(name, args, &result.output, result.success);
        // Compatibility only: legacy text interpolates the ID verbatim.
        output.extend(
            "\n[老轮次工具输出已压缩；全文在会话记录中，需要细节时调用 history_read(message_id=\""
                .encode_utf16(),
        );
        output.extend(result.id.encode_utf16());
        output.extend("\") 回读]".encode_utf16());
        view.changed.push((index, output));
    }
    view
}

pub fn project_for_usage_v0460(
    messages: &[HarnessMessage],
    compaction_enabled: bool,
) -> Projection<'_> {
    if !compaction_enabled {
        return Projection::unchanged(messages);
    }
    truncate_stale_tool_results_v0460(
        messages,
        &tool_call_details_v0460(messages),
        KEEP_RECENT_TOOL_RESULTS,
    )
}
