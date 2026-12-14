use tianxuan_workspace_archive::{
    entries::{Entry, MAX_ENTRIES},
    streams::{InputCounter, StreamError, Verifier},
    transaction::{
        AliasProbe, Cleanup, CleanupErrorPolicy, ExportPhase, ExportReceipt, Failure, Import,
        ImportPhase, ImportReceipt as R, PriorAlias, Registration, Target, Thrown,
    },
};

const CAUSES: [Thrown; 5] = [
    Thrown::CancellationException,
    Thrown::InvalidArgument,
    Thrown::InvalidState,
    Thrown::IoException,
    Thrown::Other,
];

fn receipt(token: &str) -> R {
    match token {
        "mkdir" => R::CreatedDirectory,
        "empty" => R::EmptyCanonicalTargetChecked,
        "stage" => R::PrivateStageCreated,
        "close" => R::InputClosed,
        "alone" => R::StageOnlyTargetRechecked,
        "child" | "marker" => R::ChildMovedWithoutReplacement {
            project_marker: token == "marker",
        },
        "removed" => R::StageRemoved,
        "critical" => R::CancellationCheckedAndCommitEntered,
        "temp" => R::MarkerTempCreated,
        "replaced" => R::MarkerAtomicallyReplaced,
        "finally" => R::MarkerFinallyReturned,
        "upsert" => R::RoomUpsertReturned,
        s if s.starts_with("tree") => R::TreeValidated {
            promoted_roots: s[4..].parse().unwrap(),
        },
        _ => panic!("unrecognized receipt"),
    }
}

fn expected_cleanup(token: &str) -> Cleanup {
    match token {
        "marker" => Cleanup::ProjectMarker,
        "temp" => Cleanup::MarkerTempFinally,
        "stage" => Cleanup::ImportStage,
        s if s.starts_with("dir") => Cleanup::CreatedDirectoryOnlyIfEmpty(s[3..].parse().unwrap()),
        s if s.starts_with("item") => Cleanup::PromotedChild(s[4..].parse().unwrap()),
        _ => panic!("unrecognized cleanup attempt"),
    }
}

fn expected_registration(token: &str) -> Option<Registration> {
    match token {
        "unchanged" => None,
        "owned-new" | "linked-new" | "owned-replacement" | "linked-replacement" => {
            Some(Registration {
                owns_directory: token.starts_with("owned"),
                replaced_stale_alias: token.ends_with("replacement"),
            })
        }
        _ => panic!("unrecognized registration outcome"),
    }
}

#[test]
fn replay_all_synthetic_failure_cut_points_without_invoking_any_host_operation() {
    let mut cases = 0;
    for line in include_str!("../evidence/import-faults.tsv")
        .lines()
        .skip(1)
    {
        let f: Vec<_> = line.split('\t').collect();
        assert_eq!(f.len(), 9);
        let alias = match f[1] {
            "blocked" => PriorAlias::Blocked,
            "free" => PriorAlias::Free,
            "stale" => PriorAlias::MissingCanonicalPrivate,
            _ => panic!("unexpected alias"),
        };
        let target = match f[2] {
            "new" => Target::New,
            "existing" => Target::Preexisting,
            _ => panic!("unexpected target"),
        };
        let mut transaction = Import::new(alias, target);
        for step in f[3].split(',').filter(|s| *s != "-") {
            transaction.record(receipt(step)).unwrap();
        }
        let cause = match f[4] {
            "cancel" => Thrown::CancellationException,
            "argument" => Thrown::InvalidArgument,
            "state" => Thrown::InvalidState,
            "io" => Thrown::IoException,
            "other" => Thrown::Other,
            _ => panic!("unexpected cause"),
        };
        let report = transaction.fail(cause);
        assert_eq!(format!("{:?}", report.phase), f[5], "{}", f[0]);
        assert_eq!(
            report.failure,
            if f[4] == "cancel" {
                Failure::RethrowCancellation
            } else {
                Failure::AndroidIo
            }
        );
        let expected: Vec<_> = f[6]
            .split(',')
            .filter(|s| *s != "-")
            .map(expected_cleanup)
            .collect();
        assert_eq!(report.cleanup, expected, "{}", f[0]);
        assert_eq!(report.committed, expected_registration(f[7]), "{}", f[0]);
        assert_eq!(report.possible_unenlisted_marker, f[8] == "yes", "{}", f[0]);
        cases += 1;
    }
    assert_eq!(cases, 25);
}

