//! Narrow, read-only identity check for a registered chroot. Inputs come from
//! the trusted Android owner, never from a script, command line or untrusted UI.
//! No path lookup, traversal, registration mutation, shell commands or escalation.
//! A match proves only that this registered metadata was readable at probe time.

use std::num::NonZeroU64;

pub const MAX_OS_RELEASE_BYTES: usize = 8 * 1024;
pub const BACKEND: &str = "registered_chroot";
pub const CAPABILITY: &str = "read_registered_os_release_id";

/// Identity of an already-open object during the lifetime of a registration.
/// Not a permanent fingerprint, a path, or permission to open it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ObjectId {
    pub device: u64,
    pub inode: NonZeroU64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReleaseSource {
    Etc,
    UsrLib,
}

/// Stable labels plus the two exact objects attested by the trusted registrar.
/// The TianXuan distribution key and the guest ID need not be the same string.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Registration<'a> {
    label: &'a str,
    distro_id: &'a str,
    expected_os_id: &'a str,
    rootfs: ObjectId,
    release: ObjectId,
    source: ReleaseSource,
}

fn valid_id(value: &str, max: usize, allow_dot: bool) -> bool {
    let simple = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    value.len() <= max
        && value.as_bytes().first().is_some_and(|b| simple(*b))
        && value
            .bytes()
            .all(|b| simple(b) || matches!(b, b'_' | b'-') || (allow_dot && b == b'.'))
}

impl<'a> Registration<'a> {
    /// The caller must have already validated the registered guest-relative
    /// location and containment. This constructor is not an authorization check.
    pub fn new(
        label: &'a str,
        distro_id: &'a str,
        expected_os_id: &'a str,
        rootfs: ObjectId,
        source: ReleaseSource,
        release: ObjectId,
    ) -> Option<Self> {
        (valid_id(label, 64, false)
            && valid_id(distro_id, 32, false)
            && valid_id(expected_os_id, 64, true)
            && rootfs != release)
            .then_some(Self {
                label,
                distro_id,
                expected_os_id,
                rootfs,
                release,
                source,
            })
    }

    pub fn label(self) -> &'a str {
        self.label
    }
    pub fn distro_id(self) -> &'a str {
        self.distro_id
    }
    pub fn expected_os_id(self) -> &'a str {
        self.expected_os_id
    }
    pub fn rootfs(self) -> ObjectId {
        self.rootfs
    }
    pub fn release(self) -> ObjectId {
        self.release
    }
    pub fn source(self) -> ReleaseSource {
        self.source
    }
}

/// Only a current, explicitly scoped grant from the host can authorize a read.
/// The host must advance the epoch on any registration or authorization change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access<'a> {
    Checking,
    Denied,
    Revoked,
    OtherBackend,
    RegisteredChrootRead {
        registration: Registration<'a>,
        epoch: NonZeroU64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Missing {
    Registration,
    DirectoryHandle,
    ReleaseHandle,
    ReleaseId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Denied {
    NotAuthorized,
    WrongBackend,
    DifferentRegistration,
    AuthorizationChanged,
    WrongDirectory,
    WrongReleaseFile,
    MetadataUnavailable,
    Oversized,
    Unreadable,
    ChangedDuringRead,
    MalformedRelease,
    UnexpectedReleaseId,
}

/// This is not RuntimeHealth.isHealthy. Every other capability is unprobed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Report<'a> {
    Supported(Registration<'a>),
    Missing(Missing),
    Denied(Denied),
}

impl Report<'_> {
    /// This identifies the registered source, not an active execution context.
    pub fn verified_backend(self) -> Option<&'static str> {
        matches!(self, Self::Supported(_)).then_some(BACKEND)
    }

    pub fn status(self) -> &'static str {
        match self {
            Self::Supported(_) => "supported",
            Self::Missing(_) => "missing",
            Self::Denied(_) => "denied",
        }
    }
}

/// Fail closed on ambiguous or malformed ID assignments; never interpret shell
/// expansions, run a parser supplied by the guest, or return arbitrary contents.
fn verify_release<'a>(registration: Registration<'a>, data: &[u8]) -> Report<'a> {
    if data.len() > MAX_OS_RELEASE_BYTES {
        return Report::Denied(Denied::Oversized);
    }
    let Ok(text) = std::str::from_utf8(data) else {
        return Report::Denied(Denied::MalformedRelease);
    };
    if text.contains('\0') {
        return Report::Denied(Denied::MalformedRelease);
    }
    let mut found = None;
    for raw in text.lines() {
        let line = raw.trim_ascii();
        let Some(suffix) = line.strip_prefix("ID") else {
            continue;
        };
        if suffix.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_') {
            continue;
        }
        let Some(value) = suffix.strip_prefix('=') else {
            return Report::Denied(Denied::MalformedRelease);
        };
        let value = match value.as_bytes() {
            [b'"', .., b'"'] | [b'\'', .., b'\''] => &value[1..value.len() - 1],
            _ => value,
        };
        if found.is_some() || !valid_id(value, 64, true) {
            return Report::Denied(Denied::MalformedRelease);
        }
        found = Some(value);
    }
    match found {
        None => Report::Missing(Missing::ReleaseId),
        Some(id) if id == registration.expected_os_id => Report::Supported(registration),
        Some(_) => Report::Denied(Denied::UnexpectedReleaseId),
    }
}

