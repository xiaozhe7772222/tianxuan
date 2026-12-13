//! Text output portion of the v0.46.0 LinuxSession contract.
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TerminalStream {
    Stdout,
    Stderr,
    System,
}

impl TerminalStream {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Stdout => "STDOUT",
            Self::Stderr => "STDERR",
            Self::System => "SYSTEM",
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct TerminalOutput {
    pub stream: TerminalStream,
    pub text: String,
}

// Diagnostics should not copy a user's terminal content into logs.
impl fmt::Debug for TerminalOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TerminalOutput")
            .field("stream", &self.stream)
            .field("text_bytes", &self.text.len())
            .finish()
    }
}
