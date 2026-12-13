//! In-memory archives and simulated successful host receipts only. No files,
//! Android calls, network, archive extraction, external tools or ZIP dependencies.
#[path = "fixtures/stored.rs"]
mod stored;

use std::collections::BTreeSet;
use stored::{decode, encode, Record};
use tianxuan_workspace_archive::{
    encode_marker,
    entries::{Entry, Rejected, FORMAT, MAX_COMPRESSED_BYTES},
    pipeline::{begin, Cause, Checking, Halt, Promotion, Session},
    streams::StreamError,
    transaction::{
        Cleanup as C, Failure, Import, ImportPhase as P, ImportReceipt as R, PriorAlias,
        Registration, Target, Thrown,
    },
    ImportSource, ProjectType, SelectedName, METADATA,
};

const X: u32 = 0xb7b2364b;
const STALE: &[u8] = b"name=archive\ntype=ANDROID\nsource=GITHUB\nimportedAt=-1\n";
const SAMPLE: &[Record<'_>] = &[
    ("./", b"", 0),
    ("__MACOSX/drop", b"X", X),
    ("repo/src/one", b"123456789", 0xcbf43926),
    ("repo/src/two", b"hello", 0x3610a686),
    ("repo/empty", b"", 0),
    ("repo/.tianxuan-project.properties", STALE, 0xece748b2),
    ("repo/__MACOSX/drop", b"X", X),
];

fn prepared(target: Target) -> Import {
    let mut journal = Import::new(
        match target {
            Target::Preexisting => PriorAlias::Free,
            Target::New => PriorAlias::MissingCanonicalPrivate,
        },
        target,
    );
    if target == Target::New {
        for _ in 0..2 {
            journal.record(R::CreatedDirectory).unwrap();
        }
    }
    journal.record(R::EmptyCanonicalTargetChecked).unwrap();
    journal
}

// Only fixture data decoded from the same byte slice whose chunks were counted.
fn run(
    journal: Import,
    file_name: &str,
    bytes: &[u8],
    read_width: usize,
    member_width: usize,
) -> Result<Session<Promotion>, Halt> {
    let mut input = begin(journal, file_name)?.private_stage_created()?;
    for chunk in bytes.chunks(read_width) {
        input = input.read(chunk.len())?;
    }
    let sealed = input.input_closed()?;
    assert_eq!(sealed.compressed_bytes(), bytes.len() as u64);
    let Some(zip) = decode(bytes) else {
        return Err(sealed.abort(Thrown::IoException));
    };
    let mut checking = sealed.central_directory(zip.comment, &zip.entries)?;
    while let Some(i) = checking.next_file() {
        for chunk in zip.payloads[i].chunks(member_width) {
            checking = checking.push(i, chunk)?;
        }
        checking = checking.end_file(i)?;
    }
    let verified = checking.verified_bytes();
    let promotion = checking.archive_closed()?.stage_only_target_rechecked()?;
    assert_eq!(promotion.plan().declared_total, verified);
    Ok(promotion)
}

fn commit(mut journal: Import) -> Import {
    assert_eq!(journal.phase(), P::Installed);
    journal
        .record(R::CancellationCheckedAndCommitEntered)
        .unwrap();
    journal.record(R::MarkerTempCreated).unwrap();
    let marker = encode_marker(
        SelectedName::parse("  本地-app  ").unwrap(),
        ProjectType::Flutter,
        ImportSource::LocalArchive,
        42,
    );
    assert_eq!(
        marker,
        "name=本地-app\ntype=FLUTTER\nsource=LOCAL_ARCHIVE\nimportedAt=42\n".as_bytes()
    );
    assert_ne!(marker, STALE);
    journal.record(R::MarkerAtomicallyReplaced).unwrap();
    journal.record(R::MarkerFinallyReturned).unwrap();
    journal.record(R::RoomUpsertReturned).unwrap();
    assert_eq!(journal.phase(), P::Committed);
    journal
}

