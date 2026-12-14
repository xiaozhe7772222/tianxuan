//! Pure task lifecycle: produce the same write intent as v0.46.0, and apply it
//! to one exclusively borrowed row. A persistent adapter still needs one
//! conditional database update, not a separate load followed by an upsert.
use crate::status::Status;

#[derive(Clone, PartialEq)]
pub struct Task {
    pub id: String,
    pub session_id: String,
    /// Kotlin String.take(80) counts UTF-16 units and can end on a high surrogate.
    pub title: Vec<u16>,
    pub description: String,
    pub status: Status,
    pub created_at: i64,
    pub updated_at: i64,
    pub error_message: Option<String>,
    pub progress: f32,
    pub operation_id: Option<String>,
    pub started_at: Option<i64>,
    pub completed_at: Option<i64>,
    pub next_run_at: Option<i64>,
    pub attempt_count: i32,
    pub max_attempts: i32,
    pub auto_resume: bool,
    pub last_round: i32,
    pub max_rounds: i32,
    pub status_detail: Option<String>,
}

/// JVM Char.isWhitespace is Character.isWhitespace || Character.isSpaceChar.
/// Rust's Unicode White_Space includes NEL and excludes these four separators.
pub(crate) fn jvm_whitespace(ch: char) -> bool {
    (ch.is_whitespace() && ch != '\u{85}') || ('\u{1c}'..='\u{1f}').contains(&ch)
}

pub(crate) fn is_blank(value: &str) -> bool {
    value.chars().all(jvm_whitespace)
}

#[derive(Debug, PartialEq, Eq)]
pub enum QueueError {
    BlankSessionId,
    BlankDescription,
}

pub struct NewTask {
    pub id: String,
    pub session_id: String,
    pub title: String,
    pub description: String,
    pub auto_resume: bool,
    pub max_attempts: i32,
}

impl NewTask {
    pub fn new(id: &str, session_id: &str, title: &str, description: &str) -> Self {
        Self {
            id: id.into(),
            session_id: session_id.into(),
            title: title.into(),
            description: description.into(),
            auto_resume: true,
            max_attempts: 2,
        }
    }

    pub fn queued(self, now_ms: i64) -> Result<Task, QueueError> {
        if is_blank(&self.session_id) {
            return Err(QueueError::BlankSessionId);
        }
        if is_blank(&self.description) {
            return Err(QueueError::BlankDescription);
        }
        let title = if is_blank(&self.title) {
            self.description
                .split(['\r', '\n'])
                .next()
                .unwrap_or_default()
        } else {
            &self.title
        };
        Ok(Task {
            id: self.id,
            session_id: self.session_id,
            title: title.encode_utf16().take(80).collect(),
            description: self.description,
            status: Status::Queued,
            created_at: now_ms,
            updated_at: now_ms,
            error_message: None,
            progress: 0.0,
            operation_id: None,
            started_at: None,
            completed_at: None,
            next_run_at: None,
            attempt_count: 0,
            max_attempts: self.max_attempts.clamp(1, 5),
            auto_resume: self.auto_resume,
            last_round: 0,
            max_rounds: 0,
            status_detail: Some("等待执行".into()),
        })
    }
}

pub enum Action {
    Run {
        operation_id: Option<String>,
        detail: Option<String>,
        increment_attempt: bool,
    },
    WaitForApproval {
        detail: Option<String>,
    },
    Recover {
        detail: String,
    },
    Suspend {
        detail: String,
    },
    Complete,
    Fail {
        error: String,
    },
    Cancel {
        detail: Option<String>,
    },
}

pub struct Transition {
    pub id: String,
    pub expected_statuses: &'static [Status],
    pub next_status: Status,
    pub error_message: Option<String>,
    pub status_detail: Option<String>,
    pub operation_id: Option<String>,
    pub started_at: Option<i64>,
    pub completed_at: Option<i64>,
    pub next_run_at: Option<i64>,
    pub attempt_increment: i32,
    pub updated_at: i64,
}

impl Action {
    pub fn run(operation_id: Option<String>) -> Self {
        Self::Run {
            operation_id,
            detail: None,
            increment_attempt: true,
        }
    }

