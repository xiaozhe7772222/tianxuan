use std::fmt::Write as _;
use tianxuan_workspace_archive::{
    detection::{self, Check},
    guest_display::{self, Canonical},
    observe::{observe_batch, BatchError, Display, Initial, Outcome, Row},
    package_label::{self, Candidate, TextProbe},
    project::{Entity, Failure, Hidden, InitialNames, Snapshot},
    projection::{InvalidObservation, Observation, Pass, Visibility},
    size::{self, Length, Node},
    MetadataProbe, UNLINKED,
};
use Canonical::Key;
use Check::{No, Threw, Yes};

const NAMES: [&str; 15] = [
    "Zulu", "alpha", "Alpha", " 四 ", "demo", "B", " A ", "Ω", "k", "z99", "sdcard", "Y", "q", "X",
    "last",
];

fn outer(filter: u8) -> (&'static str, Initial<'static>) {
    use Initial::{DirectoryThrew, Observed};
    use Observation::{Directory, NotDirectory};
    const A: &str = "/v/i/demo";
    const B: &str = "/v/i/demo/sub";
    let same = |s| (s, Some(s), Some(s));
    let (path, collecting, filtering) = match filter {
        b'!' => return ("/fixture/!", DirectoryThrew),
        b'0' => return ("/fixture/0", Observed(NotDirectory)),
        b'A' => same(A),
        b'Q' => ("/fixture/raw-alias", Some(A), Some(A)),
        b'B' => same(B),
        b'P' => same("/v/i/demo2"),
        b'C' => same("/v/s/team/folder"),
        b'U' => ("/fixture/U", None, None),
        b'F' => ("/fixture/F", Some(B), None),
        b'K' => ("/fixture/K", None, Some(B)),
        b'J' => ("/fixture/J", Some(B), Some(A)),
        b'R' => ("/fixture/R", Some(A), Some(B)),
        b'G' => same("/"),
        b'I' => same("/v/i"),
        b'H' => same("/v/i/demo/sub/grandchild"),
        _ => panic!("synthetic outer profile"),
    };
    (
        path,
        Observed(Directory {
            collecting,
            filtering,
        }),
    )
}

const ROOT: Node = Node {
    parent: None,
    is_directory: Yes,
    link_on_enter: No,
    is_file: No,
    link_on_filter: Threw,
    length: Length::Threw,
    listing: size::Listing::Listed,
};
const fn file(bytes: u64) -> Node {
    Node {
        parent: Some(0),
        is_directory: No,
        link_on_enter: Threw,
        is_file: Yes,
        link_on_filter: No,
        length: Length::Bytes(bytes),
        listing: size::Listing::Threw,
    }
}
const NULL_LIST: Node = Node {
    parent: Some(0),
    listing: size::Listing::Null,
    ..ROOT
};
const ORDINARY: &[Node] = &[ROOT, file(7), file(5)];
const PARTIAL: &[Node] = &[ROOT, file(7), NULL_LIST];
const WRAPPED: &[Node] = &[ROOT, file(i64::MAX as u64), file(1), NULL_LIST];
const FAILED: &[Node] = &[
    ROOT,
    file(7),
    Node {
        length: Length::Threw,
        ..file(0)
    },
];
const POISON: &[Node] = &[Node {
    is_directory: Threw,
    ..ROOT
}];

struct Inputs {
    general: MetadataProbe,
    android: MetadataProbe,
    flutter: MetadataProbe,
    reverse: MetadataProbe,
    kts: TextProbe,
    info: TextProbe,
}

impl Inputs {
    fn new() -> Self {
        let units = "packageName=note"
            .encode_utf16()
            .chain([0xd800])
            .collect::<Vec<_>>();
        Self {
            general: MetadataProbe::from_text("type=GENERAL"),
            android: MetadataProbe::from_text("type=ANDROID"),
            flutter: MetadataProbe::from_text("type=FLUTTER"),
            reverse: MetadataProbe::from_text("type=REVERSE"),
            kts: TextProbe::from_text("namespace='K'"),
            info: TextProbe::from_utf16(&units, i64::MAX),
        }
    }

