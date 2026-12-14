//! Compact JSON for the one read-only capability, not a signed device attestation.
//! Revisit the encoder if registration ceases to be restricted to ASCII identifiers.
use super::{Denied, Missing, ReleaseSource, Report, BACKEND, CAPABILITY};

pub const RECEIPT_SCHEMA: &str = "tianxuan.registered_chroot_read.v1";
pub const MAX_RECEIPT_BYTES: usize = 640;

impl Report<'_> {
    pub fn reason(self) -> Option<&'static str> {
        Some(match self {
            Self::Supported(_) => return None,
            Self::Missing(reason) => match reason {
                Missing::Registration => "registration",
                Missing::DirectoryHandle => "directory_handle",
                Missing::ReleaseHandle => "release_handle",
                Missing::ReleaseId => "release_id",
            },
            Self::Denied(reason) => match reason {
                Denied::NotAuthorized => "not_authorized",
                Denied::WrongBackend => "wrong_backend",
                Denied::DifferentRegistration => "different_registration",
                Denied::AuthorizationChanged => "authorization_changed",
                Denied::WrongDirectory => "wrong_directory",
                Denied::WrongReleaseFile => "wrong_release_file",
                Denied::MetadataUnavailable => "metadata_unavailable",
                Denied::Oversized => "oversized",
                Denied::Unreadable => "unreadable",
                Denied::ChangedDuringRead => "changed_during_read",
                Denied::MalformedRelease => "malformed_release",
                Denied::UnexpectedReleaseId => "unexpected_release_id",
            },
        })
    }

    /// A value for a trusted local consumer. It does not authorize execution.
    /// No raw os-release, paths, timestamps, keys or descriptions are serialized.
    /// Device and inode use strings to avoid JavaScript's integer precision loss.
    pub fn receipt_json(self) -> String {
        let status = self.status();
        let result = match self {
            Self::Supported(registration) => {
                let source = match registration.source() {
                    ReleaseSource::Etc => "etc",
                    ReleaseSource::UsrLib => "usr_lib",
                };
                let rootfs = registration.rootfs();
                let release = registration.release();
                // All variable-length strings were restricted to [a-z0-9_.-]
                // by Registration::new. There are no arbitrary JSON fragments.
                format!(
                    concat!(
                        r#"{{"schema":"{}","capability":"{}","status":"{}","verifiedBackend":"{}","#,
                        r#""identity":{{"registrationLabel":"{}","distroId":"{}","osId":"{}","#,
                        r#""rootfs":{{"device":"{}","inode":"{}"}},"#,
                        r#""release":{{"source":"{}","device":"{}","inode":"{}"}}}},"reason":null}}"#,
                    ),
                    RECEIPT_SCHEMA,
                    CAPABILITY,
                    status,
                    BACKEND,
                    registration.label(),
                    registration.distro_id(),
                    registration.expected_os_id(),
                    rootfs.device,
                    rootfs.inode,
                    source,
                    release.device,
                    release.inode,
                )
            }
            Self::Missing(_) | Self::Denied(_) => format!(
                concat!(
                    r#"{{"schema":"{}","capability":"{}","status":"{}","#,
                    r#""verifiedBackend":null,"identity":null,"reason":"{}"}}"#,
                ),
                RECEIPT_SCHEMA,
                CAPABILITY,
                status,
                self.reason().expect("non-success has a bounded reason"),
            ),
        };
        debug_assert!(result.len() <= MAX_RECEIPT_BYTES);
        result
    }
}
