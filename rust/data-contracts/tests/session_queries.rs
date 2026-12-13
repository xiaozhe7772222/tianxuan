//! Fixed synthetic batches of already mapped rows only.
use std::ptr;
use tianxuan_data_contracts::session::{
    count_in_range, list_all, map_session, observe_all,
    Cell::{Integer, Null, Text},
    Layout::Exported,
    Session,
};

fn row(id: &'static [u16], created: i64, updated: i64) -> Session<'static> {
    map_session(
        Exported(27),
        &[
            ("id", Text(id)),
            ("title", Text(&[])),
            ("createdAt", Integer(created)),
            ("updatedAt", Integer(updated)),
            ("modelId", Null),
            ("workspace", Text(&[])),
            ("projectType", Text(&[])),
            ("approvalMode", Text(&[])),
        ],
    )
    .unwrap()
}

#[test]
fn empty_and_single_batches_do_not_fabricate_a_row() {
    assert!(list_all(&[]).is_empty());
    assert!(observe_all(&[]).is_empty());
    assert_eq!(count_in_range(&[], None, None), Ok(0));
    let input = [row(&[1], 8, -3)];
    assert!(ptr::eq(list_all(&input), &input[..]));
    assert!(ptr::eq(observe_all(&input)[0], &input[0]));
    assert_eq!(count_in_range(&input, Some(8), Some(9)), Ok(1));
}

#[test]
fn list_view_is_the_unmodified_input_before_and_after_observation() {
    let input = [
        row(&[1], i64::MAX, i64::MIN),
        row(&[2], 0, 0),
        row(&[3], i64::MIN, i64::MAX),
        row(&[4], 1, -1),
    ];
    let raw = list_all(&input);
    assert!(ptr::eq(raw, &input[..]));
    let observed = observe_all(&input);
    assert_eq!(observed.len(), input.len());
    for (actual, expected) in observed.into_iter().zip([2, 1, 3, 0]) {
        assert!(ptr::eq(actual, &raw[expected]));
    }
    assert!(ptr::eq(list_all(&input), raw));
    assert_eq!(raw[0].updated_at, i64::MIN);
}

#[test]
fn equal_updates_have_no_id_or_created_at_secondary_key() {
    // Stability is the local fixture convention, not a DAO tie-order guarantee.
    for pair in [
        [row(&[2], 5, 7), row(&[1], 1, 7)],
        [row(&[1], 1, 7), row(&[2], 5, 7)],
    ] {
        let observed = observe_all(&pair);
        assert_eq!(observed.len(), 2);
        assert!(ptr::eq(observed[0], &pair[0]));
        assert!(ptr::eq(observed[1], &pair[1]));
    }
}

#[test]
fn range_is_nullable_half_open_and_signed_without_subtraction() {
    let input = [
        row(&[1], i64::MIN, 0),
        row(&[2], -1, 0),
        row(&[3], 0, -1),
        row(&[4], 0, 1),
        row(&[5], 1, 0),
        row(&[6], i64::MAX, 0),
    ];
    for (start, end, expected) in [
        (None, None, 6),
        (None, Some(0), 2),
        (Some(0), None, 4),
        (Some(-1), Some(1), 3),
        (Some(0), Some(1), 2),
        (Some(0), Some(0), 0),
        (Some(1), Some(0), 0),
        (None, Some(i64::MIN), 0),
        (Some(i64::MIN), Some(i64::MAX), 5),
        (Some(i64::MAX), None, 1),
        (Some(i64::MAX), Some(i64::MIN), 0),
    ] {
        assert_eq!(count_in_range(&input, start, end), Ok(expected));
    }
}

#[test]
fn changing_updated_at_does_not_move_the_created_at_window() {
    let first = [row(&[1], 10, 9), row(&[2], 20, 11)];
    let second = [row(&[1], 10, 21), row(&[2], 20, 11)];
    assert!(ptr::eq(observe_all(&first)[0], &first[1]));
    assert!(ptr::eq(observe_all(&second)[0], &second[0]));
    for batch in [&first, &second] {
        assert_eq!(count_in_range(batch, Some(10), Some(11)), Ok(1));
        assert_eq!(count_in_range(batch, Some(11), Some(12)), Ok(0));
    }
}

#[test]
fn all_rows_including_seeded_child_headers_remain_in_the_batch() {
    let child = map_session(
        Exported(57),
        &[
            ("id", Text(&[2])),
            ("title", Text(&[32])),
            ("createdAt", Integer(4)),
            ("updatedAt", Integer(9)),
            ("modelId", Null),
            ("modelVariant", Null),
            ("workspace", Text(&[87])),
            ("projectType", Text(&[])),
            ("approvalMode", Text(&[])),
            ("runMode", Text(&[112, 108, 97, 110])),
            ("parentSessionId", Text(&[1])),
            ("isSeeded", Integer(1)),
            ("origin", Text(&[115, 117, 98, 97, 103, 101, 110, 116])),
            ("delegationDepth", Integer(1)),
        ],
    )
    .unwrap();
    let input = [row(&[1], 1, 6), child];
    let observed = observe_all(&input);
    assert_eq!(list_all(&input).len(), 2);
    assert_eq!(observed.len(), 2);
    assert!(ptr::eq(observed[0], &input[1]));
    assert_eq!(count_in_range(&input, Some(4), Some(5)), Ok(1));
}