fn text(hex: &str) -> String {
    assert_eq!(hex.len() % 2, 0);
    String::from_utf8(
        (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect(),
    )
    .unwrap()
}

fn tree_add(tree: &mut BTreeSet<(String, bool)>, path: &str, directory: bool) {
    for (i, _) in path.match_indices('/') {
        tree.insert((path[..i].into(), true));
    }
    tree.insert((path.into(), directory));
}

#[test]
fn replay_all_jvm_layouts_from_stored_bytes_through_readback_or_rollback() {
    let (mut accepted, mut rejected) = (0, 0);
    let mut all_archives = Vec::new();
    for line in include_str!("../evidence/layouts.tsv").lines().skip(1) {
        let row: Vec<_> = line.split('\t').collect();
        let file_name = text(row[1]);
        let comment = (row[2] != "-").then(|| text(row[2]));
        let data: Vec<_> = row[4]
            .split(',')
            .filter(|s| *s != "-")
            .map(|item| {
                let fields: Vec<_> = item.split(':').collect();
                let payload: &[u8] = match fields[1] {
                    "0" => b"",
                    "1" => b"X",
                    _ => panic!("unexpected JVM fixture payload"),
                };
                (text(fields[0]), payload, fields[2].parse::<u32>().unwrap())
            })
            .collect();
        let records: Vec<_> = data
            .iter()
            .map(|(name, bytes, crc)| (name.as_str(), *bytes, *crc))
            .collect();
        let bytes = encode(&records, comment.as_deref());
        assert_eq!(bytes.len(), row[3].parse::<usize>().unwrap(), "{}", row[0]);
        all_archives.extend_from_slice(&bytes);
        let mut expected = BTreeSet::new();
        if !matches!(row[5], "EMPTY" | "ERR") {
            for item in row[5].split(',') {
                let (kind, hex) = item.split_once(':').unwrap();
                tree_add(&mut expected, &text(hex), kind == "D");
            }
        }
        let roots: BTreeSet<_> = expected
            .iter()
            .map(|(path, _)| path.split('/').next().unwrap())
            .collect();
        for target in [Target::Preexisting, Target::New] {
            for (read_width, member_width) in [(1, 1), (7, 3), (8192, 8192)] {
                let attempt = run(
                    prepared(target),
                    &file_name,
                    &bytes,
                    read_width,
                    member_width,
                );
                if row[5] == "ERR" {
                    let err = attempt.err().unwrap();
                    assert!(matches!(err.cause, Cause::Layout(_)), "{}", row[0]);
                    let mut cleanup = vec![];
                    if row[0] == "unknown-extension" {
                        assert_eq!(err.rollback.phase, P::EmptyTarget);
                        assert_eq!(err.cause, Cause::Layout(Rejected::Extension));
                    } else {
                        assert_eq!(err.rollback.phase, P::CheckingTree);
                        cleanup.push(C::ImportStage);
                    }
                    if target == Target::New {
                        cleanup.extend([
                            C::CreatedDirectoryOnlyIfEmpty(1),
                            C::CreatedDirectoryOnlyIfEmpty(0),
                        ]);
                    }
                    assert_eq!(err.rollback.cleanup, cleanup);
                    assert_eq!(err.rollback.committed, None);
                    assert_eq!(err.rollback.failure, Failure::AndroidIo);
                    rejected += 1;
                    continue;
                }
                let mut promotion = attempt.unwrap();
                let mut actual = BTreeSet::new();
                let plan = promotion.plan();
                assert_eq!(plan.tagged, comment.as_deref() == Some(FORMAT));
                assert_eq!(plan.members.len(), records.len());
                for member in &plan.members {
                    if let Some(path) = &member.relative_path {
                        tree_add(&mut actual, path, member.is_directory);
                    }
                }
                assert_eq!(actual, expected, "{}", row[0]);
                assert!(promotion.remaining_roots().eq(roots.iter().copied()));
                // Supply host order independently, not the order of archive entries.
                for &root in roots.iter().rev() {
                    promotion = promotion.moved_without_replacement(root).unwrap();
                }
                assert_eq!(promotion.remaining_roots().len(), 0);
                let receipt = commit(promotion.stage_removed().unwrap())
                    .readback_succeeded()
                    .unwrap();
                assert_eq!(
                    receipt,
                    Registration {
                        owns_directory: target == Target::New,
                        replaced_stale_alias: target == Target::New,
                    }
                );
                accepted += 1;
            }
        }
    }
    assert_eq!((accepted, rejected), (29 * 6, 27 * 6));
    // Fingerprint the JDK 21 STORED corpus in TSV order. CRC is only a
    // regression check, not a substitute for the independent byte comparison.
    assert_eq!(all_archives.len(), 12336);
    let envelope = encode(&[("all-layouts.bin", &all_archives, 1_442_002_559)], None);
    assert_eq!(sample(&envelope).unwrap().plan().declared_total, 12336);
}

fn reject_before_promotion(err: Halt, cause: Cause) {
    assert_eq!(err.cause, cause);
    assert_eq!(err.rollback.phase, P::CheckingTree);
    assert_eq!(err.rollback.failure, Failure::AndroidIo);
    assert_eq!(err.rollback.cleanup, [C::ImportStage]);
    assert_eq!(err.rollback.committed, None);
    assert!(!err.rollback.possible_unenlisted_marker);
}

fn sample(bytes: &[u8]) -> Result<Session<Promotion>, Halt> {
    run(prepared(Target::Preexisting), "input.zip", bytes, 7, 3)
}

#[test]
fn every_payload_bit_including_both_filtered_files_is_checked_before_promotion() {
    let mut bytes = encode(SAMPLE, None);
    assert_eq!(bytes.len(), 824);
    let ok = sample(&bytes).unwrap();
    assert_eq!(ok.plan().declared_total, 70);
    assert_eq!(
        ok.remaining_roots().collect::<Vec<_>>(),
        [METADATA, "empty", "src"]
    );
    assert!(ok.plan().members[1].relative_path.is_none());
    assert!(ok.plan().members[6].relative_path.is_none());
    let mut offset = 0;
    let mut flips = 0;
    for &(name, data, _) in SAMPLE {
        offset += 30 + name.len();
        for i in offset..offset + data.len() {
            for bit in 0..8 {
                bytes[i] ^= 1 << bit;
                let err = sample(&bytes).err().unwrap();
                reject_before_promotion(err, Cause::Stream(StreamError::CrcMismatch));
                bytes[i] ^= 1 << bit;
                flips += 1;
            }
        }
        offset += data.len();
    }
    assert_eq!(flips, 560);
    // Even an empty file needs a real EOF and a zero CRC.
    let mut invalid = SAMPLE.to_vec();
    invalid[4].2 = 1;
    reject_before_promotion(
        sample(&encode(&invalid, None)).err().unwrap(),
        Cause::Stream(StreamError::CrcMismatch),
    );
}

#[test]
fn every_strict_prefix_and_mismatched_fixture_headers_abort_without_releasing_a_plan() {
    let bytes = encode(SAMPLE, None);
    for n in 0..bytes.len() {
        let cause = if n == 0 {
            Cause::Stream(StreamError::EmptyInput)
        } else {
            Cause::Host(Thrown::IoException)
        };
        reject_before_promotion(sample(&bytes[..n]).err().unwrap(), cause);
    }
    let central = bytes.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
    let end = bytes.len() - 22;
    for i in [
        0,
        6,
        8,
        14,
        18,
        22,
        26,
        28,
        30,
        central,
        central + 16,
        central + 24,
        central + 28,
        central + 42,
        central + 46,
        end,
        end + 4,
        end + 8,
        end + 10,
        end + 12,
        end + 16,
        end + 20,
    ] {
        let mut invalid = bytes.clone();
        invalid[i] ^= 1;
        reject_before_promotion(
            sample(&invalid).err().unwrap(),
            Cause::Host(Thrown::IoException),
        );
    }
}

fn checking<'a>(entries: &'a [Entry<'a>]) -> Session<Checking<'a>> {
    begin(prepared(Target::Preexisting), "sample.zip")
        .unwrap()
        .private_stage_created()
        .unwrap()
        .read(123)
        .unwrap()
        .input_closed()
        .unwrap()
        .central_directory(None, entries)
        .unwrap()
}

#[test]
fn skipped_empty_replayed_and_unfinished_eof_cannot_be_replaced_with_a_move_receipt() {
    let entries = [
        Entry {
            name: "repo/file",
            size: 1,
            crc: i64::from(X),
        },
        Entry {
            name: "repo/empty",
            size: 0,
            crc: 0,
        },
        Entry {
            name: "repo/__MACOSX/tail",
            size: 0,
            crc: 0,
        },
    ];
    for (i, bytes, error) in [
        (0, b"".as_slice(), StreamError::ZeroProgress),
        (0, b"XX".as_slice(), StreamError::DeclaredLengthExceeded),
        (1, b"X".as_slice(), StreamError::UnexpectedMember),
        (usize::MAX, b"X".as_slice(), StreamError::UnexpectedMember),
    ] {
        reject_before_promotion(
            checking(&entries).push(i, bytes).err().unwrap(),
            Cause::Stream(error),
        );
    }
    reject_before_promotion(
        checking(&entries).end_file(0).err().unwrap(),
        Cause::Stream(StreamError::Truncated),
    );
    let first = || {
        checking(&entries)
            .push(0, b"X")
            .unwrap()
            .end_file(0)
            .unwrap()
    };
    reject_before_promotion(
        first().end_file(0).err().unwrap(),
        Cause::Stream(StreamError::UnexpectedMember),
    );
    for partial in [
        checking(&entries),
        checking(&entries).push(0, b"X").unwrap(),
        first(),
        first().end_file(1).unwrap(),
    ] {
        reject_before_promotion(
            partial.archive_closed().err().unwrap(),
            Cause::Stream(StreamError::Incomplete),
        );
    }
    let all = || first().end_file(1).unwrap().end_file(2).unwrap();
    assert_eq!(all().next_file(), None);
    reject_before_promotion(
        all().abort(Thrown::IoException),
        Cause::Host(Thrown::IoException),
    );
    let changed = all().archive_closed().unwrap().abort(Thrown::InvalidState);
    assert_eq!(changed.rollback.phase, P::TreeChecked);
    assert_eq!(changed.rollback.cleanup, [C::ImportStage]);
    assert_eq!(changed.rollback.committed, None);
}

#[test]
fn preparation_input_and_close_failures_keep_their_original_stage_ownership() {
    let blocked = Import::new(PriorAlias::Blocked, Target::Preexisting);
    let fail = begin(blocked, "file.zip").err().unwrap();
    assert_eq!(fail.cause, Cause::InvalidReceipt);
    assert_eq!(fail.rollback.phase, P::Preparing);
    assert!(fail.rollback.cleanup.is_empty());
    let new = || begin(prepared(Target::New), "a.zip").unwrap();
    let early = new().abort(Thrown::IoException);
    let dirs = [
        C::CreatedDirectoryOnlyIfEmpty(1),
        C::CreatedDirectoryOnlyIfEmpty(0),
    ];
    assert_eq!(early.rollback.cleanup, dirs);
    let staged = || new().private_stage_created().unwrap();
    let mut input = staged();
    for _ in 0..17 {
        input = input.read(256 * 1024 * 1024).unwrap();
    }
    assert_eq!(MAX_COMPRESSED_BYTES, 17 * 256 * 1024 * 1024u64);
    for (failure, cause) in [
        (
            staged().read(0).err().unwrap(),
            Cause::Stream(StreamError::ZeroProgress),
        ),
        (
            input.read(1).err().unwrap(),
            Cause::Stream(StreamError::CompressedLimit),
        ),
        (
            staged().read(123).unwrap().abort(Thrown::IoException),
            Cause::Host(Thrown::IoException),
        ),
        (
            staged().abort(Thrown::CancellationException),
            Cause::Host(Thrown::CancellationException),
        ),
    ] {
        assert_eq!(failure.cause, cause);
        assert_eq!(failure.rollback.phase, P::StagingInput);
        assert_eq!(failure.rollback.cleanup, [C::ImportStage, dirs[0], dirs[1]]);
        assert_eq!(failure.rollback.committed, None);
        assert_eq!(
            failure.rollback.failure,
            if cause == Cause::Host(Thrown::CancellationException) {
                Failure::RethrowCancellation
            } else {
                Failure::AndroidIo
            }
        );
    }
}

#[test]
fn no_early_removal_repeated_or_unplanned_child_can_finish_the_transaction() {
    let bytes = encode(SAMPLE, None);
    let one = || {
        sample(&bytes)
            .unwrap()
            .moved_without_replacement("src")
            .unwrap()
    };
    for wrong in [
        "src", "src/one", "repo", "./empty", "../empty", "__MACOSX", "other", "",
    ] {
        let failure = one().moved_without_replacement(wrong).err().unwrap();
        assert_eq!(failure.cause, Cause::UnexpectedRoot);
        assert_eq!(failure.rollback.phase, P::Promoting);
        assert_eq!(
            failure.rollback.cleanup,
            [C::PromotedChild(0), C::ImportStage]
        );
        assert_eq!(failure.rollback.committed, None);
    }
    let early = one().stage_removed().err().unwrap();
    assert_eq!(early.cause, Cause::InvalidReceipt);
    assert_eq!(
        early.rollback.cleanup,
        [C::PromotedChild(0), C::ImportStage]
    );
}

#[test]
fn all_move_orders_are_journalled_by_host_receipt_not_zip_or_lexical_order() {
    let bytes = encode(SAMPLE, None);
    for order in [
        ["src", METADATA, "empty"],
        ["src", "empty", METADATA],
        [METADATA, "src", "empty"],
        [METADATA, "empty", "src"],
        ["empty", METADATA, "src"],
        ["empty", "src", METADATA],
    ] {
        let expected: Vec<_> = order
            .iter()
            .enumerate()
            .map(|(i, &name)| {
                if name == METADATA {
                    C::ProjectMarker
                } else {
                    C::PromotedChild(i)
                }
            })
            .collect();
        let moved = |cut: usize| {
            let mut session = sample(&bytes).unwrap();
            for &root in &order[..cut] {
                session = session.moved_without_replacement(root).unwrap();
            }
            session
        };
        for cut in 0..=3 {
            let halt = moved(cut).abort(Thrown::CancellationException);
            let mut cleanup: Vec<_> = expected[..cut].iter().rev().copied().collect();
            cleanup.push(C::ImportStage);
            assert_eq!(halt.rollback.cleanup, cleanup);
            assert_eq!(halt.rollback.failure, Failure::RethrowCancellation);
            assert_eq!(halt.rollback.committed, None);
        }
        let installed = || moved(3).stage_removed().unwrap();
        let cancelled = installed().fail(Thrown::CancellationException);
        assert_eq!(cancelled.cleanup, expected);
        let mut upsert = installed();
        for receipt in [
            R::CancellationCheckedAndCommitEntered,
            R::MarkerTempCreated,
            R::MarkerAtomicallyReplaced,
            R::MarkerFinallyReturned,
        ] {
            upsert.record(receipt).unwrap();
        }
        let failure = upsert.fail(Thrown::IoException);
        assert_eq!(failure.cleanup, expected); // archived and newly replaced marker count once
        assert_eq!(failure.committed, None);
        let readback_failure = commit(installed()).fail(Thrown::InvalidState);
        assert!(readback_failure.cleanup.is_empty());
        assert_eq!(
            readback_failure.committed,
            Some(Registration {
                owns_directory: false,
                replaced_stale_alias: false,
            })
        );
    }
}

#[test]
fn both_header_copies_can_agree_and_still_fail_every_crc_bit_before_alias_replacement() {
    let mut count = 0;
    for i in 1..SAMPLE.len() {
        // six files, excluding only the conventional ./ directory
        for bit in 0..32 {
            let mut tampered = SAMPLE.to_vec();
            tampered[i].2 ^= 1 << bit;
            let bytes = encode(&tampered, None);
            let failure = run(prepared(Target::New), "demo.zip", &bytes, 17, 5)
                .err()
                .unwrap();
            assert_eq!(failure.cause, Cause::Stream(StreamError::CrcMismatch));
            assert_eq!(failure.rollback.phase, P::CheckingTree);
            assert_eq!(failure.rollback.failure, Failure::AndroidIo);
            assert_eq!(failure.rollback.committed, None);
            assert_eq!(
                failure.rollback.cleanup,
                [
                    C::ImportStage,
                    C::CreatedDirectoryOnlyIfEmpty(1),
                    C::CreatedDirectoryOnlyIfEmpty(0),
                ]
            );
            count += 1;
        }
    }
    assert_eq!(count, 192);
}

#[test]
fn tagged_empty_project_still_needs_a_fresh_marker_and_returned_upsert() {
    let bytes = encode(&[("demo/", b"", 0)], Some(FORMAT));
    for target in [Target::New, Target::Preexisting] {
        let pending = run(prepared(target), "demo.zip", &bytes, 1, 1).unwrap();
        assert!(pending.plan().tagged);
        assert_eq!(pending.remaining_roots().len(), 0);
        let mut installed = pending.stage_removed().unwrap();
        for receipt in [
            R::CancellationCheckedAndCommitEntered,
            R::MarkerTempCreated,
            R::MarkerAtomicallyReplaced,
            R::MarkerFinallyReturned,
        ] {
            installed.record(receipt).unwrap();
        }
        let mut expected = vec![C::ProjectMarker];
        if target == Target::New {
            expected.extend([
                C::CreatedDirectoryOnlyIfEmpty(1),
                C::CreatedDirectoryOnlyIfEmpty(0),
            ]);
        }
        let failure = installed.fail(Thrown::IoException);
        assert_eq!(failure.phase, P::AwaitingUpsert);
        assert_eq!(failure.cleanup, expected);
        assert_eq!(failure.committed, None);
    }
}

#[test]
fn multi_block_binary_content_resets_crc_and_deduplicates_implicit_parents() {
    let pattern = |n: usize| -> Vec<u8> {
        (0..n)
            .map(|i| ((73 * i + (i >> 8) + 17) & 255) as u8)
            .collect()
    };
    let (a, b, c) = (pattern(8191), pattern(8192), pattern(8193));
    // JDK vectors from streams.tsv, not values computed by this library.
    let records: &[Record<'_>] = &[
        ("project/src/A", &a, 2073810678),
        ("project/src/B", &b, 3100202153),
        ("project/src/sub/C", &c, 745422255),
        ("project/src/", b"", 0),
    ];
    let bytes = encode(records, Some(FORMAT));
    for read in [1, 8191, 8192, 8193, bytes.len()] {
        for block in [1, 8191, 8192, 8193, bytes.len()] {
            let stage = run(prepared(Target::New), "demo.zip", &bytes, read, block).unwrap();
            assert_eq!(stage.plan().declared_total, 24576);
            assert_eq!(stage.remaining_roots().collect::<Vec<_>>(), ["src"]);
            let installed = stage
                .moved_without_replacement("src")
                .unwrap()
                .stage_removed()
                .unwrap();
            let registration = commit(installed).readback_succeeded().unwrap();
            assert!(registration.owns_directory && registration.replaced_stale_alias);
        }
    }
}
