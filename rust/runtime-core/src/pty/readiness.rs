use super::{SanitizedChunk, CONTROLLED_PROMPT};

/// Original v0.46.0 thresholds in milliseconds. The owner supplies timestamps,
/// rather than this state machine reading a system clock or sleeping.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadinessConfig {
    pub poll_interval_ms: i64,
    pub exact_probe_after_ms: i64,
    pub idle_silence_ms: i64,
    pub handoff_grace_ms: i64,
    pub prompt_tail_grace_ms: i64,
    /// Recorded for the operation owner. Kotlin poll() does not apply this deadline.
    pub timeout_ms: i64,
}

impl Default for ReadinessConfig {
    fn default() -> Self {
        Self {
            poll_interval_ms: 50,
            exact_probe_after_ms: 150,
            idle_silence_ms: 3_000,
            handoff_grace_ms: 500,
            prompt_tail_grace_ms: 0,
            timeout_ms: 30_000,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaitReason {
    StdinRead,
    InferredIdle,
    Timeout,
    SessionExit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadinessSnapshot {
    pub prompt_seen: bool,
    pub prompt_text_seen: bool,
    pub prompt_tail: String,
    pub shell_pgid: Option<i32>,
    pub last_output_at: i64,
    pub initializing: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ForegroundState {
    pub process_group_id: i32,
    pub input_waiting: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionStatus {
    Running,
    Exited,
}

/// Readiness hints, never an authorization or an instruction to write to the PTY.
/// Keep separate instances for separate sessions; reset() intentionally retains the PGID.
pub struct PtyReadinessTracker {
    config: ReadinessConfig,
    state: ReadinessSnapshot,
    operation_start_time: i64,
}

impl PtyReadinessTracker {
    pub fn new(config: ReadinessConfig, now_ms: i64) -> Self {
        Self {
            config,
            state: ReadinessSnapshot {
                prompt_seen: false,
                prompt_text_seen: false,
                prompt_tail: String::new(),
                shell_pgid: None,
                last_output_at: now_ms,
                initializing: false,
            },
            operation_start_time: now_ms,
        }
    }

    pub fn snapshot(&self) -> ReadinessSnapshot {
        self.state.clone()
    }

    /// Reset prompt evidence only. The operation timer has a separate reset.
    pub fn reset(&mut self, now_ms: i64) {
        self.state.prompt_seen = false;
        self.state.prompt_text_seen = false;
        self.state.prompt_tail.clear();
        self.state.last_output_at = now_ms;
    }

    pub fn reset_operation_timer(&mut self, now_ms: i64) {
        self.operation_start_time = now_ms;
    }

    pub fn set_initializing(&mut self, initializing: bool) {
        self.state.initializing = initializing;
    }

    pub fn on_data(&mut self, chunk: &SanitizedChunk, now_ms: i64) {
        let state = &mut self.state;
        // Despite the field name, v0.46.0 advances lastOutputAt only on
        // prompt markers and reset(), not on arbitrary terminal output.
        if chunk.prompt {
            state.prompt_seen = true;
            state.prompt_tail.clear();
            state.last_output_at = now_ms;
        }
        if !state.prompt_seen {
            return;
        }
        if let Some(tail) = &chunk.prompt_tail {
            // Kotlin String.length counts UTF-16 code units, not bytes or scalars.
            let limit = CONTROLLED_PROMPT.encode_utf16().count() + 1;
            let remaining = limit.saturating_sub(state.prompt_tail.encode_utf16().count());
            if tail.encode_utf16().take(remaining + 1).count() > remaining {
                state.prompt_tail.clear();
                state.prompt_tail.push_str(CONTROLLED_PROMPT);
                state.prompt_tail.push('\0');
            } else {
                state.prompt_tail.push_str(tail);
            }
            state.prompt_text_seen = state.prompt_tail == CONTROLLED_PROMPT;
        }
    }

    /// Preserve the source's decision order: exit, full prompt, explicit
    /// stdin probe, then inferred idle. Inferred idle does not require a PGID.
    pub fn poll(
        &mut self,
        foreground: Option<ForegroundState>,
        scrollback_has_output: bool,
        session_status: SessionStatus,
        now_ms: i64,
    ) -> Option<WaitReason> {
        if session_status == SessionStatus::Exited {
            return Some(WaitReason::SessionExit);
        }
        let state = &mut self.state;
        let idle_for = now_ms.wrapping_sub(state.last_output_at);
        let startup_has_output = !state.initializing || scrollback_has_output;
        if let Some(fg) = foreground {
            if state.prompt_seen && state.shell_pgid.is_none() {
                state.shell_pgid = Some(fg.process_group_id);
            }
            if state.prompt_seen
                && state.prompt_text_seen
                && idle_for >= self.config.poll_interval_ms
                && state.shell_pgid == Some(fg.process_group_id)
            {
                return Some(WaitReason::StdinRead);
            }
            if startup_has_output
                && fg.input_waiting
                && now_ms.wrapping_sub(self.operation_start_time)
                    >= self.config.exact_probe_after_ms
            {
                return Some(WaitReason::StdinRead);
            }
        }

        let mut threshold = self.config.idle_silence_ms;
        if state.prompt_seen {
            threshold = threshold.wrapping_add(self.config.handoff_grace_ms);
            if !state.prompt_text_seen && CONTROLLED_PROMPT.starts_with(&state.prompt_tail) {
                threshold = threshold.wrapping_add(self.config.prompt_tail_grace_ms);
            }
        }
        (startup_has_output && idle_for >= threshold).then_some(WaitReason::InferredIdle)
    }
}
