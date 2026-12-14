#![cfg(any(target_os = "linux", target_os = "android"))]
//! The only paths used here are inside exclusively created Cargo test folders.

use std::fs::{self, DirBuilder, File, Metadata};
use std::io::{self, ErrorKind, Seek, SeekFrom};
use std::num::NonZeroU64;
use std::os::unix::fs::{symlink, DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use tianxuan_runtime_core::chroot_probe::{
    gated_receipt::Error,
    probe,
    registered_reader::{Current, Frame, Reader, Stage},
    Access, Denied, Handles, Missing, ObjectId, Registration, ReleaseSource, Report,
    MAX_OS_RELEASE_BYTES,
};
use tianxuan_runtime_core::registered_target::{Closed, Fault, Generation, Slot, Stop};

const GOOD: &[u8] = b"NAME=private-synthetic-note\nID=fixture-local\n";
const STAGES: [Stage; 3] = [Stage::Begin, Stage::BeforeRead, Stage::AfterRead];

fn nz(value: u64) -> NonZeroU64 {
    NonZeroU64::new(value).unwrap()
}

fn identity(m: &Metadata) -> ObjectId {
    ObjectId {
        device: m.dev(),
        inode: nz(m.ino()),
    }
}

struct Area {
    path: PathBuf,
    owner: File,
}

impl Area {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let parent = Path::new(env!("CARGO_TARGET_TMPDIR"));
        for _ in 0..128 {
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = parent.join(format!("tx-metadata-{n}"));
            match DirBuilder::new().mode(0o700).create(&path) {
                Ok(()) => {
                    return Self {
                        owner: File::open(&path).unwrap(),
                        path,
                    }
                }
                Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
                Err(e) => panic!("cannot create a private test area: {e}"),
            }
        }
        panic!("no exclusive test area available");
    }
}

impl Drop for Area {
    fn drop(&mut self) {
        // Never claim or remove a pre-existing, missing, linked or replaced area.
        let cleanup = || -> io::Result<()> {
            let current = fs::symlink_metadata(&self.path)?;
            if !current.is_dir() || identity(&current) != identity(&self.owner.metadata()?) {
                return Err(io::Error::other("test area identity changed"));
            }
            fs::remove_dir_all(&self.path)
        };
        if let Err(error) = cleanup() {
            if !std::thread::panicking() {
                panic!("private cleanup failed: {error}");
            }
        }
    }
}

fn components(source: ReleaseSource) -> &'static [&'static str] {
    match source {
        ReleaseSource::Etc => &["etc"],
        ReleaseSource::UsrLib => &["usr", "lib"],
    }
}

fn release(root: &Path, source: ReleaseSource) -> PathBuf {
    let mut file = root.to_path_buf();
    file.extend(components(source));
    file.join("os-release")
}

fn seed(root: &Path, source: ReleaseSource, bytes: &[u8]) {
    let file = release(root, source);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, bytes).unwrap();
}

struct Fixture {
    root: File,
    file: File,
    registration: Registration<'static>,
    generation: Generation,
    area: Area,
}

impl Fixture {
    fn new(source: ReleaseSource, data: &[u8]) -> Self {
        let area = Area::new();
        let path = area.path.join("guest");
        seed(&path, source, data);
        let root = File::open(&path).unwrap();
        let file = File::open(release(&path, source)).unwrap();
        let registration = Registration::new(
            "synthetic-entry",
            "fixture",
            "fixture-local",
            identity(&root.metadata().unwrap()),
            source,
            identity(&file.metadata().unwrap()),
        )
        .unwrap();
        Self {
            root,
            file,
            registration,
            generation: Generation::default(),
            area,
        }
    }

    fn good() -> Self {
        Self::new(ReleaseSource::Etc, GOOD)
    }
    fn guest(&self) -> PathBuf {
        self.area.path.join("guest")
    }
    fn release(&self) -> PathBuf {
        release(&self.guest(), self.registration.source())
    }

    // This is not a general-purpose resolver. All names are fixed by the test;
    // no external writer is permitted inside the private fixture.
    fn current_release(
        &self,
        root: &io::Result<Metadata>,
        source: ReleaseSource,
    ) -> io::Result<Metadata> {
        if !root.as_ref().is_ok_and(Metadata::is_dir) {
            return Err(ErrorKind::InvalidInput.into());
        }
        let mut parent = self.guest();
        for component in components(source) {
            parent.push(component);
            if !fs::symlink_metadata(&parent)?.is_dir() {
                return Err(ErrorKind::InvalidInput.into());
            }
        }
        fs::symlink_metadata(parent.join("os-release"))
    }

