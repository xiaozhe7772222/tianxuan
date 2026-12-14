//! Fixed in-memory preview checks. No external paths, pointers, text,
//! files, database, FFI export, registration, or authority.
//! The only public input is an integer selecting one of five samples.
use crate::{
    detection::{self, Check},
    discovery::{Item, Kind},
    first_read::{FirstRead, RootListing},
    guest_display::Canonical::Key,
    list::Listed,
    observe::{Decision, Display, Initial, Outcome, Row},
    package_label::{self, Source, Status, TextProbe},
    project::{Entity, InitialNames, Snapshot},
    projection::{Observation, Visibility},
    receipts::{
        Event,
        Observed::{Returned, Threw},
        Visit::{UpsertReturned, UpsertThrew},
    },
    replay::{replay_list, After, Input, Invalid, Stopped},
    size::{Length, Listing, Node, Size},
    MetadataProbe, ProjectType,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Sample {
    Populated,
    Empty,
    ReadThrew,
    RejectFalseDisplay,
    Partial,
}

/// Run a fixed v1 sample, not a live workspace check.
///
/// Success codes: 1 -> 101 (three displays), 2 -> 102 (empty read),
/// 3 -> 103 (second read threw), 4 -> 104 (false display rejected),
/// 5 -> 105 (third upsert threw). -1 rejects an unknown ID before
/// preparing observations. -2 means the observed result did not match.
/// Only the exact expected code passes; no code grants access.
pub fn workspace_sample_v1(id: u32) -> i32 {
    let sample = match id {
        1 => Sample::Populated,
        2 => Sample::Empty,
        3 => Sample::ReadThrew,
        4 => Sample::RejectFalseDisplay,
        5 => Sample::Partial,
        _ => return -1,
    };
    with_history(sample, |input| check_sample(sample, input))
}

fn check_sample(sample: Sample, input: Input<'_>) -> i32 {
    let Ok(report) = replay_list(input) else {
        return -2;
    };
    if sample == Sample::Partial {
        return if report.visits == [UpsertReturned, UpsertReturned, UpsertThrew]
            && matches!(report.display, Err(Stopped::Candidate))
        {
            105
        } else {
            -2
        };
    }
    if report.visits != [UpsertReturned; 3] {
        return -2;
    }
    match (sample, report.display) {
        (Sample::Populated, Ok(listed)) if populated_matches(&listed) => 101,
        (Sample::Empty, Ok(listed))
            if listed.decisions().is_empty()
                && listed.conversion_order().is_empty()
                && listed.displayed().is_empty() =>
        {
            102
        }
        (Sample::ReadThrew, Err(Stopped::SecondRead)) => 103,
        (Sample::RejectFalseDisplay, Err(Stopped::SecondRead)) => {
            // First prove the unmodified trace stopped at read #2. Only then
            // inject an impossible empty observation into that same trace.
            let after = Some(After {
                rows: &[],
                word_boundaries: &[],
            });
            if matches!(
                replay_list(Input { after, ..input }),
                Err(Invalid::AfterWithoutRead)
            ) {
                104
            } else {
                -2
            }
        }
        _ => -2,
    }
}

fn populated_matches(listed: &Listed<'_>) -> bool {
    let [first, second, third] = listed.displayed() else {
        return false;
    };
    listed.conversion_order() == [1, 2, 0]
        && listed.decisions()
            == [Decision {
                visibility: Visibility::KeepNoObservedDescendant,
                outcome: Outcome::Displayed,
            }; 3]
        && fields_match(first, 1)
        && fields_match(second, 2)
        && fields_match(third, 0)
}

// Literal expectations from the legacy reference, not copied at runtime
// from the rows under test. Compare the seven original fields and keep
// the overflow, unavailable subtree and package-probe evidence distinct.
fn fields_match(view: &Display<'_>, row: usize) -> bool {
    let (name, path, guest, bytes, owns, kind, label, status, observed, unavailable) = match row {
        0 => (
            "旧",
            "/v/prior",
            "/workspace/demo",
            12,
            true,
            ProjectType::General,
            &[][..],
            Status::General,
            12,
            0,
        ),
        1 => (
            "Alias",
            "/other/replaced",
            "/sdcard/team/folder",
            12,
            false,
            ProjectType::Flutter,
            &[][..],
            Status::ExistsThrew(Source::PubspecYaml),
            12,
            0,
        ),
        2 => (
            "alias",
            "/other/second",
            "/workspace/packages/example",
            i64::MIN,
            true,
            ProjectType::Reverse,
            &[0x006e, 0x006f, 0x0074, 0x0065, 0xd800][..],
            Status::Matched {
                source: Source::ApkInfoProperties,
                key_offset: 0,
            },
            1u128 << 63,
            1,
        ),
        _ => return false,
    };
    let f = view.fields;
    let review = view.review;
    let estimate = Size {
        legacy_bytes: bytes,
        observed_bytes: observed,
        counted_files: 2,
        unavailable_listings: unavailable,
        ..Size::default()
    };
    view.row == row
        && f.name == name
        && f.path == path
        && f.linux_path.display_text() == guest
        && f.size_bytes == bytes
        && f.owns_directory == owns
        && f.project_type == kind
        && f.package_name == label
        && !review.unlink_observed
        && review.stored_spelling_differs
        && review.type_basis == detection::Basis::Metadata
        && review.label_status == status
        && review.estimate == estimate
}

const ROOT: Node = Node {
    parent: None,
    is_directory: Check::Yes,
    link_on_enter: Check::No,
    is_file: Check::No,
    link_on_filter: Check::Threw,
    length: Length::Threw,
    listing: Listing::Listed,
};
const fn leaf(value: u64) -> Node {
    Node {
        parent: Some(0),
        is_directory: Check::No,
        link_on_enter: Check::Threw,
        is_file: Check::Yes,
        link_on_filter: Check::No,
        length: Length::Bytes(value),
        listing: Listing::Threw,
    }
}
const NORMAL: &[Node] = &[ROOT, leaf(7), leaf(5)];
const WRAPPED: &[Node] = &[
    ROOT,
    leaf(i64::MAX as u64),
    leaf(1),
    Node {
        parent: Some(0),
        listing: Listing::Null,
        ..ROOT
    },
];

const fn entity(
    name: &'static str,
    path: &'static str,
    created_at_ms: i64,
    owns_directory: bool,
) -> Entity<'static> {
    Entity {
        name,
        path,
        created_at_ms,
        owns_directory,
    }
}
const SECOND: [Entity<'static>; 3] = [
    entity("旧", "/v/prior", i64::MIN, true),
    entity("Alias", "/other/replaced", 7, false),
    entity("alias", "/other/second", 7, true),
];

