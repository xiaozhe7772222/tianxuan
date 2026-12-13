//! Legacy HarnessBlobStore decisions, with no I/O or path authority.
//! Callers retain private-directory confinement, symlink, collision, quota and transaction checks.
use std::borrow::Cow;

pub const PREFIX: &str = "@@TIANXUAN_BLOB@@:";
pub const DIRECTORY: &str = "harness_blobs";
pub const INLINE_BELOW_UTF16_UNITS: usize = 48 * 1024;

/// Kotlin/JVM String.length counts UTF-16 code units, not bytes or Unicode scalars.
/// Stop as soon as the threshold is reached, even for much larger payloads.
pub fn requires_blob(payload: &str) -> bool {
    payload.len() >= INLINE_BELOW_UTF16_UNITS
        && payload
            .encode_utf16()
            .nth(INLINE_BELOW_UTF16_UNITS - 1)
            .is_some()
}

fn sanitize(id: &str) -> String {
    id.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// A legacy file **candidate**, never proof that this row owns a file at that location.
/// Sanitization is many-to-one. Even a name that itself needs no changes can collide.
pub struct Candidate {
    relative: String,
    changed: bool,
}

impl Candidate {
    pub fn relative(&self) -> &str {
        &self.relative
    }
    pub fn ids_were_normalized(&self) -> bool {
        self.changed
    }

    fn for_row(session_id: &str, entry_id: &str) -> Option<Self> {
        let session = sanitize(session_id);
        let entry = sanitize(entry_id);
        // Refuse ambiguous directory components rather than producing a usable unsafe name.
        if matches!(session.as_str(), "" | "." | "..") || entry.is_empty() {
            return None;
        }
        let changed = session_id != session || entry_id != entry;
        Some(Self {
            relative: format!("{DIRECTORY}/{session}/{entry}.json"),
            changed,
        })
    }
}

pub enum Placement {
    Inline,
    ExternalCandidate(Candidate),
    /// No target is offered. Preserve the payload and surface a reviewable host error.
    InvalidIdentifiers,
}

pub struct WritePlan<'a> {
    original: &'a str,
    placement: Placement,
}

impl<'a> WritePlan<'a> {
    pub fn for_row(session_id: &str, entry_id: &str, payload: &'a str) -> Self {
        let placement = if !requires_blob(payload) {
            Placement::Inline
        } else {
            match Candidate::for_row(session_id, entry_id) {
                Some(c) => Placement::ExternalCandidate(c),
                None => Placement::InvalidIdentifiers,
            }
        };
        Self {
            original: payload,
            placement,
        }
    }

    pub fn placement(&self) -> &Placement {
        &self.placement
    }

    /// Use a pointer only after the host confirms the corresponding UTF-8 write.
    /// On write failure the legacy store keeps the entire inline payload, not a partial file.
    pub fn value_after_host_write(self, confirmed: bool) -> Cow<'a, str> {
        match self.placement {
            Placement::ExternalCandidate(c) if confirmed => {
                Cow::Owned(format!("{PREFIX}{}", c.relative))
            }
            _ => Cow::Borrowed(self.original),
        }
    }
}

pub enum Lookup {
    Inline,
    ExternalCandidate(Candidate),
    /// Hardening beyond the old prefix-only reader. Do not dereference a foreign or
    /// malformed pointer. Keep its original value available for manual recovery.
    UnverifiedPointer,
}

pub struct ReadPlan<'a> {
    original: &'a str,
    lookup: Lookup,
}

impl<'a> ReadPlan<'a> {
    pub fn for_row(session_id: &str, entry_id: &str, value: &'a str) -> Self {
        let lookup = match value.strip_prefix(PREFIX) {
            None => Lookup::Inline,
            Some(relative) => match Candidate::for_row(session_id, entry_id) {
                Some(c) if c.relative == relative => Lookup::ExternalCandidate(c),
                _ => Lookup::UnverifiedPointer,
            },
        };
        Self {
            original: value,
            lookup,
        }
    }

    pub fn lookup(&self) -> &Lookup {
        &self.lookup
    }

    /// Pass None for a missing, unreadable or unverified file. The legacy fallback returns
    /// the unchanged pointer. Check the lookup and host status before treating it as JSON.
    pub fn legacy_value(self, verified_text: Option<&'a str>) -> &'a str {
        match self.lookup {
            Lookup::ExternalCandidate(_) => verified_text.unwrap_or(self.original),
            _ => self.original,
        }
    }
}
