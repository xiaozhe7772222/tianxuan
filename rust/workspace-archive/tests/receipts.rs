use tianxuan_workspace_archive::{
    discovery::{Item, Kind},
    first_read::{review_discovery, FirstRead, RootListing},
    guest_display::Canonical,
    project::Entity,
    receipts::{
        review_receipts, Column,
        Event::{self, FindByName, LastModified, Upsert},
        Invalid,
        Observed::{Returned, Threw},
        Pair, SecondRead, Visit,
    },
    MetadataProbe,
};

fn split(cell: &str) -> Vec<&str> {
    if cell == "-" {
        Vec::new()
    } else {
        cell.split(',').collect()
    }
}

fn entity(raw: &str) -> Entity<'_> {
    let parts: Vec<_> = raw.split(':').collect();
    assert_eq!(parts.len(), 4);
    Entity {
        name: parts[0],
        path: parts[1],
        created_at_ms: parts[2].parse().unwrap(),
        owns_directory: match parts[3] {
            "1" => true,
            "0" => false,
            _ => panic!("ownership"),
        },
    }
}

fn decode<'a>(raw: &'a str, rows: &'a [Entity<'a>]) -> Event<'a> {
    let (kind, detail) = raw.split_once(':').unwrap();
    match kind {
        "F" => {
            let (name, data) = detail.split_once(':').unwrap();
            FindByName {
                name,
                result: match data {
                    "!" => Threw,
                    "-" => Returned(None),
                    row => Returned(Some(entity(row))),
                },
            }
        }
        "M" => {
            let (path, n) = detail.split_once(':').unwrap();
            LastModified {
                path,
                result: if n == "!" {
                    Threw
                } else {
                    Returned(n.parse().unwrap())
                },
            }
        }
        "U" => {
            let (data, outcome) = detail.rsplit_once(':').unwrap();
            Upsert {
                row: entity(data),
                result: match outcome {
                    "!" => Threw,
                    "+" => Returned(()),
                    _ => panic!("outcome"),
                },
            }
        }
        "R" => Event::SecondRead(if detail == "!" {
            Threw
        } else {
            assert_eq!(detail.parse::<usize>().unwrap(), rows.len());
            Returned(rows)
        }),
        _ => panic!("event"),
    }
}