#[test]
fn only_an_absent_canonical_private_alias_can_be_replaced() {
    assert_eq!(PriorAlias::from_probe(None), PriorAlias::Free);
    for mask in 0..8 {
        let alias = PriorAlias::from_probe(Some(AliasProbe {
            inside_private_root: mask & 1 != 0,
            canonical_equals_absolute: mask & 2 != 0,
            absence_confirmed_without_following_links: mask & 4 != 0,
        }));
        if mask == 7 {
            assert_eq!(alias, PriorAlias::MissingCanonicalPrivate);
        } else {
            assert_eq!(alias, PriorAlias::Blocked);
            for target in [Target::New, Target::Preexisting] {
                let mut tx = Import::new(alias, target);
                assert!(tx.record(R::CreatedDirectory).is_err());
                assert!(tx.record(R::EmptyCanonicalTargetChecked).is_err());
                assert!(tx.record(R::PrivateStageCreated).is_err());
                assert!(tx.fail(Thrown::InvalidState).cleanup.is_empty());
            }
        }
    }
}

fn prepared(alias: PriorAlias, created: usize, roots: usize) -> Import {
    let target = if created == 0 {
        Target::Preexisting
    } else {
        Target::New
    };
    let mut tx = Import::new(alias, target);
    for _ in 0..created {
        tx.record(R::CreatedDirectory).unwrap();
    }
    for event in [
        R::EmptyCanonicalTargetChecked,
        R::PrivateStageCreated,
        R::InputClosed,
        R::TreeValidated {
            promoted_roots: roots,
        },
        R::StageOnlyTargetRechecked,
    ] {
        tx.record(event).unwrap();
    }
    tx
}

fn after_moves(alias: PriorAlias, created: usize, roots: usize, marker: Option<usize>) -> Import {
    let mut tx = prepared(alias, created, roots);
    for i in 0..roots {
        tx.record(R::ChildMovedWithoutReplacement {
            project_marker: marker == Some(i),
        })
        .unwrap();
    }
    tx
}

fn installed(alias: PriorAlias, created: usize, roots: usize, marker: Option<usize>) -> Import {
    let mut tx = after_moves(alias, created, roots, marker);
    tx.record(R::StageRemoved).unwrap();
    tx
}

fn marker_written(
    alias: PriorAlias,
    created: usize,
    roots: usize,
    marker: Option<usize>,
) -> Import {
    let mut tx = installed(alias, created, roots, marker);
    for event in [
        R::CancellationCheckedAndCommitEntered,
        R::MarkerTempCreated,
        R::MarkerAtomicallyReplaced,
        R::MarkerFinallyReturned,
    ] {
        tx.record(event).unwrap();
    }
    tx
}

#[test]
fn compare_inner_reverse_and_outer_forward_cleanup_across_all_small_tree_positions() {
    let mut combinations = 0;
    for alias in [PriorAlias::Free, PriorAlias::MissingCanonicalPrivate] {
        for created in 0..=3 {
            for roots in 0..=3 {
                for marker in std::iter::once(None).chain((0..roots).map(Some)) {
                    let children: Vec<_> = (0..roots)
                        .map(|i| {
                            if marker == Some(i) {
                                Cleanup::ProjectMarker
                            } else {
                                Cleanup::PromotedChild(i)
                            }
                        })
                        .collect();
                    let empty: Vec<_> = (0..created)
                        .rev()
                        .map(Cleanup::CreatedDirectoryOnlyIfEmpty)
                        .collect();
                    for cause in CAUSES {
                        let inner = after_moves(alias, created, roots, marker).fail(cause);
                        let mut expected: Vec<_> = children.iter().copied().rev().collect();
                        expected.push(Cleanup::ImportStage);
                        expected.extend_from_slice(&empty);
                        assert_eq!(inner.cleanup, expected);
                        let outer = installed(alias, created, roots, marker).fail(cause);
                        let mut expected = children.clone();
                        expected.extend_from_slice(&empty);
                        assert_eq!(outer.cleanup, expected);
                        let persistence = marker_written(alias, created, roots, marker).fail(cause);
                        let mut expected = children.clone();
                        if !expected.contains(&Cleanup::ProjectMarker) {
                            expected.push(Cleanup::ProjectMarker);
                        }
                        expected.extend_from_slice(&empty);
                        assert_eq!(persistence.cleanup, expected);
                        let mut tx = marker_written(alias, created, roots, marker);
                        tx.record(R::RoomUpsertReturned).unwrap();
                        let late = tx.fail(cause);
                        assert!(late.cleanup.is_empty());
                        assert_eq!(
                            late.committed,
                            Some(Registration {
                                owns_directory: created > 0,
                                replaced_stale_alias: alias == PriorAlias::MissingCanonicalPrivate,
                            })
                        );
                        combinations += 1;
                    }
                }
            }
        }
    }
    assert_eq!(combinations, 400);
}