    fn empty_frame(&self, n: u64) -> Frame<'_> {
        Frame {
            generation: &self.generation,
            serial: nz(n),
            at_ms: n,
            selection: Some(self.registration),
            access: Access::RegisteredChrootRead {
                registration: self.registration,
                epoch: nz(1),
            },
            current: None,
        }
    }

    fn frame(&self, n: u64) -> Frame<'_> {
        self.frame_for(n, self.registration.source())
    }

    fn current_entries(&self, source: ReleaseSource) -> Current {
        let root = fs::symlink_metadata(self.guest());
        let release = self.current_release(&root, source);
        Current {
            source,
            root,
            release,
        }
    }

    fn frame_for(&self, n: u64, source: ReleaseSource) -> Frame<'_> {
        Frame {
            current: Some(self.current_entries(source)),
            ..self.empty_frame(n)
        }
    }

    fn held(&self) -> Handles<'_> {
        Handles {
            directory: &self.root,
            os_release: &self.file,
        }
    }

    fn bind(&self) -> Result<Reader<'static, '_>, Error> {
        Reader::bind(
            self.registration,
            &self.generation,
            self.held(),
            self.frame(1),
            50,
        )
    }

    fn reader(&self) -> Reader<'static, '_> {
        self.bind().unwrap()
    }

    fn replace(&self, root: bool) {
        if root {
            fs::rename(self.guest(), self.area.path.join("prior-guest")).unwrap();
            seed(&self.guest(), self.registration.source(), GOOD);
        } else {
            fs::rename(self.release(), self.area.path.join("prior-file")).unwrap();
            fs::write(self.release(), GOOD).unwrap();
        }
        assert!(self.root.metadata().unwrap().nlink() > 0);
        assert!(self.file.metadata().unwrap().nlink() > 0);
    }
}

fn tick(stage: Stage) -> u64 {
    match stage {
        Stage::Begin => 2,
        Stage::BeforeRead => 3,
        Stage::AfterRead => 4,
    }
}

fn once(reader: &mut Reader<'_, '_>, f: &Fixture) -> Result<(), Error> {
    reader.refresh(|stage| f.frame(tick(stage)), || 5)
}

fn terminal(reader: &mut Reader<'_, '_>, why: Error) {
    let reads = reader.read_calls();
    assert_eq!(
        reader.current(|| panic!("no fresh lookup after invalidation")),
        Err(why)
    );
    assert_eq!(
        reader.refresh(
            |_| panic!("no frame after invalidation"),
            || panic!("no delivery")
        ),
        Err(why)
    );
    assert_eq!(reader.read_calls(), reads);
}

#[test]
fn two_explicit_sources_one_positional_read_each_and_no_cursor_motion() {
    for source in [ReleaseSource::Etc, ReleaseSource::UsrLib] {
        let f = Fixture::new(source, GOOD);
        let mut cursor = f.file.try_clone().unwrap();
        cursor.seek(SeekFrom::Start(5)).unwrap();
        let mut reader = f.reader();
        assert_eq!(reader.read_calls(), 0);
        let mut events = Vec::new();
        reader
            .refresh(
                |stage| {
                    events.push(stage);
                    f.frame(tick(stage))
                },
                || 5,
            )
            .unwrap();
        assert_eq!(events, STAGES);
        let expected = Report::Supported(f.registration).receipt_json();
        for n in [6, 7] {
            let receipt = reader.current(|| f.frame(n)).unwrap().unwrap();
            assert_eq!(receipt, expected);
            assert!(!receipt.contains("private-synthetic-note"));
            assert!(!receipt.contains("tx-metadata-"));
        }
        assert_eq!(reader.read_calls(), 1);
        assert_eq!(cursor.stream_position().unwrap(), 5);
    }
}