fn histories(mut check: impl FnMut(&[&str], &str, &[Pair<'_>], &[Event<'_>], &[Entity<'_>])) {
    let first: Vec<_> = include_str!("../evidence/first-read.tsv").lines().collect();
    let mut cases = 0;
    for line in include_str!("../evidence/receipts.tsv").lines().skip(1) {
        let c: Vec<_> = line.split('\t').collect();
        assert_eq!(c.len(), 8);
        let earlier: Vec<_> = first[c[0].parse::<usize>().unwrap()].split('\t').collect();
        assert_eq!(earlier[8], "ok");
        let pairs: Vec<_> = split(earlier[9])
            .into_iter()
            .map(|p| {
                let (name, key) = p.split_once('=').unwrap();
                Pair { name, key }
            })
            .collect();
        let rows: Vec<_> = split(c[6]).into_iter().map(entity).collect();
        let events: Vec<_> = split(c[3])
            .into_iter()
            .map(|raw| decode(raw, &rows))
            .collect();
        check(&c, earlier[2], &pairs, &events, &rows);
        cases += 1;
    }
    assert_eq!(cases, 3649);
}

#[test]
fn pinned_kotlin_calls_keep_the_exact_prefix_and_independent_returned_slice() {
    let (mut returned, mut found, mut reads, mut empty, mut seen) = (0, 0, 0, 0, 0);
    let mut thrown = [0; 4];
    let mut after_return = [0; 4];
    histories(|c, root, pairs, events, rows| {
        let actual = review_receipts(root, pairs, events).unwrap();
        let mut done = String::new();
        let mut failure = None;
        for (i, &visit) in actual.visits.iter().enumerate() {
            match visit {
                Visit::Found => {
                    done.push('H');
                    found += 1;
                }
                Visit::UpsertReturned => done.push('U'),
                Visit::FindThrew => failure = Some(0),
                Visit::LastModifiedThrew => failure = Some(1),
                Visit::UpsertThrew => failure = Some(2),
            }
            if failure.is_some() {
                assert_eq!(i + 1, actual.visits.len());
            }
        }
        assert_eq!(if done.is_empty() { "-" } else { &done }, c[4]);
        assert_eq!(actual.upserts_returned(), done.matches('U').count());
        returned += actual.upserts_returned();
        if failure.is_none() {
            assert_eq!(actual.visits.len(), pairs.len());
            assert_eq!(c[7], "1");
            reads += 1;
            match actual.second {
                SecondRead::Returned(list) => {
                    assert!(std::ptr::eq(list, rows));
                    empty += usize::from(list.is_empty());
                    seen += list.len();
                }
                SecondRead::Threw => failure = Some(3),
                SecondRead::NotReached => panic!("ended early"),
            }
        } else {
            assert_eq!(c[7], "0");
            assert!(matches!(actual.second, SecondRead::NotReached));
        }
        if let Some(index) = failure {
            assert_eq!(c[5], ["!lookup", "!modified", "!upsert", "!second"][index]);
            assert!(rows.is_empty());
            thrown[index] += 1;
            after_return[index] += usize::from(actual.upserts_returned() > 0);
        } else {
            assert_eq!(c[5], "ok");
        }
    });
    assert_eq!(
        (returned, found, reads, empty, seen),
        (4733, 596, 1957, 132, 5079)
    );
    assert_eq!(thrown, [564, 564, 564, 132]);
    assert_eq!(after_return, [264, 264, 264, 128]);
}

#[test]
fn all_proper_prefixes_adjacent_swaps_and_extra_reads_are_invalid() {
    let (mut truncated, mut swapped, mut extra) = (0, 0, 0);
    histories(|_, root, pairs, events, _| {
        let mut changed = events.to_vec();
        for i in 0..events.len() {
            assert_eq!(
                review_receipts(root, pairs, &events[..i]).err(),
                Some(Invalid::Truncated)
            );
            truncated += 1;
            if i > 0 {
                changed.swap(i - 1, i);
                assert!(review_receipts(root, pairs, &changed).is_err());
                changed.swap(i - 1, i);
                swapped += 1;
            }
        }
        changed.push(Event::SecondRead(Threw));
        assert_eq!(
            review_receipts(root, pairs, &changed).err(),
            Some(Invalid::Extra {
                event: events.len()
            })
        );
        extra += 1;
    });
    assert_eq!((truncated, swapped, extra), (20136, 16487, 3649));
}

#[test]
fn all_four_columns_are_checked_even_when_the_fake_upsert_threw() {
    let mut checked = 0;
    histories(|_, root, pairs, events, _| {
        let mut changed = events.to_vec();
        for (event, item) in events.iter().enumerate() {
            let Upsert { row, result } = *item else {
                continue;
            };
            for (column, mutant) in [
                (Column::Name, Entity { name: "", ..row }),
                (
                    Column::Path,
                    Entity {
                        path: "/unrelated",
                        ..row
                    },
                ),
                (
                    Column::CreatedAt,
                    Entity {
                        created_at_ms: row.created_at_ms ^ 1,
                        ..row
                    },
                ),
                (
                    Column::OwnsDirectory,
                    Entity {
                        owns_directory: true,
                        ..row
                    },
                ),
            ] {
                changed[event] = Upsert {
                    row: mutant,
                    result,
                };
                assert_eq!(
                    review_receipts(root, pairs, &changed).err(),
                    Some(Invalid::Argument { event, column })
                );
                checked += 1;
            }
            changed[event] = *item;
        }
    });
    assert_eq!(checked, 5297 * 4);
}

#[test]
fn first_read_alias_and_unrelated_lookup_never_supply_the_second_read() {
    let marker = MetadataProbe::from_text("type=GENERAL\nname=Alias\n");
    let items = [
        Item {
            key: "z",
            kind: Kind::Directory,
        },
        Item {
            key: "a",
            kind: Kind::Directory,
        },
        Item {
            key: "a/.tianxuan-project.properties",
            kind: Kind::Metadata(&marker),
        },
    ];
    let first = review_discovery(
        FirstRead::Rows(&[]),
        Canonical::Key("/"),
        RootListing::Entries(&items),
    )
    .unwrap();
    let pairs: Vec<_> = first.candidates.iter().map(Pair::from).collect();
    assert_eq!(pairs.len(), 2);
    let lookup = entity("Alias:/unrelated:3:1");
    let independent = [entity("Zulu:/new:5:0"), entity("Alpha:/other:5:1")];
    let events = [
        FindByName {
            name: "Alias",
            result: Returned(Some(lookup)),
        },
        FindByName {
            name: "z",
            result: Returned(None),
        },
        LastModified {
            path: "/z",
            result: Returned(0),
        },
        Upsert {
            row: entity("z:/z:0:0"),
            result: Returned(()),
        },
        Event::SecondRead(Returned(&independent)),
    ];
    let reviewed = review_receipts("/", &pairs, &events).unwrap();
    assert_eq!(reviewed.visits, [Visit::Found, Visit::UpsertReturned]);
    let SecondRead::Returned(rows) = reviewed.second else {
        panic!("reread")
    };
    assert!(std::ptr::eq(rows, independent.as_slice()));
    assert_eq!((rows[0].name, rows[1].name), ("Zulu", "Alpha"));
    assert!(lookup.owns_directory);
    assert!(!first.candidates[0].owns_directory());
}

#[test]
fn exact_spelling_and_full_root_boundary_no_synthetic_repair() {
    let pairs = [Pair {
        name: "名字",
        key: "team/ spaced\\leaf ",
    }];
    let lookup = FindByName {
        name: "名字",
        result: Returned(None),
    };
    let ok = LastModified {
        path: "/v/team/ spaced\\leaf ",
        result: Threw,
    };
    let result = review_receipts("/v", &pairs, &[lookup, ok]).unwrap();
    assert_eq!(result.visits, [Visit::LastModifiedThrew]);
    assert!(matches!(result.second, SecondRead::NotReached));
    for path in [
        "/v2/team/ spaced\\leaf ",
        "/v/team/ spaced\\leaf",
        "/v/team/ spaced/leaf ",
        "/v//team/ spaced\\leaf ",
        "/v/名字",
        "/v/TEAM/ spaced\\leaf ",
    ] {
        let bad = LastModified {
            path,
            result: Threw,
        };
        assert_eq!(
            review_receipts("/v", &pairs, &[lookup, bad]).err(),
            Some(Invalid::ModifiedPath { event: 1 })
        );
    }
}

#[test]
fn zero_candidates_need_one_distinct_read_even_when_it_returns_no_rows() {
    assert_eq!(
        review_receipts("/v", &[], &[]).err(),
        Some(Invalid::Truncated)
    );
    let ok = Event::SecondRead(Returned(&[]));
    assert!(matches!(
        review_receipts("/v", &[], &[ok]).unwrap().second,
        SecondRead::Returned([])
    ));
    assert!(matches!(
        review_receipts("/v", &[], &[Event::SecondRead(Threw)])
            .unwrap()
            .second,
        SecondRead::Threw
    ));
    assert_eq!(
        review_receipts("/v", &[], &[ok, ok]).err(),
        Some(Invalid::Extra { event: 1 })
    );
}

#[test]
fn wrong_query_or_nonmatching_name_is_not_a_historical_lookup_failure() {
    let pairs = [Pair {
        name: "Alias",
        key: "a",
    }];
    for event in [
        FindByName {
            name: "a",
            result: Threw,
        },
        FindByName {
            name: "Alias",
            result: Returned(Some(entity("alias:/old:1:0"))),
        },
    ] {
        assert_eq!(
            review_receipts("/v", &pairs, &[event]).err(),
            Some(Invalid::LookupName { event: 0 })
        );
    }
    let found = FindByName {
        name: "Alias",
        result: Returned(Some(entity("Alias:/old:1:1"))),
    };
    let modified = LastModified {
        path: "/v/a",
        result: Threw,
    };
    assert_eq!(
        review_receipts("/v", &pairs, &[found, modified]).err(),
        Some(Invalid::WrongOrder { event: 1 })
    );
    let caught = review_receipts(
        "/v",
        &pairs,
        &[FindByName {
            name: "Alias",
            result: Threw,
        }],
    )
    .unwrap();
    assert_eq!(caught.visits, [Visit::FindThrew]);
    assert!(matches!(caught.second, SecondRead::NotReached));
}

#[test]
fn inconsistent_discovery_map_shapes_do_not_produce_history() {
    for root in ["", "v", "/v/", "/v//w", "/v/..", "/v\0"] {
        assert_eq!(review_receipts(root, &[], &[]).err(), Some(Invalid::Root));
    }
    let a = Pair {
        name: "Alias",
        key: "a",
    };
    for name in ["", " Alias", "Alias ", "sdcard", ".old", "a/b", "😀"] {
        assert_eq!(
            review_receipts("/v", &[Pair { name, ..a }], &[]).err(),
            Some(Invalid::Pair { index: 0 })
        );
    }
    for key in [
        "", "/a", "a/", "a//b", "a/..", "../a", ".hidden", "a/sdcard", "a/.b", "a/b/c/d", "a\0",
    ] {
        assert_eq!(
            review_receipts("/v", &[Pair { key, ..a }], &[]).err(),
            Some(Invalid::Pair { index: 0 })
        );
    }
    for other in [
        Pair {
            name: "Alias",
            key: "b",
        },
        Pair {
            name: "B",
            key: "a",
        },
        Pair {
            name: "B",
            key: "a/b",
        },
    ] {
        for pairs in [[a, other], [other, a]] {
            assert!(matches!(
                review_receipts("/v", &pairs, &[]),
                Err(Invalid::Pair { .. })
            ));
        }
    }
}
