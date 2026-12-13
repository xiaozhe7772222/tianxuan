//! Synthetic metadata only: no File, probe, external host or device.
use std::num::NonZeroU64;
use tianxuan_runtime_core::chroot_probe::{
    Access, ObjectId, Registration, ReleaseSource, MAX_OS_RELEASE_BYTES,
};
use tianxuan_runtime_core::registered_target::{
    Closed, Fault, Generation, Guard, Object, Pair, Rejected, Revision, Slot, Snapshot, Stop,
};

fn nz(n: u64) -> NonZeroU64 {
    NonZeroU64::new(n).unwrap()
}

fn object(device: u64, inode: u64) -> ObjectId {
    ObjectId {
        device,
        inode: nz(inode),
    }
}

fn registered() -> Registration<'static> {
    Registration::new(
        "fixture",
        "example",
        "example.os",
        object(0, u64::MAX),
        ReleaseSource::Etc,
        object(u64::MAX, 1),
    )
    .unwrap()
}

fn pair(item: Object) -> Pair {
    Pair {
        retained: item,
        selected: item,
    }
}

fn access(registration: Registration<'_>, epoch: u64) -> Access<'_> {
    Access::RegisteredChrootRead {
        registration,
        epoch: nz(epoch),
    }
}

const STAMP: Revision = Revision {
    bytes: MAX_OS_RELEASE_BYTES as u64,
    modified: (-4, 999_999_999),
    changed: (12, 0),
};

fn sample(generation: &Generation, serial: u64) -> Snapshot<'_> {
    let r = registered();
    Snapshot {
        generation,
        serial: nz(serial),
        selection: Some(r),
        access: access(r, 1),
        rootfs: pair(Object::Directory(r.rootfs())),
        release: pair(Object::File(r.release())),
        revision: Some(STAMP),
    }
}

fn bind(generation: &Generation) -> Guard<'static> {
    Guard::bind(registered(), generation, &sample(generation, 1)).unwrap()
}

// Repeat the same synthetic inputs on separate one-use owners. Preserve a
// deliberate foreign-generation sample instead of relabeling it as local.
fn reproduce<'a>(template: &Generation, fresh: &'a Generation, bad: Snapshot<'a>) -> Snapshot<'a> {
    if std::ptr::eq(template, bad.generation) {
        Snapshot {
            generation: fresh,
            ..bad
        }
    } else {
        bad
    }
}

// Every mutated field is checked on each of the four entry points, not just
// during registration. A later return to A must not revive the invalidated guard.
fn fails_at_every_boundary(generation: &Generation, bad: Snapshot<'_>, why: Closed) {
    for phase in 0..4 {
        let fresh = Generation::default();
        let bad = reproduce(generation, &fresh, bad);
        let next = |serial| sample(&fresh, serial);
        let mut view = bind(&fresh);
        match phase {
            0 => assert_eq!(view.observe(&bad), Err(why)),
            1 => assert_eq!(view.begin(&bad).unwrap_err(), why),
            2 => {
                let pending = view.begin(&next(2)).unwrap();
                assert_eq!(
                    view.finish(pending, &bad).unwrap_err(),
                    Rejected::Closed(why)
                );
            }
            3 => {
                let pending = view.begin(&next(2)).unwrap();
                let compared = view.finish(pending, &next(3)).unwrap();
                assert_eq!(view.recheck(&compared, &bad), Err(Rejected::Closed(why)));
            }
            _ => unreachable!(),
        }
        view.stop(Stop::Disposed);
        assert_eq!(view.observe(&next(9)), Err(why));
        assert_eq!(view.begin(&next(10)).unwrap_err(), why);
    }
}

fn invalid_baseline(generation: &Generation, bad: Snapshot<'_>, why: Closed) {
    let fresh = Generation::default();
    let initial = reproduce(generation, &fresh, bad);
    assert_eq!(Guard::bind(registered(), &fresh, &initial).err(), Some(why));
    fails_at_every_boundary(generation, bad, why);
}

