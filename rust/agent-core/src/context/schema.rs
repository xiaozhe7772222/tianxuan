//! Count inert descriptors only. This does not expose a catalog to a model,
//! implement a tool, validate arguments, or authorize visibility/execution.
use super::tokens::{estimate_text_v0460, Estimate};
use crate::message::projector::ToolCallMode;
use crate::message::ToolArguments;

pub const TOOL_SCHEMA_RESERVE_TOKENS: i32 = 6700;

#[derive(Clone, PartialEq, Eq)]
pub struct ApiFunctionDefinition {
    pub name: String,
    pub description: String,
    /// Exact JsonObject.toString() representation of the schema object.
    pub parameters: ToolArguments,
}

#[derive(Clone, PartialEq, Eq)]
pub struct ApiToolDefinition {
    pub r#type: String,
    pub function: ApiFunctionDefinition,
}

impl ApiToolDefinition {
    pub fn new(function: ApiFunctionDefinition) -> Self {
        Self {
            r#type: "function".into(),
            function,
        }
    }
}

/// Position-independent accounting. No descriptor body is retained.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Components {
    pub name: i32,
    pub description: i32,
    pub parameters: i32,
}

impl Components {
    pub fn total(self) -> Estimate {
        let mut sum = Estimate::default();
        sum.add(self.name);
        sum.add(self.description);
        sum.add(self.parameters);
        sum.add(4);
        sum
    }
}

pub fn components_v0460(tool: &ApiToolDefinition) -> Components {
    let function = &tool.function;
    Components {
        name: estimate_text_v0460(&function.name),
        description: estimate_text_v0460(&function.description),
        parameters: estimate_text_v0460(function.parameters.as_json()),
    }
}

pub fn estimate_tool_definition_tokens_v0460(tools: &[ApiToolDefinition]) -> Estimate {
    let mut sum = Estimate::default();
    for tool in tools {
        let line = components_v0460(tool).total();
        sum.add(line.tokens);
        sum.arithmetic_wrapped |= line.arithmetic_wrapped;
    }
    sum
}

/// The three legacy providers use the same separate charge rule. JSON_TEXT
/// descriptions can already be in the caller's message estimate; excluding
/// the separate charge is not a claim that their total cost is zero.
pub fn separate_schema_tokens_v0460(
    pure_chat: bool,
    mode: ToolCallMode,
    tools: &[ApiToolDefinition],
) -> Estimate {
    if !pure_chat && mode == ToolCallMode::Native {
        estimate_tool_definition_tokens_v0460(tools)
    } else {
        Estimate::default()
    }
}
