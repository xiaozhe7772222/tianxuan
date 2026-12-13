use super::*;
use crate::{guest_display::linux_path_for, receipts::Observed};
use std::fmt::Write as _;

fn fixed() -> [Sample; 5] {
    [
        Sample::Populated,
        Sample::Empty,
        Sample::ReadThrew,
        Sample::RejectFalseDisplay,
        Sample::Partial,
    ]
}
fn entity_code(e: Entity<'_>) -> String {
    format!(
        "{}:{}:{}:{}",
        e.name,
        e.path,
        e.created_at_ms,
        u8::from(e.owns_directory)
    )
}

fn data(text: &str, index: usize) -> Vec<&str> {
    text.lines().nth(index).unwrap().split('\t').collect()
}

#[test]
fn typed_inputs_match_pinned_discovery_tree_and_complete_receipts() {
    let first = data(include_str!("../evidence/first-read.tsv"), 77);
    let tree = include_str!("../evidence/discovery.tsv")
        .lines()
        .find(|line| line.starts_with("same-name-first-win\t"))
        .unwrap()
        .split('\t')
        .nth(2)
        .unwrap();
    let references = include_str!("../evidence/receipts.tsv");
    let indices = [77, 1944, 3607, 3607, 2494];
    for (sample, id) in fixed().into_iter().zip(indices) {
        with_history(sample, |input| {
            assert!(matches!(input.first, FirstRead::Rows([])));
            assert_eq!(input.root, Key(first[2]));
            assert_eq!((first[1], first[4]), ("same-name-first-win", "-"));
            let RootListing::Entries(items) = input.listing else {
                panic!("tree")
            };
            let actual = items
                .iter()
                .map(|item| match item.kind {
                    Kind::Directory => format!("D:{}", item.key),
                    Kind::Metadata(marker) => {
                        let mut raw = String::new();
                        for unit in &marker.units {
                            write!(&mut raw, "{unit:04x}").unwrap();
                        }
                        format!("M:{}:{raw}", item.key)
                    }
                    _ => panic!("node"),
                })
                .collect::<Vec<_>>()
                .join(",");
            assert_eq!(actual, tree);
            let reference = data(references, id);
            let mut second = String::new();
            let calls = input
                .receipts
                .iter()
                .map(|event| match *event {
                    Event::FindByName {
                        name,
                        result: Returned(None),
                    } => format!("F:{name}:-"),
                    Event::LastModified {
                        path,
                        result: Returned(time),
                    } => format!("M:{path}:{time}"),
                    Event::Upsert { row, result } => format!(
                        "U:{}:{}",
                        entity_code(row),
                        match result {
                            Observed::Threw => "!",
                            Observed::Returned(()) => "+",
                        }
                    ),
                    Event::SecondRead(Threw) => "R:!".into(),
                    Event::SecondRead(Returned(entries)) => {
                        second = entries
                            .iter()
                            .copied()
                            .map(entity_code)
                            .collect::<Vec<_>>()
                            .join(",");
                        format!("R:{}", entries.len())
                    }
                    _ => panic!("unexpected event"),
                })
                .collect::<Vec<_>>()
                .join(",");
            assert_eq!(calls, reference[3]);
            assert_eq!(if second.is_empty() { "-" } else { &second }, reference[6]);
        });
    }
}

#[test]
fn three_displays_are_byte_exact_including_unpaired_package_unit_and_wrapped_size() {
    with_history(Sample::Populated, |input| {
        let list = replay_list(input).unwrap().display.unwrap();
        let result = list
            .displayed()
            .iter()
            .map(|entry| {
                let f = entry.fields;
                let mut hex = String::new();
                for unit in f.package_name {
                    write!(&mut hex, "{unit:04x}").unwrap();
                }
                if hex.is_empty() {
                    hex.push('-');
                }
                format!(
                    "{}:{}:{}:{}:{}:{}:{}:{hex}",
                    entry.row,
                    f.name,
                    f.path,
                    f.linux_path.display_text(),
                    f.size_bytes,
                    u8::from(f.owns_directory),
                    f.project_type.as_str()
                )
            })
            .collect::<Vec<_>>()
            .join("|");
        assert_eq!(
            result,
            data(include_str!("../evidence/replay.tsv"), 3690)[7]
        );
        assert_eq!(list.conversion_order(), [1, 2, 0]);
        assert!(list.displayed()[1].review.estimate.wrapped());
        assert_eq!(list.displayed()[1].review.estimate.unavailable_listings, 1);
    });
}