#[test]
fn matching_metadata_is_only_a_local_comparison_and_requires_new_samples() {
    let g = Generation::default();
    let mut view = bind(&g);
    view.observe(&sample(&g, 2)).unwrap();
    let pending = view.begin(&sample(&g, 4)).unwrap();
    view.observe(&sample(&g, 5)).unwrap();
    let compared = view.finish(pending, &sample(&g, 8)).unwrap();
    view.recheck(&compared, &sample(&g, 10)).unwrap();
    view.recheck(&compared, &sample(&g, 11)).unwrap();
    assert_eq!(
        view.recheck(&compared, &sample(&g, 11)),
        Err(Rejected::Closed(Closed::ReplayedSnapshot))
    );
}

#[test]
fn independently_changing_each_registration_field_breaks_selection_and_grant() {
    let g = Generation::default();
    let r = registered();
    let base = sample(&g, 8);
    for axis in 0..8 {
        let other = Registration::new(
            if axis == 0 { "other" } else { r.label() },
            if axis == 1 { "second" } else { r.distro_id() },
            if axis == 2 {
                "other.os"
            } else {
                r.expected_os_id()
            },
            match axis {
                3 => object(1, u64::MAX),
                4 => object(0, 2),
                _ => r.rootfs(),
            },
            if axis == 5 {
                ReleaseSource::UsrLib
            } else {
                r.source()
            },
            match axis {
                6 => object(1, 1),
                7 => object(u64::MAX, 2),
                _ => r.release(),
            },
        )
        .unwrap();
        assert_ne!(other, r);
        invalid_baseline(
            &g,
            Snapshot {
                selection: Some(other),
                ..base
            },
            Closed::DifferentSelection,
        );
        invalid_baseline(
            &g,
            Snapshot {
                access: access(other, 1),
                ..base
            },
            Closed::DifferentGrant,
        );
        // No implicit switch, even when all the new facts agree with each other.
        invalid_baseline(
            &g,
            Snapshot {
                selection: Some(other),
                access: access(other, 1),
                rootfs: pair(Object::Directory(other.rootfs())),
                release: pair(Object::File(other.release())),
                ..base
            },
            Closed::DifferentSelection,
        );
    }
}

#[test]
fn no_selection_and_every_unconfirmed_access_state_fail_closed() {
    let g = Generation::default();
    let base = sample(&g, 8);
    invalid_baseline(
        &g,
        Snapshot {
            selection: None,
            ..base
        },
        Closed::NoSelection,
    );
    for (current, why) in [
        (Access::Checking, Closed::Checking),
        (Access::Denied, Closed::Denied),
        (Access::Revoked, Closed::Revoked),
        (Access::OtherBackend, Closed::OtherBackend),
    ] {
        invalid_baseline(
            &g,
            Snapshot {
                access: current,
                ..base
            },
            why,
        );
    }
}

#[test]
fn a_new_epoch_cannot_restore_old_callbacks_even_for_identical_objects() {
    let g = Generation::default();
    let next = Snapshot {
        access: access(registered(), u64::MAX),
        ..sample(&g, 8)
    };
    fails_at_every_boundary(&g, next, Closed::EpochChanged);
    let mut old = bind(&g);
    let pending = old.begin(&sample(&g, 2)).unwrap();
    let replacement = Generation::default();
    let current = Snapshot {
        generation: &replacement,
        ..next
    };
    let mut fresh = Guard::bind(registered(), &replacement, &current).unwrap();
    assert_eq!(
        fresh.finish(pending, &current).unwrap_err(),
        Rejected::StaleRound
    );
}

fn endpoint<'a>(snapshot: &'a mut Snapshot<'_>, slot: Slot) -> &'a mut Object {
    match slot {
        Slot::RetainedRoot => &mut snapshot.rootfs.retained,
        Slot::SelectedRoot => &mut snapshot.rootfs.selected,
        Slot::RetainedRelease => &mut snapshot.release.retained,
        Slot::SelectedRelease => &mut snapshot.release.selected,
    }
}

