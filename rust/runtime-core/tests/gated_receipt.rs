//! Synthetic observations only. No system probe, path, file handle or device.
#[path = "../examples/chroot_read_receipts.rs"]
mod synthetic;

use std::num::NonZeroU64;
use tianxuan_runtime_core::chroot_probe::{
    gated_receipt::{Error, Gate, Read, Response},
    Access, Denied, Missing, ObjectId, Registration, ReleaseSource, Report, MAX_OS_RELEASE_BYTES,
    MAX_RECEIPT_BYTES,
};
use tianxuan_runtime_core::registered_target::{
    Closed, Fault, Generation, Object, Pair, Revision, Slot, Snapshot, Stop,
};

const GOOD: &[u8] = b"ID=opensuse-tumbleweed\n";
// Exact v1 positive fixture, including distinct distro and guest IDs and full-width object IDs.
const SUPPORTED: &str = concat!(
    r#"{"schema":"tianxuan.registered_chroot_read.v1","capability":"read_registered_os_release_id","#,
    r#""status":"supported","verifiedBackend":"registered_chroot","identity":{"registrationLabel":"synthetic-registered","#,
    r#""distroId":"opensuse","osId":"opensuse-tumbleweed","rootfs":{"device":"18446744073709551615","#,
    r#""inode":"9007199254740993"},"release":{"source":"usr_lib","device":"0","inode":"18446744073709551615"}},"reason":null}"#
);

fn nz(n: u64) -> NonZeroU64 {
    NonZeroU64::new(n).unwrap()
}

fn registered() -> Registration<'static> {
    Registration::new(
        "synthetic-registered",
        "opensuse",
        "opensuse-tumbleweed",
        ObjectId {
            device: u64::MAX,
            inode: nz(9_007_199_254_740_993),
        },
        ReleaseSource::UsrLib,
        ObjectId {
            device: 0,
            inode: NonZeroU64::MAX,
        },
    )
    .unwrap()
}

fn same(object: Object) -> Pair {
    Pair {
        retained: object,
        selected: object,
    }
}

struct Fixture {
    generation: Generation,
    bytes: u64,
}

impl Fixture {
    fn new(bytes: usize) -> Self {
        Self {
            generation: Generation::default(),
            bytes: bytes as u64,
        }
    }
    fn good() -> Self {
        Self::new(GOOD.len())
    }
    fn at(&self, serial: u64) -> Snapshot<'_> {
        let reg = registered();
        Snapshot {
            generation: &self.generation,
            serial: nz(serial),
            selection: Some(reg),
            access: Access::RegisteredChrootRead {
                registration: reg,
                epoch: nz(4),
            },
            rootfs: same(Object::Directory(reg.rootfs())),
            release: same(Object::File(reg.release())),
            revision: Some(Revision {
                bytes: self.bytes,
                modified: (1, 12),
                changed: (3, 25),
            }),
        }
    }
    fn gate(&self) -> Gate<'static> {
        Gate::bind(registered(), &self.generation, &self.at(1), 10, 50).unwrap()
    }
    fn reply(&self, gate: &mut Gate<'_>) -> Response<'_> {
        gate.begin(&self.at(2), 11)
            .unwrap()
            .observed(self.at(3), 12, Read::Bytes(GOOD))
    }
    fn prepared(&self) -> Gate<'static> {
        let mut gate = self.gate();
        let reply = self.reply(&mut gate);
        gate.accept(reply, 13).unwrap();
        gate
    }
}

fn receipt(expected: usize, read: Read<'_>) -> String {
    let f = Fixture::new(expected);
    let mut gate = f.gate();
    let request = gate.begin(&f.at(2), 10).unwrap();
    gate.accept(request.observed(f.at(3), 10, read), 10)
        .unwrap();
    let data = gate.current(&f.at(4), 10).unwrap().unwrap();
    assert!(data.len() <= MAX_RECEIPT_BYTES);
    data.to_owned()
}

