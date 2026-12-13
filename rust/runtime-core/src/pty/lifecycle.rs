//! Host-driven PTY session bookkeeping. No system calls, timers, handles or process ownership.
//! This models the internal native and script transports, not the separate Termux UI owner.
//! A single serialized host must allocate a fresh nonzero generation per launch, verify
//! ownership before each effect, and acknowledge only confirmed completion.

use super::NATIVE_READ_BYTES;
use std::num::NonZeroU64;

pub const GRACE_MS: u64 = 500;
pub const READER_JOIN_MS: u64 = 1_000;
pub const INTERRUPT_BYTE: u8 = 3;
/// A new watchdog for unconfirmed host actions. Expiry never authorizes release or replay.
pub const HOST_ACK_MS: u64 = 1_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    UnverifiedBinding,
    BadLaunchReply,
    InvalidSize,
    Stopping,
    Busy,
    StaleTicket,
    WrongGeneration,
    TimeReversed,
    CounterExhausted,
    InvalidResult,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Window {
    columns: u16,
    rows: u16,
}

impl Window {
    /// The original open uses positive values directly, unlike later resizes.
    /// Do not silently wrap values that cannot fit the native unsigned short.
    pub fn initial(columns: i32, rows: i32) -> Result<Self, Error> {
        let dimension = |n, fallback| {
            if n <= 0 {
                Ok(fallback)
            } else {
                u16::try_from(n).map_err(|_| Error::InvalidSize)
            }
        };
        Ok(Self {
            columns: dimension(columns, 80)?,
            rows: dimension(rows, 24)?,
        })
    }

    pub fn resized(columns: i32, rows: i32) -> Self {
        Self {
            columns: columns.clamp(20, 400) as u16,
            rows: rows.clamp(5, 200) as u16,
        }
    }