#[test]
fn every_retained_and_selected_endpoint_has_independent_liveness_kind_device_and_inode_checks() {
    let g = Generation::default();
    for slot in [
        Slot::RetainedRoot,
        Slot::SelectedRoot,
        Slot::RetainedRelease,
        Slot::SelectedRelease,
    ] {
        let root = matches!(slot, Slot::RetainedRoot | Slot::SelectedRoot);
        let id = if root {
            registered().rootfs()
        } else {
            registered().release()
        };
        let correct = if root {
            Object::Directory
        } else {
            Object::File
        };
        let wrong = if root {
            Object::File
        } else {
            Object::Directory
        };
        for (current, reason) in [
            (Object::Unverified, Fault::Unverified),
            (Object::Missing, Fault::Missing),
            (Object::Indirect, Fault::Indirect),
            (Object::Other, Fault::WrongKind),
            (wrong(id), Fault::WrongKind),
            (
                correct(ObjectId {
                    device: id.device ^ 1,
                    ..id
                }),
                Fault::DifferentObject,
            ),
            (
                correct(ObjectId { inode: nz(3), ..id }),
                Fault::DifferentObject,
            ),
        ] {
            let mut bad = sample(&g, 8);
            *endpoint(&mut bad, slot) = current;
            invalid_baseline(&g, bad, Closed::Object(slot, reason));
        }
    }
}

#[test]
fn agreement_between_two_replacements_does_not_override_the_registration() {
    let g = Generation::default();
    let base = sample(&g, 8);
    invalid_baseline(
        &g,
        Snapshot {
            rootfs: pair(Object::Directory(object(4, 5))),
            ..base
        },
        Closed::Object(Slot::RetainedRoot, Fault::DifferentObject),
    );
    invalid_baseline(
        &g,
        Snapshot {
            release: pair(Object::File(object(6, 7))),
            ..base
        },
        Closed::Object(Slot::RetainedRelease, Fault::DifferentObject),
    );
}

#[test]
fn all_five_revision_fields_are_checked_even_when_object_numbers_stay_equal() {
    let g = Generation::default();
    for revision in [
        Revision { bytes: 0, ..STAMP },
        Revision {
            modified: (0, STAMP.modified.1),
            ..STAMP
        },
        Revision {
            modified: (STAMP.modified.0, 0),
            ..STAMP
        },
        Revision {
            changed: (0, STAMP.changed.1),
            ..STAMP
        },
        Revision {
            changed: (STAMP.changed.0, 999_999_999),
            ..STAMP
        },
    ] {
        let current = Snapshot {
            revision: Some(revision),
            ..sample(&g, 8)
        };
        fails_at_every_boundary(&g, current, Closed::RevisionChanged);
    }
}

#[test]
fn missing_or_invalid_revision_is_not_interpreted_as_a_default() {
    let g = Generation::default();
    let base = sample(&g, 8);
    invalid_baseline(
        &g,
        Snapshot {
            revision: None,
            ..base
        },
        Closed::RevisionMissing,
    );
    for revision in [
        Revision {
            bytes: STAMP.bytes + 1,
            ..STAMP
        },
        Revision {
            bytes: u64::MAX,
            ..STAMP
        },
        Revision {
            modified: (0, -1),
            ..STAMP
        },
        Revision {
            modified: (0, 1_000_000_000),
            ..STAMP
        },
        Revision {
            changed: (0, -1),
            ..STAMP
        },
        Revision {
            changed: (0, 1_000_000_000),
            ..STAMP
        },
    ] {
        invalid_baseline(
            &g,
            Snapshot {
                revision: Some(revision),
                ..base
            },
            Closed::RevisionInvalid,
        );
    }
}