#[test]
fn only_a_new_post_callback_check_exposes_the_exact_v1_receipt() {
    let f = Fixture::good();
    let mut gate = f.gate();
    assert_eq!(gate.current(&f.at(2), 11), Ok(None));
    let request = gate.begin(&f.at(3), 12).unwrap();
    assert_eq!(gate.current(&f.at(4), 13), Ok(None));
    let response = request.observed(f.at(5), 14, Read::Bytes(GOOD));
    gate.accept(response, 15).unwrap();
    assert_eq!(gate.current(&f.at(6), 16), Ok(Some(SUPPORTED)));
    assert_eq!(gate.current(&f.at(7), 49), Ok(Some(SUPPORTED)));
    assert_eq!(gate.current(&f.at(8), 50), Err(Error::Expired));
    assert_eq!(gate.current(&f.at(9), 20), Err(Error::Expired));
}

#[test]
fn missing_malformed_mismatched_or_detached_content_never_becomes_a_match() {
    let missing = Report::Missing(Missing::ReleaseId);
    let malformed = Report::Denied(Denied::MalformedRelease);
    let inputs: &[(&[u8], Report<'_>)] = &[
        (b"", missing),
        (b"ID_LIKE=opensuse-tumbleweed", missing),
        (SUPPORTED.as_bytes(), missing),
        (b"ID=opensuse", Report::Denied(Denied::UnexpectedReleaseId)),
        (b"ID=opensuse-tumbleweed\nID=opensuse-tumbleweed", malformed),
        (b"ID=opensuse-tumbleweed\0", malformed),
        (b"ID=opensuse-tumbleweed\n\xff", malformed),
        (b"ID='opensuse-tumbleweed", malformed),
        (b"ID=\"$NAME\"", malformed),
    ];
    for &(bytes, report) in inputs {
        let json = receipt(bytes.len(), Read::Bytes(bytes));
        assert_eq!(json, report.receipt_json());
        assert!(json.contains(r#""verifiedBackend":null,"identity":null"#));
        assert!(!json.contains("synthetic-registered"));
    }
}

#[test]
fn complete_length_and_the_existing_byte_limit_apply_before_decoding() {
    let unreadable = Report::Denied(Denied::Unreadable).receipt_json();
    assert_eq!(receipt(GOOD.len(), Read::Unreadable), unreadable);
    for length in [0, GOOD.len() - 1, GOOD.len() + 1] {
        assert_eq!(receipt(length, Read::Bytes(GOOD)), unreadable);
    }
    let mut bytes = b"ID='opensuse-tumbleweed'\r\n#private synthetic note ".to_vec();
    bytes.resize(MAX_OS_RELEASE_BYTES, b'x');
    assert_eq!(receipt(bytes.len(), Read::Bytes(&bytes)), SUPPORTED);
    bytes.push(b'y');
    assert_eq!(
        receipt(MAX_OS_RELEASE_BYTES, Read::Bytes(&bytes)),
        Report::Denied(Denied::Oversized).receipt_json()
    );
}

#[test]
fn failed_or_cancelled_refresh_does_not_restore_an_old_positive() {
    let f = Fixture::good();
    let mut gate = f.prepared();
    assert_eq!(gate.current(&f.at(4), 14), Ok(Some(SUPPORTED)));
    let request = gate.begin(&f.at(5), 15).unwrap();
    assert_eq!(gate.current(&f.at(6), 16), Ok(None));
    drop(request);
    let later = gate.begin(&f.at(7), 17).unwrap();
    drop(later.observed(f.at(8), 18, Read::Bytes(GOOD)));
    assert_eq!(gate.current(&f.at(9), 19), Ok(None));
    let failed = gate
        .begin(&f.at(10), 20)
        .unwrap()
        .observed(f.at(11), 21, Read::Unreadable);
    gate.accept(failed, 22).unwrap();
    let negative = Report::Denied(Denied::Unreadable).receipt_json();
    assert_eq!(gate.current(&f.at(12), 23), Ok(Some(negative.as_str())));
    let mut invalid = f.at(13);
    invalid.selection = None;
    let why = Error::InvalidTarget(Closed::NoSelection);
    assert_eq!(gate.begin(&invalid, 24).unwrap_err(), why);
    assert_eq!(gate.current(&f.at(14), 25), Err(why));
}

#[test]
fn stale_success_cannot_overwrite_a_new_failure_or_advance_its_clock() {
    let f = Fixture::good();
    let mut gate = f.gate();
    let old =
        gate.begin(&f.at(2), 11)
            .unwrap()
            .observed(f.at(u64::MAX), u64::MAX, Read::Bytes(GOOD));
    let latest = gate
        .begin(&f.at(3), 12)
        .unwrap()
        .observed(f.at(4), 13, Read::Unreadable);
    gate.accept(latest, 14).unwrap();
    assert_eq!(gate.accept(old, u64::MAX), Err(Error::StaleRound));
    let denied = Report::Denied(Denied::Unreadable).receipt_json();
    assert_eq!(gate.current(&f.at(5), 15), Ok(Some(denied.as_str())));
}

#[test]
fn identical_cross_instance_responses_do_not_consume_or_corrupt_the_local_round() {
    let a = Fixture::good();
    let b = Fixture::good();
    let mut foreign = a.gate();
    let mut live = b.gate();
    let old = a.reply(&mut foreign);
    let local = b.reply(&mut live);
    assert_eq!(live.accept(old, u64::MAX), Err(Error::StaleRound));
    live.accept(local, 13).unwrap();
    let other = foreign
        .begin(&a.at(4), 14)
        .unwrap()
        .observed(a.at(5), 15, Read::Unreadable);
    assert_eq!(live.accept(other, 0), Err(Error::StaleRound));
    assert_eq!(live.current(&b.at(4), 14), Ok(Some(SUPPORTED)));
}

#[test]
fn matching_ticket_with_foreign_observation_is_terminal_not_a_relabel() {
    let f = Fixture::good();
    let other = Fixture::good();
    let mut gate = f.gate();
    let reply = gate
        .begin(&f.at(2), 11)
        .unwrap()
        .observed(other.at(3), 12, Read::Bytes(GOOD));
    let why = Error::InvalidTarget(Closed::GenerationChanged);
    assert_eq!(gate.accept(reply, 13), Err(why));
    assert_eq!(gate.current(&f.at(4), 14), Err(why));
}

#[test]
fn target_replacement_before_capture_or_display_beats_an_exact_id_match() {
    for slot in [
        Slot::RetainedRoot,
        Slot::SelectedRoot,
        Slot::RetainedRelease,
        Slot::SelectedRelease,
    ] {
        for phase in 0..4 {
            let f = Fixture::good();
            let mut gate = f.gate();
            let other = ObjectId {
                device: 17,
                inode: nz(18),
            };
            let swap = |n| {
                let mut changed = f.at(n);
                match slot {
                    Slot::RetainedRoot => changed.rootfs.retained = Object::Directory(other),
                    Slot::SelectedRoot => changed.rootfs.selected = Object::Directory(other),
                    Slot::RetainedRelease => changed.release.retained = Object::File(other),
                    Slot::SelectedRelease => changed.release.selected = Object::File(other),
                }
                changed
            };
            let why = Error::InvalidTarget(Closed::Object(slot, Fault::DifferentObject));
            match phase {
                0 => assert_eq!(gate.begin(&swap(2), 11).unwrap_err(), why),
                1 => {
                    let reply =
                        gate.begin(&f.at(2), 11)
                            .unwrap()
                            .observed(swap(3), 12, Read::Bytes(GOOD));
                    assert_eq!(gate.accept(reply, 13), Err(why));
                }
                2 | 3 => {
                    let reply = f.reply(&mut gate);
                    gate.accept(reply, 13).unwrap();
                    if phase == 3 {
                        assert_eq!(gate.current(&f.at(4), 14), Ok(Some(SUPPORTED)));
                    }
                    assert_eq!(gate.current(&swap(5), 15), Err(why));
                }
                _ => unreachable!(),
            }
            assert_eq!(gate.current(&f.at(6), 16), Err(why));
        }
    }
}

#[test]
fn a_b_a_swap_while_the_callback_is_in_flight_cannot_be_erased_by_restoring_a() {
    let f = Fixture::good();
    let mut gate = f.gate();
    let reply = f.reply(&mut gate);
    let mut change = f.at(4);
    change.release.selected = Object::Indirect;
    let why = Error::InvalidTarget(Closed::Object(Slot::SelectedRelease, Fault::Indirect));
    assert_eq!(gate.observe(&change, 13), Err(why));
    assert_eq!(gate.accept(reply, 14), Err(why));
    assert_eq!(gate.current(&f.at(5), 15), Err(why));
}

#[test]
fn a_revision_or_authority_change_removes_a_previously_visible_positive() {
    for mutation in 0..6 {
        let f = Fixture::good();
        let mut gate = f.prepared();
        assert_eq!(gate.current(&f.at(4), 14), Ok(Some(SUPPORTED)));
        let mut changed = f.at(5);
        let cause = match mutation {
            0 => {
                changed.access = Access::Revoked;
                Closed::Revoked
            }
            1 => {
                changed.access = Access::OtherBackend;
                Closed::OtherBackend
            }
            2 => {
                changed.access = Access::RegisteredChrootRead {
                    registration: registered(),
                    epoch: nz(5),
                };
                Closed::EpochChanged
            }
            3 => {
                changed.revision.as_mut().unwrap().changed.1 += 1;
                Closed::RevisionChanged
            }
            4 => {
                changed.revision = None;
                Closed::RevisionMissing
            }
            5 => {
                changed.selection = None;
                Closed::NoSelection
            }
            _ => unreachable!(),
        };
        let why = Error::InvalidTarget(cause);
        assert_eq!(gate.observe(&changed, 15), Err(why));
        assert_eq!(gate.current(&f.at(6), 16), Err(why));
    }
}

#[test]
fn repeated_snapshot_at_callback_or_presentation_is_not_fresh() {
    for step in 0..3 {
        let f = Fixture::good();
        let mut gate = f.gate();
        let why = Error::InvalidTarget(Closed::ReplayedSnapshot);
        if step == 0 {
            let request = gate.begin(&f.at(2), 11).unwrap();
            let reply = request.observed(f.at(2), 12, Read::Bytes(GOOD));
            assert_eq!(gate.accept(reply, 13), Err(why));
        } else {
            let reply = f.reply(&mut gate);
            gate.accept(reply, 13).unwrap();
            if step == 2 {
                assert_eq!(gate.current(&f.at(4), 14), Ok(Some(SUPPORTED)));
            }
            assert_eq!(
                gate.current(&f.at(if step == 1 { 3 } else { 4 }), 15),
                Err(why)
            );
        }
        assert_eq!(gate.current(&f.at(5), 16), Err(why));
    }
}

#[test]
fn no_empty_window_or_rebinding_the_same_generation_after_expiry() {
    for until in [0, 9, 10] {
        let f = Fixture::good();
        assert_eq!(
            Gate::bind(registered(), &f.generation, &f.at(1), 10, until).err(),
            Some(Error::Expired)
        );
        assert_eq!(
            Gate::bind(registered(), &f.generation, &f.at(1), 10, 20).err(),
            Some(Error::InvalidTarget(Closed::GenerationConsumed))
        );
    }
}

#[test]
fn deadline_and_monotonic_order_apply_to_start_capture_delivery_observation_and_display() {
    for (time, why) in [
        (0, Error::ClockRegressed),
        (50, Error::Expired),
        (u64::MAX, Error::Expired),
    ] {
        for phase in 0..5 {
            let f = Fixture::good();
            let mut gate = f.gate();
            match phase {
                0 => assert_eq!(gate.begin(&f.at(2), time).unwrap_err(), why),
                1 => {
                    let answer = gate.begin(&f.at(2), 11).unwrap().observed(
                        f.at(3),
                        time,
                        Read::Bytes(GOOD),
                    );
                    assert_eq!(gate.accept(answer, 13), Err(why));
                }
                2 => {
                    let answer = f.reply(&mut gate);
                    assert_eq!(gate.accept(answer, time), Err(why));
                }
                3 => assert_eq!(gate.observe(&f.at(2), time), Err(why)),
                4 => {
                    let answer = f.reply(&mut gate);
                    gate.accept(answer, 13).unwrap();
                    assert_eq!(gate.current(&f.at(4), time), Err(why));
                }
                _ => unreachable!(),
            }
            gate.stop(Stop::Disposed);
            assert_eq!(gate.current(&f.at(6), 20), Err(why));
        }
    }
}

#[test]
fn capture_later_than_delivery_is_rejected_even_when_both_are_inside_the_window() {
    let f = Fixture::good();
    let mut gate = f.gate();
    let reply = gate
        .begin(&f.at(2), 11)
        .unwrap()
        .observed(f.at(3), 32, Read::Bytes(GOOD));
    assert_eq!(gate.accept(reply, 31), Err(Error::ClockRegressed));
    assert_eq!(gate.current(&f.at(4), 33), Err(Error::ClockRegressed));
}

#[test]
fn all_host_stop_events_clear_the_receipt_and_are_absorbing() {
    for stop in [
        Stop::Restarted,
        Stop::Unregistered,
        Stop::TargetReplaced,
        Stop::AuthorityChanged,
        Stop::NamespaceChanged,
        Stop::StorageCleanup,
        Stop::Expired,
        Stop::Disposed,
    ] {
        let f = Fixture::good();
        let mut gate = f.prepared();
        assert_eq!(gate.current(&f.at(4), 14), Ok(Some(SUPPORTED)));
        gate.stop(stop);
        gate.stop(Stop::Disposed);
        let why = if stop == Stop::Expired {
            Error::Expired
        } else {
            Error::InvalidTarget(Closed::Stopped(stop))
        };
        assert_eq!(gate.current(&f.at(5), 15), Err(why));
        assert_eq!(gate.begin(&f.at(6), 16).unwrap_err(), why);
    }
}

// The v1 examples are synthetic expected values, never accepted Gate inputs.
// With an intact target, only ID/content outcomes become displayable text.
// Loss of target or authority is a typed invalidation, not another receipt.
#[test]
fn all_seventeen_v1_outcomes_are_accounted_for_without_promoting_a_detached_report() {
    let mut displayed = 0;
    let mut invalidated = 0;
    for report in synthetic::synthetic_reports() {
        let f = Fixture::good();
        let mut now = f.at(5);
        let content = match report {
            Report::Supported(_) => Some(receipt(GOOD.len(), Read::Bytes(GOOD))),
            Report::Missing(Missing::ReleaseId) => Some(receipt(0, Read::Bytes(&[]))),
            Report::Denied(Denied::Oversized) => {
                let data = [0u8; MAX_OS_RELEASE_BYTES + 1];
                Some(receipt(GOOD.len(), Read::Bytes(&data)))
            }
            Report::Denied(Denied::Unreadable) => Some(receipt(GOOD.len(), Read::Unreadable)),
            Report::Denied(Denied::MalformedRelease) => Some(receipt(3, Read::Bytes(b"ID="))),
            Report::Denied(Denied::UnexpectedReleaseId) => Some(receipt(4, Read::Bytes(b"ID=x"))),
            Report::Missing(Missing::Registration) => {
                now.selection = None;
                None
            }
            Report::Missing(Missing::DirectoryHandle) => {
                now.rootfs.retained = Object::Missing;
                None
            }
            Report::Missing(Missing::ReleaseHandle) => {
                now.release.retained = Object::Missing;
                None
            }
            Report::Denied(Denied::NotAuthorized) => {
                now.access = Access::Denied;
                None
            }
            Report::Denied(Denied::WrongBackend) => {
                now.access = Access::OtherBackend;
                None
            }
            Report::Denied(Denied::DifferentRegistration) => {
                let old = registered();
                now.selection = Registration::new(
                    old.label(),
                    old.distro_id(),
                    old.expected_os_id(),
                    old.rootfs(),
                    ReleaseSource::Etc,
                    old.release(),
                );
                assert!(now.selection.is_some());
                None
            }
            Report::Denied(Denied::AuthorizationChanged) => {
                now.access = Access::RegisteredChrootRead {
                    registration: registered(),
                    epoch: nz(5),
                };
                None
            }
            Report::Denied(Denied::WrongDirectory) => {
                now.rootfs.selected = Object::Directory(registered().release());
                None
            }
            Report::Denied(Denied::WrongReleaseFile) => {
                now.release.selected = Object::File(registered().rootfs());
                None
            }
            Report::Denied(Denied::MetadataUnavailable) => {
                now.revision = None;
                None
            }
            Report::Denied(Denied::ChangedDuringRead) => {
                now.revision.as_mut().unwrap().modified.1 += 1;
                None
            }
        };
        if let Some(json) = content {
            assert_eq!(json, report.receipt_json());
            displayed += 1;
        } else {
            let mut gate = f.prepared();
            assert_eq!(gate.current(&f.at(4), 14), Ok(Some(SUPPORTED)));
            let reason = gate.current(&now, 15).unwrap_err();
            assert!(matches!(reason, Error::InvalidTarget(_)));
            assert_eq!(gate.current(&f.at(6), 16), Err(reason));
            invalidated += 1;
        }
    }
    assert_eq!((displayed, invalidated), (6, 11));
}

#[path = "support/id_presentation.rs"]
mod presentation;