    fn snapshot(&self, code: u8) -> Snapshot<'_> {
        let mut snap = Snapshot {
            initially_directory: Yes,
            initial_names: InitialNames::Returned(&[]),
            type_inputs: detection::Observations {
                metadata: Some(&self.general),
                pubspec_yaml_exists: Threw,
                ..Default::default()
            },
            label_inputs: package_label::Inputs::default(),
            directory: Key("/v/i/demo"),
            internal_root: Key("/v/i"),
            shared_root: Key("/v/s"),
            size_nodes: POISON,
            size_root_is_file: Threw,
        };
        match code {
            b'g' => snap.size_nodes = ORDINARY,
            b'a' => {
                snap.initial_names = InitialNames::Returned(&[UNLINKED]);
                snap.type_inputs.metadata = Some(&self.android);
                snap.label_inputs.app_build_gradle_kts = Candidate {
                    exists: Yes,
                    probe: Some(&self.kts),
                };
                snap.size_nodes = PARTIAL;
            }
            b'f' => {
                snap.type_inputs.metadata = Some(&self.flutter);
                snap.label_inputs.pubspec_yaml.exists = Threw;
                snap.directory = Key("/v/s/team/folder");
                snap.size_nodes = ORDINARY;
            }
            b'r' => {
                snap.type_inputs.metadata = Some(&self.reverse);
                snap.label_inputs.apk_info_properties = Some(&self.info);
                snap.directory = Key("/v/i/packages/example");
                snap.size_nodes = WRAPPED;
            }
            b'e' => snap.initially_directory = No,
            b'n' => snap.initial_names = InitialNames::Null,
            b't' => {
                snap.initial_names =
                    InitialNames::Returned(&["ordinary", ".tianxuan-import-staging-tx"])
            }
            b'd' => snap.initially_directory = Threw,
            b'l' => snap.initial_names = InitialNames::Threw,
            b'k' => snap.type_inputs.metadata = None,
            b'x' => snap.directory = Key("/outside"),
            b'm' => snap.shared_root = Canonical::Threw,
            b'z' => snap.size_nodes = FAILED,
            b'h' => snap.directory = Canonical::Threw,
            b'i' => snap.internal_root = Canonical::Threw,
            _ => panic!("synthetic conversion profile"),
        }
        snap
    }

    fn rows(&self, code: &str) -> Vec<Row<'_>> {
        if code == "-" {
            return vec![];
        }
        assert_eq!(code.len() % 2, 0);
        code.as_bytes()
            .chunks_exact(2)
            .enumerate()
            .map(|(i, pair)| {
                let (path, initial) = outer(pair[0]);
                Row {
                    entity: Entity {
                        name: NAMES[i],
                        path,
                        created_at_ms: (i / 3) as i64,
                        owns_directory: i % 2 == 0,
                    },
                    initial,
                    conversion: self.snapshot(pair[1]),
                }
            })
            .collect()
    }
}

fn render(view: &Display<'_>) -> String {
    let f = view.fields;
    let mut hex = String::new();
    for unit in f.package_name {
        write!(&mut hex, "{unit:04x}").unwrap();
    }
    if hex.is_empty() {
        hex.push('-');
    }
    format!(
        "{}:{}:{}:{}:{}:{}:{}:{}",
        view.row,
        f.name,
        f.path,
        f.linux_path.display_text(),
        f.size_bytes,
        u8::from(f.owns_directory),
        f.project_type.as_str(),
        hex
    )
}

fn signature(outcome: Outcome) -> &'static str {
    use guest_display::{Error::*, Query};
    use Outcome::{Displayed, ReturnedNull, Suppressed};
    match outcome {
        Displayed => "DLTPGB=ok",
        ReturnedNull(Hidden::NotDirectory) => "D=null",
        ReturnedNull(_) => "DL=null",
        Suppressed(Failure::DirectoryThrew) => "D=!directory",
        Suppressed(Failure::ListingThrew) => "DL=!names",
        Suppressed(Failure::Type(detection::Query::PubspecYaml)) => "DLT=!type",
        Suppressed(Failure::Guest(OutsideBothRoots)) => "DLTPG=!outside",
        Suppressed(Failure::Guest(CanonicalLookupThrew(Query::Directory))) => "DLTPG=!d",
        Suppressed(Failure::Guest(CanonicalLookupThrew(Query::InternalRoot))) => "DLTPG=!i",
        Suppressed(Failure::Guest(CanonicalLookupThrew(Query::SharedRoot))) => "DLTPG=!s",
        Suppressed(Failure::Size(size::Error::Threw {
            row: 2,
            query: size::Query::Length,
        })) => "DLTPGB=!size",
        _ => panic!("unexpected conversion result: {outcome:?}"),
    }
}

