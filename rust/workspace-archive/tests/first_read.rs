use std::collections::BTreeMap;
use tianxuan_workspace_archive::{
    discovery::{Candidate, Item, Kind, NameSource, SnapshotError},
    first_read::{review_discovery, Existing, Failure, FirstRead, RootListing, Scope},
    guest_display::Canonical::{self, Key, Threw},
    project::Entity,
    MetadataProbe, METADATA, UNLINKED,
};

fn split(cell: &str) -> Vec<&str> {
    if cell == "-" {
        Vec::new()
    } else {
        cell.split(',').collect()
    }
}
fn joined(items: impl Iterator<Item = String>) -> String {
    let text = items.collect::<Vec<_>>().join(",");
    if text.is_empty() {
        "-".into()
    } else {
        text
    }
}
fn pairs(found: &[Candidate<'_>]) -> String {
    joined(
        found
            .iter()
            .map(|entry| format!("{}={}", entry.name, entry.key)),
    )
}
fn directory(key: &str) -> Item<'_> {
    Item {
        key,
        kind: Kind::Directory,
    }
}
fn existing<'a>(name: &'a str, canonical: Canonical<'a>, row: usize) -> Existing<'a> {
    // Deliberately different from the per-row canonical lookups.
    Existing {
        entity: Entity {
            name,
            path: ["/v/space/app", "/v/space/A/a", "/fixture/path"][row % 3],
            created_at_ms: row as i64,
            owns_directory: row % 2 == 0,
        },
        canonical,
    }
}
fn canonical(code: &str) -> Canonical<'_> {
    if code == "!" {
        Threw
    } else {
        Key(code)
    }
}
fn marker(hex: &str) -> MetadataProbe {
    assert_eq!(hex.len() % 4, 0);
    let units: Vec<_> = (0..hex.len())
        .step_by(4)
        .map(|i| u16::from_str_radix(&hex[i..i + 4], 16).unwrap())
        .collect();
    MetadataProbe::from_utf16(&units)
}

#[test]
fn real_first_read_expression_and_discovery_on_virtual_snapshots() {
    let trees: BTreeMap<_, _> = include_str!("../evidence/discovery.tsv")
        .lines()
        .skip(1)
        .map(|line| {
            let c: Vec<_> = line.split('\t').collect();
            (c[0], (c[2], c[5]))
        })
        .collect();
    let (mut cases, mut mirrors, mut candidates, mut empty, mut null_roots) = (0, 0, 0, 0, 0);
    let (mut reads, mut roots, mut listings) = (0, 0, 0);
    let (mut all, mut reservations, mut names, mut keys, mut descendants) = (0, 0, 0, 0, 0);
    let mut scopes = [0; 4];
    for line in include_str!("../evidence/first-read.tsv").lines().skip(1) {
        let c: Vec<_> = line.split('\t').collect();
        assert_eq!(c.len(), 11);
        assert_eq!(split(c[9]).len(), c[10].parse::<usize>().unwrap());
        cases += 1;
        let (data, mirror) = trees[c[1]];
        let nodes: Vec<_> = split(data)
            .iter()
            .map(|s| s.splitn(3, ':').collect::<Vec<_>>())
            .collect();
        let probes: Vec<_> = nodes
            .iter()
            .map(|node| node.get(2).map(|hex| marker(hex)))
            .collect();
        let tree: Vec<_> = nodes
            .iter()
            .zip(&probes)
            .map(|(node, probe)| Item {
                key: node[1],
                kind: match node[0] {
                    "D" => Kind::Directory,
                    "F" => Kind::ChildrenUnavailable,
                    "Q" => Kind::NamesUnavailable,
                    "S" => Kind::Link,
                    "X" => Kind::Other,
                    "N" => Kind::NonCanonical,
                    "C" => Kind::CanonicalLookupFailed,
                    "M" => Kind::Metadata(probe.as_ref().unwrap()),
                    _ => panic!("node"),
                },
            })
            .collect();
        let rows: Vec<_> = split(c[4])
            .iter()
            .enumerate()
            .map(|(i, record)| {
                let (name, key) = record.split_once('=').unwrap();
                existing(name, canonical(key), i)
            })
            .collect();
        all += rows.len();
        let first = if c[3] == "R" {
            FirstRead::Threw
        } else {
            FirstRead::Rows(&rows)
        };
        let listing = match c[3] {
            "L" => RootListing::Threw,
            "N" => RootListing::Null,
            "R" | "Y" => RootListing::Entries(&tree),
            _ => panic!("mode"),
        };
        let review = match review_discovery(first, canonical(c[2]), listing) {
            Err(Failure::ReadThrew) => {
                assert_eq!(c[8], "!read");
                reads += 1;
                continue;
            }
            Err(Failure::RootCanonicalThrew) => {
                assert_eq!(c[8], "!root");
                roots += 1;
                continue;
            }
            Err(Failure::ListingThrew) => {
                assert_eq!(c[8], "!listing");
                listings += 1;
                continue;
            }
            Err(other) => panic!("unexpected {other:?}: {line}"),
            Ok(result) => result,
        };
        assert_eq!(c[8], "ok");
        assert_eq!(review.reservations.len(), rows.len());
        let canonical_rows = joined(
            review
                .reservations
                .iter()
                .enumerate()
                .filter(|(_, r)| r.scope != Scope::Unresolved && r.same_canonical_as.is_none())
                .map(|(i, _)| i.to_string()),
        );
        let name_rows = joined(
            review
                .reservations
                .iter()
                .enumerate()
                .filter(|(_, r)| r.same_name_as.is_none())
                .map(|(i, _)| i.to_string()),
        );
        assert_eq!(canonical_rows, c[6], "{line}");
        assert_eq!(name_rows, c[7], "{line}");
        assert_eq!(review.unique_names, split(c[7]).len());
        assert_eq!(review.unique_canonical, split(c[6]).len());
        assert_eq!(review.root_listed, c[3] == "Y");
        for (i, r) in review.reservations.iter().enumerate() {
            let known = rows[i].canonical;
            assert_eq!(
                r.same_name_as,
                rows[..i]
                    .iter()
                    .position(|prior| prior.entity.name == rows[i].entity.name)
            );
            let previous = rows[..i]
                .iter()
                .position(|prior| known != Threw && prior.canonical == known);
            assert_eq!(r.same_canonical_as, previous);
            scopes[match r.scope {
                Scope::Descendant => 0,
                Scope::RootItself => 1,
                Scope::Outside => 2,
                Scope::Unresolved => 3,
            }] += 1;
        }
        let actual = pairs(&review.candidates);
        assert_eq!(actual, c[9], "{line}");
        assert_eq!(review.candidates.len(), c[10].parse::<usize>().unwrap());
        if c[0] == "M" {
            assert_eq!(actual, mirror);
            mirrors += 1;
        }
        for candidate in &review.candidates {
            assert!(!candidate.owns_directory());
            assert!(!rows.iter().any(|row| row.entity.name == candidate.name));
        }
        reservations += review.reservations.len();
        names += review.unique_names;
        keys += review.unique_canonical;
        descendants += review.unique_descendants;
        candidates += review.candidates.len();
        empty += usize::from(review.candidates.is_empty());
        null_roots += usize::from(!review.root_listed);
    }
    assert_eq!((cases, mirrors, all), (1471, 288, 1985));
    assert_eq!((reads, roots, listings), (16, 12, 12));
    assert_eq!(
        (reservations, names, keys, descendants),
        (1935, 1713, 1247, 955)
    );
    assert_eq!(scopes, [1101, 186, 176, 472]);
    assert_eq!((candidates, empty, null_roots), (2248, 197, 14));
}