#[test]
fn renamed_but_living_handles_never_override_replacement_entries() {
    for root in [true, false] {
        for when in STAGES {
            let f = Fixture::good();
            let mut reader = f.reader();
            let err = reader
                .refresh(
                    |stage| {
                        if stage == when {
                            f.replace(root);
                        }
                        f.frame(tick(stage))
                    },
                    || 5,
                )
                .unwrap_err();
            let slot = if root {
                Slot::SelectedRoot
            } else {
                Slot::SelectedRelease
            };
            assert_eq!(
                err,
                Error::InvalidTarget(Closed::Object(slot, Fault::DifferentObject))
            );
            assert_eq!(reader.read_calls(), usize::from(when == Stage::AfterRead));
            terminal(&mut reader, err);
        }
    }
}

#[test]
fn a_live_match_is_invalidated_if_the_selected_target_changes_before_display() {
    for root in [true, false] {
        let f = Fixture::good();
        let mut reader = f.reader();
        once(&mut reader, &f).unwrap();
        f.replace(root);
        let slot = if root {
            Slot::SelectedRoot
        } else {
            Slot::SelectedRelease
        };
        let why = Error::InvalidTarget(Closed::Object(slot, Fault::DifferentObject));
        assert_eq!(reader.current(|| f.frame(6)), Err(why));
        assert_eq!(reader.read_calls(), 1);
        terminal(&mut reader, why);
    }
}

#[test]
fn explicit_revocation_or_new_epoch_cannot_be_hidden_by_a_matching_guest_id() {
    for revoked in [true, false] {
        for when in STAGES {
            let f = Fixture::good();
            let mut reader = f.reader();
            let result = reader.refresh(
                |stage| {
                    if stage != when {
                        return f.frame(tick(stage));
                    }
                    let mut frame = f.empty_frame(tick(stage));
                    frame.access = if revoked {
                        Access::Revoked
                    } else {
                        Access::RegisteredChrootRead {
                            registration: f.registration,
                            epoch: nz(2),
                        }
                    };
                    frame
                },
                || 5,
            );
            let why = Error::InvalidTarget(if revoked {
                Closed::Revoked
            } else {
                Closed::EpochChanged
            });
            assert_eq!(result, Err(why));
            assert_eq!(reader.read_calls(), usize::from(when == Stage::AfterRead));
            terminal(&mut reader, why);
        }
    }
}

#[test]
fn changing_length_on_the_same_inode_after_the_read_rejects_the_original_bytes() {
    let f = Fixture::good();
    let mut reader = f.reader();
    let result = reader.refresh(
        |stage| {
            if stage == Stage::AfterRead {
                fs::write(f.release(), b"ID=fixture-local\n").unwrap();
                assert_eq!(
                    identity(&f.file.metadata().unwrap()),
                    f.registration.release()
                );
            }
            f.frame(tick(stage))
        },
        || 5,
    );
    assert_eq!(result, Err(Error::InvalidTarget(Closed::RevisionChanged)));
    assert_eq!(reader.read_calls(), 1);
}

#[test]
fn missing_selected_file_does_not_fall_back_to_another_usable_location() {
    let f = Fixture::good();
    let mut reader = f.reader();
    fs::rename(f.release(), f.area.path.join("prior-file")).unwrap();
    seed(&f.guest(), ReleaseSource::UsrLib, GOOD);
    assert_eq!(
        once(&mut reader, &f),
        Err(Error::InvalidTarget(Closed::Object(
            Slot::SelectedRelease,
            Fault::Missing
        )))
    );
    assert_eq!(reader.read_calls(), 0);
}

#[test]
fn a_removed_held_file_and_a_symlink_to_the_right_file_are_distinct_rejections() {
    for link in [false, true] {
        let f = Fixture::good();
        let mut reader = f.reader();
        let why = if link {
            fs::rename(f.release(), f.release().with_file_name("prior")).unwrap();
            symlink("prior", f.release()).unwrap();
            Closed::Object(Slot::SelectedRelease, Fault::Indirect)
        } else {
            fs::remove_file(f.release()).unwrap();
            assert_eq!(f.file.metadata().unwrap().nlink(), 0);
            Closed::Object(Slot::RetainedRelease, Fault::Missing)
        };
        assert_eq!(once(&mut reader, &f), Err(Error::InvalidTarget(why)));
        assert_eq!(reader.read_calls(), 0);
    }
}