#[test]
fn original_observed_batches_match_row_decisions_and_all_seven_fields() {
    let fixture = Inputs::new();
    let (mut batches, mut total, mut aborted) = (0, 0, 0);
    let (mut visible, mut null, mut suppressed, mut filtered) = (0, 0, 0, 0);
    for line in include_str!("../evidence/observe.tsv").lines().skip(1) {
        let c: Vec<_> = line.split('\t').collect();
        assert_eq!(c.len(), 5);
        let rows = fixture.rows(c[0]);
        batches += 1;
        total += rows.len();
        let batch = match observe_batch(&rows) {
            Err(BatchError::DirectoryThrew { row }) => {
                assert_eq!(c[3], format!("!{row}"), "{line}");
                assert_eq!((c[2], c[4]), ("-", "-"));
                aborted += 1;
                continue;
            }
            Err(other) => panic!("malformed fixture: {other:?}"),
            Ok(batch) => batch,
        };
        assert_eq!(c[3], "ok", "{line}");
        assert_eq!(batch.decisions().len(), rows.len());
        let mut conversions = Vec::new();
        let mut output = Vec::new();
        let mut shown = batch.displayed().iter();
        for (i, decision) in batch.decisions().iter().enumerate() {
            assert_eq!(
                decision.visibility.retained(),
                decision.outcome != Outcome::Filtered
            );
            match decision.outcome {
                Outcome::Filtered => {
                    filtered += 1;
                    continue;
                }
                Outcome::ReturnedNull(_) => null += 1,
                Outcome::Suppressed(_) => suppressed += 1,
                Outcome::Displayed => {
                    visible += 1;
                    let display = shown.next().unwrap();
                    assert_eq!(display.row, i);
                    output.push(render(display));
                }
            }
            conversions.push(format!("{i}:{}", signature(decision.outcome)));
        }
        assert!(shown.next().is_none());
        if output.is_empty() {
            output.push("-".into());
        }
        if conversions.is_empty() {
            conversions.push("-".into());
        }
        assert_eq!(conversions.join(","), c[2], "{line}");
        assert_eq!(output.join("|"), c[4], "{line}");
    }
    assert_eq!((batches, total, aborted), (1708, 3515, 147));
    assert_eq!((visible, null, suppressed, filtered), (779, 590, 1060, 717));
}

#[test]
fn equal_paths_aliases_and_tied_times_are_not_an_identity_or_a_sort_key() {
    let fixture = Inputs::new();
    let mut rows = fixture.rows("AgAaQfQr");
    rows[0].entity.created_at_ms = i64::MAX;
    rows[3].entity.created_at_ms = i64::MIN;
    let batch = observe_batch(&rows).unwrap();
    let shown = batch.displayed();
    assert_eq!(shown.len(), 4);
    assert_eq!(
        shown.iter().map(|v| v.fields.name).collect::<Vec<_>>(),
        &NAMES[..4]
    );
    assert_eq!(shown[0].fields.path, shown[1].fields.path);
    assert_ne!(
        shown[0].fields.owns_directory,
        shown[1].fields.owns_directory
    );
    assert_ne!(shown[0].fields.path, shown[2].fields.path);
    assert!(shown[2].review.stored_spelling_differs);
    assert!(shown[1].review.unlink_observed);
    assert_eq!(shown[1].review.estimate.unavailable_listings, 1);
    assert_eq!(
        shown[2].review.label_status,
        package_label::Status::ExistsThrew(package_label::Source::PubspecYaml)
    );
    assert!(shown[2].fields.package_name.is_empty());
    assert_eq!(shown[3].fields.package_name.last(), Some(&0xd800));
    assert_eq!(shown[3].fields.size_bytes, i64::MIN);
    assert!(shown[3].review.estimate.wrapped());
    assert_eq!(shown[3].review.estimate.unavailable_listings, 1);
}

#[test]
fn an_outer_throw_precedes_canonical_validation_and_any_row_conversion() {
    let fixture = Inputs::new();
    let mut rows = fixture.rows("AgQg!g!g");
    rows[0].initial = Initial::Observed(Observation::Directory {
        collecting: Some("bad"),
        filtering: None,
    });
    rows[1].conversion.size_nodes = &[];
    assert_eq!(
        observe_batch(&rows).err(),
        Some(BatchError::DirectoryThrew { row: 2 })
    );
    assert_eq!(
        observe_batch(&rows[..2]).err(),
        Some(BatchError::InvalidProjection(InvalidObservation {
            row: 0,
            pass: Pass::Collecting
        }))
    );
    rows[0].initial = Initial::Observed(Observation::Directory {
        collecting: None,
        filtering: Some("/a/../b"),
    });
    assert_eq!(
        observe_batch(&rows[..2]).err(),
        Some(BatchError::InvalidProjection(InvalidObservation {
            row: 0,
            pass: Pass::Filtering
        }))
    );
}

#[test]
fn child_null_or_failure_never_restores_its_parent_or_drops_a_sibling() {
    let fixture = Inputs::new();
    for child in [
        "Be", "Bn", "Bt", "Bd", "Bl", "Bk", "Bx", "Bh", "Bi", "Bm", "Bz",
    ] {
        let mut rows = fixture.rows(&format!("Ag{child}Pg0gCg"));
        rows[0].conversion.size_nodes = &[];
        rows[3].conversion.initial_names = InitialNames::Returned(&["../ignored"]);
        let batch = observe_batch(&rows).unwrap();
        let decisions = batch.decisions();
        assert_eq!(decisions[0].visibility, Visibility::Ancestor);
        assert_eq!(decisions[0].outcome, Outcome::Filtered);
        assert!(matches!(
            decisions[1].outcome,
            Outcome::ReturnedNull(_) | Outcome::Suppressed(_)
        ));
        assert_eq!(decisions[3].visibility, Visibility::NotDirectory);
        assert_eq!(decisions[3].outcome, Outcome::Filtered);
        assert_eq!(
            batch.displayed().iter().map(|v| v.row).collect::<Vec<_>>(),
            [2, 4]
        );
    }
}

