//! Transport-independent Chat, Responses and Anthropic SSE processing. No network, file effects or
//! execution authority. Even a complete response still needs tool validation.
mod anthropic;
pub mod audit;
mod responses;
use crate::provider_http::Api;
use crate::provider_response::{
    decode_nonstream, generated_id, ChatResult, ChatUsage, DecodeError, ToolCallSpec,
};
use crate::provider_retry::{Cause, Failure};
use crate::provider_stream::{Chunk, Demux, FirstEventGate, ReasoningTiming, StreamFault};
use crate::task::{is_blank, jvm_whitespace};
pub use anthropic::{AnthropicStep, AnthropicStream, AssistantPrefix, PausedTurn};
pub use responses::ResponsesStream;
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::sync::Arc;

type Object = Map<String, Value>;
type Read<T> = Result<T, StreamError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Clock {
    pub wall_ms: i64,
    pub monotonic_ns: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamError {
    Cancelled,
    LocalHandling,
    TimedOut,
    EmptyResponse,
    MissingIdSource,
    InvalidShape,
    ResponseFailed { image_unsupported: bool },
    ProviderError { image_unsupported: bool },
}

impl StreamError {
    /// No response or parser detail is returned to the runner or logger.
    pub fn into_failure(self) -> Failure<'static> {
        match self {
            Self::Cancelled => Failure::Cancelled,
            Self::LocalHandling | Self::MissingIdSource => Failure::LocalStreamHandling,
            Self::TimedOut => Failure::Io(&[Cause::InterruptedIo]),
            Self::EmptyResponse => Failure::EmptyResponse,
            Self::InvalidShape => Failure::HttpRejected {
                image_unsupported: false,
            },
            Self::ResponseFailed { image_unsupported }
            | Self::ProviderError { image_unsupported } => {
                Failure::HttpRejected { image_unsupported }
            }
        }
    }
}
impl From<StreamFault> for StreamError {
    fn from(value: StreamFault) -> Self {
        match value {
            StreamFault::Cancelled => Self::Cancelled,
            StreamFault::LocalHandling => Self::LocalHandling,
        }
    }
}
impl From<DecodeError> for StreamError {
    fn from(value: DecodeError) -> Self {
        match value {
            DecodeError::Cancelled => Self::Cancelled,
            DecodeError::EmptyResponse => Self::EmptyResponse,
            DecodeError::MissingIdSource => Self::MissingIdSource,
            _ => Self::InvalidShape,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Completion {
    Done,
    JsonFallback,
    /// The legacy Anthropic adapter stops after eight pause continuations.
    PauseLimit,
    /// Legacy Chat accepts a nonblank prefix even without a terminal frame.
    /// Do not promote such a prefix to an authoritative tool instruction.
    EndOfInput,
}

pub struct StreamReport {
    pub result: ChatResult,
    pub completion: Completion,
    /// Chat ignores top-level errors as non-choice frames in v0.46.0.
    /// Expose the fact, not the untrusted error text.
    pub reported_error: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    pub name: &'static str,
    pub added_lines: i32,
    pub deleted_lines: i32,
}

#[derive(Clone, Copy)]
pub enum Event<'a> {
    /// Host should cancel its watchdog task, not the running transport.
    FirstObject,
    Text(&'a str),
    Reasoning(&'a str),
    ToolProgress(Progress),
}

const TOOL_PROGRESS_INTERVAL_NANOS: i64 = 200_000_000;

/// This is a UI estimate on an incomplete string, not a JSON validator.
pub fn partial_lines(arguments: &str, field: &str) -> Option<i32> {
    let key = format!("\"{field}\"");
    let mut search = arguments;
    while let Some((_, after)) = search.split_once(&key) {
        search = after;
        let Some(value) = after.trim_start_matches(jvm_whitespace).strip_prefix(':') else {
            continue;
        };
        let Some(value) = value.trim_start_matches(jvm_whitespace).strip_prefix('"') else {
            continue;
        };
        let mut lines = 1_i32;
        let mut escaped = false;
        for ch in value.chars() {
            if escaped {
                if ch == 'n' {
                    lines = lines.wrapping_add(1);
                }
                escaped = false;
            } else {
                match ch {
                    '\\' => escaped = true,
                    '\n' => lines = lines.wrapping_add(1),
                    '"' => break,
                    _ => {}
                }
            }
        }
        return Some(lines);
    }
    None
}

#[derive(Default)]
struct Accumulator {
    id: String,
    name: String,
    arguments: String,
    last_ns: i64,
    last_counts: Option<(i32, i32)>,
}
impl Accumulator {
    fn progress(
        &mut self,
        now: i64,
        force: bool,
        emit: &mut impl FnMut(Event<'_>) -> Result<(), StreamFault>,
    ) -> Read<()> {
        let name = match self
            .name
            .trim_matches(jvm_whitespace)
            .to_lowercase()
            .as_str()
        {
            "write" => "write",
            "edit" => "edit",
            _ => return Ok(()),
        };
        if !force
            && self.last_ns != 0
            && now.wrapping_sub(self.last_ns) < TOOL_PROGRESS_INTERVAL_NANOS
        {
            return Ok(());
        }
        let lines = |key: &str| partial_lines(&self.arguments, key).unwrap_or(0);
        let (added_lines, deleted_lines) = if name == "write" {
            (lines("content"), 0)
        } else {
            (lines("newText"), lines("oldText"))
        };
        let counts = (added_lines, deleted_lines);
        if force || self.last_counts != Some(counts) {
            self.last_ns = now;
            self.last_counts = Some(counts);
            emit(Event::ToolProgress(Progress {
                name,
                added_lines,
                deleted_lines,
            }))?;
        }
        Ok(())
    }
    fn into_call(self) -> ToolCallSpec {
        ToolCallSpec {
            id: self.id,
            name: self.name,
            arguments_json: if is_blank(&self.arguments) {
                "{}".into()
            } else {
                self.arguments
            },
        }
    }
}

#[derive(Default)]
enum LineAction {
    #[default]
    More,
    Done,
    Fallback,
}

/// Preserves partial UTF-8 scalars and CRLF across arbitrary transport chunks.
/// The adapter must enforce its own total-byte and per-line resource limits.
#[derive(Default)]
struct Input {
    gate: Arc<FirstEventGate>,
    bytes: Vec<u8>,
    mode: LineAction,
    failure: Option<StreamError>,
}
impl Drop for Input {
    fn drop(&mut self) {
        self.gate.close();
    }
}
impl Input {
    fn record<T>(&mut self, result: Read<T>) -> Read<T> {
        result.inspect_err(|err| {
            self.failure = Some(*err);
            self.gate.close();
        })
    }
    fn check(&mut self, active: bool) -> Read<()> {
        if let Some(error) = self.failure {
            return Err(error);
        }
        if !active {
            return self.record(Err(StreamError::Cancelled));
        }
        if self.gate.timed_out() {
            return self.record(Err(StreamError::TimedOut));
        }
        Ok(())
    }
    fn line(
        &mut self,
        crlf: bool,
        handler: &mut impl FnMut(&str, &FirstEventGate) -> Read<LineAction>,
    ) -> Read<()> {
        if crlf && self.bytes.last() == Some(&b'\r') {
            self.bytes.pop();
        }
        let current = String::from_utf8_lossy(&self.bytes);
        let decision = handler(&current, &self.gate);
        self.mode = self.record(decision)?;
        if matches!(self.mode, LineAction::Fallback) {
            self.bytes.push(b'\n');
        } else {
            self.bytes.clear();
        }
        Ok(())
    }
    fn feed(
        &mut self,
        mut bytes: &[u8],
        active: bool,
        mut handler: impl FnMut(&str, &FirstEventGate) -> Read<LineAction>,
    ) -> Read<()> {
        self.check(active)?;
        while !bytes.is_empty() {
            match self.mode {
                LineAction::Done => break,
                LineAction::Fallback => {
                    self.bytes.extend_from_slice(bytes);
                    break;
                }
                LineAction::More => {}
            }
            let Some(n) = bytes.iter().position(|b| *b == b'\n') else {
                self.bytes.extend_from_slice(bytes);
                break;
            };
            self.bytes.extend_from_slice(&bytes[..n]);
            self.line(true, &mut handler)?;
            bytes = &bytes[n + 1..];
        }
        Ok(())
    }
    fn finish(
        &mut self,
        active: bool,
        mut handler: impl FnMut(&str, &FirstEventGate) -> Read<LineAction>,
    ) -> Read<Completion> {
        self.check(active)?;
        if matches!(self.mode, LineAction::More) && !self.bytes.is_empty() {
            self.line(false, &mut handler)?;
        }
        self.gate.close();
        self.check(active)?;
        Ok(match self.mode {
            LineAction::Done => Completion::Done,
            LineAction::Fallback => Completion::JsonFallback,
            LineAction::More => Completion::EndOfInput,
        })
    }
}

fn first_object(
    gate: &FirstEventGate,
    emit: &mut impl FnMut(Event<'_>) -> Result<(), StreamFault>,
) -> Read<()> {
    if gate.received() {
        emit(Event::FirstObject)?;
    }
    if gate.timed_out() {
        return Err(StreamError::TimedOut);
    }
    Ok(())
}

fn timed<'a>(
    timing: &'a mut ReasoningTiming,
    wall_ms: i64,
    emit: &'a mut impl FnMut(Event<'_>) -> Result<(), StreamFault>,
) -> impl FnMut(Chunk<'_>) -> Result<(), StreamFault> + 'a {
    move |chunk| match chunk {
        Chunk::Text(s) => {
            timing.content(wall_ms);
            emit(Event::Text(s))
        }
        Chunk::Reasoning(s) => {
            timing.reasoning(wall_ms);
            emit(Event::Reasoning(s))
        }
    }
}

// Chat streaming uses safe casts, unlike the typed non-stream DTO decoder.
fn scalar(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::String(s) => Some(s.clone()),
        value @ (Value::Number(_) | Value::Bool(_)) => Some(value.to_string()),
        _ => None,
    }
}

fn stream_usage(root: &Object) -> Option<ChatUsage> {
    let count = |v: Option<&Value>| scalar(v)?.parse::<i64>().ok();
    Some(ChatUsage {
        input_tokens: count(root.get("prompt_tokens"))?,
        output_tokens: count(root.get("completion_tokens")).unwrap_or_default(),
        reasoning_tokens: count(
            root.get("completion_tokens_details")
                .and_then(|v| v.get("reasoning_tokens")),
        )
        .unwrap_or_default(),
        cache_read_tokens: count(
            root.get("prompt_tokens_details")
                .and_then(|v| v.get("cached_tokens")),
        )
        .or_else(|| count(root.get("prompt_cache_hit_tokens")))
        .unwrap_or_default(),
        cache_write_tokens: count(root.get("prompt_cache_miss_tokens")).unwrap_or_default(),
    })
}

#[derive(Default)]
struct ChatState {
    saw_data: bool,
    reported_error: bool,
    demux: Demux,
    timing: ReasoningTiming,
    calls: Vec<Accumulator>,
    positions: HashMap<i32, usize>,
    by_id: HashMap<String, i32>,
    next_synthetic: i32,
    last_active: Option<i32>,
    usage: ChatUsage,
}

impl ChatState {
    fn fresh_slot(&mut self) -> i32 {
        loop {
            let candidate = self.next_synthetic;
            self.next_synthetic = self.next_synthetic.wrapping_add(1);
            if !self.positions.contains_key(&candidate) {
                return candidate;
            }
        }
    }

    fn call(
        &mut self,
        item: &Object,
        now: i64,
        emit: &mut impl FnMut(Event<'_>) -> Result<(), StreamFault>,
    ) -> Read<()> {
        let index = scalar(item.get("index")).and_then(|s| s.parse::<i32>().ok());
        let id = scalar(item.get("id")).filter(|s| !s.is_empty());
        let slot = if let Some(i) = index {
            i
        } else if let Some(key) = id.as_ref() {
            self.by_id
                .get(key)
                .copied()
                .unwrap_or_else(|| self.fresh_slot())
        } else {
            self.last_active.unwrap_or_else(|| self.fresh_slot())
        };
        self.last_active = Some(slot);
        let pos = *self.positions.entry(slot).or_insert_with(|| {
            self.calls.push(Accumulator::default());
            self.calls.len() - 1
        });
        let call = &mut self.calls[pos];
        if let Some(id) = id {
            self.by_id.entry(id.clone()).or_insert(slot);
            call.id = id;
        }
        if let Some(function) = item.get("function").and_then(Value::as_object) {
            if let Some(name) = scalar(function.get("name")).filter(|n| !n.is_empty()) {
                call.name = name;
            }
            if let Some(args) = scalar(function.get("arguments")) {
                call.arguments.push_str(&args);
            }
        }
        call.progress(now, false, emit)
    }

    fn line(
        &mut self,
        line: &str,
        gate: &FirstEventGate,
        clock: Clock,
        emit: &mut impl FnMut(Event<'_>) -> Result<(), StreamFault>,
    ) -> Read<LineAction> {
        let Some(payload) = line.strip_prefix("data:") else {
            let trim = line.trim_start_matches(jvm_whitespace);
            let field = trim.is_empty()
                || ["event:", "id:", "retry:", ":"]
                    .iter()
                    .any(|s| trim.starts_with(s));
            return Ok(if !self.saw_data && !field {
                LineAction::Fallback
            } else {
                LineAction::More
            });
        };
        self.saw_data = true;
        let payload = payload.trim_matches(jvm_whitespace);
        if payload == "[DONE]" {
            return Ok(LineAction::Done);
        }
        let Ok(Value::Object(root)) = serde_json::from_str(payload) else {
            return Ok(LineAction::More);
        };
        first_object(gate, emit)?;
        self.reported_error |= root.get("error").is_some_and(|v| !v.is_null());
        if let Some(usage) = root
            .get("usage")
            .and_then(Value::as_object)
            .and_then(stream_usage)
        {
            self.usage = usage;
        }
        let Some(delta) = root
            .get("choices")
            .and_then(Value::as_array)
            .and_then(|rows| rows.first())
            .and_then(|choice| choice.get("delta"))
            .and_then(Value::as_object)
        else {
            return Ok(LineAction::More);
        };
        if let Some(text) = scalar(delta.get("content")) {
            self.demux
                .content(&text, &mut timed(&mut self.timing, clock.wall_ms, emit))?;
        }
        if let Some(reasoning) = scalar(
            delta
                .get("reasoning_content")
                .or_else(|| delta.get("reasoning")),
        ) {
            self.demux.explicit(
                &reasoning,
                &mut timed(&mut self.timing, clock.wall_ms, emit),
            )?;
        }
        if let Some(calls) = delta.get("tool_calls").and_then(Value::as_array) {
            for item in calls.iter().filter_map(Value::as_object) {
                self.call(item, clock.monotonic_ns, emit)?;
            }
        }
        Ok(LineAction::More)
    }
}

/// One legacy Chat attempt. Supply a fresh instance after every baseline reset.
#[derive(Default)]
pub struct ChatStream {
    input: Input,
    state: ChatState,
}
impl ChatStream {
    pub fn gate(&self) -> Arc<FirstEventGate> {
        self.input.gate.clone()
    }
    pub fn feed(
        &mut self,
        bytes: &[u8],
        clock: Clock,
        active: bool,
        emit: &mut impl FnMut(Event<'_>) -> Result<(), StreamFault>,
    ) -> Read<()> {
        self.input.feed(bytes, active, |line, gate| {
            self.state.line(line, gate, clock, emit)
        })
    }

    pub fn finish_v0460(
        mut self,
        clock: Clock,
        active: bool,
        mut ids: impl FnMut() -> Option<[u8; 8]>,
        emit: &mut impl FnMut(Event<'_>) -> Result<(), StreamFault>,
    ) -> Read<StreamReport> {
        let completion = self.input.finish(active, |line, gate| {
            self.state.line(line, gate, clock, emit)
        })?;
        let state = &mut self.state;
        state
            .demux
            .flush(&mut timed(&mut state.timing, clock.wall_ms, emit))?;
        for call in &mut state.calls {
            call.progress(clock.monotonic_ns, true, emit)?;
        }
        if completion == Completion::JsonFallback {
            let body = String::from_utf8_lossy(&self.input.bytes);
            let result =
                decode_nonstream(Api::Chat, body.trim_matches(jvm_whitespace), ids, active)
                    .map_err(|err| match err {
                        DecodeError::MissingIdSource => StreamError::MissingIdSource,
                        DecodeError::Cancelled => StreamError::Cancelled,
                        _ => StreamError::EmptyResponse,
                    })?;
            return Ok(StreamReport {
                result,
                completion,
                reported_error: false,
            });
        }
        let mut tool_calls = Vec::with_capacity(state.calls.len());
        for mut entry in state.calls.drain(..) {
            if is_blank(&entry.id) {
                entry.id = generated_id(&mut ids)?;
            }
            tool_calls.push(entry.into_call());
        }
        let text = state.demux.text();
        let reasoning = state.demux.reasoning_utf16();
        let result = ChatResult {
            content: (!text.is_empty()).then(|| text.to_owned()),
            reasoning_content: (!reasoning.is_empty()).then(|| String::from_utf16_lossy(reasoning)),
            tool_calls,
            usage: state.usage,
            reasoning_ms: state.timing.finish(clock.wall_ms),
            knowledge_sources: Vec::new(),
        }
        .checked()?;
        Ok(StreamReport {
            result,
            completion,
            reported_error: state.reported_error,
        })
    }
}