fn events(sample: Sample) -> Vec<Event<'static>> {
    let mut events = Vec::with_capacity(10);
    let partial = sample == Sample::Partial;
    for (name, path, failed) in [
        ("Alias", "/v/space/A/a", false),
        ("b", "/v/space/B/b", false),
        ("z", "/v/space/Z/z", partial),
    ] {
        let time = if failed { -17 } else { 1_700_000_000_123 };
        events.extend([
            Event::FindByName {
                name,
                result: Returned(None),
            },
            Event::LastModified {
                path,
                result: Returned(time),
            },
            Event::Upsert {
                row: entity(name, path, time, false),
                result: if failed { Threw } else { Returned(()) },
            },
        ]);
    }
    match sample {
        Sample::Populated => events.push(Event::SecondRead(Returned(&SECOND))),
        Sample::Empty => events.push(Event::SecondRead(Returned(&[]))),
        Sample::ReadThrew | Sample::RejectFalseDisplay => events.push(Event::SecondRead(Threw)),
        Sample::Partial => {}
    }
    events
}

fn observation<'a>(
    entity: Entity<'static>,
    marker: &'a MetadataProbe,
    dir: &'static str,
) -> Row<'a> {
    Row {
        entity,
        initial: Initial::Observed(Observation::Directory {
            collecting: Some("/v/i/demo"),
            filtering: Some("/v/i/demo"),
        }),
        conversion: Snapshot {
            initially_directory: Check::Yes,
            initial_names: InitialNames::Returned(&[]),
            type_inputs: detection::Observations {
                metadata: Some(marker),
                pubspec_yaml_exists: Check::Threw,
                ..Default::default()
            },
            label_inputs: package_label::Inputs::default(),
            directory: Key(dir),
            internal_root: Key("/v/i"),
            shared_root: Key("/v/s"),
            size_nodes: NORMAL,
            size_root_is_file: Check::Threw,
        },
    }
}

// All literals below are opaque synthetic observations; none are resolved.
// No TSV, JSON, user-provided history or directory handle enters this path.
fn with_history<T>(sample: Sample, inspect: impl FnOnce(Input<'_>) -> T) -> T {
    let alias = MetadataProbe::from_text("name=Alias\ntype=GENERAL\n");
    let dir = |key| Item {
        key,
        kind: Kind::Directory,
    };
    let marker = |key| Item {
        key,
        kind: Kind::Metadata(&alias),
    };
    let tree = [
        marker("B/b/.tianxuan-project.properties"),
        dir("B/b"),
        dir("B"),
        marker("A/a/.tianxuan-project.properties"),
        dir("A/a"),
        dir("A"),
        marker("Z/z/.tianxuan-project.properties"),
        dir("Z/z"),
        dir("Z"),
    ];
    let receipts = events(sample);
    let input = Input {
        first: FirstRead::Rows(&[]),
        root: Key("/v/space"),
        listing: RootListing::Entries(&tree),
        receipts: &receipts,
        after: None,
    };
    if sample != Sample::Populated {
        let after = (sample == Sample::Empty).then_some(After {
            rows: &[],
            word_boundaries: &[],
        });
        return inspect(Input { after, ..input });
    }
    let general = MetadataProbe::from_text("type=GENERAL");
    let flutter = MetadataProbe::from_text("type=FLUTTER");
    let reverse = MetadataProbe::from_text("type=REVERSE");
    let units: Vec<_> = "packageName=note".encode_utf16().chain([0xd800]).collect();
    let info = TextProbe::from_utf16(&units, i64::MAX);
    let a = observation(SECOND[0], &general, "/v/i/demo");
    let mut b = observation(SECOND[1], &flutter, "/v/s/team/folder");
    b.conversion.label_inputs.pubspec_yaml.exists = Check::Threw;
    let mut c = observation(SECOND[2], &reverse, "/v/i/packages/example");
    c.conversion.label_inputs.apk_info_properties = Some(&info);
    c.conversion.size_nodes = WRAPPED;
    let rows = [a, b, c];
    let after = Some(After {
        rows: &rows,
        word_boundaries: &[],
    });
    inspect(Input { after, ..input })
}

#[cfg(test)]
#[path = "samples_tests.rs"]
mod tests;
