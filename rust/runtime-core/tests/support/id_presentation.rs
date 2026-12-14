//! Synthetic bytes and snapshots only; no reader, filesystem probe, host or UI.
use super::{
    nz, registered, Access, Closed, Error, Fixture, Object, ObjectId, Read, Registration,
    ReleaseSource, Slot, Stop, GOOD, MAX_OS_RELEASE_BYTES, SUPPORTED,
};
use tianxuan_runtime_core::chroot_probe::gated_receipt::IdState;

fn other_selection() -> Registration<'static> {
    let r = registered();
    Registration::new(
        r.label(),
        r.distro_id(),
        r.expected_os_id(),
        r.rootfs(),
        ReleaseSource::Etc,
        r.release(),
    )
    .unwrap()
}

#[test]
fn cross_language_rows_come_from_five_live_decisions_not_detached_receipt_text() {
    let mut rows = String::new();
    for expected in [
        IdState::Unknown,
        IdState::Expired,
        IdState::Revoked,
        IdState::WrongSelection,
        IdState::Matched,
    ] {
        let f = Fixture::good();
        let mut gate = if expected == IdState::Unknown {
            f.gate()
        } else {
            f.prepared()
        };
        let mut now = f.at(4);
        let mut time = 14;
        match expected {
            IdState::Expired => time = 50,
            IdState::Revoked => now.access = Access::Revoked,
            IdState::WrongSelection => now.selection = Some(other_selection()),
            IdState::Unknown | IdState::Matched => {}
        }
        let notice = gate.presentation(&now, time);
        assert_eq!(notice.state(), expected);
        // Both strings are closed literals. The file is a test oracle only.
        rows.push_str(&format!(
            "{{\"scope\":\"{}\",\"state\":\"{}\"}}\n",
            notice.scope(),
            notice.code()
        ));
    }
    assert_eq!(
        rows,
        include_str!("../fixtures/registered-id-presentation.ndjson")
    );
}

#[test]
fn alternatives_share_the_same_freshness_check_and_raw_v1_bytes_are_unchanged() {
    let f = Fixture::good();
    let mut gate = f.prepared();
    assert_eq!(gate.presentation(&f.at(4), 14).state(), IdState::Matched);
    assert_eq!(gate.current(&f.at(5), 15), Ok(Some(SUPPORTED)));
    assert_eq!(gate.presentation(&f.at(5), 15).state(), IdState::Unknown);
    assert_eq!(
        gate.current(&f.at(6), 16),
        Err(Error::InvalidTarget(Closed::ReplayedSnapshot))
    );
    let f = Fixture::good();
    let mut gate = f.prepared();
    assert_eq!(gate.presentation(&f.at(4), 14).state(), IdState::Matched);
    assert_eq!(
        gate.current(&f.at(4), 14),
        Err(Error::InvalidTarget(Closed::ReplayedSnapshot))
    );
}

#[test]
fn beginning_cancellation_foreign_delivery_and_late_success_never_revive_a_match() {
    let f = Fixture::good();
    let mut gate = f.prepared();
    assert_eq!(gate.presentation(&f.at(4), 14).state(), IdState::Matched);
    let pending = gate.begin(&f.at(5), 15).unwrap();
    assert_eq!(gate.presentation(&f.at(6), 16).state(), IdState::Unknown);
    drop(pending);
    let foreign = Fixture::good();
    let reply = foreign.reply(&mut foreign.gate());
    assert_eq!(gate.accept(reply, 999), Err(Error::StaleRound));
    assert_eq!(gate.presentation(&f.at(7), 17).state(), IdState::Unknown);
    let old = gate
        .begin(&f.at(8), 18)
        .unwrap()
        .observed(f.at(9), 19, Read::Bytes(GOOD));
    let current = gate
        .begin(&f.at(10), 20)
        .unwrap()
        .observed(f.at(11), 21, Read::Unreadable);
    gate.accept(current, 22).unwrap();
    assert_eq!(gate.accept(old, 999), Err(Error::StaleRound));
    assert_eq!(gate.presentation(&f.at(12), 23).state(), IdState::Unknown);
}