#[test]
fn an_unresolved_path_still_reserves_the_name_but_never_its_raw_path() {
    let probe = MetadataProbe::from_text("type=UNKNOWN\nname=Alias");
    let tree = [
        directory("app"),
        Item {
            key: "app/.tianxuan-project.properties",
            kind: Kind::Metadata(&probe),
        },
    ];
    let rows = [existing("Alias", Threw, 0)];
    let result = review_discovery(
        FirstRead::Rows(&rows),
        Key("/v/space"),
        RootListing::Entries(&tree),
    )
    .unwrap();
    assert_eq!(rows[0].entity.path, "/v/space/app");
    assert!(rows[0].entity.owns_directory);
    assert_eq!(result.reservations[0].scope, Scope::Unresolved);
    assert_eq!(result.unique_canonical, 0);
    assert_eq!(pairs(&result.candidates), "app=app");
    assert_eq!(result.candidates[0].source, NameSource::MarkedDirectoryName);
    assert!(!result.candidates[0].owns_directory());
}

#[test]
fn compare_whole_segments_and_preserve_case_spaces_and_literal_backslashes() {
    let rows = [
        existing("old", Key("/home/user"), 0),
        existing("external", Key("/home/user2/app"), 1),
        existing("other", Key("/home"), 2),
        existing("child", Key("/home/user/app/old"), 3),
        existing("unrelated", Key("/home/user/apple\\extra"), 4),
        existing(" APP ", Key("/home/user/ APP "), 5),
    ];
    let tree = [directory("app"), directory("apple"), directory("APP")];
    let review = review_discovery(
        FirstRead::Rows(&rows),
        Key("/home/user"),
        RootListing::Entries(&tree),
    )
    .unwrap();
    assert_eq!(review.reservations[0].scope, Scope::RootItself);
    assert_eq!(review.reservations[1].scope, Scope::Outside);
    assert_eq!(review.reservations[2].scope, Scope::Outside);
    assert_eq!(review.unique_descendants, 3);
    assert_eq!(pairs(&review.candidates), "APP=APP,apple=apple");
}

