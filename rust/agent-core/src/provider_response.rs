//! Successful provider JSON, not an execution path. Content and tool arguments
//! remain untrusted. No keys, side effects, raw-body diagnostics or scripted IDs.
use crate::provider_http::{looks_like_json, Api};
use crate::task::{is_blank, jvm_whitespace};
use serde_json::{value::RawValue, Map, Value};
use std::collections::HashMap;

const BLANK_REASONING_RESIDUAL_CHARS: usize = 16;
type Object = Map<String, Value>;
type RawObject<'a> = HashMap<String, &'a RawValue>;
type Decode<T> = Result<T, DecodeError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodeError {
    Cancelled,
    NonJson,
    InvalidJson,
    InvalidShape,
    MissingIdSource,
    EmptyResponse,
}

#[derive(Clone, PartialEq, Eq)]
pub struct ToolCallSpec {
    pub id: String,
    pub name: String,
    pub arguments_json: String,
}

#[derive(Clone, PartialEq, Eq)]
pub struct KnowledgeCitation {
    pub doc_id: String,
    pub name: String,
    pub source: String,
    pub chunk_index: i32,
    pub excerpt: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ChatUsage {
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub reasoning_tokens: i64,
    pub cache_read_tokens: i64,
    pub cache_write_tokens: i64,
}

impl ChatUsage {
    pub fn has_data(self) -> bool {
        self.input_tokens > 0
            || self.output_tokens > 0
            || self.reasoning_tokens > 0
            || self.cache_read_tokens > 0
            || self.cache_write_tokens > 0
    }
}

#[derive(Clone, PartialEq, Eq, Default)]
pub struct ChatResult {
    pub content: Option<String>,
    pub tool_calls: Vec<ToolCallSpec>,
    pub reasoning_content: Option<String>,
    pub usage: ChatUsage,
    pub reasoning_ms: Option<i64>,
    /// Filled only by the trusted local knowledge projection, never model JSON.
    pub knowledge_sources: Vec<KnowledgeCitation>,
}

impl ChatResult {
    pub fn has_tool_calls(&self) -> bool {
        !self.tool_calls.is_empty()
    }
    pub fn is_blank_response(&self) -> bool {
        self.content.as_deref().is_none_or(is_blank)
            && residual_reasoning(self.reasoning_content.as_deref())
            && !self.has_tool_calls()
    }
    pub(crate) fn checked(self) -> Decode<Self> {
        if self.is_blank_response() {
            Err(DecodeError::EmptyResponse)
        } else {
            Ok(self)
        }
    }
}

pub fn residual_reasoning(text: Option<&str>) -> bool {
    text.is_none_or(|s| {
        s.trim_matches(jvm_whitespace)
            .encode_utf16()
            .take(BLANK_REASONING_RESIDUAL_CHARS)
            .count()
            < BLANK_REASONING_RESIDUAL_CHARS
    })
}

fn nonempty(s: String) -> Option<String> {
    (!s.is_empty()).then_some(s)
}

fn remove_closed_tags(text: &str) -> (String, Option<&str>) {
    let mut left = text;
    let mut result = String::new();
    let mut first = None;
    while let Some((before, after)) = left.split_once("<think>") {
        let Some((inside, tail)) = after.split_once("</think>") else {
            break;
        };
        result.push_str(before);
        first.get_or_insert(inside);
        left = tail;
    }
    result.push_str(left);
    (result, first)
}

pub fn extract_think_tags(
    content: Option<&str>,
    explicit: Option<&str>,
) -> (Option<String>, Option<String>) {
    let Some(text) = content else {
        return (None, explicit.map(str::to_owned));
    };
    let (stripped, closed) = remove_closed_tags(text);
    let (kept, inside) = if let Some(first) = closed {
        (stripped.as_str(), first)
    } else if let Some((before, after)) = text.split_once("<think>") {
        (before, after)
    } else {
        return (Some(stripped), explicit.map(str::to_owned));
    };
    let reasoning = explicit
        .filter(|s| !is_blank(s))
        .unwrap_or_else(|| inside.trim_matches(jvm_whitespace));
    (
        nonempty(kept.trim_matches(jvm_whitespace).to_owned()),
        nonempty(reasoning.to_owned()),
    )
}

pub fn strip_think_tags(content: Option<&str>) -> Option<String> {
    let (cleaned, _) = remove_closed_tags(content?);
    let prefix = cleaned
        .split_once("<think>")
        .map_or(cleaned.as_str(), |(head, _)| head);
    nonempty(prefix.trim_matches(jvm_whitespace).to_owned())
}

/// Supply the leading eight bytes of a fresh host UUID for a missing/blank ID.
/// A provider's existing nonblank ID is not normalized at this adapter layer.
pub(crate) fn generated_id(source: &mut impl FnMut() -> Option<[u8; 8]>) -> Decode<String> {
    let prefix = source().ok_or(DecodeError::MissingIdSource)?;
    Ok(format!("call_{:016x}", u64::from_be_bytes(prefix)))
}

fn object(value: &Value) -> Decode<&Object> {
    value.as_object().ok_or(DecodeError::InvalidShape)
}
fn elements<'a>(root: &'a Object, field: &str) -> Decode<&'a [Value]> {
    match root.get(field) {
        None => Ok(&[]),
        Some(Value::Array(a)) => Ok(a),
        _ => Err(DecodeError::InvalidShape),
    }
}
fn required_text<'a>(root: &'a Object, field: &str) -> Decode<&'a str> {
    root.get(field)
        .and_then(Value::as_str)
        .ok_or(DecodeError::InvalidShape)
}
fn nullable_text<'a>(root: &'a Object, field: &str) -> Decode<Option<&'a str>> {
    match root.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s)),
        _ => Err(DecodeError::InvalidShape),
    }
}
pub(crate) fn primitive(root: &Object, field: &str) -> Decode<Option<String>> {
    match root.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(v @ (Value::Number(_) | Value::Bool(_))) => Ok(Some(v.to_string())),
        _ => Err(DecodeError::InvalidShape),
    }
}

