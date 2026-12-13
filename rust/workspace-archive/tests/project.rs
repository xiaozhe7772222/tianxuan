use std::fmt::Write as _;
use tianxuan_workspace_archive::{
    detection::{self, Check, Child, Listing},
    guest_display::{self, Canonical},
    package_label::{self, Candidate, TextProbe},
    project::{project_from_entity, Conversion, Entity, Failure, Hidden, InitialNames, Snapshot},
    size::{self, Length, Node},
    MetadataProbe, ProjectType, METADATA, UNLINKED,
};
use Canonical::Key;
use Check::{No, Threw, Yes};

fn entity(id: &str) -> Entity<'static> {
    let (name, path, created_at_ms, owns_directory) = match id {
        "A" => ("linked-project", "/fixture/stored", i64::MIN, false),
        "B" => ("demo", "/v/i/demo", i64::MAX, true),
        "C" => ("sdcard", "/v/s/team/folder", 0, false),
        "D" => (" raw 名 ", "/v/i/odd", 42, true),
        _ => panic!("row"),
    };
    Entity {
        name,
        path,
        created_at_ms,
        owns_directory,
    }
}

fn gates(code: &str) -> (Check, InitialNames<'static>) {
    use InitialNames::{Null, Returned};
    match code {
        "0" => (No, InitialNames::Threw),
        "!" => (Check::Threw, InitialNames::Threw),
        "N" => (Yes, Null),
        "E" => (Yes, InitialNames::Threw),
        "L" => (Yes, Returned(&[".tianxuan-import-staging"])),
        "P" => (Yes, Returned(&[".tianxuan-import-staging-"])),
        "T" => (Yes, Returned(&["ordinary", ".tianxuan-import-staging-tx"])),
        "S" => (
            Yes,
            Returned(&["ordinary", UNLINKED, ".tianxuan-import-staging-old"]),
        ),
        "U" => (Yes, Returned(&[UNLINKED])),
        "M" => (Yes, Returned(&[METADATA])),
        "C" => (Yes, Returned(&[])),
        "F" => (
            Yes,
            Returned(&[".tianxuan-import-staging2", ".TIANXUAN-IMPORT-STAGING"]),
        ),
        _ => panic!("gate"),
    }
}

fn tree(code: &str) -> (Check, Vec<Node>) {
    let root = Node {
        parent: None,
        is_directory: Yes,
        link_on_enter: No,
        is_file: No,
        link_on_filter: Threw,
        listing: size::Listing::Listed,
        length: Length::Threw,
    };
    let file = |bytes| Node {
        parent: Some(0),
        is_directory: No,
        link_on_enter: Threw,
        is_file: Yes,
        link_on_filter: No,
        listing: size::Listing::Threw,
        length: Length::Bytes(bytes),
    };
    let max = file(i64::MAX as u64);
    let partial = Node {
        parent: Some(0),
        listing: size::Listing::Null,
        ..root
    };
    match code {
        "F" => (Threw, vec![root, file(7), file(5)]),
        "P" => (Threw, vec![root, file(7), partial]),
        "W" => (Threw, vec![root, max, file(1)]),
        "Z" => (Threw, vec![root, max, max, file(2)]),
        "L" => (
            Threw,
            vec![Node {
                link_on_enter: Yes,
                listing: size::Listing::Threw,
                ..root
            }],
        ),
        "T" => (
            Threw,
            vec![
                root,
                file(7),
                Node {
                    length: Length::Threw,
                    ..file(0)
                },
            ],
        ),
        "C" => (
            No,
            vec![Node {
                is_directory: No,
                ..root
            }],
        ),
        "R" => (
            Yes,
            vec![Node {
                parent: None,
                ..file(13)
            }],
        ),
        "B" => (Threw, vec![root, max, file(1), partial]),
        "D" => (
            Threw,
            vec![Node {
                is_directory: Threw,
                ..root
            }],
        ),
        _ => panic!("size"),
    }
}

