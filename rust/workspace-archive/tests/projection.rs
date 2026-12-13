use tianxuan_workspace_archive::{
    discovery::{discover, Item, Kind, NameSource},
    projection::{project_registered, InvalidObservation, Observation as O, Pass, Visibility as V},
    MetadataProbe,
};

fn observation(raw: &str) -> O<'_> {
    if raw == "X" {
        return O::NotDirectory;
    }
    let (a, b) = raw.split_once('>').unwrap_or((raw, raw));
    O::Directory {
        collecting: (a != "?").then_some(a),
        filtering: (b != "?").then_some(b),
    }
}

fn retained(rows: &[O<'_>]) -> Vec<usize> {
    project_registered(rows).unwrap().retained_rows().collect()
}

fn csv(items: Vec<String>) -> String {
    if items.is_empty() {
        "-".into()
    } else {
        items.join(",")
    }
}

#[test]
fn compare_all_kotlin_list_results_in_source_order_and_verify_two_probe_passes() {
    let (mut cases, mut inputs, mut probes, mut kept, mut empty) = (0, 0, 0, 0, 0);
    for line in include_str!("../evidence/projection.tsv").lines().skip(1) {
        let row: Vec<_> = line.split('\t').collect();
        assert_eq!(row.len(), 4);
        let rows: Vec<_> = row[1]
            .split(',')
            .filter(|s| *s != "-")
            .map(observation)
            .collect();
        let before = rows.clone();
        let mut calls: Vec<_> = (0..rows.len()).map(|n| format!("D{n}")).collect();
        for pass in ['C', 'F'] {
            for (i, item) in rows.iter().enumerate() {
                if *item != O::NotDirectory {
                    calls.push(format!("{pass}{i}"));
                }
            }
        }
        let view = project_registered(&rows).unwrap();
        let selected: Vec<_> = view.retained_rows().map(|i| i.to_string()).collect();
        assert_eq!(rows, before);
        assert_eq!(view.decisions().len(), rows.len());
        cases += 1;
        inputs += rows.len();
        probes += calls.len();
        kept += selected.len();
        empty += usize::from(selected.is_empty());
        assert_eq!(csv(calls), row[2], "{}", row[0]);
        assert_eq!(csv(selected), row[3], "{}", row[0]);
    }
    assert_eq!(
        (cases, inputs, probes, kept, empty),
        (232, 555, 1513, 398, 12)
    );
}

#[test]
fn unresolved_live_rows_stay_in_the_list_even_if_their_first_key_had_descendants() {
    let rows = ["/v/team>?", "/v/team/child", "?", "X"].map(observation);
    let view = project_registered(&rows).unwrap();
    assert_eq!(
        view.decisions(),
        [
            V::KeepUnresolved,
            V::KeepNoObservedDescendant,
            V::KeepUnresolved,
            V::NotDirectory,
        ]
    );
    assert_eq!(retained(&rows), [0, 1, 2]);
    // A failed first observation affects the comparison set, not the
    // subsequent test. A failed second observation affects that row alone.
    assert_eq!(
        retained(&["?>/v/team", "/v/team/child"].map(observation)),
        [1]
    );
    assert_eq!(
        retained(&["/v/team", "?>/v/team/child"].map(observation)),
        [0, 1]
    );
    assert_eq!(
        retained(&["/v/team", "/v/team/child>?"].map(observation)),
        [1]
    );
}

#[test]
fn reobserved_identity_is_not_filled_from_a_stale_lookup_or_deduplicated() {
    let rows = ["/v/a/old>/v/a", "/v/b", "/v/b", "X", "/v/c>/v/c/sub"].map(observation);
    let view = project_registered(&rows).unwrap();
    assert_eq!(
        view.decisions(),
        [
            V::Ancestor,
            V::KeepNoObservedDescendant,
            V::KeepNoObservedDescendant,
            V::NotDirectory,
            V::KeepNoObservedDescendant,
        ]
    );
    assert_eq!(retained(&rows), [1, 2, 4]);
    assert_eq!(
        retained(&["/v/p", "/v/p", "/v/p/child", "/v/p/child"].map(observation)),
        [2, 3]
    );
    // This is the literal result of appending '/', NOT an authorization to use root.
    assert_eq!(retained(&["/", "/v", "/v/p"].map(observation)), [0, 2]);
}

#[test]
fn whole_segment_prefixes_preserve_case_spaces_and_literal_backslashes() {
    let rows = [
        "/v/a",
        "/v/a!",
        "/v/a.b",
        "/v/A",
        "/v/apple",
        "/v/a ",
        "/v/a /leaf",
        "/v/a\\literal",
        "/v/é",
        "/v/e\u{301}/leaf",
    ]
    .map(observation);
    assert_eq!(retained(&rows), [0, 1, 2, 3, 4, 6, 7, 8, 9]);
    let mut with_child = rows.to_vec();
    with_child.push(observation("/v/a/leaf"));
    assert_eq!(retained(&with_child), [1, 2, 3, 4, 6, 7, 8, 9, 10]);
}

#[test]
fn discovery_and_registered_projection_do_not_substitute_for_each_other() {
    let marker = MetadataProbe::from_text("type=UNRECOGNIZED\nname=Taken\n");
    let mut items = vec![
        Item {
            key: "projects",
            kind: Kind::Directory,
        },
        Item {
            key: "projects/old",
            kind: Kind::Directory,
        },
        Item {
            key: "projects/old/.tianxuan-project.properties",
            kind: Kind::Metadata(&marker),
        },
    ];
    let proposed = discover(Some(&items), &[], &["Taken"]).unwrap();
    assert_eq!(proposed.len(), 1);
    assert_eq!(proposed[0].name, "old");
    assert_eq!(proposed[0].source, NameSource::MarkedDirectoryName);
    assert!(!proposed[0].owns_directory());
    // No automatic registration: an empty registry remains empty regardless of discovery.
    assert_eq!(retained(&[]), Vec::<usize>::new());
    items.push(Item {
        key: "projects/old/.tianxuan-unlinked-project",
        kind: Kind::Other,
    });
    assert!(discover(Some(&items), &[], &["Taken"]).unwrap().is_empty());
    // A separate query may still contain an old record. The narrow ancestor
    // projection neither reconciles it away nor decides if it may be opened.
    let observed = ["/v/projects", "/v/projects/old", "/v/projects/old", "?"].map(observation);
    assert_eq!(retained(&observed), [1, 2, 3]);
}

#[test]
fn malformed_known_keys_are_not_misrepresented_as_lookup_failures() {
    for bad in [
        "",
        "relative",
        "//",
        "/trailing/",
        "/empty//p",
        "/./item",
        "/a/..",
        "/a\0b",
    ] {
        for pass in [Pass::Collecting, Pass::Filtering] {
            let invalid = O::Directory {
                collecting: (pass == Pass::Collecting).then_some(bad),
                filtering: (pass == Pass::Filtering).then_some(bad),
            };
            assert_eq!(
                project_registered(&[observation("/v/ok"), invalid]),
                Err(InvalidObservation { row: 1, pass })
            );
        }
    }
    // Collection is a whole-list pass, so its errors are observed first.
    assert_eq!(
        project_registered(&[observation("?>bad"), observation("wrong>?")]),
        Err(InvalidObservation {
            row: 1,
            pass: Pass::Collecting
        })
    );
}

fn reference(rows: &[O<'_>]) -> Vec<V> {
    // Deliberately simple, quadratic oracle matching the old list filter,
    // independent of the ordered-set lower-bound optimization.
    let paths: Vec<_> = rows
        .iter()
        .filter_map(|row| match row {
            O::Directory { collecting, .. } => *collecting,
            O::NotDirectory => None,
        })
        .collect();
    rows.iter()
        .map(|row| match row {
            O::NotDirectory => V::NotDirectory,
            O::Directory {
                filtering: None, ..
            } => V::KeepUnresolved,
            O::Directory {
                filtering: Some(key),
                ..
            } => {
                let prefix = format!("{key}/");
                if paths
                    .iter()
                    .any(|path| path != key && path.starts_with(&prefix))
                {
                    V::Ancestor
                } else {
                    V::KeepNoObservedDescendant
                }
            }
        })
        .collect()
}

#[test]
fn every_five_row_sequence_of_eight_observations_matches_the_direct_predicate() {
    let choices = [
        "X",
        "?",
        "/v/a",
        "/v/a/b",
        "/v/ab",
        "/v/a>?",
        "?>/v/a",
        "/v/a/b>/v/a",
    ]
    .map(observation);
    let mut checked = 0;
    for mut bits in 0..8usize.pow(5) {
        let rows: [O<'_>; 5] = std::array::from_fn(|_| {
            let entry = choices[bits % 8];
            bits /= 8;
            entry
        });
        assert_eq!(
            project_registered(&rows).unwrap().decisions(),
            reference(&rows)
        );
        checked += 1;
    }
    assert_eq!(checked, 32_768);
}
