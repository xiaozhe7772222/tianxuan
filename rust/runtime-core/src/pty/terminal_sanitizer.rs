use super::PROMPT_MARKER_PREFIX;

const ESC: u8 = 0x1b;
const BEL: u8 = 0x07;

/// The display text is normalized. The optional tail is the printable text
/// after the last marker in this chunk, before CR/LF and BEL normalization.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SanitizedChunk {
    pub text: String,
    pub prompt: bool,
    pub prompt_tail: Option<String>,
}

#[derive(Clone, Copy)]
enum DiscardMode {
    Osc,
    Csi,
}

/// Streaming filter for the text-only PTY path, not a VT emulator or a
/// security boundary. A marker is a readiness hint, not proof of a trusted shell.
pub struct TerminalSanitizer {
    max_pending_bytes: usize,
    pending: String,
    discard_mode: Option<DiscardMode>,
    discard_osc_escape: bool,
    trailing_carriage_return: bool,
    tracking_prompt_tail: bool,
}

impl Default for TerminalSanitizer {
    fn default() -> Self {
        Self::new(8192)
    }
}

impl TerminalSanitizer {
    pub fn new(max_pending_bytes: usize) -> Self {
        Self {
            max_pending_bytes,
            pending: String::new(),
            discard_mode: None,
            discard_osc_escape: false,
            trailing_carriage_return: false,
            tracking_prompt_tail: false,
        }
    }

    pub fn push(&mut self, chunk: &str) -> SanitizedChunk {
        let mut input = std::mem::take(&mut self.pending);
        input.push_str(self.discard_prefix(chunk));
        let mut result = SanitizedChunk {
            prompt_tail: self.tracking_prompt_tail.then(String::new),
            ..SanitizedChunk::default()
        };
        let mut rest = input.as_str();
        while let Some(i) = rest.find('\x1b') {
            append(&mut result, &rest[..i]);
            rest = &rest[i..];
            match rest.as_bytes().get(1) {
                None => break,
                Some(b']') => {
                    let osc = &rest[2..];
                    let Some((end, after)) = osc_end(osc) else {
                        break;
                    };
                    if osc[..end].starts_with(PROMPT_MARKER_PREFIX) {
                        result.prompt = true;
                        self.tracking_prompt_tail = true;
                        result.prompt_tail = Some(String::new());
                    }
                    rest = &osc[after..];
                }
                Some(b'[') => {
                    let csi = &rest[2..];
                    let Some(end) = csi_end(csi) else { break };
                    rest = &csi[end..];
                }
                Some(_) => {
                    // Kotlin consumes ESC plus one UTF-16 code unit. When that
                    // splits a supplementary scalar, render its lone low half
                    // as U+FFFD rather than leaving invalid UTF-8 in Rust.
                    let next = rest[1..].chars().next().expect("nonempty short escape");
                    if next.len_utf16() == 2 {
                        append(&mut result, "\u{fffd}");
                    }
                    rest = &rest[1 + next.len_utf8()..];
                }
            }
        }
        if !rest.starts_with('\x1b') {
            append(&mut result, rest);
        } else if rest.len() <= self.max_pending_bytes {
            self.pending.push_str(rest);
        } else if rest.starts_with("\x1b]") {
            self.discard_mode = Some(DiscardMode::Osc);
            // Also recognize ST when the *same* chunk overflows and ends in ESC.
            self.discard_osc_escape = rest.ends_with('\x1b');
        } else {
            self.discard_mode = Some(DiscardMode::Csi);
        }
        result.text = self.normalize(result.text);
        result
    }

    /// Finish a text stream. Drop unfinished escapes and end any pending CR line.
    pub fn flush(&mut self) -> String {
        self.pending.clear();
        self.discard_mode = None;
        self.discard_osc_escape = false;
        self.tracking_prompt_tail = false;
        if std::mem::take(&mut self.trailing_carriage_return) {
            "\n".to_owned()
        } else {
            String::new()
        }
    }

    fn normalize(&mut self, mut text: String) -> String {
        if self.trailing_carriage_return {
            text.insert(0, '\r');
        }
        self.trailing_carriage_return = text.ends_with('\r');
        if self.trailing_carriage_return {
            text.pop();
        }
        normalize_terminal_text(&text)
    }

    fn discard_prefix<'a>(&mut self, chunk: &'a str) -> &'a str {
        let end = match self.discard_mode {
            None => return chunk,
            Some(DiscardMode::Csi) => csi_end(chunk),
            Some(DiscardMode::Osc) => {
                if chunk.is_empty() {
                    return "";
                }
                if std::mem::take(&mut self.discard_osc_escape) && chunk.starts_with('\\') {
                    Some(1)
                } else {
                    let end = osc_end(chunk).map(|(_, end)| end);
                    self.discard_osc_escape = end.is_none() && chunk.ends_with('\x1b');
                    end
                }
            }
        };
        if let Some(index) = end {
            self.discard_mode = None;
            &chunk[index..]
        } else {
            ""
        }
    }
}

fn append(result: &mut SanitizedChunk, text: &str) {
    result.text.push_str(text);
    if let Some(tail) = &mut result.prompt_tail {
        tail.push_str(text);
    }
}

// All terminators are ASCII, so their byte offsets are UTF-8 boundaries.
fn csi_end(chunk: &str) -> Option<usize> {
    chunk
        .bytes()
        .position(|b| (0x40..=0x7e).contains(&b))
        .map(|i| i + 1)
}

fn osc_end(chunk: &str) -> Option<(usize, usize)> {
    let bytes = chunk.as_bytes();
    for (i, &byte) in bytes.iter().enumerate() {
        if byte == BEL {
            return Some((i, i + 1));
        }
        if byte == ESC && bytes.get(i + 1) == Some(&b'\\') {
            return Some((i, i + 2));
        }
    }
    None
}

pub fn normalize_terminal_text(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\x07', "")
}
