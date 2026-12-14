//! PTY stream handling. This module does not own a process, file descriptor or Android service.
mod incremental_utf8;

pub use incremental_utf8::{DecodeError, IncrementalUtf8Decoder};

mod prompt_marker;
mod terminal_sanitizer;

pub use prompt_marker::{
    controlled_shell_env, BASH_PROMPT_COMMAND, BASH_PS1, CONTROLLED_PROMPT, PROMPT_MARKER_PREFIX,
};
pub use terminal_sanitizer::{normalize_terminal_text, SanitizedChunk, TerminalSanitizer};

mod readiness;

pub use readiness::{
    ForegroundState, PtyReadinessTracker, ReadinessConfig, ReadinessSnapshot, SessionStatus,
    WaitReason,
};

mod native_text;

pub use native_text::{NativePtyTextReader, NativeRead, NATIVE_OUTPUT_CAPACITY, NATIVE_READ_BYTES};

mod bounded_text;

pub use bounded_text::BoundedTextBuffer;

pub mod lifecycle;
