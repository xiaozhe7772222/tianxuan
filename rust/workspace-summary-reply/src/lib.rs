//! Synthetic TXSR v1 grammar only. No IO, clock, origin authentication,
//! permission checks, replay protection, transport or presentation.
//! The caller supplies its own expected routing and monotonic window;
//! never derive these from a packet. Repeated decoding is deterministic.
#![no_std]
#![forbid(unsafe_code)]

pub use tianxuan_workspace_summary_source::Counts;
use tianxuan_workspace_summary_source::{Reject, MAX_ROWS, MAX_WINDOW_MS};

const HEAD: usize = 22;
const FULL: usize = 28;
const COMPLETE: u8 = 0;
const UNAVAILABLE: u8 = 1;
const PREFIX: &[u8; 6] = b"TXSR\x01\x01";

/// No raw source row, path, name, account, diagnostic or consent bit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reply {
    Complete(Counts),
    Unavailable,
}

impl From<Result<Counts, Reject>> for Reply {
    fn from(result: Result<Counts, Reject>) -> Self {
        match result {
            Ok(counts) => Self::Complete(counts),
            Err(_) => Self::Unavailable,
        }
    }
}

/// Invalid input is distinct from a well-formed unavailable reply.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Invalid;

/// Wide inputs avoid narrowing a hostile binding/round before validation.
/// The trusted owner supplies times from one elapsed-millisecond clock.
#[derive(Clone, Copy)]
pub struct Window {
    pub binding: i64,
    pub round: i64,
    pub confirmed_ms: i64,
    pub now_ms: i64,
    pub expires_ms: i64,
}

struct Route {
    binding: u32,
    round: u16,
    expires_ms: i64,
}

impl Window {
    fn validate(self) -> Result<Route, Invalid> {
        let binding = u32::try_from(self.binding).map_err(|_| Invalid)?;
        let round = u16::try_from(self.round).map_err(|_| Invalid)?;
        // Establish nonnegative, increasing endpoints BEFORE subtracting.
        // Never add a window to a timestamp near i64::MAX.
        if binding == 0
            || round == 0
            || self.confirmed_ms < 0
            || self.now_ms < self.confirmed_ms
            || self.expires_ms <= self.now_ms
            || self.expires_ms - self.confirmed_ms > MAX_WINDOW_MS
        {
            return Err(Invalid);
        }
        Ok(Route {
            binding,
            round,
            expires_ms: self.expires_ms,
        })
    }
}

fn valid(c: Counts) -> bool {
    c.rows <= MAX_ROWS && c.marked_owned <= c.rows && c.adjacent_ties <= c.rows.saturating_sub(1)
}

/// Only exact-length byte slices are exposed. Unavailable has no body.
pub struct Frame(Storage);
enum Storage {
    Short([u8; HEAD]),
    Full([u8; FULL]),
}

impl Frame {
    pub fn bytes(&self) -> &[u8] {
        match &self.0 {
            Storage::Short(data) => data,
            Storage::Full(data) => data,
        }
    }
}

pub fn encode(expected: Window, reply: Reply) -> Result<Frame, Invalid> {
    let route = expected.validate()?;
    let mut head = [0u8; HEAD];
    head[..6].copy_from_slice(PREFIX);
    head[6] = match reply {
        Reply::Complete(_) => COMPLETE,
        Reply::Unavailable => UNAVAILABLE,
    };
    // Byte 7 reserved, always zero.
    head[8..12].copy_from_slice(&route.binding.to_be_bytes());
    head[12..14].copy_from_slice(&route.round.to_be_bytes());
    head[14..22].copy_from_slice(&route.expires_ms.to_be_bytes());
    let Reply::Complete(c) = reply else {
        return Ok(Frame(Storage::Short(head)));
    };
    if !valid(c) {
        return Err(Invalid);
    }
    let mut bytes = [0u8; FULL];
    bytes[..HEAD].copy_from_slice(&head);
    bytes[22..24].copy_from_slice(&c.rows.to_be_bytes());
    bytes[24..26].copy_from_slice(&c.marked_owned.to_be_bytes());
    bytes[26..28].copy_from_slice(&c.adjacent_ties.to_be_bytes());
    Ok(Frame(Storage::Full(bytes)))
}

pub fn decode(expected: Window, bytes: &[u8]) -> Result<Reply, Invalid> {
    let route = expected.validate()?;
    if !matches!(bytes.len(), HEAD | FULL)
        || &bytes[..6] != PREFIX
        || bytes[7] != 0
        || u32::from_be_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) != route.binding
        || u16::from_be_bytes([bytes[12], bytes[13]]) != route.round
        || i64::from_be_bytes(bytes[14..22].try_into().map_err(|_| Invalid)?) != route.expires_ms
    {
        return Err(Invalid);
    }
    match (bytes[6], &bytes[HEAD..]) {
        (UNAVAILABLE, []) => Ok(Reply::Unavailable),
        (COMPLETE, &[a, b, c, d, e, f]) => {
            let counts = Counts {
                rows: u16::from_be_bytes([a, b]),
                marked_owned: u16::from_be_bytes([c, d]),
                adjacent_ties: u16::from_be_bytes([e, f]),
            };
            if valid(counts) {
                Ok(Reply::Complete(counts))
            } else {
                Err(Invalid)
            }
        }
        _ => Err(Invalid),
    }
}
