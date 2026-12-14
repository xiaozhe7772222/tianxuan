//! Shared stream primitives. The host owns transport cancellation, timers,
//! screen publication and redaction. No raw chunk or model text implements Debug.
use crate::provider_retry::Failure;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU8, Ordering};

pub const MAX_STREAM_REASONING_CHARS: i32 = 128 * 1024;
pub const STREAM_PUBLISH_INTERVAL_MS: i64 = 100;
pub const READ_TIMEOUT_MS: i64 = 300_000;
pub const NON_STREAM_CALL_TIMEOUT_MS: i64 = 300_000;
pub const STREAM_CALL_TIMEOUT_MS: i64 = 0;

pub const fn first_event_timeout_ms(estimated_tokens: i32) -> i64 {
    if estimated_tokens > 80_000 {
        240_000
    } else if estimated_tokens > 40_000 {
        150_000
    } else {
        90_000
    }
}

const WAITING: u8 = 0;
const RECEIVED: u8 = 1;
const TIMED_OUT: u8 = 2;
const CLOSED: u8 = 3;

/// Per HTTP attempt, including connect/upload/header time. Only a decoded
/// SSE data object competes with the watchdog, not a heartbeat or [DONE].
#[derive(Default)]
pub struct FirstEventGate(AtomicU8);

