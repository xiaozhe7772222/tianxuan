use tianxuan_workspace_archive::{
    order::{lowercase_key, sorted_rows, KeyError, Name, SortError},
    projection::{project_registered, Observation, Projection},
};

fn units(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

fn original(s: &[u16]) -> Name<'_> {
    Name {
        original: s,
        word_boundaries: None,
    }
}

fn raw(hex: &str) -> Vec<u16> {
    if hex == "-" {
        return Vec::new();
    }
    assert_eq!(hex.len() % 4, 0);
    (0..hex.len())
        .step_by(4)
        .map(|i| u16::from_str_radix(&hex[i..i + 4], 16).unwrap())
        .collect()
}

fn indices(s: &str) -> Vec<usize> {
    if s == "-" {
        return Vec::new();
    }
    s.split(',').map(|item| item.parse().unwrap()).collect()
}

fn live(path: &str) -> Observation<'_> {
    Observation::Directory {
        collecting: Some(path),
        filtering: Some(path),
    }
}

fn retain_all(len: usize) -> Projection {
    project_registered(&vec![live("/same"); len]).unwrap()
}

#[test]
fn original_kotlin_keys_and_stable_batch_ordinals_match() {
    let mut keys: Vec<(Vec<u16>, Option<Vec<usize>>)> = Vec::new();
    let (mut batches, mut rows, mut contextual) = (0, 0, 0);
    for line in include_str!("../evidence/order.tsv").lines().skip(1) {
        let c: Vec<_> = line.split('\t').collect();
        assert_eq!(c.len(), 5);
        let id: usize = c[1].parse().unwrap();
        match c[0] {
            "K" => {
                assert_eq!(id, keys.len());
                let name = raw(c[2]);
                let boundaries = (c[3] != "-").then(|| indices(c[3]));
                let key = Name {
                    original: &name,
                    word_boundaries: boundaries.as_deref(),
                };
                assert_eq!(lowercase_key(key).unwrap(), raw(c[4]), "key {id}");
                contextual += usize::from(boundaries.is_some());
                keys.push((name, boundaries));
            }
            "B" => {
                assert_eq!(id, batches);
                assert_eq!(c[3], "-");
                let names: Vec<_> = indices(c[2])
                    .into_iter()
                    .map(|index| Name {
                        original: &keys[index].0,
                        word_boundaries: keys[index].1.as_deref(),
                    })
                    .collect();
                let projection = retain_all(names.len());
                assert_eq!(
                    sorted_rows(&projection, &names).unwrap(),
                    indices(c[4]),
                    "batch {id}"
                );
                batches += 1;
                rows += names.len();
            }
            _ => panic!("unexpected fixture"),
        }
    }
    assert_eq!(
        (keys.len(), contextual, batches, rows),
        (1734, 1604, 252, 8239)
    );
}

#[test]
fn use_retained_source_ordinals_without_merging_equal_keys_or_equal_paths() {
    let projection = project_registered(&[
        live("/root"),
        live("/root/sub"),
        live("/x"),
        Observation::NotDirectory,
        live("/root/sub"),
        Observation::Directory {
            collecting: None,
            filtering: None,
        },
        live("/other"),
    ])
    .unwrap();
    let text = ["Σ", "Z", "alpha", "AΣ", "Alpha", "aLPHA", " z"].map(units);
    let names = text.each_ref().map(|raw| original(raw));
    // Filtered rows lack contextual observations and must not reach the comparator.
    assert_eq!(sorted_rows(&projection, &names).unwrap(), [6, 2, 4, 5, 1]);
    assert_eq!(
        projection.retained_rows().collect::<Vec<_>>(),
        [1, 2, 4, 5, 6]
    );
    assert_eq!(
        text,
        ["Σ", "Z", "alpha", "AΣ", "Alpha", "aLPHA", " z"].map(units)
    );
    assert_eq!(
        sorted_rows(&projection, &names[..6]),
        Err(SortError::RowCount {
            projected: 7,
            names: 6
        })
    );
}

#[test]
fn an_empty_or_singleton_result_needs_no_case_observations() {
    let text = units("AΣ");
    assert_eq!(
        sorted_rows(&retain_all(0), &[]).unwrap(),
        Vec::<usize>::new()
    );
    assert_eq!(
        sorted_rows(&retain_all(1), &[original(&text)]).unwrap(),
        [0]
    );
    let projection = project_registered(&[Observation::NotDirectory, live("/i")]).unwrap();
    assert_eq!(
        sorted_rows(&projection, &[original(&text); 2]).unwrap(),
        [1]
    );
    let empty = project_registered(&[Observation::NotDirectory]).unwrap();
    assert!(sorted_rows(&empty, &[original(&text)]).unwrap().is_empty());
}