struct Fixture {
    marker: MetadataProbe,
    children: Vec<Child<'static>>,
    unpacked: [Child<'static>; 1],
    kts: TextProbe,
    groovy: TextProbe,
    yaml: TextProbe,
    info: TextProbe,
    root_is_file: Check,
    nodes: Vec<Node>,
}

impl Fixture {
    fn new(kind: &str, label: &str, bytes: &str) -> Self {
        let (root_is_file, nodes) = tree(bytes);
        let marker = MetadataProbe::from_text(match kind {
            "G" => "type=GENERAL",
            "A" => "type=ANDROID",
            "F" => "type=FLUTTER",
            "R" => "type=REVERSE",
            _ => "type=UNKNOWN",
        });
        let children = match kind {
            "r" => vec![Child::new("demo.ApK", Yes).unwrap()],
            "d" => vec![Child::new("unpacked", No).unwrap()],
            _ => vec![],
        };
        let control = label == "C";
        let info = if control {
            let units = "packageName=note"
                .encode_utf16()
                .chain([0xd800])
                .collect::<Vec<_>>();
            TextProbe::from_utf16(&units, i64::MAX)
        } else {
            TextProbe::from_text("packageName=I")
        };
        Self {
            marker,
            children,
            unpacked: [Child::new("classes2.dex", Yes).unwrap()],
            kts: TextProbe::from_text(if control {
                "// namespace='not trusted'"
            } else {
                "namespace='K'"
            }),
            groovy: TextProbe::from_text("applicationId='G'"),
            yaml: TextProbe::from_text(if control {
                "username: two-parts"
            } else {
                "name: Y"
            }),
            info,
            root_is_file,
            nodes,
        }
    }

    fn snapshot(&self, gate: &str, kind: &str, label: &str, guest: &str) -> Snapshot<'_> {
        let (initially_directory, initial_names) = gates(gate);
        let type_inputs = detection::Observations {
            metadata: Some(&self.marker),
            pubspec_yaml_exists: match kind {
                "!" => Threw,
                "f" => Yes,
                _ => No,
            },
            app_build_gradle_kts_exists: if kind == "a" { Yes } else { No },
            root_children: if self.children.is_empty() {
                Listing::Null
            } else {
                Listing::Entries(&self.children)
            },
            unpacked_is_directory: if kind == "d" { Yes } else { No },
            unpacked_children: Listing::Entries(&self.unpacked),
            ..Default::default()
        };
        let exists = match label {
            "!" => Threw,
            "M" => No,
            _ => Yes,
        };
        let available = !matches!(label, "!" | "M" | "N");
        let label_inputs = package_label::Inputs {
            app_build_gradle_kts: Candidate {
                exists: if label == "G" { No } else { exists },
                probe: available.then_some(&self.kts),
            },
            app_build_gradle: Candidate {
                exists,
                probe: available.then_some(&self.groovy),
            },
            pubspec_yaml: Candidate {
                exists,
                probe: available.then_some(&self.yaml),
            },
            apk_info_properties: available.then_some(&self.info),
        };
        let directory = match guest {
            "I" | "i" | "s" => Key("/v/i/demo"),
            "N" => Key("/v/i/packages/example"),
            "S" => Key("/v/s/team/folder"),
            "R" => Key("/v/s"),
            "P" => Key("/v/i"),
            "d" => Canonical::Threw,
            "x" => Key("/outside"),
            _ => panic!("guest"),
        };
        Snapshot {
            initially_directory,
            initial_names,
            type_inputs,
            label_inputs,
            directory,
            internal_root: if guest == "i" {
                Canonical::Threw
            } else {
                Key("/v/i")
            },
            shared_root: if guest == "s" {
                Canonical::Threw
            } else {
                Key("/v/s")
            },
            size_nodes: &self.nodes,
            size_root_is_file: self.root_is_file,
        }
    }
}

fn verdict(out: &Result<Conversion<'_>, Failure>) -> (&'static str, &'static str) {
    use guest_display::{Error::*, Query};
    match out {
        Ok(Conversion::Hidden(Hidden::NotDirectory)) => ("D", "null"),
        Ok(Conversion::Hidden(_)) => ("DL", "null"),
        Ok(Conversion::Display { .. }) => ("DLTPGB", "ok"),
        Err(Failure::DirectoryThrew) => ("D", "!directory"),
        Err(Failure::ListingThrew) => ("DL", "!names"),
        Err(Failure::Type(detection::Query::PubspecYaml)) => ("DLT", "!type"),
        Err(Failure::Guest(CanonicalLookupThrew(Query::Directory))) => ("DLTPG", "!d"),
        Err(Failure::Guest(CanonicalLookupThrew(Query::InternalRoot))) => ("DLTPG", "!i"),
        Err(Failure::Guest(CanonicalLookupThrew(Query::SharedRoot))) => ("DLTPG", "!s"),
        Err(Failure::Guest(OutsideBothRoots)) => ("DLTPG", "!outside"),
        Err(Failure::Size(size::Error::Threw { .. })) => ("DLTPGB", "!size"),
        _ => panic!("unexpected error"),
    }
}

