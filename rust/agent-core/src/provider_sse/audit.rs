//! Optional, offline framing audit. Deliberately independent from the legacy
//! decoders. No clock, I/O, callback, dispatch, retry or execution capability.
//! No diagnostic includes untrusted content, a tool name, an ID or a header.
use crate::task::jvm_whitespace;
use serde_json::{Map, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Protocol {
    Chat,
    Responses,
    Anthropic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameKind {
    Blank,
    Comment,
    EventName,
    EventId,
    RetryHint,
    UnexpectedLine,
    JsonFallback,
    InvalidData,
    ChatChunk,
    ChatUsage,
    ChatDone,
    ResponseText,
    ResponseReasoning,
    ResponseItem,
    ResponseArguments,
    ResponseCompleted,
    ResponseFailed,
    MessageStart,
    MessageDelta,
    BlockStart,
    BlockDelta,
    MessageStop,
    Error,
    OtherObject,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Issue {
    EmptyInput,
    InvalidUtf8,
    InvalidJson,
    NotAnObject,
    UnexpectedLine,
    MissingEventType,
    WrongTerminator,
    ProviderError,
    IncompleteStatus,
    DuplicateTerminal,
    DataAfterTerminal,
    NoDataObject,
    MissingTerminal,
    UnexpectedContinuation,
    MissingContinuation,
    PauseLimit,
    TooManySegments,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Frame {
    /// One-based physical line in this segment; a JSON fallback spans the rest.
    pub line: usize,
    /// Zero-based half-open byte range within this segment, excluding the
    /// trailing CRLF for an SSE line. A JSON fallback covers the whole suffix.
    pub start: usize,
    pub end: usize,
    pub kind: FrameKind,
    pub issues: Vec<Issue>,
}

impl Frame {
    fn flag(&mut self, issue: Issue) {
        if !self.issues.contains(&issue) {
            self.issues.push(issue);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    Missing,
    ChatDone,
    ChatJson,
    ResponseCompleted,
    MessageStop,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Segment {
    pub number: usize,
    pub frames: Vec<Frame>,
    pub end: End,
    pub pause_requested: bool,
    pub issues: Vec<Issue>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Audit {
    pub segments: Vec<Segment>,
    pub issues: Vec<Issue>,
}

impl Audit {
    /// A framing verdict only. Not a claim of nonblank content, valid
    /// arguments, a successful task, or permission to execute anything.
    pub fn framing_complete(&self) -> bool {
        !self.segments.is_empty()
            && self.issues.is_empty()
            && self.segments.iter().all(|s| {
                s.end != End::Missing
                    && s.issues.is_empty()
                    && s.frames.iter().all(|f| f.issues.is_empty())
            })
    }
}

fn terminal(segment: &mut Segment, frame: &mut Frame, end: End) {
    if segment.end == End::Missing {
        segment.end = end;
    } else {
        frame.flag(Issue::DuplicateTerminal);
    }
}

fn foreign_end(protocol: Protocol, name: &str) -> bool {
    match name {
        "response.completed" => protocol != Protocol::Responses,
        "message_stop" => protocol != Protocol::Anthropic,
        _ => false,
    }
}

fn object(
    protocol: Protocol,
    obj: &Map<String, Value>,
    segment: &mut Segment,
    frame: &mut Frame,
    fallback: bool,
) {
    let event = obj.get("type").and_then(Value::as_str);
    let nested = obj.get("response").and_then(Value::as_object);
    if obj.get("error").is_some_and(|v| !v.is_null())
        || nested
            .and_then(|v| v.get("error"))
            .is_some_and(|v| !v.is_null())
        || matches!(event, Some("response.failed" | "error"))
    {
        frame.flag(Issue::ProviderError);
    }
    // An apparently successful nested status must not hide a failed outer
    // status, or the other way around.
    let bad_status = [obj.get("status"), nested.and_then(|o| o.get("status"))]
        .into_iter()
        .flatten()
        .any(|v| {
            matches!(
                v.as_str(),
                Some("incomplete" | "failed" | "cancelled" | "canceled")
            ) || (event == Some("response.completed") && v.as_str() != Some("completed"))
        });
    if event == Some("response.incomplete") || bad_status {
        frame.flag(Issue::IncompleteStatus);
    }
    // Also check mixed envelopes: Chat usage or choices keys must not hide
    // a foreign terminator, even in non-stream JSON fallback.
    if event.is_some_and(|name| foreign_end(protocol, name)) {
        frame.flag(Issue::WrongTerminator);
    }
    if fallback {
        terminal(segment, frame, End::ChatJson);
        frame.kind = FrameKind::JsonFallback;
        return;
    }
    if protocol != Protocol::Chat && event.is_none_or(|v| v.trim_matches(jvm_whitespace).is_empty())
    {
        frame.flag(Issue::MissingEventType);
    }
    frame.kind = match (protocol, event) {
        (_, Some("error")) => FrameKind::Error,
        (_, Some("response.failed")) => FrameKind::ResponseFailed,
        (Protocol::Chat, _) if obj.contains_key("error") && !obj["error"].is_null() => {
            FrameKind::Error
        }
        (Protocol::Chat, _)
            if obj
                .get("choices")
                .and_then(Value::as_array)
                .is_some_and(|a| !a.is_empty()) =>
        {
            FrameKind::ChatChunk
        }
        (Protocol::Chat, _) if obj.get("usage").is_some_and(Value::is_object) => {
            FrameKind::ChatUsage
        }
        (Protocol::Responses, Some("response.output_text.delta")) => FrameKind::ResponseText,
        (
            Protocol::Responses,
            Some("response.reasoning_text.delta" | "response.reasoning_summary_text.delta"),
        ) => FrameKind::ResponseReasoning,
        (Protocol::Responses, Some("response.output_item.added" | "response.output_item.done")) => {
            FrameKind::ResponseItem
        }
        (
            Protocol::Responses,
            Some(
                "response.function_call_arguments.delta" | "response.function_call_arguments.done",
            ),
        ) => FrameKind::ResponseArguments,
        (Protocol::Responses, Some("response.completed")) => {
            terminal(segment, frame, End::ResponseCompleted);
            FrameKind::ResponseCompleted
        }
        (Protocol::Anthropic, Some("message_start")) => FrameKind::MessageStart,
        (Protocol::Anthropic, Some("message_delta")) => {
            if let Some(reason) = obj
                .get("delta")
                .and_then(|v| v.get("stop_reason"))
                .and_then(Value::as_str)
            {
                segment.pause_requested = reason == "pause_turn";
            }
            FrameKind::MessageDelta
        }
        (Protocol::Anthropic, Some("content_block_start")) => FrameKind::BlockStart,
        (Protocol::Anthropic, Some("content_block_delta")) => FrameKind::BlockDelta,
        (Protocol::Anthropic, Some("message_stop")) => {
            terminal(segment, frame, End::MessageStop);
            FrameKind::MessageStop
        }
        _ => FrameKind::OtherObject,
    };
}

fn data(
    protocol: Protocol,
    body: &str,
    segment: &mut Segment,
    frame: &mut Frame,
    fallback: bool,
) -> bool {
    if segment.end != End::Missing {
        frame.flag(Issue::DataAfterTerminal);
    }
    if body == "[DONE]" {
        frame.kind = FrameKind::ChatDone;
        if protocol == Protocol::Chat {
            terminal(segment, frame, End::ChatDone);
        } else {
            frame.flag(Issue::WrongTerminator);
        }
        return false;
    }
    match serde_json::from_str::<Value>(body) {
        Ok(Value::Object(obj)) => {
            object(protocol, &obj, segment, frame, fallback);
            true
        }
        Ok(_) => {
            frame.flag(Issue::NotAnObject);
            false
        }
        Err(_) => {
            frame.flag(Issue::InvalidJson);
            false
        }
    }
}

fn audit_one(protocol: Protocol, number: usize, body: &[u8]) -> Segment {
    let mut segment = Segment {
        number,
        frames: Vec::new(),
        end: End::Missing,
        pause_requested: false,
        issues: Vec::new(),
    };
    let mut start = 0;
    let mut saw_data = false;
    let mut saw_object = false;
    for (index, raw) in body.split_inclusive(|&b| b == b'\n').enumerate() {
        let line = raw
            .strip_suffix(b"\r\n")
            .or_else(|| raw.strip_suffix(b"\n"))
            .unwrap_or(raw);
        let mut frame = Frame {
            line: index + 1,
            start,
            end: start + line.len(),
            kind: FrameKind::InvalidData,
            issues: Vec::new(),
        };
        let Ok(text) = std::str::from_utf8(line) else {
            frame.flag(Issue::InvalidUtf8);
            segment.frames.push(frame);
            start += raw.len();
            continue;
        };
        let trim = text.trim_start_matches(jvm_whitespace);
        if let Some(content) = text.strip_prefix("data:") {
            saw_data = true;
            saw_object |= data(
                protocol,
                content.trim_matches(jvm_whitespace),
                &mut segment,
                &mut frame,
                false,
            );
        } else if trim.is_empty() {
            frame.kind = FrameKind::Blank;
        } else if trim.starts_with(':') {
            frame.kind = FrameKind::Comment;
        } else if let Some(event) = trim.strip_prefix("event:") {
            frame.kind = FrameKind::EventName;
            match event.trim_matches(jvm_whitespace) {
                "error" | "response.failed" => frame.flag(Issue::ProviderError),
                "response.incomplete" => frame.flag(Issue::IncompleteStatus),
                name if foreign_end(protocol, name) => frame.flag(Issue::WrongTerminator),
                _ => {}
            }
        } else if trim.starts_with("id:") {
            frame.kind = FrameKind::EventId;
        } else if trim.starts_with("retry:") {
            frame.kind = FrameKind::RetryHint;
        } else if !saw_data && protocol == Protocol::Chat && trim.starts_with(['{', '[']) {
            frame.end = body.len();
            match std::str::from_utf8(&body[start..]) {
                Ok(text) => {
                    saw_object |= data(
                        protocol,
                        text.trim_matches(jvm_whitespace),
                        &mut segment,
                        &mut frame,
                        true,
                    )
                }
                Err(_) => frame.flag(Issue::InvalidUtf8),
            }
            segment.frames.push(frame);
            break;
        } else {
            frame.kind = FrameKind::UnexpectedLine;
            frame.flag(Issue::UnexpectedLine);
        }
        segment.frames.push(frame);
        start += raw.len();
    }
    if !saw_object {
        segment.issues.push(Issue::NoDataObject);
    }
    if segment.end == End::Missing {
        segment.issues.push(Issue::MissingTerminal);
    }
    segment
}

/// Inspect complete offline byte slices. Each slice represents a separate
/// transport segment, not a chunk. Only Anthropic pause_turn may span segments.
/// Keep auditing after a bad frame; no error is hidden by a later success.
pub fn audit(protocol: Protocol, segments: &[&[u8]]) -> Audit {
    let mut result = Audit {
        segments: Vec::new(),
        issues: Vec::new(),
    };
    if segments.is_empty() {
        result.issues.push(Issue::EmptyInput);
    }
    let max_segments = if protocol == Protocol::Anthropic {
        9
    } else {
        1
    };
    if segments.len() > max_segments {
        result.issues.push(Issue::TooManySegments);
    }
    let mut expects_next = false;
    for (index, bytes) in segments.iter().enumerate() {
        let mut segment = audit_one(protocol, index + 1, bytes);
        if index > 0 && !expects_next {
            segment.issues.push(Issue::UnexpectedContinuation);
        }
        expects_next =
            segment.pause_requested && segment.end == End::MessageStop && index + 1 < max_segments;
        if segment.pause_requested {
            if index + 1 >= max_segments {
                segment.issues.push(Issue::PauseLimit);
            } else if index + 1 == segments.len() {
                segment.issues.push(Issue::MissingContinuation);
            }
        }
        result.segments.push(segment);
    }
    result
}