fn count(root: &Object, field: &str, strict: bool) -> Decode<Option<i64>> {
    let Some(raw) = primitive(root, field)? else {
        return Ok(None);
    };
    match raw.parse::<i64>() {
        Ok(n) => Ok(Some(n)),
        Err(_) if strict => Err(DecodeError::InvalidShape),
        Err(_) => Ok(None),
    }
}

fn nested_count(root: &Object, field: &str, inner: &str, strict: bool) -> Decode<Option<i64>> {
    match root.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Object(obj)) => count(obj, inner, strict),
        _ if strict => Err(DecodeError::InvalidShape),
        _ => Ok(None),
    }
}

pub(crate) fn usage(api: Api, value: Option<&Value>) -> Decode<ChatUsage> {
    let Some(v) = value.filter(|v| !v.is_null()) else {
        return Ok(ChatUsage::default());
    };
    let Some(root) = v.as_object() else {
        return if api == Api::Chat {
            Err(DecodeError::InvalidShape)
        } else {
            Ok(ChatUsage::default())
        };
    };
    Ok(match api {
        Api::Chat => ChatUsage {
            input_tokens: count(root, "prompt_tokens", true)?.unwrap_or(0),
            output_tokens: count(root, "completion_tokens", true)?.unwrap_or(0),
            reasoning_tokens: nested_count(
                root,
                "completion_tokens_details",
                "reasoning_tokens",
                true,
            )?
            .unwrap_or(0),
            cache_read_tokens: nested_count(root, "prompt_tokens_details", "cached_tokens", true)?
                .or(count(root, "prompt_cache_hit_tokens", true)?)
                .unwrap_or(0),
            cache_write_tokens: count(root, "prompt_cache_miss_tokens", true)?.unwrap_or(0),
        },
        Api::Responses => ChatUsage {
            input_tokens: count(root, "input_tokens", false)?.unwrap_or(0),
            output_tokens: count(root, "output_tokens", false)?.unwrap_or(0),
            reasoning_tokens: nested_count(
                root,
                "output_tokens_details",
                "reasoning_tokens",
                false,
            )?
            .unwrap_or(0),
            cache_read_tokens: nested_count(root, "input_tokens_details", "cached_tokens", false)?
                .unwrap_or(0),
            ..ChatUsage::default()
        },
        Api::Anthropic => ChatUsage {
            input_tokens: count(root, "input_tokens", false)?.unwrap_or(0),
            output_tokens: count(root, "output_tokens", false)?.unwrap_or(0),
            cache_read_tokens: count(root, "cache_read_input_tokens", false)?.unwrap_or(0),
            cache_write_tokens: count(root, "cache_creation_input_tokens", false)?.unwrap_or(0),
            ..ChatUsage::default()
        },
    })
}