#[test]
fn compare_original_single_row_outcomes_and_each_of_the_seven_fields() {
    let (mut cases, mut events, mut ok, mut hidden, mut errors) = (0, 0, 0, 0, 0);
    let (mut partial, mut wrapped, mut nonempty) = (0, 0, 0);
    for line in include_str!("../evidence/project.tsv").lines().skip(1) {
        let c: Vec<_> = line.split('\t').collect();
        assert_eq!(c.len(), 15);
        let fixture = Fixture::new(c[2], c[3], c[5]);
        let snapshot = fixture.snapshot(c[1], c[2], c[3], c[4]);
        let row = entity(c[0]);
        let out = project_from_entity(row, &snapshot);
        assert_eq!(verdict(&out), (c[6], c[7]), "{line}");
        cases += 1;
        events += c[6].len();
        if let Ok(Conversion::Display { fields, review }) = out {
            assert_eq!(fields.name, c[8]);
            assert_eq!(fields.path, c[9]);
            assert_eq!(fields.linux_path.display_text(), c[10]);
            assert_eq!(fields.size_bytes, c[11].parse::<i64>().unwrap());
            assert_eq!(fields.owns_directory, c[12] == "1");
            assert_eq!(fields.project_type.as_str(), c[13]);
            let mut hex = String::new();
            for unit in fields.package_name {
                write!(&mut hex, "{unit:04x}").unwrap();
            }
            assert_eq!(if hex.is_empty() { "-" } else { &hex }, c[14], "{line}");
            assert_eq!(review.unlink_observed, c[1] == "U");
            assert_eq!(
                review.stored_spelling_differs,
                snapshot.directory != Key(row.path)
            );
            assert_eq!(fields.size_bytes, review.estimate.legacy_bytes);
            nonempty += usize::from(!fields.package_name.is_empty());
            partial += usize::from(review.estimate.unavailable_listings != 0);
            wrapped += usize::from(review.estimate.wrapped());
            ok += 1;
        } else {
            assert!(c[8..].iter().all(|&field| field == "-"));
            if out.is_err() {
                errors += 1
            } else {
                hidden += 1
            }
        }
    }
    assert_eq!(
        (cases, events, ok, hidden, errors),
        (930, 5008, 676, 30, 224)
    );
    assert_eq!((partial, wrapped, nonempty), (184, 274, 490));
}

#[test]
fn initial_gate_hides_only_before_type_and_distinguishes_null_from_throw() {
    let fixture = Fixture::new("!", "!", "D");
    for (gate, reason) in [
        ("0", Hidden::NotDirectory),
        ("N", Hidden::ListingUnavailable),
        ("L", Hidden::PendingImport { index: 0 }),
        ("P", Hidden::PendingImport { index: 0 }),
        ("T", Hidden::PendingImport { index: 1 }),
        ("S", Hidden::PendingImport { index: 2 }),
    ] {
        let mut s = fixture.snapshot(gate, "!", "!", "d");
        s.size_nodes = &[];
        assert!(
            matches!(project_from_entity(entity("D"),&s),Ok(Conversion::Hidden(other)) if other==reason)
        );
    }
    for (gate, error) in [
        ("!", Failure::DirectoryThrew),
        ("E", Failure::ListingThrew),
        ("F", Failure::Type(detection::Query::PubspecYaml)),
        ("U", Failure::Type(detection::Query::PubspecYaml)),
    ] {
        let s = fixture.snapshot(gate, "!", "!", "d");
        assert!(matches!(project_from_entity(entity("A"),&s),Err(other) if other==error));
    }
}

