//! Supplied, already successful synthetic batches only.
use std::ptr;
use tianxuan_data_contracts::session::{
    find_by_id, map_session, observe_all, restore_candidate,
    Cell::{Integer, Null, Text},
    Layout::Exported,
    Session,
};

fn row(id: &'static [u16], updated: i64) -> Session<'static> {
    map_session(
        Exported(27),
        &[
            ("id", Text(id)),
            ("title", Text(&[84])),
            ("createdAt", Integer(0)),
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
fn lookup_returns_the_exact_borrowed_row_or_none_without_fallback() {
    let input = [
        row(&[65], 1),
        row(&[97], 2),
        row(&[65, 32], 3),
        row(&[65, 0], 4),
        row(&[], 5),
        row(&[0xe9], 6),
    ];
    for expected in &input {
        assert!(ptr::eq(find_by_id(&input, expected.id).unwrap(), expected));
    }
    // Neither the title nor a differently encoded equivalent string is an id match.
    for id in [&[84][..], &[32, 65], &[101, 0x301]] {
        assert!(find_by_id(&input, id).is_none());
    }
}

#[test]
fn preferred_id_beats_recency_and_result_borrows_the_row_id_not_the_request() {
    let input = [row(&[2], i64::MIN), row(&[1], i64::MAX)];
    let observed = observe_all(&input);
    let requested = vec![2];
    assert!(ptr::eq(observed[0], &input[1]));
    let chosen = restore_candidate(&observed, &requested).unwrap();
    assert!(ptr::eq(chosen, input[0].id));
    assert!(!ptr::eq(chosen, requested.as_slice()));
    assert!(ptr::eq(find_by_id(&input, chosen).unwrap(), &input[0]));
}

#[test]
fn fallback_is_the_supplied_first_row_not_another_sort_or_lookup() {
    let input = [row(&[2], 1), row(&[65], 4)];
    let observed = observe_all(&input);
    assert_eq!(restore_candidate(&observed, &[97]), Some(&[65][..]));
    // A supplied snapshot is consumed as-is, never sorted again by this selector.
    let supplied = [&input[0], &input[1]];
    for absent in [&[97][..], &[65, 32], &[84], &[]] {
        assert!(find_by_id(&input, absent).is_none());
        assert!(ptr::eq(
            restore_candidate(&supplied, absent).unwrap(),
            input[0].id
        ));
    }
}

#[test]
fn equal_updates_do_not_create_a_new_tie_breaker_for_the_fallback() {
    let a = row(&[9], 7);
    let b = row(&[1], 7);
    for supplied in [[&a, &b], [&b, &a]] {
        assert!(ptr::eq(
            restore_candidate(&supplied, &[0]).unwrap(),
            supplied[0].id
        ));
        assert!(ptr::eq(restore_candidate(&supplied, &[1]).unwrap(), b.id));
    }
}

#[test]
fn an_empty_id_can_match_and_is_not_an_empty_batch() {
    let input = [row(&[1], 3), row(&[], 2)];
    assert_eq!(restore_candidate(&observe_all(&input), &[]), Some(&[][..]));
    assert_eq!(restore_candidate(&[], &[]), None);
    assert_eq!(restore_candidate(&[], &[1]), None);
    assert!(find_by_id(&[], &[]).is_none());
}