fn chat(root: &Object, ids: &mut impl FnMut() -> Option<[u8; 8]>) -> Decode<ChatResult> {
    let mut result = ChatResult::default();
    // Kotlin decodes every typed choice but maps only the first message.
    for (index, choice) in elements(root, "choices")?.iter().enumerate() {
        let Some(item) = object(choice)?.get("message") else {
            continue;
        };
        let msg = object(item)?;
        let content = nullable_text(msg, "content")?;
        let reasoning = nullable_text(msg, "reasoning_content")?;
        if index == 0 {
            (result.content, result.reasoning_content) = extract_think_tags(content, reasoning);
        }
        if msg.get("tool_calls").is_none_or(Value::is_null) {
            continue;
        }
        for call in elements(msg, "tool_calls")? {
            let call = object(call)?;
            let id = required_text(call, "id")?;
            if call.contains_key("type") {
                required_text(call, "type")?;
            }
            let function = call
                .get("function")
                .and_then(Value::as_object)
                .ok_or(DecodeError::InvalidShape)?;
            let name = required_text(function, "name")?;
            let args = required_text(function, "arguments")?;
            if index == 0 && !is_blank(name) {
                result.tool_calls.push(ToolCallSpec {
                    id: if is_blank(id) {
                        generated_id(ids)?
                    } else {
                        id.to_owned()
                    },
                    name: name.to_owned(),
                    arguments_json: if is_blank(args) {
                        "{}".into()
                    } else {
                        args.to_owned()
                    },
                });
            }
        }
    }
    Ok(result)
}

fn responses(root: &Object, ids: &mut impl FnMut() -> Option<[u8; 8]>) -> Decode<ChatResult> {
    let mut result = ChatResult::default();
    let mut text = String::new();
    let mut summary = String::new();
    for item in elements(root, "output")? {
        let Some(item) = item.as_object() else {
            continue;
        };
        let kind = primitive(item, "type")?;
        match kind.as_deref() {
            Some("message" | "reasoning") => {
                let (list, expected, output) = if kind.as_deref() == Some("message") {
                    ("content", "output_text", &mut text)
                } else {
                    ("summary", "summary_text", &mut summary)
                };
                for part in elements(item, list)? {
                    let Some(part) = part.as_object() else {
                        continue;
                    };
                    if primitive(part, "type")?.as_deref() == Some(expected) {
                        output.push_str(&primitive(part, "text")?.unwrap_or_default());
                    }
                }
            }
            Some("function_call") => {
                let id = match primitive(item, "call_id")?.filter(|id| !is_blank(id)) {
                    Some(id) => id,
                    None => match primitive(item, "id")?.filter(|id| !is_blank(id)) {
                        Some(id) => id,
                        None => generated_id(ids)?,
                    },
                };
                result.tool_calls.push(ToolCallSpec {
                    id,
                    name: primitive(item, "name")?.unwrap_or_default(),
                    arguments_json: primitive(item, "arguments")?
                        .filter(|s| !is_blank(s))
                        .unwrap_or_else(|| "{}".into()),
                });
            }
            _ => {}
        }
    }
    result.content = nonempty(text);
    result.reasoning_content = nonempty(summary);
    Ok(result)
}

fn raw_object(text: &str) -> Decode<RawObject<'_>> {
    serde_json::from_str(text).map_err(|_| DecodeError::InvalidShape)
}
fn raw_array(text: &str) -> Decode<Vec<&RawValue>> {
    serde_json::from_str(text).map_err(|_| DecodeError::InvalidShape)
}