#[test]
fn untrusted_original_alias_stored_spelling_and_ownership_bit_are_display_only() {
    let fixture = Fixture::new("G", "Y", "L");
    let s = fixture.snapshot("U", "G", "Y", "R");
    for created_at_ms in [i64::MIN, 0, i64::MAX] {
        for owns_directory in [false, true] {
            let row = Entity {
                created_at_ms,
                owns_directory,
                ..entity("D")
            };
            let Ok(Conversion::Display { fields, review }) = project_from_entity(row, &s) else {
                panic!()
            };
            assert_eq!((fields.name, fields.path), (" raw 名 ", "/v/i/odd"));
            assert_eq!(fields.owns_directory, owns_directory);
            assert!(review.unlink_observed && review.stored_spelling_differs);
            assert!(fields.linux_path.is_root());
            assert_eq!(fields.linux_path.display_text(), "/sdcard");
            assert_eq!(fields.project_type, ProjectType::General);
            assert_eq!(review.type_basis, detection::Basis::Metadata);
            assert_eq!(review.label_status, package_label::Status::General);
            assert_eq!(review.estimate.skipped_link_directories, 1);
        }
    }
}

#[test]
fn label_failure_can_be_empty_but_later_guest_or_size_failure_has_no_row() {
    let fixture = Fixture::new("F", "!", "F");
    let mut s = fixture.snapshot("C", "F", "!", "I");
    let Ok(Conversion::Display { fields, review }) = project_from_entity(entity("B"), &s) else {
        panic!()
    };
    assert!(fields.package_name.is_empty());
    assert_eq!(
        review.label_status,
        package_label::Status::ExistsThrew(package_label::Source::PubspecYaml)
    );
    s.size_nodes = &[];
    s.shared_root = Canonical::Threw;
    assert!(matches!(
        project_from_entity(entity("B"), &s),
        Err(Failure::Guest(guest_display::Error::CanonicalLookupThrew(
            guest_display::Query::SharedRoot
        )))
    ));
    s.shared_root = Key("/v/s");
    assert!(matches!(
        project_from_entity(entity("B"), &s),
        Err(Failure::Size(size::Error::EmptySnapshot))
    ));
}

#[test]
fn independent_later_observations_can_disagree_with_the_initial_gate() {
    let fixture = Fixture::new("f", "M", "R");
    let s = fixture.snapshot("C", "f", "M", "I");
    let Ok(Conversion::Display { fields, review }) = project_from_entity(entity("B"), &s) else {
        panic!()
    };
    assert_eq!(fields.project_type, ProjectType::Flutter);
    assert_eq!(review.label_status, package_label::Status::Missing);
    assert!(fields.package_name.is_empty());
    assert_eq!(fields.size_bytes, 13);
    assert_eq!(review.estimate.counted_files, 1);
    assert!(!review.stored_spelling_differs);
}

#[test]
fn wrapped_and_partial_estimates_are_not_silently_clamped_or_treated_as_complete() {
    for (case, expected, observed, partial) in [
        ("P", 7, 7, true),
        ("W", i64::MIN, 1u128 << 63, false),
        ("Z", 0, 1u128 << 64, false),
        ("B", i64::MIN, 1u128 << 63, true),
    ] {
        let f = Fixture::new("R", "C", case);
        let s = f.snapshot("C", "R", "C", "S");
        let Ok(Conversion::Display { fields, review }) = project_from_entity(entity("C"), &s)
        else {
            panic!()
        };
        assert_eq!(fields.size_bytes, expected);
        assert_eq!(review.estimate.observed_bytes, observed);
        assert_eq!(review.estimate.wrapped(), case != "P");
        assert_eq!(review.estimate.unavailable_listings > 0, partial);
        assert_eq!(fields.package_name.last(), Some(&0xd800));
    }
}

#[test]
fn malformed_supplied_names_are_not_canonicalized_into_gate_values() {
    let fixture = Fixture::new("G", "Y", "F");
    for bad in [".", "..", "", "a/b", "a\0b"] {
        let names = ["first", bad];
        let mut s = fixture.snapshot("C", "G", "Y", "I");
        s.initial_names = InitialNames::Returned(&names);
        assert!(matches!(
            project_from_entity(entity("B"), &s),
            Err(Failure::InvalidDirectName { index: 1 })
        ));
    }
    let mut s = fixture.snapshot("C", "G", "Y", "I");
    s.initial_names = InitialNames::Returned(&[".tianxuan-import-staging", "a/b"]);
    assert!(matches!(
        project_from_entity(entity("B"), &s),
        Ok(Conversion::Hidden(Hidden::PendingImport { index: 0 }))
    ));
}