#[test]
fn slash_root_is_not_the_double_separator_guest_or_list_prefix_rule() {
    let rows = [
        existing("x", Key("/"), 0),
        existing("y", Key("/a"), 1),
        existing("z", Key("/b/c"), 2),
    ];
    let tree = [directory("a"), directory("b"), directory("ba")];
    let review = review_discovery(
        FirstRead::Rows(&rows),
        Key("/"),
        RootListing::Entries(&tree),
    )
    .unwrap();
    assert_eq!(review.unique_descendants, 2);
    assert_eq!(pairs(&review.candidates), "ba=ba");
}

#[test]
fn duplicate_diagnostics_record_first_ordinal_not_a_winning_registration() {
    let rows = [
        existing("name", Key("/v/a"), 0),
        existing("name", Key("/v/b"), 1),
        existing("other", Key("/v/a"), 2),
        existing("name", Threw, 3),
        existing("b", Threw, 4),
    ];
    let tree = [
        directory("a"),
        directory("b"),
        directory("name"),
        directory("spare"),
    ];
    let review = review_discovery(
        FirstRead::Rows(&rows),
        Key("/v"),
        RootListing::Entries(&tree),
    )
    .unwrap();
    assert_eq!((review.unique_names, review.unique_canonical), (3, 2));
    assert_eq!(review.reservations[1].same_name_as, Some(0));
    assert_eq!(review.reservations[2].same_canonical_as, Some(0));
    assert_eq!(review.reservations[3].same_name_as, Some(0));
    assert_eq!(review.reservations[4].same_canonical_as, None);
    assert_eq!(pairs(&review.candidates), "spare=spare");
}

#[test]
fn read_root_and_listing_failures_do_not_masquerade_as_empty_results() {
    let read = FirstRead::Rows(&[]);
    assert_eq!(
        review_discovery(FirstRead::Threw, Threw, RootListing::Threw),
        Err(Failure::ReadThrew)
    );
    assert_eq!(
        review_discovery(read, Threw, RootListing::Threw),
        Err(Failure::RootCanonicalThrew)
    );
    assert_eq!(
        review_discovery(read, Key("/v"), RootListing::Threw),
        Err(Failure::ListingThrew)
    );
    let unknown = review_discovery(read, Key("/v"), RootListing::Null).unwrap();
    let empty = review_discovery(read, Key("/v"), RootListing::Entries(&[])).unwrap();
    assert!(!unknown.root_listed && empty.root_listed);
    assert!(unknown.candidates.is_empty() && empty.candidates.is_empty());
}

#[test]
fn invalid_synthetic_keys_and_malformed_trees_are_not_recoverable_lookup_failures() {
    for raw in ["", "relative", "//a", "/a/", "/a/../b", "/a/./b", "/a\0b"] {
        let rows = [existing("old", Threw, 0), existing("name", Key(raw), 1)];
        assert_eq!(
            review_discovery(FirstRead::Rows(&rows), Threw, RootListing::Null),
            Err(Failure::InvalidCanonical { row: 1 })
        );
        assert_eq!(
            review_discovery(FirstRead::Rows(&[]), Key(raw), RootListing::Null),
            Err(Failure::InvalidRoot)
        );
    }
    let tree = [directory("app"), directory("missing/child")];
    assert_eq!(
        review_discovery(FirstRead::Rows(&[]), Key("/v"), RootListing::Entries(&tree)),
        Err(Failure::InvalidSnapshot(SnapshotError::MissingParent))
    );
}

#[test]
fn prescan_keeps_discovery_barriers_and_never_inherits_old_ownership() {
    let probe = MetadataProbe::from_text("type=\nname=Moved");
    let tree = [
        directory("ready"),
        directory("old"),
        directory("pending"),
        Item {
            key: "old/.tianxuan-unlinked-project",
            kind: Kind::Other,
        },
        Item {
            key: "pending/.tianxuan-import-staging-tx",
            kind: Kind::Other,
        },
        Item {
            key: "ready/.tianxuan-project.properties",
            kind: Kind::Metadata(&probe),
        },
    ];
    assert!(tree[3].key.ends_with(UNLINKED) && tree[5].key.ends_with(METADATA));
    let mut rows = [existing("Moved", Threw, 0)];
    let run = |rows: &[Existing<'_>]| {
        let review = review_discovery(
            FirstRead::Rows(rows),
            Key("/v"),
            RootListing::Entries(&tree),
        )
        .unwrap();
        assert!(review.candidates.iter().all(|c| !c.owns_directory()));
        pairs(&review.candidates)
    };
    assert_eq!(run(&rows), "ready=ready");
    rows[0].entity.created_at_ms = i64::MIN;
    rows[0].entity.owns_directory = false;
    rows[0].entity.path = "not-a-canonical-key";
    assert_eq!(run(&rows), "ready=ready");
    assert_eq!(run(&[]), "Moved=ready");
}