#[test]
fn an_unchanged_label_and_restored_numbers_cannot_replace_the_owner_generation() {
    let g = Generation::default();
    let another = Generation::default();
    invalid_baseline(&g, sample(&another, 8), Closed::GenerationChanged);
    let mut old = bind(&g);
    let pending = old.begin(&sample(&g, 2)).unwrap();
    let mut fresh = bind(&another);
    let current = fresh.begin(&sample(&another, 2)).unwrap();
    assert_eq!(
        fresh.finish(pending, &sample(&g, u64::MAX)).unwrap_err(),
        Rejected::StaleRound
    );
    let checked = fresh.finish(current, &sample(&another, 3)).unwrap();
    fresh.recheck(&checked, &sample(&another, 4)).unwrap();
}

#[test]
fn repeated_regressed_or_wrapped_serial_is_terminal() {
    for serial in [1, 2, u64::MAX - 1, u64::MAX] {
        let g = Generation::default();
        let mut view = bind(&g);
        let pending = view.begin(&sample(&g, u64::MAX)).unwrap();
        assert_eq!(
            view.finish(pending, &sample(&g, serial)).unwrap_err(),
            Rejected::Closed(Closed::ReplayedSnapshot)
        );
        assert_eq!(view.observe(&sample(&g, 3)), Err(Closed::ReplayedSnapshot));
    }
    let g = Generation::default();
    fails_at_every_boundary(&g, sample(&g, 1), Closed::ReplayedSnapshot);
}

#[test]
fn superseded_and_foreign_pending_callbacks_do_not_advance_or_retire_the_live_guard() {
    let g = Generation::default();
    let other = Generation::default();
    let mut foreign = bind(&other);
    let mut live = bind(&g);
    let unrelated = foreign.begin(&sample(&other, 2)).unwrap();
    let old = live.begin(&sample(&g, 2)).unwrap();
    let pending = live.begin(&sample(&g, 3)).unwrap();
    let stale = Snapshot {
        access: Access::Revoked,
        ..sample(&g, u64::MAX)
    };
    for callback in [unrelated, old] {
        assert_eq!(
            live.finish(callback, &stale).unwrap_err(),
            Rejected::StaleRound
        );
    }
    let checked = live.finish(pending, &sample(&g, 4)).unwrap();
    live.recheck(&checked, &sample(&g, 5)).unwrap();
}

#[test]
fn a_new_attempt_discards_the_previous_comparison_even_when_cancelled_or_failed() {
    let g = Generation::default();
    let mut live = bind(&g);
    let first = live.begin(&sample(&g, 2)).unwrap();
    let checked = live.finish(first, &sample(&g, 3)).unwrap();
    drop(live.begin(&sample(&g, 4)).unwrap());
    assert_eq!(
        live.recheck(&checked, &sample(&g, 5)),
        Err(Rejected::StaleRound)
    );
    let another = live.begin(&sample(&g, 5)).unwrap();
    let recent = live.finish(another, &sample(&g, 6)).unwrap();
    let revoked = Snapshot {
        access: Access::Revoked,
        ..sample(&g, 7)
    };
    assert_eq!(live.begin(&revoked).unwrap_err(), Closed::Revoked);
    assert_eq!(
        live.recheck(&recent, &sample(&g, 8)),
        Err(Rejected::Closed(Closed::Revoked))
    );
}

#[test]
fn first_explicit_stop_is_terminal_before_during_and_after_each_comparison() {
    for why in [
        Stop::Restarted,
        Stop::Unregistered,
        Stop::TargetReplaced,
        Stop::AuthorityChanged,
        Stop::NamespaceChanged,
        Stop::StorageCleanup,
        Stop::Expired,
        Stop::Disposed,
    ] {
        let closed = Closed::Stopped(why);
        let g = Generation::default();
        let mut idle = bind(&g);
        idle.stop(why);
        idle.stop(Stop::Disposed);
        assert_eq!(idle.begin(&sample(&g, 2)).unwrap_err(), closed);
        let g = Generation::default();
        let mut pending = bind(&g);
        let id = pending.begin(&sample(&g, 2)).unwrap();
        pending.stop(why);
        assert_eq!(
            pending.finish(id, &sample(&g, 3)).unwrap_err(),
            Rejected::Closed(closed)
        );
        let g = Generation::default();
        let mut finished = bind(&g);
        let id = finished.begin(&sample(&g, 2)).unwrap();
        let data = finished.finish(id, &sample(&g, 3)).unwrap();
        finished.stop(why);
        assert_eq!(
            finished.recheck(&data, &sample(&g, 4)),
            Err(Rejected::Closed(closed))
        );
    }
}