#[cfg(unix)]
mod unix {
    use super::*;
    use crate::registered_target::Revision;
    use std::fs::{File, Metadata};
    use std::os::unix::fs::{FileExt, MetadataExt};

    /// Borrowed only. Both handles must already be approved and open read-only.
    /// The owner keeps them live for the entire probe and vouches that the
    /// release object belongs to the selected directory and ReleaseSource.
    pub struct Handles<'a> {
        pub directory: &'a File,
        pub os_release: &'a File,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum HandleError {
        MissingDirectory,
        MissingRelease,
        Denied,
    }

    pub(super) fn object_id(meta: &Metadata) -> Option<ObjectId> {
        Some(ObjectId {
            device: meta.dev(),
            inode: NonZeroU64::new(meta.ino())?,
        })
    }

    pub(super) fn revision(meta: &Metadata) -> Revision {
        Revision {
            bytes: meta.len(),
            modified: (meta.mtime(), meta.mtime_nsec()),
            changed: (meta.ctime(), meta.ctime_nsec()),
        }
    }

    fn matches(meta: &Metadata, expected: ObjectId) -> bool {
        meta.nlink() > 0 && object_id(meta) == Some(expected)
    }

    // Internal to the metadata probes. Only call after checking this exact
    // borrowed file and its revision. Never loop or change the shared cursor.
    pub(super) fn read_once<'b>(
        file: &File,
        length: u64,
        data: &'b mut [u8; MAX_OS_RELEASE_BYTES],
    ) -> Result<&'b [u8], Denied> {
        let length = usize::try_from(length).map_err(|_| Denied::Oversized)?;
        let buf = data.get_mut(..length).ok_or(Denied::Oversized)?;
        match file.read_at(buf, 0) {
            Ok(n) if n == length => Ok(buf),
            _ => Err(Denied::Unreadable),
        }
    }

    fn inspect<'a>(registration: Registration<'a>, handles: Handles<'_>) -> Report<'a> {
        let Ok(dir) = handles.directory.metadata() else {
            return Report::Denied(Denied::MetadataUnavailable);
        };
        if !dir.is_dir() || !matches(&dir, registration.rootfs) {
            return Report::Denied(Denied::WrongDirectory);
        }
        let file = handles.os_release;
        let Ok(before) = file.metadata() else {
            return Report::Denied(Denied::MetadataUnavailable);
        };
        if !before.is_file() || !matches(&before, registration.release) {
            return Report::Denied(Denied::WrongReleaseFile);
        }
        let mut data = [0u8; MAX_OS_RELEASE_BYTES];
        let bytes = match read_once(file, before.len(), &mut data) {
            Ok(bytes) => bytes,
            Err(why) => return Report::Denied(why),
        };
        let Ok(after) = file.metadata() else {
            return Report::Denied(Denied::MetadataUnavailable);
        };
        let Ok(directory_after) = handles.directory.metadata() else {
            return Report::Denied(Denied::MetadataUnavailable);
        };
        if !matches(&directory_after, registration.rootfs)
            || !matches(&after, registration.release)
            || revision(&before) != revision(&after)
        {
            return Report::Denied(Denied::ChangedDuringRead);
        }
        verify_release(registration, bytes)
    }

    /// Host callback returns current authority (not a cached preference). It is
    /// checked before handles are requested, before reading, and before reporting.
    /// A changed grant supersedes even a successful read. Neither callbacks nor
    /// this report are an authorization API for any other kind of operation.
    pub fn probe<'a, 'files>(
        registration: Option<Registration<'a>>,
        mut authority: impl FnMut() -> Access<'a>,
        handles: impl FnOnce() -> Result<Handles<'files>, HandleError>,
    ) -> Report<'a> {
        let Some(registration) = registration else {
            return Report::Missing(Missing::Registration);
        };
        let grant = authority();
        match grant {
            Access::RegisteredChrootRead {
                registration: selected,
                ..
            } if selected == registration => {}
            Access::RegisteredChrootRead { .. } => {
                return Report::Denied(Denied::DifferentRegistration)
            }
            Access::OtherBackend => return Report::Denied(Denied::WrongBackend),
            _ => return Report::Denied(Denied::NotAuthorized),
        }
        let supplied = handles();
        if authority() != grant {
            return Report::Denied(Denied::AuthorizationChanged);
        }
        let result = match supplied {
            Ok(pair) => inspect(registration, pair),
            Err(HandleError::MissingDirectory) => Report::Missing(Missing::DirectoryHandle),
            Err(HandleError::MissingRelease) => Report::Missing(Missing::ReleaseHandle),
            Err(HandleError::Denied) => Report::Denied(Denied::NotAuthorized),
        };
        if authority() != grant {
            return Report::Denied(Denied::AuthorizationChanged);
        }
        result
    }
}

