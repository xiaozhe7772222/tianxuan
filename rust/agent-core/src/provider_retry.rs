//! One provider round's retry decisions. No sockets, sleeps, tool dispatch or
//! persistent writes. The host must recheck cancellation before every effect.
const LARGE_REQUEST_TOKEN_THRESHOLD: i32 = 64_000;
const LARGE_REQUEST_MAX_RETRIES: i32 = 1;
const TRANSIENT_MAX_RETRIES: i32 = 3;
const EMPTY_RESPONSE_MAX_RETRIES: i32 = 2;
const RETRY_BACKOFF_SEC: i64 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryPolicy {
    enabled: bool,
    max_retries: i32,
    base_delay_ms: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolicyError {
    NegativeRetries,
    NegativeDelay,
    InvalidRetryNumber,
}

impl RetryPolicy {
    pub const NETWORK_DEFAULT: Self = Self {
        enabled: true,
        max_retries: 5,
        base_delay_ms: 1_500,
    };

    pub fn new(enabled: bool, max_retries: i32, base_delay_ms: i64) -> Result<Self, PolicyError> {
        if max_retries < 0 {
            return Err(PolicyError::NegativeRetries);
        }
        if base_delay_ms < 0 {
            return Err(PolicyError::NegativeDelay);
        }
        Ok(Self {
            enabled,
            max_retries,
            base_delay_ms,
        })
    }

    /// Kotlin's property uses Int addition; the runner does not use this
    /// property to set its own ceiling (see network_limit).
    pub const fn max_attempts(self) -> i32 {
        if self.enabled {
            self.max_retries.wrapping_add(1)
        } else {
            1
        }
    }

    pub fn delay_for_retry(self, retry_number: i32) -> Result<i64, PolicyError> {
        if retry_number < 1 {
            return Err(PolicyError::InvalidRetryNumber);
        }
        if !self.enabled {
            return Ok(0);
        }
        let multiplier = 1_i64 << (retry_number - 1).min(62);
        Ok(self.base_delay_ms.saturating_mul(multiplier))
    }

    /// Exact HarnessProviderRunner limit, NOT a global safety cap. The
    /// default loop always passes NETWORK_DEFAULT. Disabled policies suppress
    /// the delay but upstream still uses the configured maxRetries here.
    pub fn network_limit(self, estimated_tokens: i32) -> i32 {
        if estimated_tokens >= LARGE_REQUEST_TOKEN_THRESHOLD {
            self.max_retries.min(LARGE_REQUEST_MAX_RETRIES)
        } else {
            self.max_retries
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    Socket,
    InterruptedIo,
    Ssl,
    Eof,
    TransientHttp,
    Other,
}

/// Supply the outer exception first. A cycle cannot cause unlimited traversal.
pub fn is_transient(chain: impl IntoIterator<Item = Cause>) -> bool {
    chain
        .into_iter()
        .take(10)
        .any(|cause| cause != Cause::Other)
}

pub fn effective_limit(network_limit: i32, transient: bool) -> i32 {
    if transient {
        network_limit.max(TRANSIENT_MAX_RETRIES)
    } else {
        network_limit
    }
}

#[derive(Clone, Copy)]
pub enum Failure<'a> {
    Cancelled,
    LocalStreamHandling,
    RateLimited {
        quota_exhausted: bool,
        retry_after_seconds: Option<i64>,
    },
    InvalidOutputTokens,
    ContextOverflow,
    EmptyResponse,
    Io(&'a [Cause]),
    /// Already-formatted exception message, only used to detect image rejection.
    Other(&'a str),
    /// HTTP adapter has already inspected and discarded untrusted detail.
    HttpRejected {
        image_unsupported: bool,
    },
}

#[derive(Clone, Copy)]
pub struct Observed {
    pub active: bool,
    /// Length > 0, not a textual nonblank test. Reasoning alone is not a body.
    pub has_body: bool,
    pub has_knowledge_sources: bool,
    pub image_count: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Intent {
    pub attempt: i32,
    pub max_attempts: i32,
    pub max_tokens: Option<i32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exit {
    Cancelled,
    LocalStreamHandling,
    QuotaExhausted,
    RateLimitExceeded,
    InvalidOutputTokens,
    KnowledgeTooLarge,
    ContextTooLarge,
    EmptyResponse,
    IoExceeded,
    ModelError,
}

impl Exit {
    /// These exceptions are rethrown; others return TurnProviderOutcome.Failed.
    pub fn propagates(self) -> bool {
        matches!(
            self,
            Self::Cancelled
                | Self::RateLimitExceeded
                | Self::InvalidOutputTokens
                | Self::IoExceeded
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Partial {
    /// No settlement in the source catch branch.
    Unchanged,
    RemoveBubble,
    PersistPartial,
    /// If the non-cancellable write fails, remove the streaming bubble.
    PersistCancelledOrRemove,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Retry {
    RateLimit {
        wait_seconds: i64,
    },
    EmptyResponse {
        delay_ms: i64,
    },
    Network {
        delay_ms: i64,
        transient: bool,
        budget: i32,
    },
    ReduceOutput {
        max_tokens: i32,
    },
    ReassembleAfterFold,
    StripImages {
        count: usize,
        overflow: bool,
    },
}

impl Retry {
    pub fn counts_stream_retry(self) -> bool {
        matches!(
            self,
            Self::RateLimit { .. } | Self::EmptyResponse { .. } | Self::Network { .. }
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Every retry first clears text and reasoning AND removes the bubble.
    ResetAndRetry(Retry),
    /// Only mechanical compaction is permitted here; not another model call.
    RequestMechanicalFold,
    Exit {
        reason: Exit,
        partial: Partial,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FoldResult {
    Folded,
    Unavailable,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransitionError {
    NotRequesting,
    NoPendingFold,
    CounterOverflow,
}

#[derive(Clone, Copy)]
enum Phase {
    Requesting,
    Folding(Observed),
    Done,
}

pub struct Round {
    policy: RetryPolicy,
    network_limit: i32,
    net_retry: i32,
    estimated_input: i32,
    max_tokens: Option<i32>,
    output_reduced: bool,
    fold_attempted: bool,
    images_stripped: bool,
    phase: Phase,
}

impl Round {
    pub fn new(policy: RetryPolicy, estimated_input: i32, max_tokens: Option<i32>) -> Self {
        Self {
            policy,
            network_limit: policy.network_limit(estimated_input),
            net_retry: 0,
            estimated_input,
            max_tokens,
            output_reduced: false,
            fold_attempted: false,
            images_stripped: false,
            phase: Phase::Requesting,
        }
    }

    /// The displayed attempt counter is shared by network, 429 and empty
    /// responses only. It may exceed max_attempts for transient failures.
    pub fn intent(&self) -> Option<Intent> {
        matches!(self.phase, Phase::Requesting).then_some(Intent {
            attempt: self.net_retry.wrapping_add(1),
            max_attempts: self.network_limit.wrapping_add(1),
            max_tokens: self.max_tokens,
        })
    }

    /// Record this estimate only on success; successful compaction and image
    /// fallback do not change the estimate initially captured by this runner.
    pub fn succeed(&mut self) -> Result<i32, TransitionError> {
        if !matches!(self.phase, Phase::Requesting) {
            return Err(TransitionError::NotRequesting);
        }
        self.phase = Phase::Done;
        Ok(self.estimated_input)
    }

    fn finish(&mut self, reason: Exit, partial: Partial) -> Action {
        self.phase = Phase::Done;
        Action::Exit { reason, partial }
    }

    fn settle(&mut self, reason: Exit, observed: Observed) -> Action {
        self.finish(
            reason,
            if observed.has_body {
                Partial::PersistPartial
            } else {
                Partial::RemoveBubble
            },
        )
    }

    fn strip_or_stop(&mut self, observed: Observed, overflow: bool) -> Action {
        if !self.images_stripped && observed.image_count > 0 {
            self.images_stripped = true;
            return Action::ResetAndRetry(Retry::StripImages {
                count: observed.image_count,
                overflow,
            });
        }
        self.settle(
            if overflow {
                Exit::ContextTooLarge
            } else {
                Exit::ModelError
            },
            observed,
        )
    }

    pub fn after_fold(&mut self, result: FoldResult) -> Result<Action, TransitionError> {
        let Phase::Folding(observed) = self.phase else {
            return Err(TransitionError::NoPendingFold);
        };
        self.phase = Phase::Requesting;
        Ok(match result {
            FoldResult::Folded => Action::ResetAndRetry(Retry::ReassembleAfterFold),
            FoldResult::Unavailable => self.strip_or_stop(observed, true),
            FoldResult::Cancelled => self.finish(Exit::Cancelled, Partial::Unchanged),
        })
    }

    pub fn fail(
        &mut self,
        failure: Failure<'_>,
        observed: Observed,
    ) -> Result<Action, TransitionError> {
        if !matches!(self.phase, Phase::Requesting) {
            return Err(TransitionError::NotRequesting);
        }
        if matches!(failure, Failure::Cancelled)
            || (!observed.active && matches!(failure, Failure::Io(_)))
        {
            let partial = if observed.has_body {
                Partial::PersistCancelledOrRemove
            } else {
                Partial::RemoveBubble
            };
            return Ok(self.finish(Exit::Cancelled, partial));
        }
        // ensureActive() in specialized catch blocks propagates cancellation
        // directly, without running the ordinary IOException cleanup.
        if !observed.active
            && matches!(
                failure,
                Failure::RateLimited { .. }
                    | Failure::InvalidOutputTokens
                    | Failure::ContextOverflow
                    | Failure::EmptyResponse
            )
        {
            return Ok(self.finish(Exit::Cancelled, Partial::Unchanged));
        }
        let next = match failure {
            Failure::Cancelled => unreachable!("handled before exception dispatch"),
            Failure::LocalStreamHandling => self.settle(Exit::LocalStreamHandling, observed),
            Failure::RateLimited {
                quota_exhausted: true,
                ..
            } => self.finish(Exit::QuotaExhausted, Partial::RemoveBubble),
            Failure::InvalidOutputTokens => {
                if self.output_reduced {
                    self.finish(Exit::InvalidOutputTokens, Partial::Unchanged)
                } else {
                    self.output_reduced = true;
                    let current = self.max_tokens.filter(|n| *n > 0).unwrap_or(8_192);
                    let max_tokens = (current / 2).max(1);
                    self.max_tokens = Some(max_tokens);
                    Action::ResetAndRetry(Retry::ReduceOutput { max_tokens })
                }
            }
            Failure::ContextOverflow if observed.has_knowledge_sources => {
                self.settle(Exit::KnowledgeTooLarge, observed)
            }
            Failure::ContextOverflow if !self.fold_attempted => {
                self.fold_attempted = true;
                self.phase = Phase::Folding(observed);
                Action::RequestMechanicalFold
            }
            Failure::ContextOverflow => self.strip_or_stop(observed, true),
            Failure::Other(message) if image_rejected(message) => {
                self.strip_or_stop(observed, false)
            }
            Failure::HttpRejected {
                image_unsupported: true,
            } => self.strip_or_stop(observed, false),
            Failure::HttpRejected {
                image_unsupported: false,
            }
            | Failure::Other(_) => self.settle(Exit::ModelError, observed),
            Failure::RateLimited {
                retry_after_seconds,
                ..
            } => {
                self.increment()?;
                if self.net_retry > self.network_limit {
                    self.settle(Exit::RateLimitExceeded, observed)
                } else {
                    let wait_seconds = retry_after_seconds
                        .unwrap_or((i64::from(self.net_retry) * RETRY_BACKOFF_SEC).min(60));
                    Action::ResetAndRetry(Retry::RateLimit { wait_seconds })
                }
            }
            Failure::EmptyResponse => {
                self.increment()?;
                if self.net_retry > EMPTY_RESPONSE_MAX_RETRIES {
                    self.finish(Exit::EmptyResponse, Partial::RemoveBubble)
                } else {
                    Action::ResetAndRetry(Retry::EmptyResponse {
                        delay_ms: self.delay_ms(),
                    })
                }
            }
            Failure::Io(chain) => {
                self.increment()?;
                let transient = is_transient(chain.iter().copied());
                let budget = effective_limit(self.network_limit, transient);
                if self.net_retry > budget {
                    self.settle(Exit::IoExceeded, observed)
                } else {
                    Action::ResetAndRetry(Retry::Network {
                        delay_ms: self.delay_ms(),
                        transient,
                        budget,
                    })
                }
            }
        };
        Ok(next)
    }

    fn increment(&mut self) -> Result<(), TransitionError> {
        let Some(next) = self.net_retry.checked_add(1) else {
            self.phase = Phase::Done;
            return Err(TransitionError::CounterOverflow);
        };
        self.net_retry = next;
        Ok(())
    }

    fn delay_ms(&self) -> i64 {
        self.policy
            .delay_for_retry(self.net_retry)
            .expect("retry counter starts at one")
    }
}

pub(crate) fn image_rejected(message: &str) -> bool {
    let lower = message.to_lowercase();
    [
        "do not support image",
        "does not support image",
        "image input",
        "supports image",
        "image not supported",
        "不支持图片",
        "不支持图像",
        "图片输入",
        "图像输入",
    ]
    .iter()
    .any(|pattern| lower.contains(pattern))
}
