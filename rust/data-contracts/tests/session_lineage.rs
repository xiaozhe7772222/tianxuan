//! Synthetic named cells only. No database, callbacks, permissions or lineage updates.
use std::ptr;
use tianxuan_data_contracts::session::{
    find_children, find_lineage, map_session,
    Cell::{self, Integer, Null, Text},
    Layout::Exported,
    Lineage, Session,
    Sourced::{Added, Stored},
};

type TextUnits = &'static [u16];
type CellPair = (&'static str, Cell<'static>);

fn cells(id: TextUnits, parent: Option<TextUnits>, created: i64, updated: i64) -> [CellPair; 14] {
    [
        ("id", Text(id)),
        ("title", Text(&[84])),
        ("createdAt", Integer(created)),
        ("updatedAt", Integer(updated)),
        ("modelId", Null),
        ("modelVariant", Null),
        ("workspace", Text(&[])),
        ("projectType", Text(&[])),
        ("approvalMode", Text(&[])),
        ("runMode", Text(&[])),
        ("parentSessionId", parent.map_or(Null, Text)),
        ("isSeeded", Integer(0)),
        ("origin", Null),
        ("delegationDepth", Null),
    ]
}

fn row(id: TextUnits, parent: Option<TextUnits>, created: i64, updated: i64) -> Session<'static> {
    map_session(Exported(57), &cells(id, parent, created, updated)).unwrap()
}

#[test]
fn distinguish_no_match_from_stored_empty_and_pre_lineage_defaults() {
    let old = map_session(Exported(56), &cells(&[2], None, 0, 0)[..10]).unwrap();
    let batch = [row(&[1], None, 0, 0), old];
    assert!(find_lineage(&[], &[1]).is_none());
    assert!(find_lineage(&batch, &[3]).is_none());
    let current = find_lineage(&batch, &[1]).unwrap();
    assert!(current.parent_session_id == &Stored(None));
    assert!(current.is_seeded == &Stored(false));
    assert!(current.origin == &Stored(None));
    assert!(current.delegation_depth == &Stored(None));
    let previous = find_lineage(&batch, &[2]).unwrap();
    assert!(previous.parent_session_id == &Added(None));
    assert!(previous.is_seeded == &Added(false));
    assert!(previous.origin == &Added(None));
    assert!(previous.delegation_depth == &Added(None));
    assert!(find_children(&batch, &[]).is_empty());
}

#[test]
fn projection_borrows_only_the_four_lineage_fields_of_the_requested_row() {
    let mut child = cells(&[2], Some(&[1]), 2, 0);
    child[11].1 = Integer(1);
    child[12].1 = Text(&[115, 117, 98, 97, 103, 101, 110, 116]);
    child[13].1 = Integer(0);
    let batch = [
        row(&[1], None, 1, 1),
        map_session(Exported(57), &child).unwrap(),
    ];
    let Lineage {
        parent_session_id,
        is_seeded,
        origin,
        delegation_depth,
    } = find_lineage(&batch, &[2]).unwrap();
    assert!(ptr::eq(parent_session_id, &batch[1].parent_session_id));
    assert!(ptr::eq(is_seeded, &batch[1].is_seeded));
    assert!(ptr::eq(origin, &batch[1].origin));
    assert!(ptr::eq(delegation_depth, &batch[1].delegation_depth));
    assert!(is_seeded == &Stored(true));
    assert!(delegation_depth == &Stored(Some(0)));
    assert!(ptr::eq(find_children(&batch, &[1])[0], &batch[1]));
}

#[test]
fn only_immediate_children_are_ordered_by_signed_creation_time() {
    let batch = [
        row(&[1], None, 0, 0),
        row(&[2], Some(&[1]), i64::MAX, i64::MIN),
        row(&[3], Some(&[2]), -1, 2),
        row(&[4], Some(&[1]), i64::MIN, i64::MAX),
        row(&[5], Some(&[1]), 1, 1),
        row(&[6], Some(&[9]), 2, 2),
    ];
    let children = find_children(&batch, &[1]);
    assert_eq!(children.len(), 3);
    for (actual, expected) in children.into_iter().zip([3, 4, 1]) {
        assert!(ptr::eq(actual, &batch[expected]));
    }
    assert!(ptr::eq(find_children(&batch, &[2])[0], &batch[2]));
    assert!(find_children(&batch, &[6]).is_empty());
    assert!(find_lineage(&batch, &[9]).is_none());
    assert!(ptr::eq(find_children(&batch, &[9])[0], &batch[5]));
}

#[test]
fn exact_ids_do_not_fold_case_trim_or_equate_null_and_empty() {
    let batch = [
        row(&[65], None, 0, 0),
        row(&[97], Some(&[]), 1, 0),
        row(&[65, 32], Some(&[65]), 2, 0),
        row(&[], Some(&[97]), 3, 0),
        row(&[4], Some(&[65, 32]), 4, 0),
    ];
    for (id, expected) in [(&[][..], 1), (&[65], 2), (&[97], 3), (&[65, 32], 4)] {
        let children = find_children(&batch, id);
        assert_eq!(children.len(), 1);
        assert!(ptr::eq(children[0], &batch[expected]));
    }
    for row in &batch {
        let found = find_lineage(&batch, row.id).unwrap();
        assert!(ptr::eq(found.parent_session_id, &row.parent_session_id));
    }
    assert!(find_lineage(&batch, &[32, 65]).is_none());
}

#[test]
fn equal_creation_times_have_no_secondary_sort_key() {
    let a = row(&[2], Some(&[1]), 4, 10);
    let b = row(&[3], Some(&[1]), 4, 12);
    let mut batch = [b, a];
    for _ in 0..2 {
        let children = find_children(&batch, &[1]);
        assert_eq!(children.len(), 2);
        assert!(ptr::eq(children[0], &batch[0]));
        assert!(ptr::eq(children[1], &batch[1]));
        batch.reverse();
    }
}

#[test]
fn direct_equality_does_not_walk_or_repair_cycles() {
    let batch = [
        row(&[1], Some(&[2]), 10, 1),
        row(&[2], Some(&[1]), 11, 1),
        row(&[3], Some(&[3]), 12, 1),
    ];
    for (id, idx) in [([1], 1), ([2], 0), ([3], 2)] {
        let found = find_children(&batch, &id);
        assert_eq!(found.len(), 1);
        assert!(ptr::eq(found[0], &batch[idx]));
    }
}
