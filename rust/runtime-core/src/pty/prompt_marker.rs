//! Bash prompt protocol from v0.46.0. These values are data, not an instruction to run a shell.
pub const PROMPT_MARKER_PREFIX: &str = "133;D;";
pub const CONTROLLED_PROMPT: &str = "tx> ";
pub const BASH_PS1: &str = CONTROLLED_PROMPT;
pub const BASH_PROMPT_COMMAND: &str = r#"printf "\033]133;D;%s\007" "$?"; PS1='tx> '"#;

/// Preserve the eight environment overrides and their order. The session ID is
/// one environment value and must never be interpolated into a shell command.
pub fn controlled_shell_env(session_id: &str) -> [(&'static str, &str); 8] {
    [
        ("TERM", "dumb"),
        ("PAGER", "cat"),
        ("GIT_PAGER", "cat"),
        ("TIANXUAN_SHELL", "1"),
        ("TIANXUAN_SESSION_ID", session_id),
        ("PS1", BASH_PS1),
        ("PROMPT_COMMAND", BASH_PROMPT_COMMAND),
        ("BASH_SILENCE_DEPRECATION_WARNING", "1"),
    ]
}
