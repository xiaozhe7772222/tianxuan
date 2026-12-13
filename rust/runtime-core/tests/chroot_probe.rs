#![cfg(unix)]
use std::fs::File;
use std::io::{Seek, SeekFrom};
use std::num::NonZeroU64;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use tianxuan_runtime_core::chroot_probe::{
    probe, Access, Denied, HandleError, Handles, Missing, ObjectId, Registration, ReleaseSource,
    Report, BACKEND, CAPABILITY,
};

fn identity(file: &File) -> ObjectId {
    let metadata = file.metadata().unwrap();
    ObjectId {
        device: metadata.dev(),
        inode: NonZeroU64::new(metadata.ino()).unwrap(),
    }
}

fn fixture() -> (File, File, Registration<'static>) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/chroot");
    let root = File::open(&dir).unwrap();
    let release = File::open(dir.join("etc/os-release")).unwrap();
    let registration = Registration::new(
        "test-001",
        "ubuntu",
        "ubuntu",
        identity(&root),
        ReleaseSource::Etc,
        identity(&release),
    )
    .unwrap();
    (root, release, registration)
}

fn granted(r: Registration) -> Access {
    Access::RegisteredChrootRead {
        registration: r,
        epoch: NonZeroU64::MIN,
    }
}

#[test]
fn real_read_only_fixture_handles_match_and_the_cursor_never_moves() {
    let (root, mut release, r) = fixture();
    release.seek(SeekFrom::Start(5)).unwrap();
    let mut checks = 0;
    let result = probe(
        Some(r),
        || {
            checks += 1;
            granted(r)
        },
        || {
            Ok(Handles {
                directory: &root,
                os_release: &release,
            })
        },
    );
    assert_eq!(checks, 3);
    assert_eq!(result, Report::Supported(r));
    assert_eq!(result.status(), "supported");
    assert_eq!(result.verified_backend(), Some(BACKEND));
    assert_eq!(BACKEND, "registered_chroot");
    assert_eq!(CAPABILITY, "read_registered_os_release_id");
    assert_eq!(r.rootfs(), identity(&root));
    assert_eq!(r.release(), identity(&release));
    assert_eq!(release.stream_position().unwrap(), 5);
    assert!(!format!("{result:?}").contains("IGNORED_FIXTURE_VALUE"));
}

#[test]
fn no_registration_never_requests_authority_or_handles() {
    let result = probe(
        None,
        || panic!("no authority lookup"),
        || panic!("no handle lookup"),
    );
    assert_eq!(result, Report::Missing(Missing::Registration));
    assert_eq!(result.verified_backend(), None);
    assert_eq!(result.status(), "missing");
}

#[test]
fn checking_denied_revoked_and_other_backend_never_request_handles() {
    let (_, _, r) = fixture();
    for access in [
        Access::Checking,
        Access::Denied,
        Access::Revoked,
        Access::OtherBackend,
    ] {
        let result = probe(Some(r), || access, || panic!("must not acquire handles"));
        assert_eq!(
            result,
            Report::Denied(if access == Access::OtherBackend {
                Denied::WrongBackend
            } else {
                Denied::NotAuthorized
            })
        );
        assert_eq!(result.status(), "denied");
        assert_eq!(result.verified_backend(), None);
    }
}

#[test]
fn wrong_registered_subject_does_not_acquire_handles() {
    let (_, _, r) = fixture();
    let other = Registration::new(
        "test-002",
        "ubuntu",
        "ubuntu",
        r.rootfs(),
        r.source(),
        r.release(),
    )
    .unwrap();
    let result = probe(
        Some(r),
        || granted(other),
        || panic!("different registration"),
    );
    assert_eq!(result, Report::Denied(Denied::DifferentRegistration));
}

#[test]
fn missing_descriptors_are_distinct_from_denied_access() {
    let (_, _, r) = fixture();
    for (err, expected) in [
        (
            HandleError::MissingDirectory,
            Report::Missing(Missing::DirectoryHandle),
        ),
        (
            HandleError::MissingRelease,
            Report::Missing(Missing::ReleaseHandle),
        ),
        (HandleError::Denied, Report::Denied(Denied::NotAuthorized)),
    ] {
        assert_eq!(probe(Some(r), || granted(r), || Err(err)), expected);
    }
}

