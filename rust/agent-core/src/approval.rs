//! Frozen approval validation. This module has no executor and does not parse,
//! log or transmit tool arguments. A successful check is NOT a durable claim.
use crate::operation::{ApprovalRef, Owner, MAIN_LANE};
use crate::task::is_blank;
use sha2::{Digest, Sha256};

pub const APPROVAL_TTL_MS: i64 = 600_000;
pub const QUESTION_TTL_MS: i64 = 1_800_000;

/// Existing requests always use the stored expires_at instead.
pub fn ttl_for_new_request(tool_name: &str) -> i64 {
    if tool_name == "ask_user" {
        QUESTION_TTL_MS
    } else {
        APPROVAL_TTL_MS
    }
}

pub fn args_hash(arguments_json: &str) -> String {
    // Deliberately hash exactly the original UTF-8. Never parse and reserialize.
    format!("{:x}", Sha256::digest(arguments_json.as_bytes()))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Pending,
    Approved,
    Rejected,
    Executed,
    Failed,
    Expired,
}

impl State {
    pub const fn id(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Approved => "approved",
            Self::Rejected => "rejected",
            Self::Executed => "executed",
            Self::Failed => "failed",
            Self::Expired => "expired",
        }
    }
}

/// All fields are required at the adapter boundary. Old rows may have an empty
/// args_hash, no operation_id and expires_at == i64::MAX.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Request<'a> {
    pub id: &'a str,
    pub session_id: &'a str,
    pub tool_call_id: &'a str,
    pub tool_name: &'a str,
    pub arguments_json: &'a str,
    pub workspace: &'a str,
    pub risk_level: &'a str,
    pub reason: &'a str,
    pub summary: &'a str,
    pub status: &'a str,
    pub created_at: i64,
    pub resolved_at: Option<i64>,
    pub operation_id: Option<&'a str>,
    pub args_hash: &'a str,
    pub expires_at: i64,
}

impl<'a> Request<'a> {
    pub const fn identity(self) -> ApprovalRef<'a> {
        ApprovalRef {
            id: self.id,
            session_id: self.session_id,
            tool_call_id: self.tool_call_id,
            status: self.status,
            operation_id: self.operation_id,
            expires_at: self.expires_at,
        }
    }
}

#[derive(Clone, Copy)]
pub struct Session<'a> {
    pub id: &'a str,
    pub workspace: Option<&'a str>,
}

#[derive(Clone, Copy)]
pub struct Context<'a> {
    pub session: Option<Session<'a>>,
    pub owner: Option<Owner<'a>>,
    pub now_ms: i64,
}