#[test]
fn two_independent_canonical_passes_can_hide_an_alias_even_when_a_lookup_fails() {
    let fixture = Inputs::new();
    let batch = observe_batch(&fixture.rows("AgFgUgQg")).unwrap();
    use Visibility::*;
    assert_eq!(
        batch
            .decisions()
            .iter()
            .map(|d| d.visibility)
            .collect::<Vec<_>>(),
        [Ancestor, KeepUnresolved, KeepUnresolved, Ancestor]
    );
    assert_eq!(
        batch.displayed().iter().map(|v| v.row).collect::<Vec<_>>(),
        [1, 2]
    );
    let changed = observe_batch(&fixture.rows("AgKg")).unwrap();
    assert_eq!(changed.displayed().len(), 2);
    let self_shadowed = observe_batch(&fixture.rows("Jg")).unwrap();
    assert_eq!(self_shadowed.decisions()[0].visibility, Ancestor);
    assert!(self_shadowed.displayed().is_empty());
}

#[test]
fn absent_directory_listing_and_staging_are_not_suppressed_throws() {
    use Outcome::*;
    let fixture = Inputs::new();
    let batch = observe_batch(&fixture.rows("AeAnAtAdAlAg")).unwrap();
    assert_eq!(
        batch
            .decisions()
            .iter()
            .map(|d| d.outcome)
            .collect::<Vec<_>>(),
        [
            ReturnedNull(Hidden::NotDirectory),
            ReturnedNull(Hidden::ListingUnavailable),
            ReturnedNull(Hidden::PendingImport { index: 1 }),
            Suppressed(Failure::DirectoryThrew),
            Suppressed(Failure::ListingThrew),
            Displayed,
        ]
    );
    assert_eq!(batch.displayed()[0].row, 5);
}

#[test]
fn malformed_reached_observations_fail_closed_without_exposing_a_partial_list() {
    let fixture = Inputs::new();
    let mut rows = fixture.rows("AgQgCg");
    let invalid = |reason| Some(BatchError::InvalidConversion { row: 1, reason });
    rows[1].conversion.initial_names = InitialNames::Returned(&[".", "ignored"]);
    assert_eq!(
        observe_batch(&rows).err(),
        invalid(Failure::InvalidDirectName { index: 0 })
    );
    rows[1].conversion = fixture.snapshot(b'g');
    rows[1].conversion.shared_root = Key("bad");
    assert_eq!(
        observe_batch(&rows).err(),
        invalid(Failure::Guest(guest_display::Error::InvalidObservation(
            guest_display::Query::SharedRoot
        )))
    );
    rows[1].conversion = fixture.snapshot(b'g');
    rows[1].conversion.size_nodes = &[];
    assert_eq!(
        observe_batch(&rows).err(),
        invalid(Failure::Size(size::Error::EmptySnapshot))
    );
    let bad_parent = [ROOT, ROOT];
    rows[1].conversion.size_nodes = &bad_parent;
    assert_eq!(
        observe_batch(&rows).err(),
        invalid(Failure::Size(size::Error::InvalidParent { row: 1 }))
    );
    let bad_length = [ROOT, file(u64::MAX)];
    rows[1].conversion.size_nodes = &bad_length;
    assert_eq!(
        observe_batch(&rows).err(),
        invalid(Failure::Size(size::Error::InvalidLength { row: 1 }))
    );
    rows[1].conversion.initial_names = InitialNames::Null;
    assert_eq!(observe_batch(&rows).unwrap().displayed().len(), 2);
}

#[test]
fn projections_are_independent_across_emissions_and_empty_batches() {
    let fixture = Inputs::new();
    let early = observe_batch(&fixture.rows("AgBt")).unwrap();
    assert!(early.displayed().is_empty());
    let second = observe_batch(&fixture.rows("Ag0t")).unwrap();
    assert_eq!(second.displayed().len(), 1);
    assert_eq!(second.displayed()[0].row, 0);
    let empty = observe_batch(&[]).unwrap();
    assert!(empty.decisions().is_empty() && empty.displayed().is_empty());
    assert!(early.displayed().is_empty());
}

// Exercise both paths with the exact same synthetic row builders.
#[path = "support/list.rs"]
mod list;

// Use the same post-read observations for the full synthetic call boundary.
#[path = "support/replay.rs"]
mod replay;
