//! v0.46.0 HarnessEvent values. These are observations, not commands or
//! durable decisions. No automatic Debug output: detail may contain user data.

#[derive(Clone, PartialEq, Eq)]
pub struct Event {
    pub session_id: String,
    pub timestamp: i64,
    pub payload: Payload,
}

#[derive(Clone, PartialEq, Eq)]
pub enum Payload {
    OperationStarted {
        operation_id: String,
        lane_name: String,
    },
    OperationFinished {
        operation_id: String,
        lane_name: String,
        outcome: String,
        detail: Option<String>,
    },
    ProviderRoundStarted {
        operation_id: String,
        round: i32,
        attempt: i32,
        model_id: Option<String>,
    },
    ProviderRoundSettled {
        operation_id: String,
        round: i32,
        entry_id: Option<String>,
        input_tokens: i64,
        output_tokens: i64,
    },
    ToolCallStarted {
        operation_id: String,
        tool_call_id: String,
        tool_name: String,
    },
    ToolCallSettled {
        operation_id: String,
        tool_call_id: String,
        tool_name: String,
        success: bool,
        duration_ms: Option<i64>,
    },
    ApprovalRequested {
        operation_id: Option<String>,
        approval_request_id: String,
        tool_name: String,
        risk_level: String,
    },
    RecoveryApplied {
        operation_id: Option<String>,
        outcome: String,
        detail: Option<String>,
    },
    PermissionRequired {
        permission: String,
        reason: String,
    },
    PlanStepProgress {
        step_id: String,
        title: String,
        status: String,
        dependencies: Vec<String>,
        result_summary: Option<String>,
    },
    ApprovalAsked {
        request_id: String,
        tool_name: String,
        tool_call_id: Option<String>,
        reason: String,
    },
    ApprovalDecided {
        request_id: String,
        outcome: String,
    },
}

impl Event {
    pub fn new(session_id: impl Into<String>, timestamp: i64, payload: Payload) -> Self {
        Self {
            session_id: session_id.into(),
            timestamp,
            payload,
        }
    }
}

impl Payload {
    /// Names of the source classes, not a newly promised serialization protocol.
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::OperationStarted { .. } => "OperationStarted",
            Self::OperationFinished { .. } => "OperationFinished",
            Self::ProviderRoundStarted { .. } => "ProviderRoundStarted",
            Self::ProviderRoundSettled { .. } => "ProviderRoundSettled",
            Self::ToolCallStarted { .. } => "ToolCallStarted",
            Self::ToolCallSettled { .. } => "ToolCallSettled",
            Self::ApprovalRequested { .. } => "ApprovalRequested",
            Self::RecoveryApplied { .. } => "RecoveryApplied",
            Self::PermissionRequired { .. } => "PermissionRequired",
            Self::PlanStepProgress { .. } => "PlanStepProgress",
            Self::ApprovalAsked { .. } => "ApprovalAsked",
            Self::ApprovalDecided { .. } => "ApprovalDecided",
        }
    }

    // Only fields actually defaulted by Kotlin may be omitted using these
    // constructors. Other nullable fields must still be supplied explicitly.
    pub fn operation_finished(operation_id: String, lane_name: String, outcome: String) -> Self {
        Self::OperationFinished {
            operation_id,
            lane_name,
            outcome,
            detail: None,
        }
    }

    pub fn provider_round_started(operation_id: String, round: i32, attempt: i32) -> Self {
        Self::ProviderRoundStarted {
            operation_id,
            round,
            attempt,
            model_id: None,
        }
    }

    pub fn tool_call_settled(
        operation_id: String,
        tool_call_id: String,
        tool_name: String,
        success: bool,
    ) -> Self {
        Self::ToolCallSettled {
            operation_id,
            tool_call_id,
            tool_name,
            success,
            duration_ms: None,
        }
    }

    pub fn recovery_applied(operation_id: Option<String>, outcome: String) -> Self {
        Self::RecoveryApplied {
            operation_id,
            outcome,
            detail: None,
        }
    }

    pub fn plan_step_progress(step_id: String, title: String, status: String) -> Self {
        Self::PlanStepProgress {
            step_id,
            title,
            status,
            dependencies: Vec::new(),
            result_summary: None,
        }
    }

    pub fn approval_asked(request_id: String, tool_name: String) -> Self {
        Self::ApprovalAsked {
            request_id,
            tool_name,
            tool_call_id: None,
            reason: String::new(),
        }
    }
}