#[test]
fn one_owner_cannot_rebind_after_success_failure_stop_or_drop() {
    let g = Generation::default();
    let mut first = bind(&g);
    let retry = || Guard::bind(registered(), &g, &sample(&g, 1)).err();
    assert_eq!(retry(), Some(Closed::GenerationConsumed));
    // An attempted duplicate cannot damage the already-bound comparison.
    let pending = first.begin(&sample(&g, 2)).unwrap();
    let compared = first.finish(pending, &sample(&g, 3)).unwrap();
    first.recheck(&compared, &sample(&g, 4)).unwrap();
    first.stop(Stop::TargetReplaced);
    assert_eq!(retry(), Some(Closed::GenerationConsumed));
    drop(first);
    assert_eq!(retry(), Some(Closed::GenerationConsumed));

    let denied = Generation::default();
    let bad = Snapshot {
        access: Access::Denied,
        ..sample(&denied, 1)
    };
    assert_eq!(
        Guard::bind(registered(), &denied, &bad).err(),
        Some(Closed::Denied)
    );
    assert_eq!(
        Guard::bind(registered(), &denied, &sample(&denied, 2)).err(),
        Some(Closed::GenerationConsumed)
    );
}

#[test]
fn a_foreign_baseline_cannot_consume_a_fresh_local_owner() {
    let expected = Generation::default();
    let other = Generation::default();
    assert_eq!(
        Guard::bind(registered(), &expected, &sample(&other, 1)).err(),
        Some(Closed::GenerationChanged)
    );
    let mut live = bind(&expected);
    let pending = live.begin(&sample(&expected, 2)).unwrap();
    let compared = live.finish(pending, &sample(&expected, 3)).unwrap();
    live.recheck(&compared, &sample(&expected, 4)).unwrap();
}

#[test]
fn completed_comparison_cannot_move_to_an_identical_later_registration() {
    let a = Generation::default();
    let b = Generation::default();
    let mut old = bind(&a);
    let first = old.begin(&sample(&a, 2)).unwrap();
    let checked = old.finish(first, &sample(&a, 3)).unwrap();
    old.stop(Stop::Unregistered);
    let mut fresh = bind(&b);
    assert_eq!(
        fresh.recheck(&checked, &sample(&b, u64::MAX)),
        Err(Rejected::StaleRound)
    );
    let second = fresh.begin(&sample(&b, 2)).unwrap();
    let own = fresh.finish(second, &sample(&b, 3)).unwrap();
    assert_eq!(
        fresh.recheck(&checked, &sample(&b, 1)),
        Err(Rejected::StaleRound)
    );
    fresh.recheck(&own, &sample(&b, 4)).unwrap();
}

#[test]
fn a_transient_selected_entry_swap_retires_a_pending_round_despite_a_living_old_handle() {
    for root in [true, false] {
        let g = Generation::default();
        let mut guard = bind(&g);
        let pending = guard.begin(&sample(&g, 2)).unwrap();
        let mut during = sample(&g, 3);
        let slot = if root {
            during.rootfs.selected = Object::Directory(object(4, 8));
            Slot::SelectedRoot
        } else {
            during.release.selected = Object::File(object(4, 9));
            Slot::SelectedRelease
        };
        let why = Closed::Object(slot, Fault::DifferentObject);
        assert_eq!(guard.observe(&during), Err(why));
        // A is back at completion, including both original object numbers.
        assert_eq!(
            guard.finish(pending, &sample(&g, 4)).unwrap_err(),
            Rejected::Closed(why)
        );
        assert_eq!(guard.observe(&sample(&g, 5)), Err(why));
    }
}
