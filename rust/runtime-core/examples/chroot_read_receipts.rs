//! Synthetic wire fixtures only. No registration, device, file or runtime is probed.
use std::num::NonZeroU64;
use tianxuan_runtime_core::chroot_probe::{
    Denied, Missing, ObjectId, Registration, ReleaseSource, Report,
};

pub fn synthetic_reports() -> [Report<'static>; 17] {
    let registration = Registration::new(
        "synthetic-registered",
        "opensuse",
        "opensuse-tumbleweed",
        ObjectId {
            device: u64::MAX,
            inode: NonZeroU64::new(9_007_199_254_740_993).unwrap(),
        },
        ReleaseSource::UsrLib,
        ObjectId {
            device: 0,
            inode: NonZeroU64::MAX,
        },
    )
    .unwrap();
    [
        Report::Supported(registration),
        Report::Missing(Missing::Registration),
        Report::Missing(Missing::DirectoryHandle),
        Report::Missing(Missing::ReleaseHandle),
        Report::Missing(Missing::ReleaseId),
        Report::Denied(Denied::NotAuthorized),
        Report::Denied(Denied::WrongBackend),
        Report::Denied(Denied::DifferentRegistration),
        Report::Denied(Denied::AuthorizationChanged),
        Report::Denied(Denied::WrongDirectory),
        Report::Denied(Denied::WrongReleaseFile),
        Report::Denied(Denied::MetadataUnavailable),
        Report::Denied(Denied::Oversized),
        Report::Denied(Denied::Unreadable),
        Report::Denied(Denied::ChangedDuringRead),
        Report::Denied(Denied::MalformedRelease),
        Report::Denied(Denied::UnexpectedReleaseId),
    ]
}

#[cfg(not(test))]
fn main() {
    for report in synthetic_reports() {
        println!("{}", report.receipt_json());
    }
}