    pub fn dimensions(self) -> (u16, u16) {
        (self.columns, self.rows)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Binding {
    /// A loadable library is not proof of a usable binding.
    Unverified,
    /// Fallback must have been approved before any native open attempt.
    AbsentWithScriptFallback,
    Verified,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transport {
    Native,
    Script,
}

/// Not Clone or Copy: consume this attempt even if opening fails. The host remains
/// responsible for investigating an ambiguous outcome; never replay a command.
pub struct Launch {
    generation: NonZeroU64,
    transport: Transport,
}

impl Launch {
    pub fn plan(generation: NonZeroU64, binding: Binding) -> Result<Self, Error> {
        let transport = match binding {
            Binding::Verified => Transport::Native,
            Binding::AbsentWithScriptFallback => Transport::Script,
            Binding::Unverified => return Err(Error::UnverifiedBinding),
        };
        Ok(Self {
            generation,
            transport,
        })
    }

    pub fn transport(&self) -> Transport {
        self.transport
    }

    /// Native replies are [masterFd, childPid]. For script sessions the host
    /// owns a Process-like object and the legacy PID is nullable. No IDs are
    /// retained or exposed to later events: numeric reuse cannot prove ownership.
    pub fn opened(self, reply: Opened<'_>) -> Result<Lifecycle, Error> {
        match (self.transport, reply) {
            (Transport::Native, Opened::Native([fd, pid])) if *fd >= 0 && *pid > 1 => {}
            (Transport::Script, Opened::Script) => {}
            _ => return Err(Error::BadLaunchReply),
        }
        Ok(Lifecycle {
            launch: self,
            serial: 0,
            closing: false,
            exit_seen: false,
            eof: false,
            reader_stopped: false,
            reading: None,
            control: None,
            stage: Stage::Running,
            pending: None,
            last_ms: 0,
        })
    }
}

pub enum Opened<'a> {
    Native(&'a [i32]),
    Script,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ticket {
    generation: NonZeroU64,
    serial: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Io {
    Read,
    Write { bytes: u32 },
    Interrupt,
    Resize { columns: i32, rows: i32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IoResult {
    /// Bytes on the native transport; UTF-16 units on the legacy script reader.
    Read(u32),
    /// No automatic retry. The owner must distinguish waiting from real EOF.
    NoProgress,
    End,
    /// Re-acquire the control slot before writing any remainder.
    Written {
        accepted: u32,
        remaining: u32,
        may_continue: bool,
    },
    WriteStopped,
    Resized(bool),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Child {
    /// A numeric PID or a successful existence probe alone is insufficient.
    OwnedLive,
    OwnedExited,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    RequestGracefulStop,
    RequestForceStop,
    ConfirmReap,
    ReleaseTransport,
    FinishOutputAndScope,
    CleanupMarker,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    Idle,
    CheckOwnership,
    /// A one-shot claim, not a request to act on a supplied PID or descriptor.
    Claim {
        action: Action,
        ticket: Ticket,
    },
    AwaitAcknowledgement(Action),
    Grace {
        remaining_ms: u64,
    },
    AwaitExit,
    DrainReaderAndControls {
        remaining_ms: u64,
    },
    /// A timeout does not prove completion. Preserve ownership for reconciliation.
    RecoveryRequired,
    Closed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Running,
    Grace(u64),
    ForceRequested(u64),
    Reaped(u64),
    Released,
    OutputFinished,
    Closed,
}

#[derive(Clone, Copy)]
struct Pending {
    action: Action,
    ticket: Ticket,
    since: u64,
}

/// Exactly one read, one write/interrupt/resize, and one lifecycle claim can be
/// in flight. All other state is fixed-size. No buffers, maps, or process data.
pub struct Lifecycle {
    launch: Launch,
    serial: u64,
    closing: bool,
    exit_seen: bool,
    eof: bool,
    reader_stopped: bool,
    reading: Option<Ticket>,
    control: Option<(Ticket, Io)>,
    stage: Stage,
    pending: Option<Pending>,
    last_ms: u64,
}

impl Lifecycle {
    fn ticket(&mut self) -> Result<Ticket, Error> {
        self.serial = self.serial.checked_add(1).ok_or(Error::CounterExhausted)?;
        Ok(Ticket {
            generation: self.launch.generation,
            serial: self.serial,
        })
    }

    fn check_generation(&self, generation: NonZeroU64) -> Result<(), Error> {
        if generation == self.launch.generation {
            Ok(())
        } else {
            Err(Error::WrongGeneration)
        }
    }

    fn time(&mut self, now_ms: u64) -> Result<(), Error> {
        if now_ms < self.last_ms {
            return Err(Error::TimeReversed);
        }
        self.last_ms = now_ms;
        Ok(())
    }

    fn writable(&self) -> bool {
        !self.closing
            && !self.exit_seen
            && !self.eof
            && !self.reader_stopped
            && self.stage == Stage::Running
            && self.pending.is_none()
    }

    /// The owner must use the normalized operation returned here, not raw dimensions.
    pub fn begin_io(&mut self, generation: NonZeroU64, io: Io) -> Result<(Ticket, Io), Error> {
        self.check_generation(generation)?;
        if self.closing || self.eof || self.reader_stopped {
            return Err(Error::Stopping);
        }
        if io == Io::Read {
            // Natural exit may still have unread bytes. Explicit close forbids new reads.
            if matches!(self.stage, Stage::Reaped(at) if self.last_ms - at >= READER_JOIN_MS) {
                return Err(Error::Stopping);
            }
            if self.reading.is_some() {
                return Err(Error::Busy);
            }
            let ticket = self.ticket()?;
            self.reading = Some(ticket);
            return Ok((ticket, io));
        }
        if !self.writable() {
            return Err(Error::Stopping);
        }
        if self.control.is_some() {
            return Err(Error::Busy);
        }
        let normalized = match io {
            Io::Write { bytes } if bytes == 0 || bytes > i32::MAX as u32 => {
                return Err(Error::InvalidSize)
            }
            Io::Resize { columns, rows } => {
                let (columns, rows) = Window::resized(columns, rows).dimensions();
                Io::Resize {
                    columns: columns.into(),
                    rows: rows.into(),
                }
            }
            other => other,
        };
        let ticket = self.ticket()?;
        self.control = Some((ticket, normalized));
        Ok((ticket, normalized))
    }

    /// An impossible result leaves its slot occupied pending a corrected report.
    pub fn finish_io(&mut self, ticket: Ticket, result: i32) -> Result<IoResult, Error> {
        self.check_generation(ticket.generation)?;
        if self.reading == Some(ticket) {
            let limit = match self.launch.transport {
                Transport::Native => NATIVE_READ_BYTES as i32,
                Transport::Script => 4096,
            };
            if result > limit {
                return Err(Error::InvalidResult);
            }
            self.reading = None;
            return Ok(match result {
                ..=-1 => {
                    self.eof = true;
                    IoResult::End
                }
                0 => IoResult::NoProgress,
                n => IoResult::Read(n as u32),
            });
        }

        let Some((expected, io)) = self.control else {
            return Err(Error::StaleTicket);
        };
        if ticket != expected {
            return Err(Error::StaleTicket);
        }
        let outcome = match io {
            Io::Write { .. } | Io::Interrupt => {
                let bytes = if let Io::Write { bytes } = io {
                    bytes
                } else {
                    1
                };
                if result <= 0 {
                    IoResult::WriteStopped
                } else {
                    let accepted = result as u32;
                    let remaining = bytes.checked_sub(accepted).ok_or(Error::InvalidResult)?;
                    IoResult::Written {
                        accepted,
                        remaining,
                        may_continue: remaining > 0 && self.writable(),
                    }
                }
            }
            Io::Resize { .. } if result == 0 || result == -1 => IoResult::Resized(result == 0),
            _ => return Err(Error::InvalidResult),
        };
        self.control = None;
        Ok(outcome)
    }

    /// Acknowledge only after the read job has really stopped and its decoder
    /// tail has been delivered or cancellation accounted for. EOF is not a join.
    pub fn reader_stopped(&mut self, generation: NonZeroU64) -> Result<(), Error> {
        self.check_generation(generation)?;
        if self.reading.is_some() {
            return Err(Error::Busy);
        }
        self.reader_stopped = true;
        Ok(())
    }

    /// Returns true only on the first explicit close request before cleanup.
    pub fn request_close(&mut self, generation: NonZeroU64) -> Result<bool, Error> {
        self.check_generation(generation)?;
        if self.closing || self.stage == Stage::Closed {
            return Ok(false);
        }
        self.closing = true;
        Ok(true)
    }

    fn claim(&mut self, action: Action) -> Result<Next, Error> {
        let ticket = self.ticket()?;
        self.pending = Some(Pending {
            action,
            ticket,
            since: self.last_ms,
        });
        Ok(Next::Claim { action, ticket })
    }

    /// Poll with a fresh observation of this exact generation, never an old PID.
    /// Effects are not reissued if their first acknowledgement is delayed.
    pub fn advance(
        &mut self,
        generation: NonZeroU64,
        now_ms: u64,
        child: Child,
    ) -> Result<Next, Error> {
        self.check_generation(generation)?;
        self.time(now_ms)?;
        // An exit notification can race with an earlier stop claim. Never forget
        // it if the same numeric PID is later observed as live.
        self.exit_seen |= child == Child::OwnedExited;
        if let Some(pending) = self.pending {
            return Ok(if now_ms - pending.since >= HOST_ACK_MS {
                Next::RecoveryRequired
            } else {
                Next::AwaitAcknowledgement(pending.action)
            });
        }
        match self.stage {
            Stage::Closed => return Ok(Next::Closed),
            Stage::OutputFinished => return self.claim(Action::CleanupMarker),
            Stage::Released => return self.claim(Action::FinishOutputAndScope),
            Stage::Reaped(at) => {
                if self.reader_stopped && self.reading.is_none() && self.control.is_none() {
                    return self.claim(Action::ReleaseTransport);
                }
                let remaining_ms = READER_JOIN_MS.saturating_sub(now_ms - at);
                return Ok(if remaining_ms == 0 {
                    Next::RecoveryRequired
                } else {
                    Next::DrainReaderAndControls { remaining_ms }
                });
            }
            _ => {}
        }
        if self.exit_seen {
            return self.claim(Action::ConfirmReap);
        }
        if !self.closing {
            return Ok(Next::Idle);
        }
        if child != Child::OwnedLive {
            return Ok(Next::CheckOwnership);
        }
        match self.stage {
            Stage::Running => self.claim(Action::RequestGracefulStop),
            Stage::Grace(at) => {
                let remaining_ms = GRACE_MS.saturating_sub(now_ms - at);
                if remaining_ms == 0 {
                    self.claim(Action::RequestForceStop)
                } else {
                    Ok(Next::Grace { remaining_ms })
                }
            }
            Stage::ForceRequested(at) => Ok(if now_ms - at >= HOST_ACK_MS {
                Next::RecoveryRequired
            } else {
                Next::AwaitExit
            }),
            _ => unreachable!("released or reaped sessions return before child handling"),
        }
    }

    /// The host must NOT confirm an uncertain result, including an interrupted
    /// wait, a failed release, or a lost identity. Resolve it without replay first.
    pub fn confirm(&mut self, ticket: Ticket, now_ms: u64) -> Result<(), Error> {
        self.check_generation(ticket.generation)?;
        let pending = self
            .pending
            .filter(|p| p.ticket == ticket)
            .ok_or(Error::StaleTicket)?;
        self.time(now_ms)?;
        self.stage = match pending.action {
            Action::RequestGracefulStop => Stage::Grace(now_ms),
            Action::RequestForceStop => Stage::ForceRequested(now_ms),
            Action::ConfirmReap => Stage::Reaped(now_ms),
            Action::ReleaseTransport => Stage::Released,
            Action::FinishOutputAndScope => Stage::OutputFinished,
            Action::CleanupMarker => Stage::Closed,
        };
        self.pending = None;
        Ok(())
    }
}