// Kotlin JsonElement.toString() emits compact input with original object order
// and numeric lexemes. Do not round large integers or exponents through f64.
fn append_compact(value: &Value, raw: &RawValue, out: &mut String) -> Decode<()> {
    match value {
        Value::Number(_) => out.push_str(raw.get()),
        Value::Object(map) => {
            let fields = raw_object(raw.get())?;
            out.push('{');
            for (i, (key, v)) in map.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&Value::String(key.clone()).to_string());
                out.push(':');
                append_compact(v, fields.get(key).ok_or(DecodeError::InvalidShape)?, out)?;
            }
            out.push('}');
        }
        Value::Array(list) => {
            let items = raw_array(raw.get())?;
            if list.len() != items.len() {
                return Err(DecodeError::InvalidShape);
            }
            out.push('[');
            for (i, (v, r)) in list.iter().zip(items).enumerate() {
                if i > 0 {
                    out.push(',');
                }
                append_compact(v, r, out)?;
            }
            out.push(']');
        }
        _ => out.push_str(&value.to_string()),
    }
    Ok(())
}

fn anthropic(
    root: &Object,
    body: &str,
    ids: &mut impl FnMut() -> Option<[u8; 8]>,
) -> Decode<ChatResult> {
    let mut result = ChatResult::default();
    let mut text = String::new();
    let mut reasoning = String::new();
    let mut raw_blocks = None;
    for (index, item) in elements(root, "content")?.iter().enumerate() {
        let Some(block) = item.as_object() else {
            continue;
        };
        match primitive(block, "type")?.as_deref() {
            Some("text") => text.push_str(&primitive(block, "text")?.unwrap_or_default()),
            Some("thinking") => {
                reasoning.push_str(&primitive(block, "thinking")?.unwrap_or_default())
            }
            Some("tool_use") => {
                let id = match primitive(block, "id")?.filter(|s| !is_blank(s)) {
                    Some(id) => id,
                    None => generated_id(ids)?,
                };
                let mut arguments_json = String::new();
                if let Some(input) = block.get("input") {
                    if raw_blocks.is_none() {
                        let fields = raw_object(body)?;
                        raw_blocks = Some(raw_array(
                            fields
                                .get("content")
                                .ok_or(DecodeError::InvalidShape)?
                                .get(),
                        )?);
                    }
                    let raw = raw_blocks
                        .as_ref()
                        .and_then(|list| list.get(index))
                        .ok_or(DecodeError::InvalidShape)?;
                    let raw = raw_object(raw.get())?;
                    append_compact(
                        input,
                        raw.get("input").ok_or(DecodeError::InvalidShape)?,
                        &mut arguments_json,
                    )?;
                } else {
                    arguments_json.push_str("{}");
                }
                result.tool_calls.push(ToolCallSpec {
                    id,
                    name: primitive(block, "name")?.unwrap_or_default(),
                    arguments_json,
                });
            }
            _ => {}
        }
    }
    result.content = nonempty(text);
    result.reasoning_content = nonempty(reasoning);
    Ok(result)
}

/// Decode a complete 2xx body. The host must cancel/close pending reads and
/// recheck liveness before projecting or settling the untrusted result.
pub fn decode_nonstream(
    api: Api,
    body: &str,
    mut ids: impl FnMut() -> Option<[u8; 8]>,
    active: bool,
) -> Decode<ChatResult> {
    if !active {
        return Err(DecodeError::Cancelled);
    }
    if !looks_like_json(body) {
        return Err(DecodeError::NonJson);
    }
    let parsed: Value = serde_json::from_str(body).map_err(|_| DecodeError::InvalidJson)?;
    let root = object(&parsed)?;
    let mut result = match api {
        Api::Chat => chat(root, &mut ids)?,
        Api::Responses => responses(root, &mut ids)?,
        Api::Anthropic => anthropic(root, body, &mut ids)?,
    };
    result.usage = usage(api, root.get("usage"))?;
    result.checked()
}
