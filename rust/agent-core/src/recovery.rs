//! Read-only, single-lane crash reconciliation. A plan is not a persisted
//! outcome. Its caller must check the same owner again before any commit.
use crate::event::Payload;
use crate::operation::{ApprovalRef, Owner, Phase, ReplayPolicy, Snapshot, Status};
use crate::replay::{Call, Entry, Notice};
use crate::task::is_blank;

pub struct Branch<'a, 'h> {
    pub session_id: &'a str,
    pub lane_name: &'a str,
    pub entries: &'h [Entry<'a>],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ForeignBranch;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Suspension {
    CorruptSnapshot,
    ConflictingCall,
    ToolIntent,
    ProviderIntent,
    Other,
}

impl Suspension {
    pub const fn requires_review(self) -> bool {
        matches!(self, Self::CorruptSnapshot | Self::ConflictingCall)
    }

    pub const fn display_reason(self) -> &'static str {
        match self {
            Self::CorruptSnapshot => "运行状态损坏",
            Self::ConflictingCall => "工具调用记录缺失、冲突或已有结果，请先核验实际状态",
            Self::ToolIntent => "可安全重放的工具在执行期间中断",
            Self::ProviderIntent => "模型请求结果未落盘，是否产生费用无法确定",
            Self::Other => "运行在检查点之外中断",
        }
    }

    pub const fn stored_reason(self) -> &'static str {
        match self {
            Self::CorruptSnapshot => "无法解码持久化运行状态",
            _ => self.display_reason(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Interruption<'a> {
    pub call_id: &'a str,
    pub round: i32,
    pub notice: Notice,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Plan<'a> {
    Clean,
    KeepReview {
        operation_id: &'a str,
        reason: &'a str,
    },
    KeepWaiting {
        operation_id: &'a str,
    },
    RestoreWait {
        operation_id: &'a str,
        snapshot: Snapshot<'a>,
    },
    /// Record the optional notice first, then close only this operation as aborted.
    EndInvalidWait {
        operation_id: &'a str,
        notice: Option<Interruption<'a>>,
    },
    Suspend {
        operation_id: &'a str,
        reason: Suspension,
    },
    /// Commit both the no-replay checkpoint and the notice in one transaction.
    RecordUnknown {
        operation_id: &'a str,
        interruption: Interruption<'a>,
    },
}

impl Plan<'_> {
    /// Use only after the caller has committed the indicated effects. The
    /// timeout-only main-lane path does not publish a recovery event.
    pub fn event_after_commit(self) -> Option<Payload> {
        let (id, outcome, detail) = match self {
            Self::Clean => return None,
            Self::KeepReview {
                operation_id,
                reason,
            } => (Some(operation_id), "Suspended", reason),
            Self::KeepWaiting { .. } | Self::RestoreWait { .. } => {
                (None, "WaitingApproval", "存在等待中的审批")
            }
            Self::EndInvalidWait { operation_id, .. } => {
                (Some(operation_id), "Suspended", "等待中的审批已过期或失效")
            }
            Self::Suspend {
                operation_id,
                reason,
            } => (Some(operation_id), "Suspended", reason.display_reason()),
            Self::RecordUnknown { operation_id, .. } => (
                Some(operation_id),
                "ToolInterrupted",
                "工具结果未知，已写入核验指引",
            ),
        };
        Some(Payload::RecoveryApplied {
            operation_id: id.map(str::to_owned),
            outcome: outcome.to_owned(),
            detail: Some(detail.to_owned()),
        })
    }
}

/// Unlike dangling history repair, an approval placeholder is not a terminal
/// answer. Only a non-waiting result after the last matching call closes it.
fn unanswered<'a>(entries: &[Entry<'a>], id: &str) -> Option<Call<'a>> {
    for item in entries.iter().rev() {
        match item {
            Entry::Call(call) if call.id == id => return Some(*call),
            Entry::Result {
                call_id,
                awaiting_approval: false,
                ..
            } if *call_id == id => return None,
            _ => {}
        }
    }
    None
}

