//! Offline compatibility projection of historical messages. None of these
//! fields contain authority: "user" on a wire record need not mean user input.
//! No model, tool, network, filesystem or persistence boundary is called.
pub mod review;
use std::borrow::Cow;
use std::collections::HashMap;

const MISSING: &str = "（工具结果缺失：历史中断或被裁剪，如仍需要请重新发起该工具调用）";
const REWRITTEN: &str = "【工具执行结果（历史顺序异常，已转写为文本）】\n";

// Deliberately no Debug for historical text, tool arguments, IDs or images.
#[derive(Clone, PartialEq, Eq)]
pub struct ApiFunctionCall {
    pub name: String,
    pub arguments: String,
}

#[derive(Clone, PartialEq, Eq)]
pub struct ApiToolCall {
    pub id: String,
    pub r#type: String,
    pub function: ApiFunctionCall,
}

impl ApiToolCall {
    pub fn new(id: impl Into<String>, function: ApiFunctionCall) -> Self {
        Self {
            id: id.into(),
            r#type: "function".into(),
            function,
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct ApiMessage {
    pub role: String,
    pub content: Option<String>,
    pub reasoning_content: Option<String>,
    pub tool_calls: Option<Vec<ApiToolCall>>,
    pub tool_call_id: Option<String>,
    pub image_urls: Vec<String>,
}

impl ApiMessage {
    pub fn new(role: impl Into<String>) -> Self {
        Self {
            role: role.into(),
            content: None,
            reasoning_content: None,
            tool_calls: None,
            tool_call_id: None,
            image_urls: vec![],
        }
    }
}

/// Local provenance, not part of the wire DTO. Indices are zero-based and
/// refer to the original input. A duplicate ID belongs to its first call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    Retained {
        input: usize,
    },
    MatchedTool {
        input: usize,
        owner: usize,
        call: usize,
    },
    RewrittenTool {
        input: usize,
    },
    MissingTool {
        owner: usize,
        call: usize,
    },
}

pub struct Entry<'a> {
    message: Cow<'a, ApiMessage>,
    origin: Origin,
}

impl Entry<'_> {
    pub fn message(&self) -> &ApiMessage {
        &self.message
    }

    pub fn origin(&self) -> Origin {
        self.origin
    }
}

struct Pending<'a> {
    owner: usize,
    calls: &'a [ApiToolCall],
    remaining: HashMap<&'a str, usize>,
}

impl<'a> Pending<'a> {
    fn start(owner: usize, calls: &'a [ApiToolCall]) -> Self {
        let mut remaining = HashMap::with_capacity(calls.len());
        for (index, call) in calls.iter().enumerate() {
            remaining.entry(call.id.as_str()).or_insert(index);
        }
        Self {
            owner,
            calls,
            remaining,
        }
    }

    fn match_tool(&mut self, input: usize, id: &str) -> Option<Origin> {
        if id.is_empty() {
            return None;
        }
        Some(Origin::MatchedTool {
            input,
            owner: self.owner,
            call: self.remaining.remove(id)?,
        })
    }

    fn flush(mut self, out: &mut Vec<Entry<'a>>) {
        // Use the original calls for order, never a hash map iterator.
        for call in self.calls {
            let Some(index) = self.remaining.remove(call.id.as_str()) else {
                continue;
            };
            let mut message = ApiMessage::new("tool");
            message.content = Some(MISSING.into());
            message.tool_call_id = Some(call.id.clone());
            out.push(Entry {
                message: Cow::Owned(message),
                origin: Origin::MissingTool {
                    owner: self.owner,
                    call: index,
                },
            });
        }
    }
}

/// Exact v0.46.0 sequence transform, not an authorization or validity check.
/// Unchanged messages are borrowed. Rewrites and placeholders are new values.
pub fn sanitize_v0460(messages: &[ApiMessage]) -> Vec<Entry<'_>> {
    let mut out = Vec::with_capacity(messages.len());
    let mut pending: Option<Pending<'_>> = None;
    for (input, message) in messages.iter().enumerate() {
        if message.role == "tool" {
            let id = message.tool_call_id.as_deref().unwrap_or_default();
            let matched = pending.as_mut().and_then(|p| p.match_tool(input, id));
            if let Some(origin) = matched {
                out.push(Entry {
                    message: Cow::Borrowed(message),
                    origin,
                });
            } else {
                // Kotlin rewrites an orphan but does NOT flush the other IDs
                // here. A later result can be detached from its wire owner.
                let mut rewrite = ApiMessage::new("user");
                let text = message.content.as_deref().unwrap_or_default();
                rewrite.content = Some(format!("{REWRITTEN}{text}"));
                out.push(Entry {
                    message: Cow::Owned(rewrite),
                    origin: Origin::RewrittenTool { input },
                });
            }
            continue;
        }
        if let Some(previous) = pending.take() {
            previous.flush(&mut out);
        }
        out.push(Entry {
            message: Cow::Borrowed(message),
            origin: Origin::Retained { input },
        });
        if message.role == "assistant" {
            if let Some(calls) = message
                .tool_calls
                .as_deref()
                .filter(|calls| !calls.is_empty())
            {
                pending = Some(Pending::start(input, calls));
            }
        }
    }
    if let Some(last) = pending {
        last.flush(&mut out);
    }
    out
}

/// Separate, non-mutating diagnostic. Report output indices of tool results
/// separated from their issuing assistant by a non-tool row. No content or
/// IDs are returned. An empty list is not proof of protocol or tool validity.
pub fn detached_tool_indices(entries: &[Entry<'_>]) -> Vec<usize> {
    let mut last_assistant = None;
    let mut detached = Vec::new();
    for (index, row) in entries.iter().enumerate() {
        match row.origin {
            Origin::MatchedTool { owner, .. } | Origin::MissingTool { owner, .. } => {
                if last_assistant != Some(owner) {
                    detached.push(index);
                }
            }
            Origin::Retained { input } if row.message().role == "assistant" => {
                last_assistant = Some(input);
            }
            _ => last_assistant = None,
        }
    }
    detached
}
