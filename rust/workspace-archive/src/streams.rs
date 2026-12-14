//! Stateful checks on counts and already uncompressed bytes, with no I/O.
//! CRC32 detects accidental damage, not malicious replacements or authorship.
//! The caller owns ZIP parsing, cancellation, staging, cleanup and publication.
use crate::entries::{preflight, Entry, Plan, Rejected, MAX_COMPRESSED_BYTES, MAX_TOTAL_BYTES};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StreamError {
    EmptyInput,
    ZeroProgress,
    CompressedLimit,
    UnexpectedMember,
    DeclaredLengthExceeded,
    TotalLimit,
    Truncated,
    CrcMismatch,
    Incomplete,
}

/// A count produced by successfully finishing a compressed input stream.
/// This is not a capability or proof that the host parsed that stream correctly.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CompressedBytes(u64);

impl CompressedBytes {
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// Call record_read for each positive compressed read before staging the data.
/// Rust Read returning zero at EOF should trigger finish, not record_read(0).
#[derive(Default)]
pub struct InputCounter {
    count: u64,
    failure: Option<StreamError>,
}

impl InputCounter {
    pub fn record_read(&mut self, len: usize) -> Result<u64, StreamError> {
        if let Some(err) = self.failure {
            return Err(err);
        }
        let next = self.count.checked_add(len as u64);
        if len == 0 {
            self.failure = Some(StreamError::ZeroProgress);
            return Err(StreamError::ZeroProgress);
        }
        let Some(total) = next.filter(|&n| n <= MAX_COMPRESSED_BYTES) else {
            self.failure = Some(StreamError::CompressedLimit);
            return Err(StreamError::CompressedLimit);
        };
        self.count = total;
        Ok(total)
    }

    pub fn finish(self) -> Result<CompressedBytes, StreamError> {
        if let Some(err) = self.failure {
            return Err(err);
        }
        if self.count == 0 {
            return Err(StreamError::EmptyInput);
        }
        Ok(CompressedBytes(self.count))
    }
}

/// Verify every non-directory member in central-directory order, including files
/// filtered out during wrapper selection. Do not reuse a verifier after a failed read.
/// The first error is sticky; no plan can be returned afterwards.
#[must_use = "finish verification before considering a plan for publication"]
pub struct Verifier<'a> {
    entries: &'a [Entry<'a>],
    plan: Plan,
    index: usize,
    complete: u64,
    current: u64,
    crc: u32,
    failure: Option<StreamError>,
}

