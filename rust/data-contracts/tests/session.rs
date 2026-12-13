//! Synthetic named cells only. No database or migration runner.
use tianxuan_data_contracts::session::{
    map_session,
    Cell::{self, Integer, Null, Other, Text},
    Layout::{self, Exported, V52WithRunMode},
    MapError::{self, *},
    Sourced::{Added, Stored},
};

type Pair = (&'static str, Cell<'static>);
const BUILD: &[u16] = &[98, 117, 105, 108, 100];
const PLAN: &[u16] = &[112, 108, 97, 110];
// Spaces, a supplementary character, unpaired surrogates and embedded NUL.
const TITLE: &[u16] = &[32, 0xd83d, 0xde03, 0xd800, 0, 0xdc00, 32];

const FULL: [Pair; 14] = [
    ("id", Text(&[73])),
    ("title", Text(TITLE)),
    ("createdAt", Integer(i64::MAX)),
    ("updatedAt", Integer(i64::MIN)),
    ("modelId", Text(&[77])),
    ("modelVariant", Text(&[86])),
    ("workspace", Text(&[87])),
    ("projectType", Text(&[])),
    ("approvalMode", Text(&[63])),
    ("runMode", Text(PLAN)),
    ("parentSessionId", Text(&[80])),
    ("isSeeded", Integer(1)),
    ("origin", Text(&[79])),
    ("delegationDepth", Integer(3)),
];

fn rejected(layout: Layout, cells: &[Pair]) -> MapError {
    match map_session(layout, cells) {
        Err(error) => error,
        Ok(_) => panic!("unexpectedly accepted a malformed synthetic row"),
    }
}

#[test]
fn every_exported_version_uses_its_exact_shape_and_keeps_all_fields() {
    assert!(BUILD.iter().copied().eq("build".encode_utf16()));
    assert!(PLAN.iter().copied().eq("plan".encode_utf16()));
    for v in 27..=57 {
        let mut cells = FULL[..match v {
            27..=52 => 9,
            53..=56 => 10,
            _ => 14,
        }]
            .to_vec();
        if v < 39 {
            cells.remove(5);
        }
        let row = map_session(Exported(v), &cells).unwrap();
        assert_eq!(row.id, &[73]);
        assert_eq!(row.title, TITLE);
        assert_eq!(row.created_at, i64::MAX);
        assert_eq!(row.updated_at, i64::MIN);
        assert_eq!(row.model_id, Some(&[77][..]));
        assert!(
            row.model_variant
                == if v < 39 {
                    Added(None)
                } else {
                    Stored(Some(&[86]))
                }
        );
        assert_eq!(row.workspace, &[87]);
        assert!(row.project_type.is_empty());
        assert_eq!(row.approval_mode, &[63]);
        assert!(row.run_mode == if v < 53 { Added(BUILD) } else { Stored(PLAN) });
        assert!(
            row.parent_session_id
                == if v < 57 {
                    Added(None)
                } else {
                    Stored(Some(&[80]))
                }
        );
        assert!(row.is_seeded == if v < 57 { Added(false) } else { Stored(true) });
        assert!(
            row.origin
                == if v < 57 {
                    Added(None)
                } else {
                    Stored(Some(&[79]))
                }
        );
        assert!(row.delegation_depth == if v < 57 { Added(None) } else { Stored(Some(3)) });
    }
}

#[test]
fn version_52_intermediate_must_not_turn_a_missing_or_null_plan_into_build() {
    let row = map_session(V52WithRunMode, &FULL[..10]).unwrap();
    assert!(row.run_mode == Stored(PLAN));
    assert_eq!(rejected(V52WithRunMode, &FULL[..9]), Missing("runMode"));
    assert_eq!(rejected(Exported(52), &FULL[..10]), Unexpected("runMode"));
    let mut bad = FULL;
    bad[9].1 = Null;
    assert_eq!(
        rejected(V52WithRunMode, &bad[..10]),
        NullRequired("runMode")
    );
    bad[9].1 = Text(&[0x1234]);
    assert!(map_session(V52WithRunMode, &bad[..10]).unwrap().run_mode == Stored(&[0x1234]));
}