#[test]
fn unsigned_utf16_is_not_utf8_or_replacement_character_order() {
    let private = units("\u{e000}");
    let supplementary = units("\u{10000}");
    assert!("\u{10000}" > "\u{e000}");
    let names = [
        original(&private),
        original(&supplementary),
        original(&[0xd800]),
        original(&[0xd800, 65]),
        original(&[0xdc00]),
        original(&[0xfffd]),
    ];
    assert_eq!(
        sorted_rows(&retain_all(names.len()), &names).unwrap(),
        [2, 3, 1, 4, 0, 5]
    );
    assert_eq!(lowercase_key(names[3]).unwrap(), [0xd800, 97]);
    assert_eq!(lowercase_key(names[4]).unwrap(), [0xdc00]);
    assert_eq!(lowercase_key(original(&units("𐐀"))).unwrap(), units("𐐨"));
}

#[test]
fn no_case_folding_trimming_normalization_or_numeric_sorting() {
    let words = [
        "ß", "SS", "ẞ", "ss", "é", "É", "e\u{301}", "10", "2", " A", "A ", "A",
    ];
    let text = words.map(units);
    let names = text.each_ref().map(|raw| original(raw));
    assert_eq!(
        sorted_rows(&retain_all(names.len()), &names).unwrap(),
        [9, 7, 8, 11, 10, 6, 1, 3, 0, 2, 4, 5]
    );
    assert_eq!(
        lowercase_key(original(&units("İIıi"))).unwrap(),
        units("i\u{307}iıi")
    );
    // Newer runtimes may already map these code points differently.
    assert_eq!(
        lowercase_key(original(&[0x1c89, 0xa7cb])).unwrap(),
        [0x1c89, 0xa7cb]
    );
}

#[test]
fn sigma_requires_the_observed_word_context_not_a_default_unicode_guess() {
    for (text, offsets, expected) in [
        ("Σ", &[0, 1][..], "σ"),
        ("ΣΣ", &[0, 2], "σς"),
        ("ΟΣΑ", &[0, 3], "οσα"),
        ("ΟΣΣ", &[0, 3], "οσς"),
        ("A Σ", &[0, 1, 2, 3], "a σ"),
        ("A-Σ", &[0, 3], "a-ς"),
        ("A_Σ", &[0, 3], "a_ς"),
        ("A.Σ", &[0, 3], "a.ς"),
        ("A1Σ", &[0, 3], "a1ς"),
        ("AΣ\u{301}", &[0, 3], "aς\u{301}"),
        ("𐐀Σ", &[0, 3], "𐐨ς"),
    ] {
        let input = units(text);
        let name = Name {
            original: &input,
            word_boundaries: Some(offsets),
        };
        assert_eq!(lowercase_key(name).unwrap(), units(expected), "{text}");
    }
}

#[test]
fn malformed_context_fails_without_returning_partial_order() {
    let text = units("𐐀Σ");
    let names = [original(&[0x41]), original(&text), original(&[0x42])];
    assert_eq!(
        sorted_rows(&retain_all(3), &names),
        Err(SortError::Key {
            row: 1,
            reason: KeyError::WordBoundariesRequired
        })
    );
    for offsets in [
        &[][..],
        &[0],
        &[3],
        &[0, 1, 3],
        &[0, 0, 3],
        &[0, 2, 2, 3],
        &[0, 2, 1, 3],
        &[0, usize::MAX, 3],
        &[1, 3],
        &[0, 4],
    ] {
        let mut invalid = names;
        invalid[1].word_boundaries = Some(offsets);
        assert_eq!(
            sorted_rows(&retain_all(3), &invalid),
            Err(SortError::Key {
                row: 1,
                reason: KeyError::InvalidWordBoundaries
            })
        );
    }
}

#[test]
fn four_thousand_distinct_equal_key_spellings_keep_input_order() {
    let text: Vec<Vec<u16>> = (0..4096)
        .map(|bits| {
            (0..12)
                .map(|i| if bits & (1 << i) == 0 { 0x41 } else { 0x61 })
                .collect()
        })
        .collect();
    let names: Vec<_> = text.iter().rev().map(|raw| original(raw)).collect();
    let expected: Vec<_> = (0..4096).collect();
    assert_eq!(
        sorted_rows(&retain_all(names.len()), &names).unwrap(),
        expected
    );
}