#[test]
fn each_display_field_is_independently_checked_at_each_ordinal() {
    let guest = linux_path_for(Key("/x/impostor"), Key("/x"), Key("/y")).unwrap();
    with_history(Sample::Populated, |input| {
        let list = replay_list(input).unwrap().display.unwrap();
        let mut changed = 0;
        for &original in list.displayed() {
            assert!(fields_match(&original, original.row));
            let f = original.fields;
            use crate::project::Fields;
            for fields in [
                Fields { name: "wrong", ..f },
                Fields {
                    path: "/wrong",
                    ..f
                },
                Fields {
                    linux_path: guest,
                    ..f
                },
                Fields {
                    size_bytes: f.size_bytes ^ 1,
                    ..f
                },
                Fields {
                    owns_directory: !f.owns_directory,
                    ..f
                },
                Fields {
                    project_type: ProjectType::Android,
                    ..f
                },
                Fields {
                    package_name: &[0xfffd],
                    ..f
                },
            ] {
                assert!(!fields_match(&Display { fields, ..original }, original.row));
                changed += 1;
            }
            let mut altered = original;
            altered.review.estimate.observed_bytes ^= 1;
            assert!(!fields_match(&altered, original.row));
            assert!(!fields_match(&original, (original.row + 1) % 3));
        }
        assert_eq!(changed, 21);
    });
}

#[test]
fn no_wrong_terminal_prefix_or_incomplete_trace_can_pass() {
    for actual in fixed() {
        with_history(actual, |input| {
            for expected in fixed() {
                // 3 and 4 intentionally share one valid precursor. The latter
                // must also execute and reject the additional forged evidence.
                let same = expected == actual
                    || matches!(
                        (actual, expected),
                        (Sample::ReadThrew, Sample::RejectFalseDisplay)
                            | (Sample::RejectFalseDisplay, Sample::ReadThrew)
                    );
                assert_eq!(check_sample(expected, input) != -2, same);
            }
            for end in 0..input.receipts.len() {
                let short = Input {
                    receipts: &input.receipts[..end],
                    ..input
                };
                assert_eq!(check_sample(actual, short), -2);
            }
            let mut extra = input.receipts.to_vec();
            extra.push(Event::SecondRead(Returned(&[])));
            assert_eq!(
                check_sample(
                    actual,
                    Input {
                        receipts: &extra,
                        ..input
                    }
                ),
                -2
            );
        });
    }
}

#[test]
fn forged_display_alone_does_not_prove_the_required_failure_stage() {
    with_history(Sample::Partial, |input| {
        let fake = Input {
            after: Some(After {
                rows: &[],
                word_boundaries: &[],
            }),
            ..input
        };
        assert_eq!(replay_list(fake).err(), Some(Invalid::AfterWithoutRead));
        assert_eq!(check_sample(Sample::RejectFalseDisplay, input), -2);
        assert_eq!(check_sample(Sample::RejectFalseDisplay, fake), -2);
    });
    with_history(Sample::ReadThrew, |input| {
        let fake = Input {
            after: Some(After {
                rows: &[],
                word_boundaries: &[],
            }),
            ..input
        };
        assert_eq!(check_sample(Sample::RejectFalseDisplay, input), 104);
        assert_eq!(check_sample(Sample::RejectFalseDisplay, fake), -2);
    });
}

#[test]
fn same_list_with_a_skipped_registration_is_not_the_fixed_history() {
    for sample in fixed() {
        with_history(sample, |input| {
            let mut events = vec![Event::FindByName {
                name: "Alias",
                result: Returned(Some(entity("Alias", "/unrelated", 0, false))),
            }];
            events.extend_from_slice(&input.receipts[3..]);
            let changed = Input {
                receipts: &events,
                ..input
            };
            assert!(replay_list(changed).is_ok());
            assert_eq!(check_sample(sample, changed), -2);
        });
    }
}