#[cfg(unix)]
pub use unix::{probe, HandleError, Handles};

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Registration<'static> {
        Registration::new(
            "fixture-01",
            "ubuntu",
            "ubuntu",
            ObjectId {
                device: 1,
                inode: NonZeroU64::MIN,
            },
            ReleaseSource::Etc,
            ObjectId {
                device: 2,
                inode: NonZeroU64::MIN,
            },
        )
        .unwrap()
    }

    #[test]
    fn exact_plain_and_quoted_ids_only() {
        let r = fixture();
        for data in [
            "ID=ubuntu",
            "ID=\"ubuntu\"\n",
            "ID='ubuntu'\r\n",
            "ID_LIKE=debian\n#ID=debian\nID=ubuntu\n",
        ] {
            assert_eq!(verify_release(r, data.as_bytes()), Report::Supported(r));
        }
        assert_eq!(
            verify_release(r, b"ID=debian"),
            Report::Denied(Denied::UnexpectedReleaseId)
        );
        assert_eq!(
            verify_release(r, b"ID_LIKE=ubuntu\n"),
            Report::Missing(Missing::ReleaseId)
        );
        assert_eq!(verify_release(r, b""), Report::Missing(Missing::ReleaseId));
    }

    #[test]
    fn malformed_ambiguous_or_nonliteral_input_is_rejected() {
        let r = fixture();
        for data in [
            "ID=",
            "ID=ubuntu\nID=ubuntu",
            "ID=ubuntu\nID=debian",
            "ID =ubuntu",
            "ID=ubuntu #comment",
            "ID=\"$NAME\"",
            "ID='ubuntu\"",
            "ID=ubuntu\0",
            "ID=ubuntu/path",
            "ID=UPPER",
        ] {
            assert_eq!(
                verify_release(r, data.as_bytes()),
                Report::Denied(Denied::MalformedRelease)
            );
        }
        assert_eq!(
            verify_release(r, b"ID=ubuntu\n\xff"),
            Report::Denied(Denied::MalformedRelease)
        );
    }

    #[test]
    fn the_limit_applies_to_the_whole_file_not_only_the_first_id() {
        let r = fixture();
        let mut data = vec![b'x'; MAX_OS_RELEASE_BYTES];
        data[..11].copy_from_slice(b"ID=ubuntu\n#");
        assert_eq!(verify_release(r, &data), Report::Supported(r));
        data.push(b'x');
        assert_eq!(verify_release(r, &data), Report::Denied(Denied::Oversized));
    }

    #[test]
    fn distro_and_registered_guest_id_are_separate_without_alias_guessing() {
        let seed = fixture();
        let r = Registration::new(
            "external-01",
            "opensuse",
            "opensuse-tumbleweed",
            seed.rootfs,
            ReleaseSource::UsrLib,
            seed.release,
        )
        .unwrap();
        assert_eq!(
            verify_release(r, b"ID=opensuse-tumbleweed"),
            Report::Supported(r)
        );
        assert_eq!(
            verify_release(r, b"ID=opensuse"),
            Report::Denied(Denied::UnexpectedReleaseId)
        );
        assert_eq!(r.source(), ReleaseSource::UsrLib);
        assert_eq!(r.label(), "external-01");
        assert_eq!(r.distro_id(), "opensuse");
        assert_eq!(r.expected_os_id(), "opensuse-tumbleweed");
    }

    #[test]
    fn registration_does_not_accept_paths_unknown_formats_or_same_object() {
        let s = fixture();
        for name in [
            "", "/rootfs", ".", "../data", "id:1", "id\n", "a b", "a\0b", "中文",
        ] {
            assert!(Registration::new(name, "a", "b", s.rootfs, s.source, s.release).is_none());
            assert!(Registration::new("a", name, "b", s.rootfs, s.source, s.release).is_none());
            assert!(Registration::new("a", "b", name, s.rootfs, s.source, s.release).is_none());
        }
        assert!(Registration::new("a", "a", "a", s.rootfs, s.source, s.rootfs).is_none());
        assert!(
            Registration::new(&"a".repeat(65), "a", "a", s.rootfs, s.source, s.release).is_none()
        );
        assert!(
            Registration::new("a", &"a".repeat(33), "a", s.rootfs, s.source, s.release).is_none()
        );
        assert!(
            Registration::new("a", "a", &"a".repeat(65), s.rootfs, s.source, s.release).is_none()
        );
    }
}

mod receipt;
pub use receipt::{MAX_RECEIPT_BYTES, RECEIPT_SCHEMA};

/// Transaction-scoped v1 receipts from host-supplied observations only.
pub mod gated_receipt;

/// Synchronous receipt adapter for preselected, borrowed read-only handles.
#[cfg(any(target_os = "linux", target_os = "android"))]
pub mod registered_reader;