#[test]
fn stored_null_false_and_build_are_distinct_from_added_defaults() {
    let mut cells = FULL;
    for idx in [4, 5, 10, 12, 13] {
        cells[idx].1 = Null;
    }
    cells[9].1 = Text(BUILD);
    cells[11].1 = Integer(0);
    let row = map_session(Exported(57), &cells).unwrap();
    assert_eq!(row.model_id, None);
    assert!(row.model_variant == Stored(None));
    assert!(row.run_mode == Stored(BUILD));
    assert!(row.parent_session_id == Stored(None));
    assert!(row.is_seeded == Stored(false));
    assert!(row.origin == Stored(None));
    assert!(row.delegation_depth == Stored(None));
}

#[test]
fn mapping_is_by_name_even_when_added_model_variant_is_after_approval_mode() {
    let row = map_session(Exported(57), &FULL).unwrap();
    let mut moved = FULL;
    moved[5..=8].rotate_left(1);
    assert!(map_session(Exported(57), &moved).unwrap() == row);
    moved.reverse();
    assert!(map_session(Exported(57), &moved).unwrap() == row);
}

#[test]
fn reject_unknown_versions_names_duplicates_missing_and_premature_columns() {
    for version in [i32::MIN, 0, 26, 58, i32::MAX] {
        assert_eq!(rejected(Exported(version), &FULL), UnsupportedLayout);
    }
    for (idx, &pair) in FULL.iter().enumerate() {
        let mut cells = FULL.to_vec();
        cells.remove(idx);
        assert_eq!(rejected(Exported(57), &cells), Missing(pair.0));
        let mut cells = FULL.to_vec();
        cells.push(pair);
        assert_eq!(rejected(Exported(57), &cells), Duplicate(pair.0));
    }
    for unknown in ["", "Title", "title ", "synthetic-extra"] {
        let mut cells = FULL;
        cells[1].0 = unknown;
        assert_eq!(rejected(Exported(57), &cells), UnknownColumn);
    }
    assert_eq!(
        rejected(Exported(38), &FULL[..9]),
        Unexpected("modelVariant")
    );
    assert_eq!(rejected(Exported(51), &FULL[..10]), Unexpected("runMode"));
    for &pair in &FULL[10..] {
        let mut cells = FULL[..10].to_vec();
        cells.push(pair);
        assert_eq!(rejected(Exported(56), &cells), Unexpected(pair.0));
    }
}

#[test]
fn enforce_all_fourteen_storage_types_and_nine_required_values() {
    for (idx, &(name, value)) in FULL.iter().enumerate() {
        let mut cells = FULL;
        let other = if matches!(value, Integer(_)) {
            Text(&[])
        } else {
            Integer(0)
        };
        for invalid in [other, Other] {
            cells[idx].1 = invalid;
            assert_eq!(rejected(Exported(57), &cells), WrongStorage(name));
        }
        cells[idx].1 = Null;
        if [4, 5, 10, 12, 13].contains(&idx) {
            assert!(map_session(Exported(57), &cells).is_ok());
        } else {
            assert_eq!(rejected(Exported(57), &cells), NullRequired(name));
        }
    }
}

#[test]
fn preserve_stored_text_and_signed_int_depth_without_lossy_coercion() {
    for text in [&[][..], &[32, 32], &[0], &[0xd800]] {
        let mut cells = FULL;
        cells[1].1 = Text(text);
        cells[4].1 = Text(text);
        let row = map_session(Exported(57), &cells).unwrap();
        assert_eq!(row.title, text);
        assert_eq!(row.model_id, Some(text));
    }
    for value in [i32::MIN, -1, 0, i32::MAX] {
        let mut cells = FULL;
        cells[13].1 = Integer(i64::from(value));
        assert!(map_session(Exported(57), &cells).unwrap().delegation_depth == Stored(Some(value)));
    }
    for value in [
        i64::MIN,
        i64::from(i32::MIN) - 1,
        i64::from(i32::MAX) + 1,
        i64::MAX,
    ] {
        let mut cells = FULL;
        cells[13].1 = Integer(value);
        assert_eq!(rejected(Exported(57), &cells), DepthOutOfRange);
    }
    for value in [i64::MIN, -1, 2, i64::MAX] {
        let mut cells = FULL;
        cells[11].1 = Integer(value);
        assert_eq!(rejected(Exported(57), &cells), InvalidBoolean);
    }
}
