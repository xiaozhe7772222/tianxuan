use super::{
    DecodeError, IncrementalUtf8Decoder, PtyReadinessTracker, ReadinessConfig, ReadinessSnapshot,
    SessionStatus, TerminalSanitizer, WaitReason,
};
use crate::shell::{TerminalOutput, TerminalStream};

pub const NATIVE_READ_BYTES: usize = 8192;
/// Original channel budget, in events. The host owns the bounded queue and backpressure.
pub const NATIVE_OUTPUT_CAPACITY: usize = 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NativeRead {
    NoOutput,
    Output(TerminalOutput),
    /// Optional final text must be delivered before the host closes the output queue.
    EndOfStream(Option<TerminalOutput>),
}

/// Text-only native PTY read path. Not the user-facing Termux VT emulator,
/// the script fallback, a binary transport, or a process/descriptor owner.
pub struct NativePtyTextReader {
    decoder: IncrementalUtf8Decoder,
    sanitizer: TerminalSanitizer,
    readiness: PtyReadinessTracker,
    ended: bool,
}

impl NativePtyTextReader {
    pub fn new(config: ReadinessConfig, now_ms: i64) -> Self {
        Self {
            decoder: IncrementalUtf8Decoder::new(NATIVE_READ_BYTES)
                .expect("fixed native PTY buffer fits the Android capacity"),
            sanitizer: TerminalSanitizer::default(),
            readiness: PtyReadinessTracker::new(config, now_ms),
            ended: false,
        }
    }

    /// Accept the original JNI readFd result: negative ends the stream, zero
    /// means no new bytes, positive is the length of the valid buffer prefix.
    pub fn read_result(
        &mut self,
        buffer: &[u8],
        count: i32,
        now_ms: i64,
    ) -> Result<NativeRead, DecodeError> {
        if self.ended {
            return Err(DecodeError::AlreadyFinished);
        }
        if count < 0 {
            return self.finish();
        }
        if count == 0 {
            return Ok(NativeRead::NoOutput);
        }
        let length = count as usize;
        if length > NATIVE_READ_BYTES {
            return Err(DecodeError::LengthOutOfRange);
        }
        let text = self.decoder.decode(buffer, length)?;
        if text.is_empty() {
            return Ok(NativeRead::NoOutput);
        }
        let clean = self.sanitizer.push(&text);
        // A marker-only packet still changes readiness, even if it has no display text.
        self.readiness.on_data(&clean, now_ms);
        Ok(match stdout(clean.text) {
            Some(frame) => NativeRead::Output(frame),
            None => NativeRead::NoOutput,
        })
    }

    /// Also usable by the host when a closed descriptor is reported as EOF.
    /// The descriptor, process reaping and queue close remain host responsibilities.
    pub fn finish(&mut self) -> Result<NativeRead, DecodeError> {
        if self.ended {
            return Err(DecodeError::AlreadyFinished);
        }
        let decoder_tail = self.decoder.finish()?;
        // Unlike the old read loop, also account for a pending lone CR at EOF.
        let mut last = self.sanitizer.flush();
        last.push_str(&decoder_tail);
        self.ended = true;
        Ok(NativeRead::EndOfStream(stdout(last)))
    }

    /// The original native caller supplies no foreground probe and assumes
    /// scrollback. EOF is not proof that the process exited: status comes from the host.
    pub fn readiness_state(&mut self, status: SessionStatus, now_ms: i64) -> Option<WaitReason> {
        self.readiness.poll(None, true, status, now_ms)
    }

    pub fn reset_readiness(&mut self, now_ms: i64) {
        self.readiness.reset(now_ms);
    }

    pub fn snapshot(&self) -> ReadinessSnapshot {
        self.readiness.snapshot()
    }
}

fn stdout(text: String) -> Option<TerminalOutput> {
    (!text.is_empty()).then_some(TerminalOutput {
        stream: TerminalStream::Stdout,
        text,
    })
}