    pub fn transition(self, id: &str, now_ms: i64) -> Transition {
        use Status::*;
        let expected_statuses: &'static [Status] = match &self {
            Self::Run { .. } => &[Queued, WaitingApproval, Recovering, Suspended, Failed],
            Self::WaitForApproval { .. } => &[Running, Recovering],
            Self::Recover { .. } => &[Running, Recovering, Suspended],
            Self::Suspend { .. } => &[Queued, Running, WaitingApproval, Recovering, Failed],
            Self::Complete | Self::Fail { .. } => &[Running, Recovering, WaitingApproval],
            Self::Cancel { .. } => &[
                Queued,
                Running,
                WaitingApproval,
                Recovering,
                Suspended,
                Failed,
            ],
        };
        let mut operation_id = None;
        let mut attempt_increment = 0;
        let mut error_message = None;
        let (next_status, detail) = match self {
            Self::Run {
                operation_id: op,
                detail,
                increment_attempt,
            } => {
                operation_id = op;
                attempt_increment = i32::from(increment_attempt);
                (Running, detail.unwrap_or_else(|| "正在执行".into()))
            }
            Self::WaitForApproval { detail } => (
                WaitingApproval,
                detail.unwrap_or_else(|| "等待用户批准".into()),
            ),
            Self::Recover { detail } => (Recovering, detail),
            Self::Suspend { detail } => (Suspended, detail),
            Self::Complete => (Completed, "已完成".into()),
            Self::Fail { error } => {
                error_message = Some(error);
                (Failed, "执行失败".into())
            }
            Self::Cancel { detail } => (Cancelled, detail.unwrap_or_else(|| "用户已取消".into())),
        };
        Transition {
            id: id.into(),
            expected_statuses,
            next_status,
            error_message,
            status_detail: Some(detail),
            operation_id,
            started_at: (next_status == Running).then_some(now_ms),
            completed_at: next_status.is_terminal().then_some(now_ms),
            next_run_at: None,
            attempt_increment,
            updated_at: now_ms,
        }
    }
}

impl Transition {
    /// False leaves every field unchanged, including for stale terminal rows.
    #[must_use]
    pub fn apply(self, row: &mut Task) -> bool {
        if self.id != row.id
            || !Status::allows_all(self.expected_statuses, self.next_status)
            || !self.expected_statuses.contains(&row.status)
        {
            return false;
        }
        // A damaged or oversized counter cannot be represented as Kotlin Int.
        // Refuse the write rather than wrapping into a new auto-resume budget.
        let Some(attempt_count) = row.attempt_count.checked_add(self.attempt_increment) else {
            return false;
        };
        row.status = self.next_status;
        row.error_message = self.error_message;
        row.status_detail = self.status_detail;
        if self.operation_id.is_some() {
            row.operation_id = self.operation_id;
        }
        row.started_at = row.started_at.or(self.started_at);
        row.completed_at = self.completed_at;
        row.next_run_at = self.next_run_at;
        row.attempt_count = attempt_count;
        row.updated_at = self.updated_at;
        true
    }
}

pub struct Checkpoint {
    pub id: String,
    pub operation_id: Option<String>,
    pub last_round: i32,
    pub max_rounds: i32,
    pub progress: f32,
    pub status_detail: Option<String>,
    pub updated_at: i64,
}

impl Checkpoint {
    pub fn new(
        id: &str,
        operation_id: Option<String>,
        round: i32,
        max_rounds: i32,
        detail: &str,
        now_ms: i64,
    ) -> Self {
        let progress = if max_rounds <= 0 {
            0.0
        } else {
            (round as f32 / max_rounds as f32).clamp(0.0, 0.99)
        };
        Self {
            id: id.into(),
            operation_id,
            last_round: round.max(0),
            max_rounds: max_rounds.max(0),
            progress,
            status_detail: Some(detail.into()),
            updated_at: now_ms,
        }
    }

    #[must_use]
    pub fn apply(self, row: &mut Task) -> bool {
        if self.id != row.id || !matches!(row.status, Status::Running | Status::Recovering) {
            return false;
        }
        // Unlike a transition, a checkpoint assigning null clears the operation.
        row.operation_id = self.operation_id;
        row.last_round = self.last_round;
        row.max_rounds = self.max_rounds;
        row.progress = self.progress.clamp(0.0, 1.0);
        row.status_detail = self.status_detail;
        row.updated_at = self.updated_at;
        true
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recovery {
    NotCandidate,
    Exhausted,
    Scheduled,
    Ready,
}

impl Task {
    pub fn recovery(&self, now_ms: i64) -> Recovery {
        if !self.status.is_recoverable() {
            Recovery::NotCandidate
        } else if is_blank(&self.session_id)
            || !self.auto_resume
            || self.attempt_count >= self.max_attempts
        {
            Recovery::Exhausted
        } else if self.next_run_at.is_some_and(|at| at > now_ms) {
            Recovery::Scheduled
        } else {
            Recovery::Ready
        }
    }
}

/// Room orders rows by creation time before selecting the highest-priority
/// active task. Equal timestamp and priority preserve the input order.
pub fn active_for_session<'a>(rows: &'a [Task], session_id: &str) -> Option<&'a Task> {
    rows.iter()
        .filter(|row| row.session_id == session_id)
        .filter_map(|row| {
            let priority = match row.status {
                Status::Running => 0,
                Status::Recovering => 1,
                Status::WaitingApproval => 2,
                Status::Queued => 3,
                _ => return None,
            };
            Some((priority, row))
        })
        .min_by_key(|(priority, row)| (*priority, row.created_at))
        .map(|(_, row)| row)
}
