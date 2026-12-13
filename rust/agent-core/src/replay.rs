//! Branch-local recovery inputs. Planning does not execute any tool.
use crate::operation::ReplayPolicy;
use crate::tool::Tool;
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Call<'a> {
    pub id: &'a str,
    pub tool: Tool,
    pub raw_name: Option<&'a str>,
}

#[derive(Clone, Copy)]
pub enum Entry<'a> {
    Call(Call<'a>),
    Result {
        call_id: &'a str,
        awaiting_approval: bool,
        approval_request_id: Option<&'a str>,
    },
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notice {
    ApprovalUnavailable,
    OutcomeUnknown,
    StoppedUnknown,
    StoppedRead,
}

impl Notice {
    pub const fn code(self) -> &'static str {
        match self {
            Self::ApprovalUnavailable => "APPROVAL_UNAVAILABLE",
            Self::OutcomeUnknown | Self::StoppedUnknown => "TOOL_OUTCOME_UNKNOWN",
            Self::StoppedRead => "TOOL_INTERRUPTED",
        }
    }

    pub const fn output(self) -> &'static str {
        match self {
            Self::ApprovalUnavailable => "审批已过期或已失效，未自动重放。若此前已批准，请先核验实际执行状态。",
            Self::OutcomeUnknown => "工具执行期间应用进程中断，执行结果未知，可能已产生副作用。该工具不可自动重放，未再次执行。请先核验实际状态，未经确认不要重复操作。",
            Self::StoppedUnknown => "用户停止了本次执行。工具结果未知，可能已产生副作用。请先核验实际状态，未经确认不要重复操作。",
            Self::StoppedRead => "用户停止了本次执行，只读工具已中断，未自动重放。",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Repair<'a> {
    ReadCandidate(Call<'a>),
    Stub { call: Call<'a>, notice: Notice },
}

/// This is the pre-run/cancellation history repair, NOT operation recovery.
/// Any existing result (even an approval placeholder) suppresses this repair.
/// Keep the first otherwise-unanswered call per ID, preserving transcript order.
pub fn plan_dangling<'a>(history: &[Entry<'a>], interrupted: bool) -> Vec<Repair<'a>> {
    let mut excluded: HashSet<&str> = history
        .iter()
        .filter_map(|entry| match entry {
            Entry::Result { call_id, .. } => Some(*call_id),
            _ => None,
        })
        .collect();
    history
        .iter()
        .filter_map(|entry| {
            let Entry::Call(call) = *entry else {
                return None;
            };
            if !excluded.insert(call.id) {
                return None;
            }
            let safe = call.tool.replay_policy(call.raw_name) == ReplayPolicy::Safe;
            let notice = match (interrupted, safe) {
                (false, true) => return Some(Repair::ReadCandidate(call)),
                (false, false) => Notice::OutcomeUnknown,
                (true, true) => Notice::StoppedRead,
                (true, false) => Notice::StoppedUnknown,
            };
            Some(Repair::Stub { call, notice })
        })
        .collect()
}
