use super::{render, signature, Inputs};
use std::collections::BTreeMap;
use tianxuan_workspace_archive::{
    discovery::{Item, Kind},
    first_read::{Existing, Failure, FirstRead, RootListing},
    guest_display::Canonical,
    list::ListError,
    observe::{Outcome, Row},
    order::{KeyError, SortError},
    project::Entity,
    receipts::{
        Column, Event, Invalid as BadReceipt,
        Observed::{Returned, Threw},
        Visit,
    },
    replay::{replay_list, After, Input, Invalid, Stopped},
    MetadataProbe,
};

fn split(s: &str) -> Vec<&str> {
    if s == "-" {
        Vec::new()
    } else {
        s.split(',').collect()
    }
}
fn join(values: impl Iterator<Item = String>, separator: &str) -> String {
    let result = values.collect::<Vec<_>>().join(separator);
    if result.is_empty() {
        "-".to_owned()
    } else {
        result
    }
}
fn canonical(raw: &str) -> Canonical<'_> {
    if raw == "!" {
        Canonical::Threw
    } else {
        Canonical::Key(raw)
    }
}
fn row<'a>(s: &[&'a str]) -> Entity<'a> {
    assert_eq!(s.len(), 4);
    Entity {
        name: s[0],
        path: s[1],
        created_at_ms: s[2].parse().unwrap(),
        owns_directory: match s[3] {
            "0" => false,
            "1" => true,
            _ => panic!("ownership"),
        },
    }
}
fn receipt<'a>(record: &'a str, second: &'a [Entity<'a>]) -> Event<'a> {
    let parts: Vec<_> = record.split(':').collect();
    match parts.as_slice() {
        ["F", name, "!"] => Event::FindByName {
            name,
            result: Threw,
        },
        ["F", name, "-"] => Event::FindByName {
            name,
            result: Returned(None),
        },
        ["F", name, data @ ..] => Event::FindByName {
            name,
            result: Returned(Some(row(data))),
        },
        ["M", path, value] => Event::LastModified {
            path,
            result: if *value == "!" {
                Threw
            } else {
                Returned(value.parse().unwrap())
            },
        },
        ["U", data @ .., status] => Event::Upsert {
            row: row(data),
            result: match *status {
                "!" => Threw,
                "+" => Returned(()),
                _ => panic!("upsert"),
            },
        },
        ["R", "!"] => Event::SecondRead(Threw),
        ["R", n] => {
            assert_eq!(n.parse::<usize>().unwrap(), second.len());
            Event::SecondRead(Returned(second))
        }
        _ => panic!("invalid history"),
    }
}
fn table(text: &str) -> Vec<Vec<&str>> {
    text.lines().map(|s| s.split('\t').collect()).collect()
}
fn each(mut check: impl FnMut(&[&str], Input<'_>)) {
    let trees: BTreeMap<_, _> = table(include_str!("../../evidence/discovery.tsv"))
        .into_iter()
        .skip(1)
        .map(|r| (r[0], r[2]))
        .collect();
    let first = table(include_str!("../../evidence/first-read.tsv"));
    let receipts = table(include_str!("../../evidence/receipts.tsv"));
    let inputs = Inputs::new();
    let mut batches = 0;
    for data in table(include_str!("../../evidence/replay.tsv"))
        .iter()
        .skip(1)
    {
        assert_eq!(data.len(), 8);
        let f = &first[data[0].parse::<usize>().unwrap()];
        let rid = data[1].parse::<usize>().unwrap();
        let (calls, second) = if rid == 0 {
            assert_ne!(f[8], "ok");
            ("-", "-")
        } else {
            let r = &receipts[rid];
            assert_eq!(f[8], "ok");
            assert_eq!(r[0], data[0]);
            (r[3], r[6])
        };
        let existing: Vec<_> = split(f[4])
            .iter()
            .enumerate()
            .map(|(i, item)| {
                let (name, key) = item.split_once('=').unwrap();
                Existing {
                    entity: Entity {
                        name,
                        path: ["/v/space/app", "/v/space/A/a", "/fixture/path"][i % 3],
                        created_at_ms: i as i64,
                        owns_directory: i % 2 == 0,
                    },
                    canonical: canonical(key),
                }
            })
            .collect();
        let nodes: Vec<_> = split(trees[f[1]])
            .iter()
            .map(|s| s.splitn(3, ':').collect::<Vec<_>>())
            .collect();
        let markers: Vec<_> = nodes
            .iter()
            .map(|n| {
                n.get(2).map(|hex| {
                    let units: Vec<_> = (0..hex.len())
                        .step_by(4)
                        .map(|j| u16::from_str_radix(&hex[j..j + 4], 16).unwrap())
                        .collect();
                    MetadataProbe::from_utf16(&units)
                })
            })
            .collect();
        let tree: Vec<_> = nodes
            .iter()
            .zip(&markers)
            .map(|(n, m)| Item {
                key: n[1],
                kind: match n[0] {
                    "D" => Kind::Directory,
                    "F" => Kind::ChildrenUnavailable,
                    "Q" => Kind::NamesUnavailable,
                    "S" => Kind::Link,
                    "X" => Kind::Other,
                    "C" => Kind::CanonicalLookupFailed,
                    "N" => Kind::NonCanonical,
                    "M" => Kind::Metadata(m.as_ref().unwrap()),
                    _ => panic!("node"),
                },
            })
            .collect();
        let second: Vec<_> = split(second)
            .into_iter()
            .map(|r| row(&r.split(':').collect::<Vec<_>>()))
            .collect();
        let events: Vec<_> = split(calls)
            .into_iter()
            .map(|record| receipt(record, &second))
            .collect();
        let mut rows = if data[2] == "_" {
            vec![]
        } else {
            inputs.rows(data[2])
        };
        assert_eq!(rows.len(), second.len());
        for (slot, entity) in rows.iter_mut().zip(&second) {
            slot.entity = *entity;
        }
        check(
            data,
            Input {
                first: if f[3] == "R" {
                    FirstRead::Threw
                } else {
                    FirstRead::Rows(&existing)
                },
                root: canonical(f[2]),
                listing: match f[3] {
                    "R" | "Y" => RootListing::Entries(&tree),
                    "N" => RootListing::Null,
                    "L" => RootListing::Threw,
                    _ => panic!("listing"),
                },
                receipts: &events,
                after: (data[2] != "_").then_some(After {
                    rows: &rows,
                    word_boundaries: &[],
                }),
            },
        );
        batches += 1;
    }
    assert_eq!(batches, 4179);
}

#[test]
fn source_block_keeps_history_failure_order_and_seven_fields() {
    let (mut first, mut candidates, mut second, mut outer, mut ok) = (0, 0, 0, 0, 0);
    let (mut calls, mut hidden, mut caught, mut shown) = (0, 0, 0, 0);
    let (mut visits, mut returned, mut empty) = (0, 0, 0);
    each(|c, input| {
        let report = replay_list(input).unwrap();
        let prefix = join(
            report.visits.iter().map(|v| {
                match v {
                    Visit::Found => "H",
                    Visit::UpsertReturned => "U",
                    Visit::FindThrew => "Q",
                    Visit::LastModifiedThrew => "M",
                    Visit::UpsertThrew => "X",
                }
                .to_owned()
            }),
            "",
        );
        assert_eq!(prefix, c[3]);
        visits += report.visits.len();
        returned += prefix.matches('U').count();
        match report.display {
            Err(stopped) => {
                let code = match stopped {
                    Stopped::FirstRead => {
                        first += 1;
                        "!read".into()
                    }
                    Stopped::RootCanonical => {
                        first += 1;
                        "!root".into()
                    }
                    Stopped::RootListing => {
                        first += 1;
                        "!listing".into()
                    }
                    Stopped::Candidate => {
                        candidates += 1;
                        match report.visits.last().unwrap() {
                            Visit::FindThrew => "!lookup",
                            Visit::LastModifiedThrew => "!modified",
                            Visit::UpsertThrew => "!upsert",
                            _ => panic!("terminal visit"),
                        }
                        .into()
                    }
                    Stopped::SecondRead => {
                        second += 1;
                        "!second".into()
                    }
                    Stopped::OuterDirectory { row } => {
                        outer += 1;
                        assert_eq!(join((0..=row).map(|i| format!("D{i}")), ","), c[5]);
                        format!("!outer{row}")
                    }
                };
                assert_eq!(code, c[4]);
                assert_eq!(&c[6..], &["-", "-"]);
                if !matches!(stopped, Stopped::OuterDirectory { .. }) {
                    assert!(input.after.is_none());
                    assert_eq!(c[5], "-");
                }
            }
            Ok(display) => {
                ok += 1;
                assert_eq!(c[4], "ok");
                assert_eq!(display.decisions().len(), input.after.unwrap().rows.len());
                let trace = join(
                    display.conversion_order().iter().map(|&i| {
                        calls += 1;
                        let result = display.decisions()[i].outcome;
                        match result {
                            Outcome::Displayed => shown += 1,
                            Outcome::ReturnedNull(_) => hidden += 1,
                            Outcome::Suppressed(_) => caught += 1,
                            Outcome::Filtered => panic!("filtered row converted"),
                        }
                        format!("{i}:{}", signature(result))
                    }),
                    ",",
                );
                assert_eq!(trace, c[6]);
                assert_eq!(join(display.displayed().iter().map(render), "|"), c[7]);
                empty += usize::from(display.displayed().is_empty());
            }
        }
    });
    assert_eq!(
        (first, candidates, second, outer, ok),
        (40, 1692, 132, 390, 1925)
    );
    assert_eq!((visits, returned, empty), (8491, 6203, 1076));
    assert_eq!((calls, shown, hidden, caught), (3594, 991, 722, 1881));
}

#[test]
fn no_successful_read_means_no_display_evidence_not_even_an_empty_batch() {
    let (mut refused, mut missing, mut forged) = (0, 0, 0);
    each(|_, input| {
        if input.after.is_none() {
            let after = Some(After {
                rows: &[],
                word_boundaries: &[],
            });
            assert_eq!(
                replay_list(Input { after, ..input }).err(),
                Some(Invalid::AfterWithoutRead)
            );
            refused += 1;
            let mut calls = input.receipts.to_vec();
            calls.push(Event::SecondRead(Returned(&[])));
            let error = replay_list(Input {
                receipts: &calls,
                after,
                ..input
            })
            .err();
            assert!(matches!(
                error,
                Some(
                    Invalid::ReceiptsBeforeDiscovery | Invalid::Receipts(BadReceipt::Extra { .. })
                )
            ));
            forged += 1;
        } else {
            assert_eq!(
                replay_list(Input {
                    after: None,
                    ..input
                })
                .err(),
                Some(Invalid::MissingAfter)
            );
            missing += 1;
        }
    });
    assert_eq!((refused, forged, missing), (1864, 1864, 2315));
}

#[test]
fn every_original_column_binds_even_if_later_filtered_or_projection_throws() {
    let (mut mutations, mut lengths, mut swaps) = (0, 0, 0);
    each(|_, input| {
        let Some(after) = input.after else { return };
        let n = after.rows.len();
        if n == 0 {
            return;
        }
        assert_eq!(n, 3);
        let run = |rows: &[Row<'_>]| {
            replay_list(Input {
                after: Some(After { rows, ..after }),
                ..input
            })
            .err()
        };
        assert_eq!(
            run(&after.rows[1..]),
            Some(Invalid::RowCount {
                read: n,
                observed: n - 1
            })
        );
        lengths += 1;
        let mut changed = after.rows.to_vec();
        for i in 0..n {
            let e = after.rows[i].entity;
            for (column, mutant) in [
                (Column::Name, Entity { name: "stale", ..e }),
                (
                    Column::Path,
                    Entity {
                        path: "/stale",
                        ..e
                    },
                ),
                (
                    Column::CreatedAt,
                    Entity {
                        created_at_ms: e.created_at_ms ^ 1,
                        ..e
                    },
                ),
                (
                    Column::OwnsDirectory,
                    Entity {
                        owns_directory: !e.owns_directory,
                        ..e
                    },
                ),
            ] {
                changed[i].entity = mutant;
                assert_eq!(run(&changed), Some(Invalid::Mismatch { row: i, column }));
                mutations += 1;
            }
            changed[i].entity = e;
        }
        changed.swap(1, 2);
        assert_eq!(
            run(&changed),
            Some(Invalid::Mismatch {
                row: 1,
                column: Column::Name
            })
        );
        swaps += 1;
    });
    assert_eq!((mutations, lengths, swaps), (26196, 2183, 2183));
}

fn empty<'a>(receipts: &'a [Event<'a>], rows: &'a [Row<'a>]) -> Input<'a> {
    Input {
        first: FirstRead::Rows(&[]),
        root: Canonical::Key("/v"),
        listing: RootListing::Null,
        receipts,
        after: Some(After {
            rows,
            word_boundaries: &[],
        }),
    }
}

#[test]
fn null_listing_can_still_display_old_rows_and_empty_read_is_not_an_error() {
    let inputs = Inputs::new();
    let rows = inputs.rows("AgAa");
    let second = [rows[0].entity, rows[1].entity];
    let receipts = [Event::SecondRead(Returned(&second))];
    let old = replay_list(empty(&receipts, &rows))
        .unwrap()
        .display
        .unwrap();
    assert_eq!(old.conversion_order(), [1, 0]);
    let list = replay_list(empty(&[Event::SecondRead(Returned(&[]))], &[]))
        .unwrap()
        .display
        .unwrap();
    assert!(list.displayed().is_empty());
    let failed = [Event::SecondRead(Threw)];
    let call = empty(&failed, &rows);
    assert_eq!(replay_list(call).err(), Some(Invalid::AfterWithoutRead));
    assert_eq!(
        replay_list(Input {
            after: None,
            ..call
        })
        .unwrap()
        .display
        .err(),
        Some(Stopped::SecondRead)
    );
}

#[test]
fn earlier_returns_survive_outer_failure_without_exposing_partial_results() {
    let inputs = Inputs::new();
    let rows = inputs.rows("Ag!a");
    let second = [rows[0].entity, rows[1].entity];
    let listing = [Item {
        key: "new",
        kind: Kind::Directory,
    }];
    let receipts = [
        Event::FindByName {
            name: "new",
            result: Returned(None),
        },
        Event::LastModified {
            path: "/v/new",
            result: Returned(0),
        },
        Event::Upsert {
            row: row(&["new", "/v/new", "0", "0"]),
            result: Returned(()),
        },
        Event::SecondRead(Returned(&second)),
    ];
    let report = replay_list(Input {
        listing: RootListing::Entries(&listing),
        ..empty(&receipts, &rows)
    })
    .unwrap();
    assert_eq!(report.visits, [Visit::UpsertReturned]);
    assert_eq!(
        report.display.err(),
        Some(Stopped::OuterDirectory { row: 1 })
    );
}

#[test]
fn malformed_history_is_not_a_suppressed_legacy_failure() {
    let read = [Event::SecondRead(Returned(&[]))];
    let ok = empty(&read, &[]);
    assert_eq!(
        replay_list(Input {
            root: Canonical::Key("/bad//root"),
            ..ok
        })
        .err(),
        Some(Invalid::First(Failure::InvalidRoot))
    );
    assert_eq!(
        replay_list(Input {
            receipts: &[],
            ..ok
        })
        .err(),
        Some(Invalid::Receipts(BadReceipt::Truncated))
    );
    let prior = [Existing {
        entity: row(&["old", "/old", "0", "1"]),
        canonical: Canonical::Key("/bad/.."),
    }];
    assert_eq!(
        replay_list(Input {
            first: FirstRead::Rows(&prior),
            ..ok
        })
        .err(),
        Some(Invalid::First(Failure::InvalidCanonical { row: 0 }))
    );
    let fake = [Event::SecondRead(Threw), Event::SecondRead(Returned(&[]))];
    assert_eq!(
        replay_list(Input {
            receipts: &fake,
            ..ok
        })
        .err(),
        Some(Invalid::Receipts(BadReceipt::Extra { event: 1 }))
    );
}

#[test]
fn missing_sort_context_fails_closed_and_only_suppressed_rows_can_disappear() {
    let inputs = Inputs::new();
    let mut rows = inputs.rows("AgAk");
    rows[0].entity.name = "AΣ";
    let second = [rows[0].entity, rows[1].entity];
    let receipts = [Event::SecondRead(Returned(&second))];
    let call = empty(&receipts, &rows);
    assert_eq!(
        replay_list(call).err(),
        Some(Invalid::Projection(ListError::Order(SortError::Key {
            row: 0,
            reason: KeyError::WordBoundariesRequired
        })))
    );
    let contexts = [Some(&[0, 2][..]), None];
    let after = After {
        rows: &rows,
        word_boundaries: &contexts,
    };
    let display = replay_list(Input {
        after: Some(after),
        ..call
    })
    .unwrap()
    .display
    .unwrap();
    assert_eq!(display.displayed().len(), 1);
    assert_eq!(display.displayed()[0].row, 0);
    assert!(matches!(
        display.decisions()[1].outcome,
        Outcome::Suppressed(_)
    ));
}