impl<'a> Context<'a> {
    fn matching_owner(self, request: Request<'_>) -> Option<Owner<'a>> {
        self.owner.filter(|owner| {
            owner.operation().lane_name == MAIN_LANE && owner.matches_approval(request.identity())
        })
    }
}

pub struct Verdict {
    pub invalidation_reason: Option<String>,
    pub claim_status: State,
}

impl Verdict {
    pub fn is_invalid(&self) -> bool {
        self.invalidation_reason.is_some()
    }
}

fn workspace_label(value: &str) -> &str {
    if is_blank(value) {
        "无"
    } else {
        value
    }
}

/// The order is observable: expiry wins over hash, session, workspace and owner.
/// Legacy blank hashes skip only the digest check, never the live owner check.
pub fn invalidation(request: Request<'_>, context: Context<'_>) -> Option<String> {
    if request.expires_at <= context.now_ms {
        return Some(format!(
            "该审批已过期（等待超过 {} 分钟）",
            APPROVAL_TTL_MS / 60_000
        ));
    }
    if !is_blank(request.args_hash) && request.args_hash != args_hash(request.arguments_json) {
        return Some("审批记录的参数摘要校验不一致，审批可能已损坏".into());
    }
    let Some(session) = context
        .session
        .filter(|session| session.id == request.session_id)
    else {
        return Some("该审批所属的会话已删除".into());
    };
    let workspace = session.workspace.unwrap_or_default();
    if workspace != request.workspace {
        return Some(format!(
            "会话工作区已变更（审批时：{}，当前：{}）",
            workspace_label(request.workspace),
            workspace_label(workspace)
        ));
    }
    if context.matching_owner(request).is_none() {
        return Some("该审批所属的运行已结束或被新运行接管".into());
    }
    None
}

pub fn evaluate(request: Request<'_>, approved: bool, context: Context<'_>) -> Verdict {
    let invalidation_reason = invalidation(request, context);
    let claim_status = match (invalidation_reason.is_some(), approved) {
        (true, _) if request.expires_at <= context.now_ms => State::Expired,
        (true, _) => State::Failed,
        (false, true) => State::Approved,
        (false, false) => State::Rejected,
    };
    Verdict {
        invalidation_reason,
        claim_status,
    }
}

pub const fn final_status(approved: bool, result_success: bool) -> State {
    match (approved, result_success) {
        (false, _) => State::Rejected,
        (true, true) => State::Executed,
        (true, false) => State::Failed,
    }
}

pub fn invalidation_message(reason: &str) -> String {
    format!("{reason}。该工具调用未执行；如仍需要，请重新发起。")
}

pub const REJECTION_MESSAGE: &str =
    "用户拒绝了该工具操作。请尊重用户决定，并选择不需要该权限的替代方案。";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reply {
    ApproveTool,
    Reject,
    AnswerQuestion,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Idle,
    Tombstoned,
    Cancelling,
    Occupied,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FollowUp {
    RecordInvalid,
    RecordRejection,
    FormatAnswer,
    RecheckTool,
}

pub struct Claim<'a> {
    frozen: Request<'a>,
    owner_id: &'a str,
    verdict: Verdict,
    reply: Reply,
}

/// Mirrors the two checks around the session mutex: the observed request must
/// still be pending and byte-for-byte identical when the slot becomes idle.
pub fn plan_claim<'a>(
    observed: Request<'a>,
    current: Option<Request<'_>>,
    reply: Reply,
    slot: Slot,
    context: Context<'a>,
) -> Option<Claim<'a>> {
    let is_question = observed.tool_name == "ask_user";
    if observed.status != State::Pending.id()
        || (reply == Reply::ApproveTool && is_question)
        || (reply == Reply::AnswerQuestion && !is_question)
        || slot != Slot::Idle
        || current != Some(observed)
    {
        return None;
    }
    let owner = context.matching_owner(observed)?;
    Some(Claim {
        frozen: observed,
        owner_id: owner.operation().id,
        verdict: evaluate(observed, reply != Reply::Reject, context),
        reply,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecheckFailure {
    NotAToolApproval,
    Invalidated,
    ReplacedOwner,
    ChangedRecord,
}

impl Claim<'_> {
    pub fn verdict(&self) -> &Verdict {
        &self.verdict
    }
    pub fn owner_id(&self) -> &str {
        self.owner_id
    }
    pub fn follow_up(&self) -> FollowUp {
        if self.verdict.is_invalid() {
            return FollowUp::RecordInvalid;
        }
        match self.reply {
            Reply::Reject => FollowUp::RecordRejection,
            Reply::AnswerQuestion => FollowUp::FormatAnswer,
            Reply::ApproveTool => FollowUp::RecheckTool,
        }
    }

    /// In-memory equivalent only. A database adapter must claim with a single
    /// conditional UPDATE in the session critical section, then check row count.
    #[must_use]
    pub fn compare_and_claim(&self, row: &mut Request<'_>, now_ms: i64) -> bool {
        if *row != self.frozen || row.status != State::Pending.id() {
            return false;
        }
        row.status = self.verdict.claim_status.id();
        row.resolved_at = Some(now_ms);
        true
    }

    /// Re-read the claimed row, deadline, workspace and current owner inside
    /// the mutation lock. Does not validate JSON or record an execution intent.
    pub fn recheck_tool(
        &self,
        current: Option<Request<'_>>,
        context: Context<'_>,
    ) -> Result<(), RecheckFailure> {
        if self.follow_up() != FollowUp::RecheckTool {
            return Err(RecheckFailure::NotAToolApproval);
        }
        if invalidation(self.frozen, context).is_some() {
            return Err(RecheckFailure::Invalidated);
        }
        if context.owner.map(|owner| owner.operation().id) != Some(self.owner_id) {
            return Err(RecheckFailure::ReplacedOwner);
        }
        let Some(row) = current else {
            return Err(RecheckFailure::ChangedRecord);
        };
        let original = Request {
            status: self.frozen.status,
            resolved_at: self.frozen.resolved_at,
            ..row
        };
        if row.status != State::Approved.id() || original != self.frozen {
            return Err(RecheckFailure::ChangedRecord);
        }
        Ok(())
    }
}

impl<'a> Claim<'a> {
    /// Only the host's settlement path can pass a valid non-question tool
    /// decision to the in-process grant cache. No field is exported publicly.
    pub(crate) fn into_grant_candidate(self) -> Option<Request<'a>> {
        (self.follow_up() == FollowUp::RecheckTool && self.verdict.claim_status == State::Approved)
            .then_some(self.frozen)
    }
}