#[test]
fn a_link_in_an_intermediate_component_is_never_traversed() {
    let f = Fixture::good();
    let mut reader = f.reader();
    fs::rename(f.guest().join("etc"), f.guest().join("other")).unwrap();
    symlink("other", f.guest().join("etc")).unwrap();
    assert_eq!(
        once(&mut reader, &f),
        Err(Error::InvalidTarget(Closed::Object(
            Slot::SelectedRelease,
            Fault::Unverified
        )))
    );
    assert_eq!(reader.read_calls(), 0);
}

#[test]
fn empty_ambiguous_or_unexpected_identity_is_not_supported() {
    let cases: &[(&[u8], Report<'_>)] = &[
        (b"", Report::Missing(Missing::ReleaseId)),
        (
            b"ID=fixture-local\nID=fixture-local\n",
            Report::Denied(Denied::MalformedRelease),
        ),
        (b"ID=another\n", Report::Denied(Denied::UnexpectedReleaseId)),
    ];
    for &(data, expected) in cases {
        let f = Fixture::new(ReleaseSource::Etc, data);
        let mut reader = f.reader();
        once(&mut reader, &f).unwrap();
        assert_eq!(
            reader.current(|| f.frame(6)).unwrap().unwrap(),
            expected.receipt_json()
        );
        assert_eq!(reader.read_calls(), 1);
    }
}

#[test]
fn exact_file_size_limit_is_accepted_and_one_more_byte_is_rejected_at_binding() {
    let mut data = GOOD.to_vec();
    data.push(b'#');
    data.resize(MAX_OS_RELEASE_BYTES, b'x');
    let f = Fixture::new(ReleaseSource::Etc, &data);
    let mut reader = f.reader();
    once(&mut reader, &f).unwrap();
    assert_eq!(
        reader.current(|| f.frame(6)).unwrap().unwrap(),
        Report::Supported(f.registration).receipt_json()
    );
    data.push(b'x');
    let large = Fixture::new(ReleaseSource::Etc, &data);
    assert_eq!(
        large.bind().err(),
        Some(Error::InvalidTarget(Closed::RevisionInvalid))
    );
}

#[test]
fn an_expired_pre_read_observation_ends_the_adapter_before_reading() {
    let f = Fixture::good();
    let mut reader = f.reader();
    let result = reader.refresh(
        |stage| {
            let mut frame = f.frame(tick(stage));
            if stage == Stage::BeforeRead {
                frame.at_ms = 50;
            }
            frame
        },
        || panic!("no delivery after expiry"),
    );
    assert_eq!(result, Err(Error::Expired));
    assert_eq!(reader.read_calls(), 0);
    terminal(&mut reader, Error::Expired);
}

#[test]
fn matching_names_and_bytes_do_not_make_another_instances_held_objects_valid() {
    for root in [true, false] {
        let f = Fixture::good();
        let other = Fixture::good();
        assert_eq!(f.registration.label(), other.registration.label());
        assert_eq!(
            f.registration.expected_os_id(),
            other.registration.expected_os_id()
        );
        let mut held = f.held();
        let slot = if root {
            held.directory = &other.root;
            Slot::RetainedRoot
        } else {
            held.os_release = &other.file;
            Slot::RetainedRelease
        };
        let result = Reader::bind(f.registration, &f.generation, held, f.frame(1), 50);
        assert_eq!(
            result.err(),
            Some(Error::InvalidTarget(Closed::Object(
                slot,
                Fault::DifferentObject
            )))
        );
        assert_eq!(
            f.bind().err(),
            Some(Error::InvalidTarget(Closed::GenerationConsumed))
        );
    }
}

#[test]
fn withdrawing_authority_after_display_never_reuses_the_first_receipt_or_calls_the_owner_again() {
    let f = Fixture::good();
    let mut reader = f.reader();
    once(&mut reader, &f).unwrap();
    assert_eq!(
        reader.current(|| f.frame(6)).unwrap().unwrap(),
        Report::Supported(f.registration).receipt_json()
    );
    let why = Error::InvalidTarget(Closed::Revoked);
    let result = reader.current(|| Frame {
        access: Access::Revoked,
        ..f.empty_frame(7)
    });
    assert_eq!(result, Err(why));
    assert_eq!(reader.read_calls(), 1);
    terminal(&mut reader, why);
}

#[test]
fn held_objects_alone_without_current_owner_metadata_never_start_a_read() {
    let f = Fixture::good();
    let mut reader = f.reader();
    let why = Error::InvalidTarget(Closed::Object(Slot::RetainedRoot, Fault::Unverified));
    let result = reader.refresh(
        |stage| {
            assert_eq!(stage, Stage::Begin);
            f.empty_frame(2)
        },
        || panic!("no delivery without a current observation"),
    );
    assert_eq!(result, Err(why));
    assert_eq!(reader.read_calls(), 0);
    terminal(&mut reader, why);
}

#[test]
fn a_bound_directory_is_not_a_receipt_and_stop_does_not_close_the_owners_files() {
    let f = Fixture::good();
    let mut reader = f.reader();
    assert_eq!(reader.current(|| f.frame(2)), Ok(None));
    assert_eq!(reader.read_calls(), 0);
    reader.stop(Stop::Disposed);
    assert_eq!(
        identity(&f.root.metadata().unwrap()),
        f.registration.rootfs()
    );
    assert_eq!(
        identity(&f.file.metadata().unwrap()),
        f.registration.release()
    );
    assert_eq!(
        f.bind().err(),
        Some(Error::InvalidTarget(Closed::GenerationConsumed))
    );
}

#[test]
fn unknown_or_other_source_is_not_substituted_even_with_the_exact_same_inode() {
    for other in [false, true] {
        for at in [1, 2, 3, 4, 6, 7] {
            let f = Fixture::good();
            // The same synthetic file is deliberately linked at both allowed
            // locations before binding. Matching inode and version are not
            // proof that the owner supplied the selected source.
            let alias = release(&f.guest(), ReleaseSource::UsrLib);
            fs::create_dir_all(alias.parent().unwrap()).unwrap();
            fs::hard_link(f.release(), &alias).unwrap();
            assert_eq!(
                identity(&fs::symlink_metadata(alias).unwrap()),
                f.registration.release()
            );
            let frame = |n| {
                if n != at {
                    f.frame(n)
                } else if other {
                    f.frame_for(n, ReleaseSource::UsrLib)
                } else {
                    f.empty_frame(n)
                }
            };
            let why = Error::InvalidTarget(Closed::Object(Slot::RetainedRoot, Fault::Unverified));
            let result = Reader::bind(f.registration, &f.generation, f.held(), frame(1), 50);
            if at == 1 {
                assert_eq!(result.err(), Some(why));
                continue;
            }
            let mut reader = result.unwrap();
            let refreshed = reader.refresh(|stage| frame(tick(stage)), || 5);
            if at < 6 {
                assert_eq!(refreshed, Err(why));
            } else {
                refreshed.unwrap();
                if at == 7 {
                    assert!(reader.current(|| frame(6)).unwrap().is_some());
                }
                assert_eq!(reader.current(|| frame(at)), Err(why));
            }
            assert_eq!(reader.read_calls(), usize::from(at >= 4));
            terminal(&mut reader, why);
        }
    }
}

#[test]
fn current_metadata_errors_are_unknown_not_an_inferred_denial_or_other_capability() {
    for root in [true, false] {
        let f = Fixture::good();
        let mut reader = f.reader();
        let result = reader.refresh(
            |stage| {
                let mut frame = f.frame(tick(stage));
                if stage == Stage::BeforeRead {
                    let entries = frame.current.as_mut().unwrap();
                    let slot = if root {
                        &mut entries.root
                    } else {
                        &mut entries.release
                    };
                    *slot = Err(ErrorKind::PermissionDenied.into());
                }
                frame
            },
            || panic!("no delivery"),
        );
        let slot = if root {
            Slot::SelectedRoot
        } else {
            Slot::SelectedRelease
        };
        let why = Error::InvalidTarget(Closed::Object(slot, Fault::Unverified));
        assert_eq!(result, Err(why));
        assert_eq!(reader.read_calls(), 0);
        terminal(&mut reader, why);
    }
}

#[test]
fn the_owner_cannot_supply_a_stale_revision_of_the_same_live_file() {
    let f = Fixture::good();
    let mut reader = f.reader();
    let result = reader.refresh(
        |stage| {
            let frame = f.frame(tick(stage));
            if stage == Stage::BeforeRead {
                fs::write(f.release(), b"ID=fixture-local\n").unwrap();
                assert_eq!(
                    identity(&f.file.metadata().unwrap()),
                    f.registration.release()
                );
            }
            frame
        },
        || panic!("no delivery"),
    );
    let why = Error::InvalidTarget(Closed::RevisionMissing);
    assert_eq!(result, Err(why));
    assert_eq!(reader.read_calls(), 0);
    terminal(&mut reader, why);
}

#[test]
fn fresh_entries_alone_cannot_override_generation_selection_or_access() {
    for reason in [
        Closed::GenerationChanged,
        Closed::ReplayedSnapshot,
        Closed::NoSelection,
        Closed::DifferentSelection,
        Closed::DifferentGrant,
        Closed::OtherBackend,
        Closed::Checking,
        Closed::Denied,
        Closed::Revoked,
        Closed::EpochChanged,
    ] {
        let f = Fixture::good();
        let other = Fixture::good();
        let mut reader = f.reader();
        let result = reader.refresh(
            |stage| {
                let mut frame = f.frame(tick(stage));
                if stage == Stage::BeforeRead {
                    match reason {
                        Closed::GenerationChanged => frame.generation = &other.generation,
                        Closed::ReplayedSnapshot => frame.serial = nz(2),
                        Closed::NoSelection => frame.selection = None,
                        Closed::DifferentSelection => frame.selection = Some(other.registration),
                        Closed::DifferentGrant => frame.access = other.empty_frame(3).access,
                        Closed::OtherBackend => frame.access = Access::OtherBackend,
                        Closed::Checking => frame.access = Access::Checking,
                        Closed::Denied => frame.access = Access::Denied,
                        Closed::Revoked => frame.access = Access::Revoked,
                        Closed::EpochChanged => {
                            frame.access = Access::RegisteredChrootRead {
                                registration: f.registration,
                                epoch: nz(2),
                            }
                        }
                        _ => unreachable!(),
                    }
                }
                frame
            },
            || panic!("no delivery"),
        );
        let why = Error::InvalidTarget(reason);
        assert_eq!(result, Err(why));
        assert_eq!(reader.read_calls(), 0);
        terminal(&mut reader, why);
    }
}

#[test]
fn expired_or_regressed_delivery_cannot_leave_an_earlier_display_ready() {
    for (delivery, why) in [(8, Error::ClockRegressed), (50, Error::Expired)] {
        let f = Fixture::good();
        let mut reader = f.reader();
        once(&mut reader, &f).unwrap();
        assert!(reader.current(|| f.frame(6)).unwrap().is_some());
        assert_eq!(
            reader.refresh(|stage| f.frame(tick(stage) + 5), || delivery),
            Err(why)
        );
        assert_eq!(reader.read_calls(), 2);
        terminal(&mut reader, why);
    }
}

#[test]
fn shared_reader_preserves_the_legacy_probe_boundary_without_publishing_extra_facts() {
    let mut full = GOOD.to_vec();
    full.push(b'#');
    full.resize(MAX_OS_RELEASE_BYTES, b'x');
    let mut oversized = full.clone();
    oversized.push(b'x');
    for data in [
        GOOD,
        b"",
        b"ID=unexpected\n",
        b"ID=broken id\n",
        &full,
        &oversized,
    ] {
        let f = Fixture::new(ReleaseSource::UsrLib, data);
        let mut cursor = f.file.try_clone().unwrap();
        cursor.seek(SeekFrom::Start(3)).unwrap();
        let old = probe(
            Some(f.registration),
            || f.empty_frame(1).access,
            || Ok(f.held()),
        );
        assert_eq!(cursor.stream_position().unwrap(), 3);
        if data.len() > MAX_OS_RELEASE_BYTES {
            assert_eq!(old, Report::Denied(Denied::Oversized));
            assert_eq!(
                f.bind().err(),
                Some(Error::InvalidTarget(Closed::RevisionInvalid))
            );
            continue;
        }
        let mut reader = f.reader();
        once(&mut reader, &f).unwrap();
        let json = reader.current(|| f.frame(6)).unwrap().unwrap();
        assert_eq!(json, old.receipt_json());
        for key in [
            "architecture",
            "workspaceWritable",
            "osRelease",
            "health",
            "pty",
            "granted",
            "command",
        ] {
            assert!(!json.contains(&format!("\"{key}\":")));
        }
        assert_eq!(reader.read_calls(), 1);
        assert_eq!(cursor.stream_position().unwrap(), 3);
    }
}

#[cfg(target_os = "linux")]
#[path = "support/registered_owner.rs"]
mod owner;
