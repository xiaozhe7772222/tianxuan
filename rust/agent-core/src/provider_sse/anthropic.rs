//! AnthropicApi.kt:72-275. A pause yields an assistant-only prefix, not a
//! request or permission to contact a provider. Each segment has its own gate.
use super::{
    first_object, Accumulator, ChatResult, ChatUsage, Clock, Completion, Event, FirstEventGate,
    Input, LineAction, Read, ReasoningTiming, StreamError, StreamFault, StreamReport, ToolCallSpec,
};
use crate::provider_http::Api;
use crate::provider_response::{primitive, usage};
use crate::provider_stream::{StreamBuffer, MAX_STREAM_REASONING_CHARS};
use crate::task::jvm_whitespace;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;

const MAX_PAUSE_TURN_CONTINUATIONS: u8 = 8;

struct Segment {
    text: String,
    reasoning: StreamBuffer,
    positions: HashMap<i32, usize>,
    calls: Vec<Accumulator>,
    usage: ChatUsage,
    pause_turn: bool,
    reported_error: bool,
}

impl Default for Segment {
    fn default() -> Self {
        Self {
            text: String::new(),
            reasoning: StreamBuffer::new(MAX_STREAM_REASONING_CHARS),
            positions: HashMap::new(),
            calls: Vec::new(),
            usage: ChatUsage::default(),
            pause_turn: false,
            reported_error: false,
        }
    }
}
impl Segment {
    fn call(&mut self, index: i32) -> &mut Accumulator {
        let pos = *self.positions.entry(index).or_insert_with(|| {
            self.calls.push(Accumulator::default());
            self.calls.len() - 1
        });
        &mut self.calls[pos]
    }

    fn line(
        &mut self,
        line: &str,
        gate: &FirstEventGate,
        clock: Clock,
        timing: &mut ReasoningTiming,
        emit: &mut impl FnMut(Event<'_>) -> Result<(), StreamFault>,
    ) -> Read<LineAction> {
        let Some(payload) = line.strip_prefix("data:") else {
            return Ok(LineAction::More);
        };
        let payload = payload.trim_matches(jvm_whitespace);
        if payload.is_empty() {
            return Ok(LineAction::More);
        }
        let Ok(Value::Object(event)) = serde_json::from_str(payload) else {
            return Ok(LineAction::More);
        };
        first_object(gate, emit)?;
        let index = || -> Read<i32> {
            Ok(primitive(&event, "index")?
                .and_then(|s| s.parse().ok())
                .unwrap_or(0))
        };
        match primitive(&event, "type")?.as_deref() {
            Some("message_start") => {
                let value = event.get("message").and_then(|v| v.get("usage"));
                if value.is_some_and(Value::is_object) {
                    self.usage = usage(Api::Anthropic, value)?;
                }
            }
            Some("message_delta") => {
                if let Some(block) = event.get("usage").and_then(Value::as_object) {
                    if let Some(tokens) =
                        primitive(block, "output_tokens")?.and_then(|s| s.parse::<i64>().ok())
                    {
                        self.usage.output_tokens = tokens;
                    }
                }
                if let Some(delta) = event.get("delta").and_then(Value::as_object) {
                    if let Some(reason) = primitive(delta, "stop_reason")? {
                        self.pause_turn = reason == "pause_turn";
                    }
                }
            }
            Some("content_block_start") => {
                let key = index()?;
                let Some(block) = event.get("content_block").and_then(Value::as_object) else {
                    return Ok(LineAction::More);
                };
                if primitive(block, "type")?.as_deref() == Some("tool_use") {
                    let entry = self.call(key);
                    entry.id = primitive(block, "id")?.unwrap_or_default();
                    entry.name = primitive(block, "name")?.unwrap_or_default();
                    entry.progress(clock.monotonic_ns, false, emit)?;
                }
            }
            Some("content_block_delta") => {
                let key = index()?;
                let Some(delta) = event.get("delta").and_then(Value::as_object) else {
                    return Ok(LineAction::More);
                };
                match primitive(delta, "type")?.as_deref() {
                    Some("text_delta") => {
                        if let Some(chunk) = primitive(delta, "text")?.filter(|s| !s.is_empty()) {
                            self.text.push_str(&chunk);
                            timing.content(clock.wall_ms);
                            emit(Event::Text(&chunk))?;
                        }
                    }
                    Some("thinking_delta") => {
                        if let Some(chunk) = primitive(delta, "thinking")?.filter(|s| !s.is_empty())
                        {
                            self.reasoning.append(&chunk);
                            timing.reasoning(clock.wall_ms);
                            emit(Event::Reasoning(&chunk))?;
                        }
                    }
                    Some("input_json_delta") => {
                        if let Some(chunk) = primitive(delta, "partial_json")? {
                            let entry = self.call(key);
                            entry.arguments.push_str(&chunk);
                            entry.progress(clock.monotonic_ns, false, emit)?;
                        }
                    }
                    _ => {}
                }
            }
            Some("message_stop") => return Ok(LineAction::Done),
            // Upstream skips these frames. Keep an explicit warning bit so a
            // legacy nonblank partial cannot be mistaken for a clean result.
            Some("error") => self.reported_error = true,
            _ => {}
        }
        Ok(LineAction::More)
    }
}

#[derive(Default)]
struct Aggregate {
    text: String,
    reasoning: Vec<u16>,
    calls: Vec<ToolCallSpec>,
    usage: ChatUsage,
    timing: ReasoningTiming,
    continuations: u8,
    incomplete: bool,
    reported_error: bool,
}

impl Aggregate {
    fn add(&mut self, segment: Segment, completion: Completion) {
        self.text.push_str(&segment.text);
        self.reasoning
            .extend_from_slice(segment.reasoning.as_utf16());
        self.calls
            .extend(segment.calls.into_iter().map(Accumulator::into_call));
        self.incomplete |= completion != Completion::Done;
        self.reported_error |= segment.reported_error;
        let left = self.usage;
        let right = segment.usage;
        self.usage = ChatUsage {
            input_tokens: left.input_tokens.wrapping_add(right.input_tokens),
            output_tokens: left.output_tokens.wrapping_add(right.output_tokens),
            reasoning_tokens: left.reasoning_tokens.wrapping_add(right.reasoning_tokens),
            cache_read_tokens: left.cache_read_tokens.wrapping_add(right.cache_read_tokens),
            cache_write_tokens: left
                .cache_write_tokens
                .wrapping_add(right.cache_write_tokens),
        };
    }
}

/// View of this segment only. The host's request adapter maps each spec to a
/// function call; no synthetic user message or reasoning is part of the prefix.
pub struct AssistantPrefix<'a> {
    pub role: &'static str,
    pub content: Option<&'a str>,
    pub tool_calls: &'a [ToolCallSpec],
}