fn has_conflict(entries: &[Entry<'_>], request: ApprovalRef<'_>) -> bool {
    entries.iter().any(|item| {
        matches!(item, Entry::Result {
        call_id,approval_request_id:Some(id),..
    } if *call_id==request.tool_call_id && *id!=request.id)
    })
}

/// None for approvals means a missing approval repository, not a known-empty
/// repository. v0.46.0 preserves an existing wait when the store is absent.
pub fn plan_lane<'a>(
    owner: Option<Owner<'a>>,
    approvals: Option<&[ApprovalRef<'a>]>,
    history: Branch<'a, '_>,
    now_ms: i64,
) -> Result<Plan<'a>, ForeignBranch> {
    let Some(owner) = owner else {
        return Ok(Plan::Clean);
    };
    let op = owner.operation();
    if op.session_id != history.session_id || op.lane_name != history.lane_name {
        return Err(ForeignBranch);
    }
    let operation_id = op.id;
    if let Some(snapshot) = op.snapshot.filter(|s| s.requires_review) {
        return Ok(Plan::KeepReview {
            operation_id,
            reason: snapshot.last_error.unwrap_or("等待人工核验"),
        });
    }
    if op.status == Status::WaitingApproval.id() {
        if approvals.is_none_or(|rows| owner.single_pending(rows, now_ms).is_some()) {
            return Ok(Plan::KeepWaiting { operation_id });
        }
        let notice = op
            .pending_effect_id
            .or_else(|| op.snapshot.and_then(|s| s.effect_id))
            .filter(|id| !is_blank(id))
            .and_then(|id| unanswered(history.entries, id))
            .map(|call| Interruption {
                call_id: call.id,
                round: op.snapshot.map_or(0, |s| s.round),
                notice: Notice::ApprovalUnavailable,
            });
        return Ok(Plan::EndInvalidWait {
            operation_id,
            notice,
        });
    }

    let Some(snapshot) = op.snapshot.filter(|s| s.phase == op.phase) else {
        return Ok(Plan::Suspend {
            operation_id,
            reason: Suspension::CorruptSnapshot,
        });
    };
    let phase = Phase::from_id(op.phase);
    if op.status == Status::Running.id()
        && matches!(phase, Some(Phase::ToolIntent | Phase::ToolSettled))
    {
        let mut candidates = approvals
            .unwrap_or_default()
            .iter()
            .copied()
            .filter(|request| {
                let bound = match request.operation_id {
                    Some(id) => id == op.id,
                    None => Some(request.tool_call_id) == op.pending_effect_id,
                };
                request.pending_at(op.session_id, now_ms)
                    && bound
                    && !is_blank(request.tool_call_id)
                    && unanswered(history.entries, request.tool_call_id).is_some()
                    && !has_conflict(history.entries, *request)
            });
        if let (Some(request), None) = (candidates.next(), candidates.next()) {
            return Ok(Plan::RestoreWait {
                operation_id,
                snapshot: Snapshot::waiting(
                    snapshot.round,
                    Some(request.tool_call_id),
                    Some(request.id),
                ),
            });
        }

        if phase == Some(Phase::ToolIntent) {
            let call = op
                .pending_effect_id
                .or(snapshot.effect_id)
                .and_then(|id| unanswered(history.entries, id))
                .filter(|call| snapshot.effect_id.is_none_or(|id| call.id == id));
            let Some(call) = call else {
                return Ok(Plan::Suspend {
                    operation_id,
                    reason: Suspension::ConflictingCall,
                });
            };
            let safe = op.replay_policy == Some(ReplayPolicy::Safe.id())
                && snapshot.replay_policy == Some(ReplayPolicy::Safe.id())
                && call.tool.replay_policy(call.raw_name) == ReplayPolicy::Safe;
            if !safe {
                return Ok(Plan::RecordUnknown {
                    operation_id,
                    interruption: Interruption {
                        call_id: call.id,
                        round: snapshot.round,
                        notice: Notice::OutcomeUnknown,
                    },
                });
            }
        }
    }
    let reason = match phase {
        Some(Phase::ToolIntent) => Suspension::ToolIntent,
        Some(Phase::ProviderIntent) => Suspension::ProviderIntent,
        _ => Suspension::Other,
    };
    Ok(Plan::Suspend {
        operation_id,
        reason,
    })
}