#[test]
fn pending_caller_cancellation_is_distinct_from_an_escaping_exception() {
    let mut tx = installed(PriorAlias::Free, 0, 0, None);
    assert!(!tx.masks_caller_cancellation());
    for event in [
        R::CancellationCheckedAndCommitEntered,
        R::MarkerTempCreated,
        R::MarkerAtomicallyReplaced,
        R::MarkerFinallyReturned,
    ] {
        tx.record(event).unwrap();
        assert!(tx.masks_caller_cancellation());
    }
    tx.record(R::RoomUpsertReturned).unwrap();
    assert!(!tx.masks_caller_cancellation());
    let linked = tx.readback_succeeded().unwrap();
    assert!(!linked.owns_directory);
    assert!(!linked.replaced_stale_alias);
    let mut tx = marker_written(PriorAlias::MissingCanonicalPrivate, 2, 1, None);
    tx.record(R::RoomUpsertReturned).unwrap();
    let owned = tx.readback_succeeded().unwrap();
    assert!(owned.owns_directory && owned.replaced_stale_alias);
}

#[test]
fn invalid_receipts_cannot_invent_moves_staging_or_a_commit() {
    let mut existing = Import::new(PriorAlias::Free, Target::Preexisting);
    assert!(existing.record(R::CreatedDirectory).is_err());
    assert!(existing.record(R::PrivateStageCreated).is_err());
    assert_eq!(existing.readback_succeeded(), Err(ImportPhase::Preparing));
    let mut created = Import::new(PriorAlias::Free, Target::New);
    assert!(created.record(R::EmptyCanonicalTargetChecked).is_err());
    for event in [
        R::CreatedDirectory,
        R::EmptyCanonicalTargetChecked,
        R::PrivateStageCreated,
        R::InputClosed,
    ] {
        created.record(event).unwrap();
    }
    assert!(created
        .record(R::TreeValidated {
            promoted_roots: MAX_ENTRIES + 1
        })
        .is_err());
    created
        .record(R::TreeValidated { promoted_roots: 2 })
        .unwrap();
    assert!(created.record(receipt("child")).is_err());
    created.record(R::StageOnlyTargetRechecked).unwrap();
    created.record(receipt("marker")).unwrap();
    assert!(created.record(receipt("marker")).is_err());
    assert!(created.record(R::StageRemoved).is_err());
    created.record(receipt("child")).unwrap();
    assert!(created.record(receipt("child")).is_err());
    assert!(created.record(R::RoomUpsertReturned).is_err());
    assert_eq!(created.phase(), ImportPhase::Promoting);
    assert_eq!(
        created.fail(Thrown::InvalidState).cleanup,
        [
            Cleanup::PromotedChild(1),
            Cleanup::ProjectMarker,
            Cleanup::ImportStage,
            Cleanup::CreatedDirectoryOnlyIfEmpty(0)
        ]
    );
}

