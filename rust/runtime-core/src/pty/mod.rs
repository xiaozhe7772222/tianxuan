//! PTY stream handling. This module does not own a process, file descriptor or Android service.
mod incremental_utf8;

pub use incremental_utf8::{DecodeError, IncrementalUtf8Decoder};