impl<'a> Verifier<'a> {
    pub fn new(
        file_name: &str,
        compressed: CompressedBytes,
        comment: Option<&str>,
        entries: &'a [Entry<'a>],
    ) -> Result<Self, Rejected> {
        let plan = preflight(file_name, compressed.get(), comment, entries)?;
        let mut verifier = Self {
            entries,
            plan,
            index: 0,
            complete: 0,
            current: 0,
            crc: u32::MAX,
            failure: None,
        };
        verifier.skip_directories();
        Ok(verifier)
    }

    /// Use the index to select the matching ZIP entry, never its raw path as a destination.
    /// Even if this returns None, the host must call finish and check the result.
    pub fn next_file(&self) -> Option<usize> {
        (self.failure.is_none() && self.index < self.entries.len()).then_some(self.index)
    }

    /// Total length of files whose CRC and final size have already passed.
    pub const fn verified_bytes(&self) -> u64 {
        self.complete
    }

    /// Validate a positive uncompressed read before staging. Returns the progress count:
    /// finalized bytes plus bytes read so far from this file, not a completion signal.
    pub fn push(&mut self, index: usize, block: &[u8]) -> Result<u64, StreamError> {
        let entry = self.check_index(index)?;
        let next = match next_length(self.current, block.len(), entry.size as u64, self.complete) {
            Ok(n) => n,
            Err(err) => return self.fail(err),
        };
        self.crc = update_crc(self.crc, block);
        self.current = next;
        Ok(self.complete + self.current)
    }

    /// Signal EOF for the current member. Empty files still require this call and a zero CRC.
    pub fn end_file(&mut self, index: usize) -> Result<(), StreamError> {
        let entry = self.check_index(index)?;
        if self.current != entry.size as u64 {
            return self.fail(StreamError::Truncated);
        }
        if i64::from(!self.crc) != entry.crc {
            return self.fail(StreamError::CrcMismatch);
        }
        self.complete += self.current;
        self.current = 0;
        self.crc = u32::MAX;
        self.index += 1;
        self.skip_directories();
        Ok(())
    }

    /// Return a checked layout only after the last required file ends. This does not
    /// certify the ZIP structure, path containment, filesystem state or caller permissions.
    pub fn finish(self) -> Result<Plan, StreamError> {
        if let Some(err) = self.failure {
            return Err(err);
        }
        if self.index != self.entries.len() || self.complete != self.plan.declared_total {
            return Err(StreamError::Incomplete);
        }
        Ok(self.plan)
    }

    fn skip_directories(&mut self) {
        while self
            .plan
            .members
            .get(self.index)
            .is_some_and(|e| e.is_directory)
        {
            self.index += 1;
        }
    }

    fn check_index(&mut self, index: usize) -> Result<Entry<'a>, StreamError> {
        if let Some(err) = self.failure {
            return Err(err);
        }
        if self.index != index || index >= self.entries.len() {
            return self.fail(StreamError::UnexpectedMember);
        }
        // preflight established nonnegative size, bounded length and a u32 CRC.
        Ok(self.entries[index])
    }

    fn fail<T>(&mut self, err: StreamError) -> Result<T, StreamError> {
        self.failure = Some(err);
        Err(err)
    }
}

fn next_length(current: u64, len: usize, declared: u64, complete: u64) -> Result<u64, StreamError> {
    if len == 0 {
        return Err(StreamError::ZeroProgress);
    }
    let next = current
        .checked_add(len as u64)
        .filter(|&n| n <= declared)
        .ok_or(StreamError::DeclaredLengthExceeded)?;
    if complete
        .checked_add(next)
        .is_none_or(|n| n > MAX_TOTAL_BYTES)
    {
        return Err(StreamError::TotalLimit);
    }
    Ok(next)
}

// Reflected ZIP CRC-32 (IEEE), not CRC-32C. The initial and final XORs are all ones.
const CRC_TABLE: [u32; 256] = {
    let mut table = [0; 256];
    let mut i = 0;
    while i < table.len() {
        let mut x = i as u32;
        let mut bit = 0;
        while bit < 8 {
            x = if x & 1 == 0 {
                x >> 1
            } else {
                (x >> 1) ^ 0xedb88320
            };
            bit += 1;
        }
        table[i] = x;
        i += 1;
    }
    table
};

fn update_crc(mut crc: u32, block: &[u8]) -> u32 {
    for &byte in block {
        let idx = ((crc ^ u32::from(byte)) & 0xff) as usize;
        crc = CRC_TABLE[idx] ^ (crc >> 8);
    }
    crc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_are_inclusive_and_cannot_wrap_before_comparison() {
        assert_eq!(next_length(3, 1, 4, MAX_TOTAL_BYTES - 4), Ok(4));
        assert_eq!(
            next_length(3, 1, 4, MAX_TOTAL_BYTES - 3),
            Err(StreamError::TotalLimit)
        );
        assert_eq!(
            next_length(3, 1, 3, 0),
            Err(StreamError::DeclaredLengthExceeded)
        );
        assert_eq!(
            next_length(u64::MAX, 1, u64::MAX, 0),
            Err(StreamError::DeclaredLengthExceeded)
        );
        assert_eq!(next_length(0, 1, 1, u64::MAX), Err(StreamError::TotalLimit));
    }

    #[test]
    fn ieee_standard_check_value() {
        assert_eq!(!update_crc(u32::MAX, b"123456789"), 0xcbf43926);
        assert_eq!(!update_crc(u32::MAX, b""), 0);
    }
}