#[test]
fn crc_rejection_from_the_previous_checkpoint_never_promotes_a_child() {
    let mut tx = Import::new(PriorAlias::MissingCanonicalPrivate, Target::Preexisting);
    tx.record(R::EmptyCanonicalTargetChecked).unwrap();
    tx.record(R::PrivateStageCreated).unwrap();
    let mut input = InputCounter::default();
    input.record_read(128).unwrap();
    tx.record(R::InputClosed).unwrap();
    let entries = [Entry {
        name: "readme",
        size: 1,
        crc: 0,
    }];
    let mut reader = Verifier::new("test.zip", input.finish().unwrap(), None, &entries).unwrap();
    reader.push(0, b"X").unwrap();
    assert_eq!(reader.end_file(0), Err(StreamError::CrcMismatch));
    assert!(reader.finish().is_err());
    let failure = tx.fail(Thrown::InvalidArgument);
    assert_eq!(failure.phase, ImportPhase::CheckingTree);
    assert_eq!(failure.failure, Failure::AndroidIo);
    assert_eq!(failure.cleanup, [Cleanup::ImportStage]);
    assert!(failure.committed.is_none());
}

#[test]
fn failed_export_can_only_request_removal_of_a_new_incomplete_document() {
    use ExportReceipt as E;
    let events = [
        E::PrivateTempCreated,
        E::PrivateZipVerified,
        E::NewDocumentCreated,
        E::PublishAndCloseReturned,
    ];
    for cut in 0..=events.len() {
        let mut phase = ExportPhase::default();
        for &event in &events[..cut] {
            phase.record(event).unwrap();
        }
        for cause in CAUSES {
            let report = phase.fail(cause);
            let expected = match cut {
                0 | 4 => vec![],
                1 | 2 => vec![Cleanup::ExportTemp],
                3 => vec![Cleanup::RequestRemovalOfNewDocument, Cleanup::ExportTemp],
                _ => unreachable!(),
            };
            assert_eq!(report.cleanup, expected);
            assert_eq!(report.publication_already_returned, cut == 4);
            assert_eq!(report.failure, cause.classify());
        }
        assert_eq!(phase.cleanup_returned().is_ok(), cut == 4);
        for &event in &events {
            let mut candidate = phase;
            assert_eq!(
                candidate.record(event).is_ok(),
                events.get(cut) == Some(&event)
            );
        }
    }
}

#[test]
fn cleanup_annotations_never_turn_an_attempt_into_a_deletion_guarantee() {
    for action in [
        Cleanup::ProjectMarker,
        Cleanup::PromotedChild(0),
        Cleanup::ImportStage,
        Cleanup::CreatedDirectoryOnlyIfEmpty(0),
    ] {
        assert_eq!(action.error_policy(), CleanupErrorPolicy::SuppressOnPrimary);
    }
    assert_eq!(
        Cleanup::MarkerTempFinally.error_policy(),
        CleanupErrorPolicy::MayReplacePrimary
    );
    assert_eq!(
        Cleanup::ExportTemp.error_policy(),
        CleanupErrorPolicy::MayReplacePrimary
    );
    assert_eq!(
        Cleanup::RequestRemovalOfNewDocument.error_policy(),
        CleanupErrorPolicy::IgnoreRequestFailure
    );
}

#[test]
fn every_event_kind_at_each_prefix_of_a_new_single_root_import() {
    let steps = [
        R::CreatedDirectory,
        R::EmptyCanonicalTargetChecked,
        R::PrivateStageCreated,
        R::InputClosed,
        R::TreeValidated { promoted_roots: 1 },
        R::StageOnlyTargetRechecked,
        R::ChildMovedWithoutReplacement {
            project_marker: false,
        },
        R::StageRemoved,
        R::CancellationCheckedAndCommitEntered,
        R::MarkerTempCreated,
        R::MarkerAtomicallyReplaced,
        R::MarkerFinallyReturned,
        R::RoomUpsertReturned,
    ];
    let mut count = 0;
    for cut in 0..=steps.len() {
        for event in steps.into_iter().chain([R::ChildMovedWithoutReplacement {
            project_marker: true,
        }]) {
            let mut journal = Import::new(PriorAlias::Free, Target::New);
            for &e in &steps[..cut] {
                journal.record(e).unwrap();
            }
            let original = journal.phase();
            let allowed = steps.get(cut) == Some(&event)
                || (cut == 1 && event == R::CreatedDirectory)
                || (cut == 6
                    && event
                        == R::ChildMovedWithoutReplacement {
                            project_marker: true,
                        });
            assert_eq!(
                journal.record(event).is_ok(),
                allowed,
                "cut {cut}, event {event:?}"
            );
            if !allowed {
                assert_eq!(journal.phase(), original);
            }
            count += 1;
        }
    }
    assert_eq!(count, 196);
}
