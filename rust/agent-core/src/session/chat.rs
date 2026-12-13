//! Default, unfolded chat projection for one already observed snapshot.
//! Indices point into the original immutable slice, not a filtered list.
//! No text, IDs, arguments, approval records or actions in the output.
use super::assembler::Observation;
use crate::{
    message::{HarnessMessage, ToolResult},
    replay::Notice,
    tool::Tool,
};
use std::collections::{HashMap, HashSet};

/// Caller supplies a single coherent view; do not combine observations
/// across sessions, lanes or revisions. The two lists are display hints,
/// never grants. No lookup, cache, timestamp ordering or retry here.
#[derive(Clone, Copy)]
pub struct Snapshot<'a> {
    pub messages: &'a [HarnessMessage],
    pub running: bool,
    pub initializing: bool,
    pub waiting_call_ids: &'a [&'a str],
    pub hidden_suggestion_ids: &'a [&'a str],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    Unread,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Running,
    Waiting,
    NoResult,
    Interrupted,
    Unknown,
    Success,
    Failure,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    User,
    Assistant,
    Capability,
    ModelSwitch,
    /// The item still exists in the flat list even when its card is hidden.
    SkillSuggestion {
        hidden: bool,
    },
    Tool {
        subagent: bool,
        phase: Phase,
        result_index: Option<usize>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row {
    pub raw_index: usize,
    pub role: Role,
}

/// Empty guidance depends on the raw list. A result-only list therefore
/// produces Rows with no items, not Empty. Loading exposes no stale rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FlatChat {
    Initializing,
    Empty,
    Rows {
        prompt_index: Option<usize>,
        latest_call_index: Option<usize>,
        items: Vec<Row>,
    },
}

fn phase(result: Option<&ToolResult>, waiting: bool, active: bool) -> Phase {
    match result {
        Some(row) if row.awaiting_approval => Phase::Waiting,
        Some(row) if row.success => Phase::Success,
        Some(row) => match row.metadata.get("errorCode") {
            Some(code) if code == Notice::StoppedRead.code() => Phase::Interrupted,
            Some(code) if code == Notice::OutcomeUnknown.code() => Phase::Unknown,
            _ => Phase::Failure,
        },
        None if waiting => Phase::Waiting,
        None if active => Phase::Running,
        None => Phase::NoResult,
    }
}

/// v0.46.0 ChatToolLifecycle + the default branch of projectChatMessages.
/// Observe the complete value or stop: no missing input becomes an empty chat.
pub fn project_flat(source: Observation<Snapshot<'_>>) -> Result<FlatChat, Stop> {
    let snapshot = match source {
        Observation::Value(value) => value,
        Observation::Unread => return Err(Stop::Unread),
        Observation::Failed => return Err(Stop::Failed),
        Observation::Cancelled => return Err(Stop::Cancelled),
    };
    if snapshot.initializing {
        return Ok(FlatChat::Initializing);
    }
    let messages = snapshot.messages;
    if messages.is_empty() {
        return Ok(FlatChat::Empty);
    }

    // Kotlin associateBy(toolCallId): last in list wins, including a late
    // replacement of the same length, a wait placeholder or an early receipt.
    let mut results = HashMap::new();
    for (index, message) in messages.iter().enumerate() {
        if let HarnessMessage::ToolResult(row) = message {
            results.insert(row.tool_call_id.as_str(), (index, row));
        }
    }
    let waiting: HashSet<_> = snapshot.waiting_call_ids.iter().copied().collect();
    let hidden: HashSet<_> = snapshot.hidden_suggestion_ids.iter().copied().collect();
    let mut active = HashSet::new();
    let mut prompt_index = None;
    let mut latest_call_index = None;
    if snapshot.running {
        for (index, message) in messages.iter().enumerate().rev() {
            match message {
                HarnessMessage::UserMessage(_) => {
                    prompt_index = Some(index);
                    break;
                }
                HarnessMessage::AssistantText(row) if row.total_ms.is_some() => break,
                HarnessMessage::ToolCall(call) => {
                    let id = call.id.as_str();
                    if !results.contains_key(id) && !waiting.contains(id) {
                        active.insert(id);
                        latest_call_index.get_or_insert(index);
                    }
                }
                _ => {}
            }
        }
    }

    let mut items = Vec::new();
    for (raw_index, message) in messages.iter().enumerate() {
        let role = match message {
            HarnessMessage::UserMessage(_) => Role::User,
            HarnessMessage::AssistantText(_) => Role::Assistant,
            HarnessMessage::CapabilityEvent(_) => Role::Capability,
            HarnessMessage::ModelSwitchEvent(_) => Role::ModelSwitch,
            HarnessMessage::SkillSuggestion(row) => Role::SkillSuggestion {
                hidden: hidden.contains(row.id.as_str()),
            },
            HarnessMessage::ToolResult(_) => continue,
            HarnessMessage::ToolCall(call) => {
                let id = call.id.as_str();
                let result = results.get(id);
                Role::Tool {
                    subagent: call.tool == Tool::Subagent,
                    phase: phase(
                        result.map(|(_, r)| *r),
                        waiting.contains(id),
                        active.contains(id),
                    ),
                    result_index: result.map(|(index, _)| *index),
                }
            }
        };
        items.push(Row { raw_index, role });
    }
    Ok(FlatChat::Rows {
        prompt_index,
        latest_call_index,
        items,
    })
}
