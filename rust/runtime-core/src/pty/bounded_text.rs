use std::collections::VecDeque;

const COALESCED_CHUNK_UNITS: usize = 4096;

struct TextChunk {
    text: String,
    start: usize,
    utf16_units: usize,
}

/// Retain the newest visible terminal text. The line limit includes an empty
/// last line after a newline. Neither snapshots nor truncation split a scalar.
pub struct BoundedTextBuffer {
    max_bytes: usize,
    max_lines: Option<usize>,
    chunks: VecDeque<TextChunk>,
    bytes: usize,
    newlines: usize,
    dropped: bool,
}

impl Default for BoundedTextBuffer {
    fn default() -> Self {
        Self::new(4 * 1024 * 1024, Some(10_000))
    }
}

impl BoundedTextBuffer {
    pub fn new(max_bytes: usize, max_lines: Option<usize>) -> Self {
        Self {
            max_bytes,
            max_lines,
            chunks: VecDeque::new(),
            bytes: 0,
            newlines: 0,
            dropped: false,
        }
    }

    pub fn truncated(&self) -> bool {
        self.dropped
    }

    pub fn is_empty(&self) -> bool {
        self.chunks.is_empty()
    }

    pub fn append(&mut self, mut text: &str) {
        if text.is_empty() {
            return;
        }
        // Trim an oversized incoming block before copying it. If its own
        // prefix must go then no earlier chunks can remain in the suffix.
        if text.len() > self.max_bytes {
            let mut start = text.len() - self.max_bytes;
            while !text.is_char_boundary(start) {
                start += 1;
            }
            text = &text[start..];
            self.clear_text();
            self.dropped = true;
        }
        if let Some(lines) = self.max_lines {
            if lines == 0 {
                self.clear_text();
                self.dropped = true;
                return;
            }
            if let Some((i, _)) = text.rmatch_indices('\n').nth(lines - 1) {
                text = &text[i + 1..];
                self.clear_text();
                self.dropped = true;
            }
        }
        if text.is_empty() {
            return;
        }

        self.bytes += text.len();
        self.newlines += text.bytes().filter(|&b| b == b'\n').count();
        let units = text.encode_utf16().count();
        let tail = if self.chunks.len() > 1 {
            self.chunks.back_mut()
        } else {
            None
        };
        if let Some(chunk) = tail.filter(|c| c.utf16_units + units <= COALESCED_CHUNK_UNITS) {
            chunk.text.push_str(text);
            chunk.utf16_units += units;
        } else {
            self.chunks.push_back(TextChunk {
                text: text.to_owned(),
                start: 0,
                utf16_units: units,
            });
        }

        while self.bytes > self.max_bytes
            || self.max_lines.is_some_and(|limit| self.newlines >= limit)
        {
            let head = self.chunks.front_mut().expect("nonempty retained text");
            let ch = head.text[head.start..]
                .chars()
                .next()
                .expect("nonempty chunk");
            self.bytes -= ch.len_utf8();
            self.newlines -= usize::from(ch == '\n');
            head.start += ch.len_utf8();
            head.utf16_units -= ch.len_utf16();
            self.dropped = true;
            if head.start == head.text.len() {
                self.chunks.pop_front();
            }
        }
        if let Some(head) = self.chunks.front_mut() {
            if head.start > 0 && head.start >= head.text.len() / 2 {
                head.text = head.text[head.start..].to_owned();
                head.start = 0;
            }
        }
    }

    /// Return retained text and whether anything was dropped since the last consume.
    pub fn snapshot(&self) -> (String, bool) {
        let mut text = String::with_capacity(self.bytes);
        for chunk in &self.chunks {
            text.push_str(&chunk.text[chunk.start..]);
        }
        (text, self.dropped)
    }

    pub fn consume(&mut self) -> (String, bool) {
        let snapshot = self.snapshot();
        self.clear_text();
        self.dropped = false;
        snapshot
    }

    fn clear_text(&mut self) {
        self.chunks.clear();
        self.bytes = 0;
        self.newlines = 0;
    }
}