#[test]
fn both_device_and_inode_must_match_the_authorized_registration() {
    let (root, release, r) = fixture();
    let changed = |raw: ObjectId, device: bool| {
        if device {
            ObjectId {
                device: raw.device.wrapping_add(1),
                ..raw
            }
        } else {
            ObjectId {
                inode: if raw.inode == NonZeroU64::MIN {
                    NonZeroU64::MAX
                } else {
                    NonZeroU64::MIN
                },
                ..raw
            }
        }
    };
    for change_device in [false, true] {
        for change_root in [false, true] {
            let altered = Registration::new(
                r.label(),
                r.distro_id(),
                r.expected_os_id(),
                if change_root {
                    changed(r.rootfs(), change_device)
                } else {
                    r.rootfs()
                },
                r.source(),
                if change_root {
                    r.release()
                } else {
                    changed(r.release(), change_device)
                },
            )
            .unwrap();
            let result = probe(
                Some(altered),
                || granted(altered),
                || {
                    Ok(Handles {
                        directory: &root,
                        os_release: &release,
                    })
                },
            );
            assert_eq!(
                result,
                Report::Denied(if change_root {
                    Denied::WrongDirectory
                } else {
                    Denied::WrongReleaseFile
                })
            );
        }
    }
}

#[test]
fn type_mismatch_fails_even_when_object_numbers_match() {
    let (root, release, r) = fixture();
    let swapped = Registration::new(
        r.label(),
        r.distro_id(),
        r.expected_os_id(),
        r.release(),
        r.source(),
        r.rootfs(),
    )
    .unwrap();
    assert_eq!(
        probe(
            Some(swapped),
            || granted(swapped),
            || Ok(Handles {
                directory: &release,
                os_release: &root
            })
        ),
        Report::Denied(Denied::WrongDirectory)
    );
    let subdir =
        File::open(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/chroot/etc"))
            .unwrap();
    let invalid = Registration::new(
        r.label(),
        r.distro_id(),
        r.expected_os_id(),
        r.rootfs(),
        r.source(),
        identity(&subdir),
    )
    .unwrap();
    assert_eq!(
        probe(
            Some(invalid),
            || granted(invalid),
            || Ok(Handles {
                directory: &root,
                os_release: &subdir
            })
        ),
        Report::Denied(Denied::WrongReleaseFile)
    );
}

#[test]
fn revocation_or_new_grant_before_or_after_read_cannot_publish_a_match() {
    let (root, release, r) = fixture();
    for changed_at in [2, 3] {
        for changed in [
            Access::Revoked,
            Access::OtherBackend,
            Access::RegisteredChrootRead {
                registration: r,
                epoch: NonZeroU64::MAX,
            },
        ] {
            let mut n = 0;
            let result = probe(
                Some(r),
                || {
                    n += 1;
                    if n == changed_at {
                        changed
                    } else {
                        granted(r)
                    }
                },
                || {
                    Ok(Handles {
                        directory: &root,
                        os_release: &release,
                    })
                },
            );
            assert_eq!(n, changed_at);
            assert_eq!(result, Report::Denied(Denied::AuthorizationChanged));
            assert_eq!(result.verified_backend(), None);
        }
    }
}

#[test]
fn selected_registration_never_falls_back_to_another_valid_installation() {
    // The upstream health test registers Ubuntu plus Alpine. This test reads
    // synthetic os-release files only, never a shell, loader or workspace.
    let (ubuntu_root, ubuntu_release, ubuntu) = fixture();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/chroot-alpine");
    let alpine_root = File::open(&dir).unwrap();
    let alpine_release = File::open(dir.join("etc/os-release")).unwrap();
    let alpine = Registration::new(
        "test-002",
        "alpine",
        "alpine",
        identity(&alpine_root),
        ReleaseSource::Etc,
        identity(&alpine_release),
    )
    .unwrap();
    for (selected, root, release, other_root, other_release) in [
        (
            ubuntu,
            &ubuntu_root,
            &ubuntu_release,
            &alpine_root,
            &alpine_release,
        ),
        (
            alpine,
            &alpine_root,
            &alpine_release,
            &ubuntu_root,
            &ubuntu_release,
        ),
    ] {
        let inspect = |directory: &File, os_release: &File| {
            probe(
                Some(selected),
                || granted(selected),
                || {
                    Ok(Handles {
                        directory,
                        os_release,
                    })
                },
            )
        };
        assert_eq!(inspect(root, release), Report::Supported(selected));
        assert_eq!(
            inspect(other_root, other_release),
            Report::Denied(Denied::WrongDirectory)
        );
        assert_eq!(
            inspect(root, other_release),
            Report::Denied(Denied::WrongReleaseFile)
        );
        assert_eq!(
            probe(
                Some(selected),
                || granted(selected),
                || Err(HandleError::MissingRelease)
            ),
            Report::Missing(Missing::ReleaseHandle)
        );
    }
}