impl FirstEventGate {
    fn win(&self, state: u8) -> bool {
        self.0
            .compare_exchange(WAITING, state, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    }
    /// True means the timer should be cancelled by the caller.
    #[must_use]
    pub fn received(&self) -> bool {
        self.win(RECEIVED)
    }
    /// True means the caller must cancel its live transport once.
    #[must_use]
    pub fn timeout(&self) -> bool {
        self.win(TIMED_OUT)
    }
    pub fn timed_out(&self) -> bool {
        self.0.load(Ordering::Acquire) == TIMED_OUT
    }
    /// Use on completion/cancellation as well as cancelling the timer task.
    pub fn close(&self) {
        self.win(CLOSED);
    }
}

#[derive(Default)]
pub struct ReasoningTiming {
    started_at: Option<i64>,
    finished_at: Option<i64>,
}
impl ReasoningTiming {
    pub fn reasoning(&mut self, now_ms: i64) {
        self.started_at.get_or_insert(now_ms);
    }
    pub fn content(&mut self, now_ms: i64) {
        if self.started_at.is_some() {
            self.finished_at.get_or_insert(now_ms);
        }
    }
    pub fn finish(&mut self, now_ms: i64) -> Option<i64> {
        self.content(now_ms);
        Some(self.finished_at?.wrapping_sub(self.started_at?).max(0))
    }
}

/// Tracks UTF-16 units just like Kotlin StringBuilder. A cap can end on a
/// half-surrogate: use as_utf16 for exact units or lossy_text for valid UTF-8.
pub struct StreamBuffer {
    max_units: usize,
    units: Vec<u16>,
    last_publish_at: i64,
    published_length: usize,
}
impl Default for StreamBuffer {
    fn default() -> Self {
        Self::new(i32::MAX)
    }
}
impl StreamBuffer {
    pub fn new(max_chars: i32) -> Self {
        Self {
            max_units: max_chars.max(0) as usize,
            units: Vec::new(),
            last_publish_at: 0,
            published_length: 0,
        }
    }
    pub fn append(&mut self, chunk: &str) {
        self.units
            .extend(chunk.encode_utf16().take(self.max_units - self.units.len()));
    }
    pub fn clear(&mut self) {
        self.units.clear();
        self.last_publish_at = 0;
        self.published_length = 0;
    }
    pub fn as_utf16(&self) -> &[u16] {
        &self.units
    }
    pub fn lossy_text(&self) -> String {
        String::from_utf16_lossy(&self.units)
    }
    /// Return a borrowed full snapshot only when changed and due. The caller
    /// flushes any remaining text unconditionally at successful stream end.
    pub fn publish_if_due(&mut self, now_ms: i64, interval_ms: i64) -> Option<&[u16]> {
        if self.units.is_empty()
            || self.units.len() == self.published_length
            || now_ms.wrapping_sub(self.last_publish_at) < interval_ms
        {
            return None;
        }
        self.last_publish_at = now_ms;
        self.published_length = self.units.len();
        Some(&self.units)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Chunk<'a> {
    Text(&'a str),
    Reasoning(&'a str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamFault {
    Cancelled,
    LocalHandling,
}
impl StreamFault {
    pub fn into_failure(self) -> Failure<'static> {
        match self {
            Self::Cancelled => Failure::Cancelled,
            Self::LocalHandling => Failure::LocalStreamHandling,
        }
    }
}

pub const LOOP_NOTICE: &str =
    "\n[天玄提示：检测到思维链重复自旋死循环，已自动截断冗余思考内容并继续执行]\n";

/// Chat and Responses content routing. Explicit reasoning and tagged content
/// share a single mute/limit state. Anthropic uses a separate block protocol.
pub struct Demux {
    text: String,
    reasoning: StreamBuffer,
    in_tag: bool,
    pending: String,
    muted: bool,
    terminal_fault: Option<StreamFault>,
}
impl Default for Demux {
    fn default() -> Self {
        Self::new(MAX_STREAM_REASONING_CHARS)
    }
}
impl Demux {
    pub fn new(max_reasoning_chars: i32) -> Self {
        Self {
            text: String::new(),
            reasoning: StreamBuffer::new(max_reasoning_chars),
            in_tag: false,
            pending: String::new(),
            muted: false,
            terminal_fault: None,
        }
    }
    pub fn text(&self) -> &str {
        &self.text
    }
    pub fn reasoning_utf16(&self) -> &[u16] {
        self.reasoning.as_utf16()
    }
    pub fn muted(&self) -> bool {
        self.muted
    }

    pub fn explicit(
        &mut self,
        chunk: &str,
        emit: &mut impl FnMut(Chunk<'_>) -> Result<(), StreamFault>,
    ) -> Result<(), StreamFault> {
        if let Some(error) = self.terminal_fault {
            return Err(error);
        }
        self.append(chunk, true, emit)
    }
    pub fn content(
        &mut self,
        chunk: &str,
        emit: &mut impl FnMut(Chunk<'_>) -> Result<(), StreamFault>,
    ) -> Result<(), StreamFault> {
        if let Some(error) = self.terminal_fault {
            return Err(error);
        }
        if chunk.is_empty() {
            return Ok(());
        }
        // Retain only an ASCII tag prefix between chunks. Process slices in
        // order instead of shifting the remaining buffer after each tag.
        let mut buffer = std::mem::take(&mut self.pending);
        let mut tail = if buffer.is_empty() {
            chunk
        } else {
            buffer.push_str(chunk);
            &buffer
        };
        while !tail.is_empty() {
            let target = if self.in_tag { "</think>" } else { "<think>" };
            if let Some((prefix, rest)) = tail.split_once(target) {
                self.append(prefix, self.in_tag, emit)?;
                self.in_tag = !self.in_tag;
                tail = rest;
            } else {
                let partial = (1..target.len())
                    .rev()
                    .find(|&n| tail.ends_with(&target[..n]))
                    .unwrap_or(0);
                let (ready, pending) = tail.split_at(tail.len() - partial);
                self.append(ready, self.in_tag, emit)?;
                self.pending.push_str(pending);
                break;
            }
        }
        Ok(())
    }
    pub fn flush(
        &mut self,
        emit: &mut impl FnMut(Chunk<'_>) -> Result<(), StreamFault>,
    ) -> Result<(), StreamFault> {
        if let Some(error) = self.terminal_fault {
            return Err(error);
        }
        let leftover = std::mem::take(&mut self.pending);
        self.append(&leftover, self.in_tag, emit)
    }
    fn append(
        &mut self,
        chunk: &str,
        reasoning: bool,
        emit: &mut impl FnMut(Chunk<'_>) -> Result<(), StreamFault>,
    ) -> Result<(), StreamFault> {
        if chunk.is_empty() || (reasoning && self.muted) {
            return Ok(());
        }
        let event = if !reasoning {
            self.text.push_str(chunk);
            Chunk::Text(chunk)
        } else if repeated_suffix(self.reasoning.as_utf16(), chunk) {
            self.muted = true;
            if self.reasoning.units.len() + LOOP_NOTICE.encode_utf16().count()
                <= self.reasoning.max_units
            {
                self.reasoning.append(LOOP_NOTICE);
            }
            Chunk::Reasoning(LOOP_NOTICE)
        } else {
            self.reasoning.append(chunk);
            // Upstream callback gets the full chunk even when storage is full.
            Chunk::Reasoning(chunk)
        };
        emit(event).inspect_err(|error| self.terminal_fault = Some(*error))
    }
}

fn repeated_suffix(history: &[u16], next: &str) -> bool {
    if history.len() < 200 {
        return false;
    }
    // The source checks the last 300 plus the new chunk. Four 40-unit
    // patterns inspect at most 160 trailing units, even for huge chunks.
    let mut recent = VecDeque::from(history[history.len() - 160..].to_vec());
    for unit in next.encode_utf16() {
        recent.pop_front();
        recent.push_back(unit);
    }
    let end = recent.make_contiguous();
    (12..=40).any(|size| {
        let suffix = &end[end.len() - size * 4..];
        suffix
            .chunks_exact(size)
            .all(|part| part == &suffix[..size])
    })
}
