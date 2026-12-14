use std::fmt;
use std::str;

const MAX_UTF8_SEQUENCE_BYTES: usize = 4;

/// A rejected call does not discard a pending UTF-8 prefix or expose the input in its error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodeError {
    CapacityOutOfRange,
    LengthOutOfRange,
    ChunkExceedsCapacity,
    AlreadyFinished,
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::CapacityOutOfRange => "UTF-8 decoder capacity exceeds the Android Int range",
            Self::LengthOutOfRange => "UTF-8 input length exceeds the supplied buffer",
            Self::ChunkExceedsCapacity => "UTF-8 input chunk exceeds decoder capacity",
            Self::AlreadyFinished => "UTF-8 decoder has already been flushed",
        })
    }
}

impl std::error::Error for DecodeError {}

/// One decoder per PTY byte stream. Mirrors v0.46.0's Kotlin IncrementalUtf8Decoder.
/// Never apply this text decoder to binary protocol payloads.
pub struct IncrementalUtf8Decoder {
    capacity: usize,
    bytes: Vec<u8>,
    finished: bool,
}

impl IncrementalUtf8Decoder {
    /// The Kotlin ByteBuffer capacity is maxChunkBytes + 4, not maxChunkBytes.
    /// Avoid eagerly allocating a potentially large caller-supplied limit.
    pub fn new(max_chunk_bytes: usize) -> Result<Self, DecodeError> {
        if max_chunk_bytes > i32::MAX as usize - MAX_UTF8_SEQUENCE_BYTES {
            return Err(DecodeError::CapacityOutOfRange);
        }
        Ok(Self {
            capacity: max_chunk_bytes + MAX_UTF8_SEQUENCE_BYTES,
            bytes: Vec::new(),
            finished: false,
        })
    }

    /// Decode exactly the prefix reported by read(2), retaining at most three
    /// incomplete bytes. In particular, the tail of a reused read buffer is not input.
    pub fn decode(&mut self, input: &[u8], length: usize) -> Result<String, DecodeError> {
        if length > input.len() {
            return Err(DecodeError::LengthOutOfRange);
        }
        if length > self.capacity - self.bytes.len() {
            return Err(DecodeError::ChunkExceedsCapacity);
        }
        if self.finished {
            return Err(DecodeError::AlreadyFinished);
        }
        self.bytes.extend_from_slice(&input[..length]);
        let mut text = String::with_capacity(self.bytes.len());
        let mut rest = self.bytes.as_slice();
        while !rest.is_empty() {
            let error = match str::from_utf8(rest) {
                Ok(valid) => {
                    text.push_str(valid);
                    rest = &[];
                    break;
                }
                Err(error) => error,
            };
            let (prefix, invalid) = rest.split_at(error.valid_up_to());
            // valid_up_to() is the length of a validated UTF-8 prefix, not a character count.
            text.push_str(str::from_utf8(prefix).expect("validated UTF-8 prefix"));
            rest = invalid;
            // OpenJDK's NIO decoder treats an encoded surrogate as one
            // malformed unit. Rust's from_utf8_lossy would emit three U+FFFD.
            // Wait for byte 3, preserving a non-continuation for the next unit.
            let malformed = match rest {
                [0xed, 0xa0..=0xbf] => None,
                [0xed, 0xa0..=0xbf, 0x80..=0xbf, ..] => Some(3),
                [0xed, 0xa0..=0xbf, _, ..] => Some(2),
                _ => error.error_len(),
            };
            let Some(consumed) = malformed else { break };
            text.push(char::REPLACEMENT_CHARACTER);
            rest = &rest[consumed..];
        }
        let pending = rest.len();
        debug_assert!(pending < MAX_UTF8_SEQUENCE_BYTES);
        let start = self.bytes.len() - pending;
        self.bytes.copy_within(start.., 0);
        self.bytes.truncate(pending);
        Ok(text)
    }

    /// End of input. An unfinished sequence maps to one U+FFFD, once only.
    pub fn finish(&mut self) -> Result<String, DecodeError> {
        if self.finished {
            return Err(DecodeError::AlreadyFinished);
        }
        self.finished = true;
        if self.bytes.is_empty() {
            return Ok(String::new());
        }
        self.bytes.clear();
        Ok(char::REPLACEMENT_CHARACTER.to_string())
    }
}
