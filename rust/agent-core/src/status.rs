//! TianXuan v0.46.0: AgentTaskStatus and AgentTaskTransitionPolicy.
//! Persisted spellings are part of the Room and UI contract.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Status {
    Queued,
    Running,
    WaitingApproval,
    Recovering,
    Suspended,
    Failed,
    Completed,
    Cancelled,
}

impl Status {
    pub const ALL: [Self; 8] = [
        Self::Queued,
        Self::Running,
        Self::WaitingApproval,
        Self::Recovering,
        Self::Suspended,
        Self::Failed,
        Self::Completed,
        Self::Cancelled,
    ];

    pub const fn as_str(self) -> &'static str {
        use Status::*;
        match self {
            Queued => "QUEUED",
            Running => "RUNNING",
            WaitingApproval => "WAITING_APPROVAL",
            Recovering => "RECOVERING",
            Suspended => "SUSPENDED",
            Failed => "FAILED",
            Completed => "COMPLETED",
            Cancelled => "CANCELLED",
        }
    }

    /// No case folding, no fallback. An unknown row must not be run.
    pub fn from_persisted(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|status| status.as_str() == value)
    }

    pub const fn is_active(self) -> bool {
        use Status::*;
        matches!(self, Queued | Running | WaitingApproval | Recovering)
    }

    pub const fn is_recoverable(self) -> bool {
        use Status::*;
        matches!(self, Running | Recovering)
    }

    /// FAILED is classified as terminal for display, but allows explicit retry.
    pub const fn is_terminal(self) -> bool {
        use Status::*;
        matches!(self, Failed | Completed | Cancelled)
    }

    pub const fn allows(self, next: Status) -> bool {
        use Status::*;
        match self {
            Queued | Failed => matches!(next, Running | Suspended | Cancelled),
            Running => matches!(
                next,
                WaitingApproval | Recovering | Suspended | Failed | Completed | Cancelled
            ),
            WaitingApproval => matches!(next, Running | Suspended | Failed | Completed | Cancelled),
            Recovering => matches!(
                next,
                Recovering | Running | WaitingApproval | Suspended | Failed | Completed | Cancelled
            ),
            Suspended => matches!(next, Recovering | Running | Cancelled),
            Completed | Cancelled => false,
        }
    }

    /// Validates every candidate source of a compare-and-set, not just the current row.
    pub fn allows_all(expected: &[Status], next: Status) -> bool {
        !expected.is_empty() && expected.iter().all(|status| status.allows(next))
    }
}
