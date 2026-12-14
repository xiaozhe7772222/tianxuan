//! Historical DTOs and the single-row compatibility mapper. Not a Room codec,
//! dispatch mechanism, source of instructions, or proof of approval. The
//! history projector must omit the three UI-only rows before model requests.
pub mod projector;
pub mod text;
use crate::provider_response::KnowledgeCitation;
use crate::tool::Tool;
use crate::transcript::{ApiFunctionCall, ApiMessage, ApiToolCall};
use serde_json::value::RawValue;
use std::collections::HashMap;

// No Debug for history, image references, local evidence or tool arguments.
#[derive(Clone, PartialEq, Eq)]
pub struct SkillSuggestion {
    pub id: String,
    pub created_at: i64,
    pub action: String,
    pub skill_name: String,
    pub description: String,
    pub system_prompt: String,
    pub trigger_command: Option<String>,
    pub target_skill_id: Option<String>,
    pub reason: String,
    pub status: String,
}

impl SkillSuggestion {
    pub fn new(
        id: String,
        created_at: i64,
        action: String,
        skill_name: String,
        description: String,
        system_prompt: String,
    ) -> Self {
        Self {
            id,
            created_at,
            action,
            skill_name,
            description,
            system_prompt,
            trigger_command: None,
            target_skill_id: None,
            reason: String::new(),
            status: "pending".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Skill,
    Mcp,
}

#[derive(Clone, PartialEq, Eq)]
pub struct CapabilityEvent {
    pub id: String,
    pub created_at: i64,
    pub kind: Kind,
    pub name: String,
    pub details: String,
}

impl CapabilityEvent {
    pub fn new(id: String, created_at: i64, kind: Kind, name: String) -> Self {
        Self {
            id,
            created_at,
            kind,
            name,
            details: String::new(),
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct ModelSwitchEvent {
    pub id: String,
    pub created_at: i64,
    pub from_label: String,
    pub to_label: String,
    pub from_context_tokens: Option<i32>,
    pub to_context_tokens: i32,
    pub compacted: bool,
    pub folded_message_count: i32,
    pub compaction_pending: bool,
}

impl ModelSwitchEvent {
    pub fn new(id: String, created_at: i64, to_label: String, to_context_tokens: i32) -> Self {
        Self {
            id,
            created_at,
            from_label: String::new(),
            to_label,
            from_context_tokens: None,
            to_context_tokens,
            compacted: false,
            folded_message_count: 0,
            compaction_pending: false,
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct UserMessage {
    pub id: String,
    pub created_at: i64,
    pub text: String,
    pub image_urls: Vec<String>,
}

impl UserMessage {
    pub fn new(id: String, created_at: i64, text: String) -> Self {
        Self {
            id,
            created_at,
            text,
            image_urls: vec![],
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct AssistantText {
    pub id: String,
    pub created_at: i64,
    pub text: String,
    pub reasoning: Option<String>,
    pub total_ms: Option<i64>,
    pub model_id: Option<String>,
    pub provider_id: Option<String>,
    pub prompt_tokens: Option<i32>,
    pub completion_tokens: Option<i32>,
    pub cached_tokens: Option<i32>,
    pub reasoning_ms: Option<i64>,
    pub knowledge_sources: Vec<KnowledgeCitation>,
}

impl AssistantText {
    pub fn new(id: String, created_at: i64, text: String) -> Self {
        Self {
            id,
            created_at,
            text,
            reasoning: None,
            total_ms: None,
            model_id: None,
            provider_id: None,
            prompt_tokens: None,
            completion_tokens: None,
            cached_tokens: None,
            reasoning_ms: None,
            knowledge_sources: vec![],
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct ToolArguments(String);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidObject;

impl ToolArguments {
    /// Preserve an existing Kotlin JsonObject.toString() exactly. The caller
    /// supplies that representation, not raw Room data or an approval hash.
    /// Check the envelope, not canonicalization or a tool-specific schema.
    pub fn from_kotlin_object(text: String) -> Result<Self, InvalidObject> {
        let raw = serde_json::from_str::<&RawValue>(&text).map_err(|_| InvalidObject)?;
        if raw.get() != text || !text.starts_with('{') {
            return Err(InvalidObject);
        }
        Ok(Self(text))
    }

    pub fn as_json(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct ToolCall {
    pub id: String,
    pub created_at: i64,
    pub tool: Tool,
    pub args: ToolArguments,
    pub reasoning: Option<String>,
    pub raw_tool_name: Option<String>,
}

impl ToolCall {
    pub fn new(id: String, created_at: i64, tool: Tool, args: ToolArguments) -> Self {
        Self {
            id,
            created_at,
            tool,
            args,
            reasoning: None,
            raw_tool_name: None,
        }
    }

    pub fn api_name(&self) -> &str {
        self.raw_tool_name
            .as_deref()
            .unwrap_or_else(|| self.tool.api_name())
    }

    pub fn api_call(&self) -> ApiToolCall {
        ApiToolCall::new(
            self.id.clone(),
            ApiFunctionCall {
                name: self.api_name().to_owned(),
                arguments: self.args.as_json().to_owned(),
            },
        )
    }
}

/// An opaque historical reference. No attempt to open or validate its URI.
#[derive(Clone, PartialEq, Eq)]
pub struct ToolImageRef {
    pub id: String,
    pub uri: String,
    pub mime: String,
    pub width: i32,
    pub height: i32,
    pub caption: String,
}

impl ToolImageRef {
    pub fn new(id: String, uri: String) -> Self {
        Self {
            id,
            uri,
            mime: "image/png".into(),
            width: 0,
            height: 0,
            caption: String::new(),
        }
    }
}

/// String-only map. Preserve insertion order while comparing by keys/values,
/// like a Kotlin linked map. Nothing in this map goes into the API projection.
#[derive(Clone, Default)]
pub struct Metadata {
    order: Vec<String>,
    fields: HashMap<String, String>,
}

impl Metadata {
    pub fn insert(&mut self, key: String, value: String) -> Option<String> {
        if !self.fields.contains_key(&key) {
            self.order.push(key.clone());
        }
        self.fields.insert(key, value)
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.fields.get(key).map(String::as_str)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.order
            .iter()
            .map(|key| (key.as_str(), self.fields[key].as_str()))
    }
}

impl PartialEq for Metadata {
    fn eq(&self, other: &Self) -> bool {
        self.fields == other.fields
    }
}
impl Eq for Metadata {}

#[derive(Clone, PartialEq, Eq)]
pub struct ToolResult {
    pub id: String,
    pub created_at: i64,
    pub tool_call_id: String,
    pub success: bool,
    pub output: String,
    pub duration_ms: Option<i64>,
    pub awaiting_approval: bool,
    pub approval_request_id: Option<String>,
    pub approval_deferred: bool,
    pub image_attachments: Vec<ToolImageRef>,
    pub metadata: Metadata,
    pub image_data_url: Option<String>,
}

impl ToolResult {
    pub fn new(
        id: String,
        created_at: i64,
        tool_call_id: String,
        success: bool,
        output: String,
    ) -> Self {
        Self {
            id,
            created_at,
            tool_call_id,
            success,
            output,
            duration_ms: None,
            awaiting_approval: false,
            approval_request_id: None,
            approval_deferred: false,
            image_attachments: vec![],
            metadata: Metadata::default(),
            image_data_url: None,
        }
    }
}

macro_rules! messages {
    ($($kind:ident => $tag:literal),+ $(,)?) => {
        #[derive(Clone, PartialEq, Eq)]
        pub enum HarnessMessage {
            $($kind($kind)),+
        }

        $(impl From<$kind> for HarnessMessage {
            fn from(value: $kind) -> Self { Self::$kind(value) }
        })+

        impl HarnessMessage {
            pub const fn serial_type(&self) -> &'static str {
                match self { $(Self::$kind(_) => $tag),+ }
            }
            pub fn id(&self) -> &str {
                match self { $(Self::$kind(m) => &m.id),+ }
            }
            pub const fn created_at(&self) -> i64 {
                match self { $(Self::$kind(m) => m.created_at),+ }
            }
        }
    }
}

messages! {
    SkillSuggestion => "skill_suggestion",
    CapabilityEvent => "capability_event",
    ModelSwitchEvent => "model_switch",
    UserMessage => "user",
    AssistantText => "assistant",
    ToolCall => "tool_call",
    ToolResult => "tool_result",
}

impl HarnessMessage {
    pub fn ui_only(&self) -> bool {
        matches!(
            self,
            Self::SkillSuggestion(_) | Self::CapabilityEvent(_) | Self::ModelSwitchEvent(_)
        )
    }

    /// HarnessApiMapper.toApiMessage only. The old mapper uses empty system
    /// placeholders for UI-only events. They are NOT instructions; the history
    /// projector skips them entirely. No messages are sent from here.
    pub fn to_api_message_v0460(&self) -> ApiMessage {
        match self {
            Self::SkillSuggestion(_) | Self::CapabilityEvent(_) | Self::ModelSwitchEvent(_) => {
                ApiMessage::new("system")
            }
            Self::UserMessage(m) => ApiMessage {
                content: Some(m.text.clone()),
                image_urls: m.image_urls.clone(),
                ..ApiMessage::new("user")
            },
            Self::AssistantText(m) => ApiMessage {
                content: Some(m.text.clone()),
                reasoning_content: m.reasoning.clone(),
                ..ApiMessage::new("assistant")
            },
            Self::ToolCall(m) => ApiMessage {
                reasoning_content: m.reasoning.clone(),
                tool_calls: Some(vec![m.api_call()]),
                ..ApiMessage::new("assistant")
            },
            Self::ToolResult(m) => ApiMessage {
                content: Some(m.output.clone()),
                tool_call_id: Some(m.tool_call_id.clone()),
                ..ApiMessage::new("tool")
            },
        }
    }
}
