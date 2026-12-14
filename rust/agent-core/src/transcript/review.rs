//! Optional, offline adjacency review of the ORIGINAL historical messages.
//! This is not v0.46.0 behavior. No new messages are synthesized, no tool
//! output is relabelled as user input, and no historical text, IDs, URLs or
//! arguments are included in this report. Nothing here dispatches a request.
use super::{ApiMessage, ApiToolCall};
use crate::task::is_blank;
use std::collections::hash_map::Entry;
use std::collections::HashMap;

/// Why an assistant's complete group is held back. Call positions refer to
/// its own tool_calls array, in input order. Blank IDs are never matched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallIssue {
    Blank,
    Duplicate { first: usize },
    MissingResult,
    MultipleResults { first: usize, second: usize },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Finding {
    pub owner: usize,
    pub call: usize,
    pub issue: CallIssue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResultIssue {
    MissingId,
    BlankId,
    NoOwner,
    UnknownId { owner: usize },
    Duplicate { owner: usize, first_result: usize },
}

/// One classification per original row. All positions are zero-based input
/// indices, except call, which indexes the issuing assistant's tool_calls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    Other,
    CompleteGroup,
    Matched { owner: usize, call: usize },
    HoldGroup,
    HoldMember { owner: usize, call: usize },
    HoldResult(ResultIssue),
}

impl Row {
    pub fn held(self) -> bool {
        matches!(
            self,
            Self::HoldGroup | Self::HoldMember { .. } | Self::HoldResult(_)
        )
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Review {
    pub rows: Vec<Row>,
    pub findings: Vec<Finding>,
}

impl Review {
    /// The input needs review even if the remaining rows form a complete
    /// sequence. No caller should silently drop held records.
    pub fn requires_review(&self) -> bool {
        self.rows.iter().any(|r| r.held())
    }
}

fn result_id(m: &ApiMessage) -> Result<&str, ResultIssue> {
    match m.tool_call_id.as_deref() {
        None => Err(ResultIssue::MissingId),
        Some(id) if is_blank(id) => Err(ResultIssue::BlankId),
        Some(id) => Ok(id),
    }
}

struct Slot {
    call: usize,
    first_result: Option<usize>,
}

fn group(messages: &[ApiMessage], calls: &[ApiToolCall], review: &mut Review) {
    let owner = review.rows.len();
    let mut slots: HashMap<&str, Slot> = HashMap::with_capacity(calls.len());
    let mut problems = Vec::with_capacity(calls.len());
    for (call, spec) in calls.iter().enumerate() {
        let problem = if is_blank(&spec.id) {
            CallIssue::Blank
        } else {
            match slots.entry(spec.id.as_str()) {
                Entry::Occupied(entry) => CallIssue::Duplicate {
                    first: entry.get().call,
                },
                Entry::Vacant(entry) => {
                    entry.insert(Slot {
                        call,
                        first_result: None,
                    });
                    CallIssue::MissingResult
                }
            }
        };
        problems.push(Some(problem));
    }

    review.rows.push(Row::CompleteGroup);
    while let Some(m) = messages.get(review.rows.len()).filter(|m| m.role == "tool") {
        let index = review.rows.len();
        let row = match result_id(m) {
            Err(problem) => Row::HoldResult(problem),
            Ok(id) => match slots.get_mut(id) {
                None => Row::HoldResult(ResultIssue::UnknownId { owner }),
                Some(slot) => match slot.first_result {
                    Some(first_result) => {
                        // Never resolve two conflicting outputs by picking the
                        // first or last. Hold the issuing group for review.
                        problems[slot.call].get_or_insert(CallIssue::MultipleResults {
                            first: first_result,
                            second: index,
                        });
                        Row::HoldResult(ResultIssue::Duplicate {
                            owner,
                            first_result,
                        })
                    }
                    None => {
                        slot.first_result = Some(index);
                        problems[slot.call] = None;
                        Row::Matched {
                            owner,
                            call: slot.call,
                        }
                    }
                },
            },
        };
        review.rows.push(row);
    }

    if problems.iter().any(Option::is_some) {
        review.rows[owner] = Row::HoldGroup;
        for row in &mut review.rows[owner + 1..] {
            if let Row::Matched { owner, call } = *row {
                *row = Row::HoldMember { owner, call };
            }
        }
        for (call, problem) in problems.into_iter().enumerate() {
            if let Some(issue) = problem {
                review.findings.push(Finding { owner, call, issue });
            }
        }
    }
}

/// Inspect input order exactly once per group. Only consecutive tool results
/// belong to an assistant with nonempty tool_calls. A malformed/incomplete
/// call set is held as one group, not partially rewritten. Extra results
/// remain held in their original positions. No profile or permission state
/// is consulted. This checks call/result adjacency, not full wire validity.
pub fn inspect(messages: &[ApiMessage]) -> Review {
    let mut review = Review {
        rows: Vec::with_capacity(messages.len()),
        findings: vec![],
    };
    while let Some(m) = messages.get(review.rows.len()) {
        if m.role == "assistant" {
            if let Some(calls) = m.tool_calls.as_deref().filter(|calls| !calls.is_empty()) {
                group(messages, calls, &mut review);
                continue;
            }
        }
        if m.role == "tool" {
            let issue = result_id(m).err().unwrap_or(ResultIssue::NoOwner);
            review.rows.push(Row::HoldResult(issue));
        } else {
            review.rows.push(Row::Other);
        }
    }
    review
}
