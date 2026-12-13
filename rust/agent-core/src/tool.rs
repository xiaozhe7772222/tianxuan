//! Typed identity of persisted tools, not an executor or permission system.
use crate::operation::ReplayPolicy;
use crate::task::jvm_whitespace;

macro_rules! tools {
    ($($variant:ident => ($label:literal, $name:literal, $timeout:literal)),+ $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Tool { $($variant),+ }
        impl Tool {
            pub const ALL: [Self; 31] = [$(Self::$variant),+];

            pub const fn source_name(self) -> &'static str {
                match self { $(Self::$variant => $label),+ }
            }
            pub const fn api_name(self) -> &'static str {
                match self { $(Self::$variant => $name),+ }
            }
            pub fn from_persisted(value: &str) -> Option<Self> {
                match value { $($name => Some(Self::$variant),)+ _ => None }
            }
            pub const fn timeout_ms(self) -> i64 {
                match self { $(Self::$variant => $timeout),+ }
            }
        }
    }
}

tools! {
    Read => ("READ", "read", 30_000),
    Write => ("WRITE", "write", 30_000),
    Edit => ("EDIT", "edit", 30_000),
    Base => ("BASE", "base", 900_000),
    Process => ("PROCESS", "process", 5_000),
    Host => ("HOST", "host", 60_000),
    Download => ("DOWNLOAD", "download", 300_000),
    Memory => ("MEMORY", "memory", 10_000),
    Plan => ("PLAN", "plan", 10_000),
    Scratchpad => ("SCRATCHPAD", "scratchpad", 10_000),
    HistorySearch => ("HISTORY_SEARCH", "history_search", 30_000),
    HistoryRead => ("HISTORY_READ", "history_read", 30_000),
    BuildScript => ("BUILD_SCRIPT", "build_script", 300_000),
    Subagent => ("SUBAGENT", "invoke_subagent", 1_800_000),
    Mcp => ("MCP", "mcp", 120_000),
    LoadRule => ("LOAD_RULE", "load_rule", 10_000),
    LoadSkill => ("LOAD_SKILL", "load_skill", 10_000),
    Compress => ("COMPRESS", "compress", 60_000),
    AskUser => ("ASK_USER", "ask_user", 300_000),
    RenderSurface => ("RENDER_SURFACE", "render_surface", 10_000),
    Knowledge => ("KNOWLEDGE", "kb_search", 30_000),
    KbAdd => ("KB_ADD", "kb_add", 30_000),
    KbList => ("KB_LIST", "kb_list", 30_000),
    GoalCreate => ("GOAL_CREATE", "goal_create", 10_000),
    GoalPause => ("GOAL_PAUSE", "goal_pause", 10_000),
    GoalResume => ("GOAL_RESUME", "goal_resume", 10_000),
    GoalComplete => ("GOAL_COMPLETE", "goal_complete", 10_000),
    GoalBlock => ("GOAL_BLOCK", "goal_block", 10_000),
    GoalStatus => ("GOAL_STATUS", "goal_status", 10_000),
    GoalClear => ("GOAL_CLEAR", "goal_clear", 10_000),
    Batch => ("BATCH", "batch", 600_000),
}

impl Tool {
    /// Mirrors HarnessApiMapper.toolByName, including its legacy BASE fallback.
    /// Never discard the original name or use the fallback as execution permission.
    pub fn legacy_lookup(name: &str) -> Self {
        let trimmed = name.trim_matches(jvm_whitespace);
        if trimmed.starts_with("mcp__") {
            return Self::Mcp;
        }
        match trimmed.to_lowercase().as_str() {
            "history.search" => Self::HistorySearch,
            "history.read" => Self::HistoryRead,
            "subagent" | "invoke_dual_agent" => Self::Subagent,
            "use_capability" => Self::Mcp,
            "mcp" => Self::Base,
            normalized => Self::from_persisted(normalized).unwrap_or(Self::Base),
        }
    }

    pub fn replay_policy(self, raw_name: Option<&str>) -> ReplayPolicy {
        if !raw_name.is_some_and(|name| name.starts_with("mcp__"))
            && matches!(self, Self::Read | Self::HistorySearch | Self::HistoryRead)
        {
            ReplayPolicy::Safe
        } else {
            ReplayPolicy::Never
        }
    }

    pub const fn enforce_tool_timeout(self) -> bool {
        !matches!(self, Self::Base | Self::Process | Self::AskUser)
    }
}
