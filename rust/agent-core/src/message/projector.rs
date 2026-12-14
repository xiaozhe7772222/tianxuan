//! Pure offline history projection. Rows are NOT trusted instructions. An
//! apparent "user" row may contain tool output or a tool image. No dispatch,
//! receipt, approval, image access, decoding, persistence or network path.
use super::text::{assistant_context_v0460, encode_call_v0460};
use super::{HarnessMessage as Message, ToolResult};
use crate::task::is_blank;
use crate::transcript::ApiMessage;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolCallMode {
    Native,
    JsonText,
    Disabled,
}

/// Local only, never part of the legacy DTO. All indices refer to original
/// input rows, not output positions. No text, names, IDs or URLs are stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    User {
        input: usize,
        recalled: bool,
        images_suppressed: bool,
    },
    Assistant {
        text_from: Option<usize>,
        calls_from: Vec<usize>,
        reasoning_from: Option<usize>,
    },
    EncodedCall {
        input: usize,
    },
    ToolResult {
        input: usize,
        as_text: bool,
        name_from: Option<usize>,
    },
    ToolImage {
        input: usize,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Omission {
    UiOnly {
        input: usize,
    },
    /// The call is omitted. Its reasoning can still be selected by the
    /// original grouped branch; see Origin::Assistant::reasoning_from.
    UnansweredCall {
        input: usize,
    },
}

pub struct Projected {
    message: ApiMessage,
    origin: Origin,
}

impl Projected {
    pub fn message(&self) -> &ApiMessage {
        &self.message
    }
    pub fn origin(&self) -> &Origin {
        &self.origin
    }
}

#[derive(Default)]
pub struct Projection {
    rows: Vec<Projected>,
    omissions: Vec<Omission>,
}

impl Projection {
    pub fn rows(&self) -> &[Projected] {
        &self.rows
    }
    pub fn omissions(&self) -> &[Omission] {
        &self.omissions
    }

    fn push(&mut self, message: ApiMessage, origin: Origin) {
        self.rows.push(Projected { message, origin });
    }

    fn result(
        &mut self,
        input: usize,
        result: &ToolResult,
        as_text: bool,
        name: Option<(usize, &str)>,
        vision: bool,
    ) {
        let message = if as_text {
            let label = name.map_or("工具", |(_, label)| label);
            let status = if result.success { "成功" } else { "失败" };
            ApiMessage {
                content: Some(format!(
                    "【工具 {label} 执行结果·{status}】\n{}",
                    result.output
                )),
                ..ApiMessage::new("user")
            }
        } else {
            ApiMessage {
                content: Some(result.output.clone()),
                tool_call_id: Some(result.tool_call_id.clone()),
                ..ApiMessage::new("tool")
            }
        };
        self.push(
            message,
            Origin::ToolResult {
                input,
                as_text,
                name_from: name.map(|(index, _)| index),
            },
        );
        if vision && result.success {
            if let Some(payload) = &result.image_data_url {
                self.push(
                    ApiMessage {
                        content: Some("[read 工具读取的图片，已作为多模态图像提供]".into()),
                        image_urls: vec![payload.clone()],
                        ..ApiMessage::new("user")
                    },
                    Origin::ToolImage { input },
                );
            }
        }
    }

    /// Called only at AssistantText or at an answered ToolCall. Contiguous
    /// positions matter: even a later-omitted UI row is a group boundary.
    fn group(&mut self, history: &[Message], start: usize, answered: &HashSet<&str>) -> usize {
        let mut cursor = start;
        let mut content = None;
        let mut text_from = None;
        let mut reasoning = None;
        if let Message::AssistantText(m) = &history[start] {
            content = Some(assistant_context_v0460(&m.text));
            text_from = Some(start);
            reasoning = m.reasoning.as_deref().map(|r| (start, r));
            cursor += 1;
        }
        let mut calls = Vec::new();
        let mut calls_from = Vec::new();
        while let Some(Message::ToolCall(call)) = history.get(cursor) {
            if reasoning.is_none() {
                // The Kotlin firstNotNullOfOrNull includes unanswered rows
                // in this span and treats the empty string as present.
                reasoning = call.reasoning.as_deref().map(|r| (cursor, r));
            }
            if answered.contains(call.id.as_str()) {
                calls_from.push(cursor);
                calls.push(call.api_call());
            } else {
                self.omissions
                    .push(Omission::UnansweredCall { input: cursor });
            }
            cursor += 1;
        }
        if calls.is_empty() {
            reasoning = None;
        }
        self.push(
            ApiMessage {
                content,
                reasoning_content: reasoning.map(|(_, r)| r.to_owned()),
                tool_calls: (!calls.is_empty()).then_some(calls),
                ..ApiMessage::new("assistant")
            },
            Origin::Assistant {
                text_from,
                calls_from,
                reasoning_from: reasoning.map(|(i, _)| i),
            },
        );
        cursor
    }
}

/// ApiMessageProjector.project in v0.46.0. This is not the subsequent request
/// assembly, transcript sanitizer, or a tool-enablement decision. Disabled
/// mode still uses the legacy native history representation.
pub fn project_v0460(
    history: &[Message],
    mode: ToolCallMode,
    vision: bool,
    recall_suffixes: &HashMap<String, String>,
) -> Projection {
    let as_text = mode == ToolCallMode::JsonText;
    let mut answered = HashSet::new();
    let mut names = HashMap::new();
    for (index, message) in history.iter().enumerate() {
        match message {
            Message::ToolResult(m) => {
                answered.insert(m.tool_call_id.as_str());
            }
            Message::ToolCall(m) if as_text => {
                names.insert(m.id.as_str(), (index, m.api_name()));
            }
            _ => {}
        }
    }
    let mut result = Projection::default();
    let mut i = 0;
    while let Some(message) = history.get(i) {
        match message {
            Message::SkillSuggestion(_)
            | Message::ModelSwitchEvent(_)
            | Message::CapabilityEvent(_) => {
                result.omissions.push(Omission::UiOnly { input: i });
            }
            Message::UserMessage(m) => {
                let suffix = recall_suffixes.get(&m.id).filter(|s| !is_blank(s));
                let mut content = m.text.clone();
                if let Some(s) = suffix {
                    content.push_str("\n\n");
                    content.push_str(s);
                }
                result.push(
                    ApiMessage {
                        content: Some(content),
                        image_urls: if vision { m.image_urls.clone() } else { vec![] },
                        ..ApiMessage::new("user")
                    },
                    Origin::User {
                        input: i,
                        recalled: suffix.is_some(),
                        images_suppressed: !vision && !m.image_urls.is_empty(),
                    },
                );
            }
            Message::ToolResult(m) => {
                result.result(
                    i,
                    m,
                    as_text,
                    names.get(m.tool_call_id.as_str()).copied(),
                    vision,
                );
            }
            Message::AssistantText(m) if as_text => {
                result.push(
                    ApiMessage {
                        content: Some(assistant_context_v0460(&m.text)),
                        ..ApiMessage::new("assistant")
                    },
                    Origin::Assistant {
                        text_from: Some(i),
                        calls_from: vec![],
                        reasoning_from: None,
                    },
                );
            }
            Message::ToolCall(m) if as_text => {
                names.insert(m.id.as_str(), (i, m.api_name()));
                if answered.contains(m.id.as_str()) {
                    result.push(
                        ApiMessage {
                            content: Some(encode_call_v0460(m.api_name(), m.args.as_json())),
                            ..ApiMessage::new("assistant")
                        },
                        Origin::EncodedCall { input: i },
                    );
                } else {
                    result.omissions.push(Omission::UnansweredCall { input: i });
                }
            }
            Message::ToolCall(m) if !answered.contains(m.id.as_str()) => {
                result.omissions.push(Omission::UnansweredCall { input: i });
            }
            Message::AssistantText(_) | Message::ToolCall(_) => {
                i = result.group(history, i, &answered);
                continue;
            }
        }
        i += 1;
    }
    result
}