#[test]
fn none_of_the_missing_or_denied_content_receipts_claim_a_specific_selection_or_revocation() {
    let oversized = [0u8; MAX_OS_RELEASE_BYTES + 1];
    for data in [
        &b""[..],
        b"ID_LIKE=opensuse-tumbleweed",
        b"ID=opensuse",
        b"ID=",
        b"ID=opensuse-tumbleweed\nID=opensuse-tumbleweed",
        SUPPORTED.as_bytes(),
        include_bytes!("../fixtures/registered-id-presentation.ndjson"),
        &oversized,
    ] {
        let f = Fixture::new(data.len().min(MAX_OS_RELEASE_BYTES));
        let mut gate = f.gate();
        let reply = gate
            .begin(&f.at(2), 11)
            .unwrap()
            .observed(f.at(3), 12, Read::Bytes(data));
        gate.accept(reply, 13).unwrap();
        assert_eq!(gate.presentation(&f.at(4), 14).state(), IdState::Unknown);
    }
    for read in [Read::Unreadable, Read::Bytes(GOOD)] {
        let f = Fixture::new(GOOD.len() + 1);
        let mut gate = f.gate();
        let reply = gate
            .begin(&f.at(2), 11)
            .unwrap()
            .observed(f.at(3), 12, read);
        gate.accept(reply, 13).unwrap();
        assert_eq!(gate.presentation(&f.at(4), 14).state(), IdState::Unknown);
    }
}

#[test]
fn only_explicit_revocation_is_called_revoked() {
    for access in [
        Access::Checking,
        Access::Denied,
        Access::Revoked,
        Access::OtherBackend,
        Access::RegisteredChrootRead {
            registration: registered(),
            epoch: nz(5),
        },
        Access::RegisteredChrootRead {
            registration: other_selection(),
            epoch: nz(4),
        },
    ] {
        let f = Fixture::good();
        let mut gate = f.prepared();
        let mut now = f.at(4);
        now.access = access;
        let expected = if access == Access::Revoked {
            IdState::Revoked
        } else {
            IdState::Unknown
        };
        assert_eq!(gate.presentation(&now, 14).state(), expected);
        assert_eq!(gate.presentation(&f.at(5), 15).state(), expected);
    }
}

#[test]
fn changed_selected_objects_are_not_confused_with_stale_retained_handles_or_missing_entries() {
    let other = ObjectId {
        device: 82,
        inode: nz(9),
    };
    for slot in [
        Slot::RetainedRoot,
        Slot::SelectedRoot,
        Slot::RetainedRelease,
        Slot::SelectedRelease,
    ] {
        let f = Fixture::good();
        let mut gate = f.prepared();
        let mut now = f.at(4);
        let expected = match slot {
            Slot::RetainedRoot => {
                now.rootfs.retained = Object::Directory(other);
                IdState::Unknown
            }
            Slot::RetainedRelease => {
                now.release.retained = Object::File(other);
                IdState::Unknown
            }
            Slot::SelectedRoot => {
                now.rootfs.selected = Object::Directory(other);
                IdState::WrongSelection
            }
            Slot::SelectedRelease => {
                now.release.selected = Object::File(other);
                IdState::WrongSelection
            }
        };
        assert_eq!(gate.presentation(&now, 14).state(), expected);
        assert_eq!(gate.presentation(&f.at(5), 15).state(), expected);
    }
    for entry in [
        Object::Unverified,
        Object::Missing,
        Object::Indirect,
        Object::Other,
        Object::Directory(other),
    ] {
        let f = Fixture::good();
        let mut gate = f.prepared();
        let mut now = f.at(4);
        now.release.selected = entry;
        assert_eq!(gate.presentation(&now, 14).state(), IdState::Unknown);
    }
}

#[test]
fn no_selection_unknown_provenance_and_changed_revision_do_not_guess_a_reason() {
    for scenario in 0..4 {
        let f = Fixture::good();
        let foreign = Fixture::good();
        let mut gate = f.prepared();
        let mut now = f.at(4);
        match scenario {
            0 => now.selection = None,
            1 => now.generation = &foreign.generation,
            2 => now.revision = None,
            3 => now.revision.as_mut().unwrap().modified.1 += 1,
            _ => unreachable!(),
        }
        assert_eq!(gate.presentation(&now, 14).state(), IdState::Unknown);
    }
}

#[test]
fn the_cutoff_is_exclusive_and_clock_regression_is_not_an_expiration_claim() {
    for (time, expected) in [
        (48, IdState::Unknown),
        (50, IdState::Expired),
        (u64::MAX, IdState::Expired),
    ] {
        let f = Fixture::good();
        let mut gate = f.prepared();
        assert_eq!(gate.presentation(&f.at(4), 49).state(), IdState::Matched);
        assert_eq!(gate.presentation(&f.at(5), time).state(), expected);
        assert_eq!(gate.presentation(&f.at(6), 49).state(), expected);
    }
}

#[test]
fn host_stops_clear_a_match_and_only_explicit_reasons_get_specific_labels() {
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
        gate.stop(stop);
        let expected = match stop {
            Stop::Expired => IdState::Expired,
            Stop::TargetReplaced => IdState::WrongSelection,
            _ => IdState::Unknown,
        };
        assert_eq!(gate.presentation(&f.at(4), 14).state(), expected);
    }
}
