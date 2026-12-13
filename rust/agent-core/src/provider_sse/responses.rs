//! ResponsesApi.kt:75-222. Insertion order follows the first sight of item_id.
//! Output fragments are data only and do not authorize external effects.
use super::{
    first_object, timed, Accumulator, ChatResult, ChatUsage, Clock, Demux, Event, FirstEventGate,
    Input, LineAction, Read, ReasoningTiming, StreamError, StreamFault, StreamReport,
};
use crate::provider_http::Api;
use crate::provider_response::{primitive, usage};
use crate::provider_retry::image_rejected;
use crate::task::{is_blank, jvm_whitespace};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Default)]
struct ResponsesState {
    positions: HashMap<String, usize>,
    calls: Vec<Accumulator>,
    demux: Demux,
    timing: ReasoningTiming,
    usage: ChatUsage,
}

impl ResponsesState {
    fn accumulator(&mut self, key: String) -> &mut Accumulator {
        let index = *self.positions.entry(key).or_insert_with(|| {
            self.calls.push(Accumulator::default());
            self.calls.len() - 1
        });
        &mut self.calls[index]
    }
    fn line(
        &mut self,
        line: &str,
        gate: &FirstEventGate,
        clock: Clock,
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
        let kind = primitive(&event, "type")?;
        match kind.as_deref() {
            Some("response.output_text.delta") => {
                if let Some(text) = primitive(&event, "delta")?.filter(|s| !s.is_empty()) {
                    self.demux
                        .content(&text, &mut timed(&mut self.timing, clock.wall_ms, emit))?;
                }
            }
            Some("response.reasoning_text.delta" | "response.reasoning_summary_text.delta") => {
                if let Some(text) = primitive(&event, "delta")?.filter(|s| !s.is_empty()) {
                    self.demux
                        .explicit(&text, &mut timed(&mut self.timing, clock.wall_ms, emit))?;
                }
            }
            Some("response.output_item.added" | "response.output_item.done") => {
                let Some(item) = event.get("item").and_then(Value::as_object) else {
                    return Ok(LineAction::More);
                };
                if primitive(item, "type")?.as_deref() != Some("function_call") {
                    return Ok(LineAction::More);
                }
                let id = primitive(item, "id")?.unwrap_or_default();
                let call = self.accumulator(id.clone());
                let added = kind.as_deref() == Some("response.output_item.added");
                if added || is_blank(&call.id) {
                    call.id = primitive(item, "call_id")?
                        .filter(|s| !is_blank(s))
                        .unwrap_or(id);
                }
                if added || is_blank(&call.name) {
                    call.name = primitive(item, "name")?.unwrap_or_default();
                }
                if !added {
                    if let Some(args) = primitive(item, "arguments")?.filter(|s| !is_blank(s)) {
                        if call.arguments.is_empty() {
                            call.arguments.push_str(&args);
                        }
                    }
                }
                call.progress(clock.monotonic_ns, false, emit)?;
            }
            Some("response.function_call_arguments.delta") => {
                let id = primitive(&event, "item_id")?.unwrap_or_default();
                if let Some(piece) = primitive(&event, "delta")?.filter(|s| !s.is_empty()) {
                    let call = self.accumulator(id);
                    call.arguments.push_str(&piece);
                    call.progress(clock.monotonic_ns, false, emit)?;
                }
            }
            Some("response.completed") => {
                let value = event.get("response").and_then(|v| v.get("usage"));
                if value.is_some_and(Value::is_object) {
                    self.usage = usage(Api::Responses, value)?;
                }
                return Ok(LineAction::Done);
            }
            Some("response.failed") => {
                let message = event
                    .get("response")
                    .and_then(|v| v.get("error"))
                    .and_then(Value::as_object)
                    .map(|obj| primitive(obj, "message"))
                    .transpose()?
                    .flatten()
                    .unwrap_or_default();
                return Err(StreamError::ResponseFailed {
                    image_unsupported: image_rejected(&message),
                });
            }
            Some("error") => {
                let message = primitive(&event, "message")?.unwrap_or_default();
                let code = primitive(&event, "code")?.unwrap_or_default();
                return Err(StreamError::ProviderError {
                    image_unsupported: image_rejected(&message) || image_rejected(&code),
                });
            }
            // Standalone arguments.done and completed.output are NOT deltas.
            _ => {}
        }
        Ok(LineAction::More)
    }
}

/// A single Responses SSE attempt. There is no Chat JSON fallback here.
#[derive(Default)]
pub struct ResponsesStream {
    input: Input,
    state: ResponsesState,
}
impl ResponsesStream {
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
        emit: &mut impl FnMut(Event<'_>) -> Result<(), StreamFault>,
    ) -> Read<StreamReport> {
        let completion = self.input.finish(active, |line, gate| {
            self.state.line(line, gate, clock, emit)
        })?;
        let mut state = self.state;
        state
            .demux
            .flush(&mut timed(&mut state.timing, clock.wall_ms, emit))?;
        for call in &mut state.calls {
            call.progress(clock.monotonic_ns, true, emit)?;
        }
        let text = state.demux.text();
        let reasoning = state.demux.reasoning_utf16();
        let result = ChatResult {
            content: (!text.is_empty()).then(|| text.to_owned()),
            reasoning_content: (!reasoning.is_empty()).then(|| String::from_utf16_lossy(reasoning)),
            tool_calls: state
                .calls
                .into_iter()
                .map(Accumulator::into_call)
                .collect(),
            usage: state.usage,
            reasoning_ms: state.timing.finish(clock.wall_ms),
            knowledge_sources: Vec::new(),
        }
        .checked()?;
        Ok(StreamReport {
            result,
            completion,
            reported_error: false,
        })
    }
}
