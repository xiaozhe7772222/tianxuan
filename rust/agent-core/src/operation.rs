//! Read-only operation and approval ownership checks, not a grant of permission.
//! Resolve against a fresh lane and row within the caller's transaction.
use crate::task::is_blank;

pub const MAIN_LANE: &str = "main";

macro_rules! stable_ids {
    ($name:ident { $($variant:ident => $id:literal),+ $(,)? }) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum $name { $($variant),+ }
        impl $name {
            pub const fn id(self) -> &'static str {
                match self { $(Self::$variant => $id),+ }
            }

            pub fn from_id(value: &str) -> Option<Self> {
                match value { $($id => Some(Self::$variant),)+ _ => None }
            }
        }
    };
}

stable_ids!(Kind { Run => "run", Compaction => "compaction", Navigation => "navigation" });
stable_ids!(Status {
    Running => "running",
    WaitingApproval => "waiting_approval",
    Suspended => "suspended",
    Aborting => "aborting",
});
stable_ids!(Phase {
    Checkpoint => "checkpoint",
    ProviderIntent => "provider_intent",
    ProviderSettled => "provider_settled",
    ToolIntent => "tool_intent",
    ToolSettled => "tool_settled",
    WaitingApproval => "waiting_approval",
});
stable_ids!(ReplayPolicy { Safe => "safe", Never => "never" });

/// All 12 OperationSnapshot fields, including legacy optional bindings.
/// Unknown external strings must not silently become known replay policies.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Snapshot<'a> {
    pub phase: &'a str,
    pub round: i32,
    pub effect_kind: Option<&'a str>,
    pub effect_id: Option<&'a str>,
    pub effect_payload_json: Option<&'a str>,
    pub replay_policy: Option<&'a str>,
    pub reserved_entry_id: Option<&'a str>,
    pub attempt: i32,
    pub max_attempts: i32,
    pub last_error: Option<&'a str>,
    pub approval_request_id: Option<&'a str>,
    pub requires_review: bool,
}

impl<'a> Snapshot<'a> {
    pub const fn new(phase: &'a str) -> Self {
        Self {
            phase,
            round: 0,
            effect_kind: None,
            effect_id: None,
            effect_payload_json: None,
            replay_policy: None,
            reserved_entry_id: None,
            attempt: 0,
            max_attempts: 1,
            last_error: None,
            approval_request_id: None,
            requires_review: false,
        }
    }

    /// Never inherit a sibling's effect arguments or safe-replay marker.
    pub const fn waiting(
        round: i32,
        call_id: Option<&'a str>,
        request_id: Option<&'a str>,
    ) -> Self {
        Self {
            round,
            effect_kind: Some("tool"),
            effect_id: call_id,
            replay_policy: Some(ReplayPolicy::Never.id()),
            approval_request_id: request_id,
            ..Self::new(Phase::WaitingApproval.id())
        }
    }
}

/// Storage projections. These borrowed views intentionally do not own a DB row.
#[derive(Clone, Copy)]
pub struct Lane<'a> {
    pub session_id: &'a str,
    pub name: &'a str,
    pub current_operation_id: Option<&'a str>,
}

#[derive(Clone, Copy)]
pub struct Operation<'a> {
    pub id: &'a str,
    pub session_id: &'a str,
    pub lane_name: &'a str,
    pub status: &'a str,
    pub phase: &'a str,
    /// None explicitly means that the persisted state could not be decoded.
    pub snapshot: Option<Snapshot<'a>>,
    pub pending_effect_id: Option<&'a str>,
    pub replay_policy: Option<&'a str>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ApprovalRef<'a> {
    pub id: &'a str,
    pub session_id: &'a str,
    pub tool_call_id: &'a str,
    pub status: &'a str,
    pub operation_id: Option<&'a str>,
    pub expires_at: i64,
}

impl ApprovalRef<'_> {
    pub fn pending_at(self, session_id: &str, now_ms: i64) -> bool {
        self.session_id == session_id && self.status == "pending" && self.expires_at > now_ms
    }
}

/// An identity-checked view, not an execution permit. A saved copy cannot
/// replace a fresh owner lookup immediately before a write or effect.
#[derive(Clone, Copy)]
pub struct Owner<'a>(Operation<'a>);

impl<'a> Owner<'a> {
    pub fn resolve(lane: Lane<'_>, row: Option<Operation<'a>>) -> Option<Self> {
        let op = row?;
        (lane.current_operation_id == Some(op.id)
            && lane.session_id == op.session_id
            && lane.name == op.lane_name)
            .then_some(Self(op))
    }

    pub const fn operation(self) -> Operation<'a> {
        self.0
    }

    pub fn requires_review(self) -> bool {
        self.0
            .snapshot
            .is_none_or(|snapshot| snapshot.requires_review)
    }

    /// Identity comparison only: expiry and pending status are intentionally
    /// separate so an expiry sweep can also identify a just-expired request.
    pub fn matches_approval(self, request: ApprovalRef<'_>) -> bool {
        let op = self.0;
        let Some(snapshot) = op.snapshot else {
            return false;
        };
        op.status == Status::WaitingApproval.id()
            && op.phase == Phase::WaitingApproval.id()
            && op.session_id == request.session_id
            && !is_blank(request.tool_call_id)
            && request.operation_id.is_none_or(|id| id == op.id)
            && op.pending_effect_id == Some(request.tool_call_id)
            && snapshot.phase == op.phase
            && snapshot.effect_id == Some(request.tool_call_id)
            && snapshot
                .approval_request_id
                .is_none_or(|id| id == request.id)
    }

    /// Kotlin singleOrNull: two matching legacy rows are not a valid selection.
    pub fn single_pending<'b>(
        self,
        rows: &[ApprovalRef<'b>],
        now_ms: i64,
    ) -> Option<ApprovalRef<'b>> {
        let mut matches = rows
            .iter()
            .copied()
            .filter(|row| row.pending_at(self.0.session_id, now_ms) && self.matches_approval(*row));
        let first = matches.next()?;
        matches.next().is_none().then_some(first)
    }

    /// A late result for a different call may append history, but must not
    /// overwrite the outstanding approval snapshot. None is not a ToolResult.
    pub fn keep_waiting(self, incoming_phase: &str, result_call_id: Option<&str>) -> bool {
        self.0.status == Status::WaitingApproval.id()
            && incoming_phase == Phase::ToolSettled.id()
            && (result_call_id.is_none() || result_call_id != self.0.pending_effect_id)
    }
}