pub struct PausedTurn {
    aggregate: Aggregate,
    text_start: usize,
    calls_start: usize,
}
impl PausedTurn {
    pub fn prefix(&self) -> AssistantPrefix<'_> {
        let text = &self.aggregate.text[self.text_start..];
        AssistantPrefix {
            role: "assistant",
            content: (!text.is_empty()).then_some(text),
            tool_calls: &self.aggregate.calls[self.calls_start..],
        }
    }
    pub fn continuations(&self) -> u8 {
        self.aggregate.continuations
    }
    pub fn incomplete(&self) -> bool {
        self.aggregate.incomplete
    }
    pub fn reported_error(&self) -> bool {
        self.aggregate.reported_error
    }
    /// v0.46.0 can continue even after an unterminated segment. Inspect both
    /// warning bits before considering a host-authorized continuation.
    pub fn resume_v0460(self, active: bool) -> Read<AnthropicStream> {
        if !active {
            return Err(StreamError::Cancelled);
        }
        Ok(AnthropicStream {
            aggregate: self.aggregate,
            ..Default::default()
        })
    }
}

pub enum AnthropicStep {
    Paused(PausedTurn),
    Complete(StreamReport),
}

#[derive(Default)]
pub struct AnthropicStream {
    input: Input,
    current: Segment,
    aggregate: Aggregate,
}
impl AnthropicStream {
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
            self.current
                .line(line, gate, clock, &mut self.aggregate.timing, emit)
        })
    }
    pub fn finish_segment_v0460(
        mut self,
        clock: Clock,
        active: bool,
        emit: &mut impl FnMut(Event<'_>) -> Result<(), StreamFault>,
    ) -> Read<AnthropicStep> {
        let completion = self.input.finish(active, |line, gate| {
            self.current
                .line(line, gate, clock, &mut self.aggregate.timing, emit)
        })?;
        for call in &mut self.current.calls {
            call.progress(clock.monotonic_ns, true, emit)?;
        }
        let mut aggregate = self.aggregate;
        let pause = self.current.pause_turn;
        let text_start = aggregate.text.len();
        let calls_start = aggregate.calls.len();
        aggregate.add(self.current, completion);
        if pause && aggregate.continuations < MAX_PAUSE_TURN_CONTINUATIONS {
            aggregate.continuations += 1;
            return Ok(AnthropicStep::Paused(PausedTurn {
                aggregate,
                text_start,
                calls_start,
            }));
        }
        let completion = if aggregate.incomplete {
            Completion::EndOfInput
        } else if pause {
            Completion::PauseLimit
        } else {
            Completion::Done
        };
        let result = ChatResult {
            content: (!aggregate.text.is_empty()).then_some(aggregate.text),
            tool_calls: aggregate.calls,
            reasoning_content: (!aggregate.reasoning.is_empty())
                .then(|| String::from_utf16_lossy(&aggregate.reasoning)),
            usage: aggregate.usage,
            reasoning_ms: aggregate.timing.finish(clock.wall_ms),
            knowledge_sources: Vec::new(),
        }
        .checked()?;
        Ok(AnthropicStep::Complete(StreamReport {
            result,
            completion,
            reported_error: aggregate.reported_error,
        }))
    }
}
