use std::collections::BTreeSet;
use tianxuan_workspace_archive::{
    discovery::{discover, Candidate, Item, Kind, NameSource, SnapshotError, DISCOVERY_DEPTH},
    MetadataProbe, MAX_METADATA_UNITS,
};

fn list(raw: &str) -> Vec<&str> {
    raw.split(',').filter(|s| *s != "-").collect()
}

fn decode_marker(hex: &str) -> MetadataProbe {
    assert_eq!(hex.len() % 4, 0);
    let units: Vec<_> = (0..hex.len())
        .step_by(4)
        .map(|i| u16::from_str_radix(&hex[i..i + 4], 16).unwrap())
        .collect();
    MetadataProbe::from_utf16(&units)
}

fn dir(key: &str) -> Item<'_> {
    Item {
        key,
        kind: Kind::Directory,
    }
}

fn pairs(rows: &[Candidate<'_>]) -> String {
    if rows.is_empty() {
        return "-".into();
    }
    rows.iter()
        .map(|c| format!("{}={}", c.name, c.key))
        .collect::<Vec<_>>()
        .join(",")
}

#[test]
fn all_original_discover_results_match_in_order_even_with_reversed_input() {
    let (mut cases, mut nodes, mut empty, mut additions) = (0, 0, 0, 0);
    for line in include_str!("../evidence/discovery.tsv").lines().skip(1) {
        let row: Vec<_> = line.split('\t').collect();
        assert_eq!(row.len(), 7);
        let items: Vec<_> = list(row[2])
            .iter()
            .map(|s| s.splitn(3, ':').collect::<Vec<_>>())
            .collect();
        let probes: Vec<_> = items
            .iter()
            .map(|f| f.get(2).map(|hex| decode_marker(hex)))
            .collect();
        let mut entries: Vec<_> = items
            .iter()
            .zip(&probes)
            .map(|(f, probe)| Item {
                key: f[1],
                kind: match f[0] {
                    "D" => Kind::Directory,
                    "F" => Kind::ChildrenUnavailable,
                    "Q" => Kind::NamesUnavailable,
                    "S" => Kind::Link,
                    "X" => Kind::Other,
                    "N" => Kind::NonCanonical,
                    "C" => Kind::CanonicalLookupFailed,
                    "M" => Kind::Metadata(probe.as_ref().unwrap()),
                    _ => panic!("unexpected snapshot item"),
                },
            })
            .collect();
        let (keys, names) = (list(row[3]), list(row[4]));
        let run = |input: &[Item<'_>]| {
            let found = discover((row[1] == "1").then_some(input), &keys, &names).unwrap();
            assert_eq!(pairs(&found), row[5], "{}", row[0]);
            assert_eq!(found.len(), row[6].parse::<usize>().unwrap());
            let mut seen_keys = BTreeSet::new();
            let mut seen_names = BTreeSet::new();
            for c in &found {
                assert!(!c.owns_directory());
                assert!(seen_keys.insert(c.key));
                assert!(seen_names.insert(c.name.as_str()));
                assert!(!names.contains(&c.name.as_str()));
                assert!(!keys.contains(&c.key));
            }
            found.len()
        };
        let count = run(&entries);
        entries.reverse();
        assert_eq!(run(&entries), count);
        cases += 1;
        nodes += entries.len();
        empty += usize::from(count == 0);
        additions += count;
    }
    assert_eq!((cases, nodes, empty, additions), (144, 575, 55, 119));
}

#[test]
fn type_presence_is_distinct_from_type_recognition_and_alias_validation() {
    for kind in ["", "ANDROID", "unknown", "android"] {
        let marker = MetadataProbe::from_text(&format!("type={kind}\nname=  Preferred  \n"));
        let tree = [
            dir("parent"),
            dir("parent/item"),
            Item {
                key: "parent/item/.tianxuan-project.properties",
                kind: Kind::Metadata(&marker),
            },
        ];
        let preferred = discover(Some(&tree), &[], &[]).unwrap();
        assert_eq!(preferred[0].source, NameSource::MarkerAlias);
        assert_eq!(pairs(&preferred), "Preferred=parent/item");
        let fallback = discover(Some(&tree), &[], &["Preferred"]).unwrap();
        assert_eq!(fallback[0].source, NameSource::MarkedDirectoryName);
        assert_eq!(pairs(&fallback), "item=parent/item");
        assert!(discover(Some(&tree), &[], &["Preferred", "item"])
            .unwrap()
            .is_empty());
    }
    let marked = MetadataProbe::from_text("name=Alias\ntype=ANDROID");
    let rows = [
        dir(" top"),
        dir("bottom "),
        dir("group"),
        dir("group/ valid "),
        dir("plain"),
        Item {
            key: "group/ valid /.tianxuan-project.properties",
            kind: Kind::Metadata(&marked),
        },
    ];
    let found = discover(Some(&rows), &[], &[]).unwrap();
    assert_eq!(pairs(&found), "Alias=group/ valid ,plain=plain");
    assert_eq!(found[1].source, NameSource::UnmarkedTopLevel);
    assert_eq!(
        pairs(&discover(Some(&rows), &[], &["Alias"]).unwrap()),
        "plain=plain"
    );
}

#[test]
fn metadata_probe_cutoff_preserves_empty_type_and_never_repairs_a_broken_alias() {
    let run = |probe: &MetadataProbe| {
        let tree = [
            dir("team"),
            dir("team/old"),
            Item {
                key: "team/old/.tianxuan-project.properties",
                kind: Kind::Metadata(probe),
            },
        ];
        pairs(&discover(Some(&tree), &[], &[]).unwrap())
    };
    let end = |n| MetadataProbe::from_text(&("中".repeat(n) + "\ntype=ANDROID"));
    assert_eq!(run(&end(MAX_METADATA_UNITS - 6)), "old=team/old");
    assert_eq!(run(&end(MAX_METADATA_UNITS - 5)), "team=team");
    let truncated = "type=\nname=A"
        .encode_utf16()
        .chain([0xd800])
        .collect::<Vec<_>>();
    assert_eq!(run(&MetadataProbe::from_utf16(&truncated)), "old=team/old");
}

#[test]
fn arbitrary_enumeration_order_cannot_change_the_utf16_alias_winner() {
    let common = MetadataProbe::from_text("type=GENERAL\nname=common");
    let later = MetadataProbe::from_text("type=\nname=Later");
    let mut nodes = [
        dir("😀"),
        Item {
            key: "😀/.tianxuan-project.properties",
            kind: Kind::Metadata(&common),
        },
        dir("\u{e000}"),
        Item {
            key: "\u{e000}/.tianxuan-project.properties",
            kind: Kind::Metadata(&common),
        },
        dir("終"),
        Item {
            key: "終/.tianxuan-project.properties",
            kind: Kind::Metadata(&later),
        },
    ];
    fn permute(rows: &mut [Item<'_>], i: usize) -> usize {
        if i == rows.len() {
            let found = discover(Some(rows), &[], &[]).unwrap();
            assert_eq!(pairs(&found), "Later=終,common=😀");
            return 1;
        }
        let mut count = 0;
        for j in i..rows.len() {
            rows.swap(i, j);
            count += permute(rows, i + 1);
            rows.swap(i, j);
        }
        count
    }
    assert_eq!(permute(&mut nodes, 0), 720);
}

#[test]
fn registration_uses_exact_segment_boundaries_even_for_absent_descendants() {
    let t = [dir("a"), dir("a.b"), dir("ab"), dir("a-b"), dir("x")];
    let keys = ["a!", "a/deep/missing", "a0", "a.b/sub", "a-b2", "xab"];
    let found = discover(Some(&t), &keys, &["ab"]).unwrap();
    assert_eq!(pairs(&found), "a-b=a-b,x=x");
    // Denial by a missing descendant must not consume the preferred alias.
    let m = MetadataProbe::from_text("name=Alias\ntype=\n");
    let t = [
        dir("a"),
        dir("b"),
        Item {
            key: "a/.tianxuan-project.properties",
            kind: Kind::Metadata(&m),
        },
        Item {
            key: "b/.tianxuan-project.properties",
            kind: Kind::Metadata(&m),
        },
    ];
    assert_eq!(
        pairs(&discover(Some(&t), &["a/known"], &[]).unwrap()),
        "Alias=b"
    );
}

#[test]
fn a_pending_or_unlinked_child_suppresses_only_its_ancestors_not_siblings() {
    let m = MetadataProbe::from_text("type=ANDROID\n");
    for name in [
        ".tianxuan-import-staging",
        ".tianxuan-import-staging-",
        ".tianxuan-import-staging-any",
        ".tianxuan-unlinked-project",
    ] {
        let key = format!("top/old/{name}");
        for kind in [
            Kind::Other,
            Kind::Link,
            Kind::NonCanonical,
            Kind::Directory,
            Kind::CanonicalLookupFailed,
        ] {
            let items = [
                dir("top"),
                dir("top/old"),
                Item { key: &key, kind },
                dir("next"),
                dir("top/ready"),
                Item {
                    key: "top/ready/.tianxuan-project.properties",
                    kind: Kind::Metadata(&m),
                },
            ];
            assert_eq!(
                pairs(&discover(Some(&items), &[], &[]).unwrap()),
                "next=next,ready=top/ready"
            );
            assert!(discover(Some(&items[..3]), &[], &[]).unwrap().is_empty());
        }
    }
    let unavailable = [
        dir("top"),
        Item {
            key: "top/child",
            kind: Kind::NamesUnavailable,
        },
    ];
    assert!(discover(Some(&unavailable), &[], &[]).unwrap().is_empty());
    let later_listing_failed = [
        Item {
            key: "top",
            kind: Kind::ChildrenUnavailable,
        },
        dir("top/child"),
        Item {
            key: "top/child/.tianxuan-project.properties",
            kind: Kind::Metadata(&m),
        },
    ];
    assert_eq!(
        pairs(&discover(Some(&later_listing_failed), &[], &[]).unwrap()),
        "top=top"
    );
}

#[test]
fn depth_is_relative_to_the_root_and_late_markers_do_not_extend_the_scan() {
    assert_eq!(DISCOVERY_DEPTH, 3);
    let marker = MetadataProbe::from_text("type=GENERAL\nname=inner");
    let nodes = [
        dir("top"),
        dir("top/team"),
        dir("top/team/l3"),
        dir("top/team/l3/l4"),
        Item {
            key: "top/team/l3/l4/.tianxuan-project.properties",
            kind: Kind::Metadata(&marker),
        },
    ];
    // This is an old fallback, NOT proof that top is a project or may be deleted.
    let result = discover(Some(&nodes), &[], &[]).unwrap();
    assert_eq!(pairs(&result), "top=top");
    assert!(!result[0].owns_directory());
    assert!(discover(Some(&nodes), &["top/team/l3/l4"], &[])
        .unwrap()
        .is_empty());
    let mut shallower = nodes;
    shallower[4].key = "top/team/l3/.tianxuan-project.properties";
    assert_eq!(
        pairs(&discover(Some(&shallower), &[], &[]).unwrap()),
        "inner=top/team/l3"
    );
}

#[test]
fn invalid_virtual_topology_fails_without_partially_returned_candidates() {
    for bad in [
        "", ".", "..", "/root", "root/", "a//b", "a/./b", "a/../b", "a\0b",
    ] {
        assert_eq!(
            discover(Some(&[dir("ok"), dir(bad)]), &[], &[]),
            Err(SnapshotError::InvalidKey)
        );
        assert_eq!(
            discover(Some(&[dir("ok")]), &[bad], &[]),
            Err(SnapshotError::InvalidKey)
        );
    }
    assert_eq!(
        discover(Some(&[dir("a"), dir("a")]), &[], &[]),
        Err(SnapshotError::DuplicateKey)
    );
    assert_eq!(
        discover(Some(&[dir("top"), dir("absent/leaf")]), &[], &[]),
        Err(SnapshotError::MissingParent)
    );
    for kind in [Kind::Link, Kind::Other] {
        assert_eq!(
            discover(Some(&[Item { key: "x", kind }, dir("x/sub")]), &[], &[]),
            Err(SnapshotError::NotADirectory)
        );
    }
    let marker = MetadataProbe::from_text("type=GENERAL");
    let fake = [
        dir("top"),
        Item {
            key: "top/not-metadata",
            kind: Kind::Metadata(&marker),
        },
    ];
    assert_eq!(
        discover(Some(&fake), &[], &[]),
        Err(SnapshotError::MisplacedProbe)
    );
    assert!(discover(None, &[], &[]).unwrap().is_empty());
}
