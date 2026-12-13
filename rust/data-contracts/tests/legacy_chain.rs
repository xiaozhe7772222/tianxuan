//! Synthetic identities, times, type labels and opaque integer placeholders only.
use std::ptr;
use tianxuan_data_contracts::legacy_chain::{
    project_29_to_30, ChainError, LegacyMessage, PayloadMarker,
};

type Units = &'static [u16];
const USER: Units = &[117, 115, 101, 114];
const ASSISTANT: Units = &[97, 115, 115, 105, 115, 116, 97, 110, 116];

fn message(
    id: Units,
    session_id: Units,
    created_at: i64,
    rowid: i64,
    legacy_type: Units,
    marker: u32,
) -> LegacyMessage<'static> {
    LegacyMessage {
        id,
        session_id,
        created_at,
        rowid,
        legacy_type,
        payload_marker: PayloadMarker(marker),
    }
}

#[test]
fn empty_input_does_not_fabricate_entries() {
    let projected = project_29_to_30(&[]).unwrap();
    assert!(projected.is_empty());
    assert_eq!(projected.len(), 0);
    assert!(projected.by_id(&[]).is_none());
}

#[test]
fn linear_history_keeps_all_source_fields_but_does_not_guess_an_entry_kind() {
    let input = [
        message(&[1], &[10], 100, 1, USER, 11),
        message(&[2], &[10], 200, 2, ASSISTANT, 12),
        message(&[3], &[10], 300, 3, &[0, 0xd800, 32], 13),
    ];
    let result = project_29_to_30(&input).unwrap();
    assert_eq!(result.len(), 3);
    assert!(!result.is_empty());
    for (i, original) in input.iter().enumerate() {
        let linked = result.by_id(original.id).unwrap();
        let entry = &linked.entry;
        assert_eq!(linked.source_rowid, original.rowid);
        assert!(ptr::eq(linked.legacy_type, original.legacy_type));
        assert!(ptr::eq(entry.id, original.id));
        assert!(ptr::eq(entry.session_id, original.session_id));
        assert_eq!(entry.created_at, original.created_at);
        assert_eq!(entry.parent_id, i.checked_sub(1).map(|p| input[p].id));
        assert_eq!(entry.entry_type, "message");
        assert_eq!(entry.custom_type, None);
        assert!(entry.payload_marker == original.payload_marker);
    }
    assert!(result.by_id(&[4]).is_none());
}

#[test]
fn equal_timestamps_use_signed_rowid_not_input_order_or_message_id() {
    let input = [
        message(&[2], &[], 500, i64::MAX, USER, 0),
        message(&[1], &[], 500, -1, USER, 0),
        message(&[4], &[], 500, 0, USER, 0),
        message(&[3], &[], 500, i64::MIN, USER, 0),
    ];
    let result = project_29_to_30(&input).unwrap();
    let parent = |id: &[u16]| result.by_id(id).unwrap().entry.parent_id;
    assert_eq!(parent(&[3]), None);
    assert_eq!(parent(&[1]), Some(&[3][..]));
    assert_eq!(parent(&[4]), Some(&[1][..]));
    assert_eq!(parent(&[2]), Some(&[4][..]));
}

#[test]
fn exact_session_partition_keeps_empty_parent_id_distinct_from_no_parent() {
    let input = [
        message(&[], &[65], 100, 9, &[], 5),
        message(&[1], &[97], 150, 8, USER, 6),
        message(&[2], &[65, 0], 175, 7, USER, 7),
        message(&[3], &[65], 200, 6, USER, 5),
        message(&[4], &[97], 201, 5, USER, 6),
    ];
    let result = project_29_to_30(&input).unwrap();
    for id in [&[][..], &[1], &[2]] {
        assert_eq!(result.by_id(id).unwrap().entry.parent_id, None);
    }
    assert_eq!(result.by_id(&[3]).unwrap().entry.parent_id, Some(&[][..]));
    assert_eq!(result.by_id(&[4]).unwrap().entry.parent_id, Some(&[1][..]));
    assert!(result.by_id(&[]).unwrap().legacy_type.is_empty());
}

#[test]
fn duplicate_global_primary_keys_or_rowids_fail_the_whole_batch() {
    for (id, rowid, expected) in [
        (&[1][..], -8, ChainError::DuplicateId),
        (&[3][..], 1, ChainError::DuplicateRowid),
    ] {
        let rows = [
            message(&[1], &[2], 100, 1, USER, 11),
            message(&[2], &[2], 200, 2, USER, 12),
            message(id, &[3], 300, rowid, ASSISTANT, 13),
        ];
        assert_eq!(project_29_to_30(&rows).err(), Some(expected));
    }
}

// Direct candidate scan mirrors the old correlated predecessor rule independently
// of the mapper. It does not assume any sequence or enumeration order.
fn reference_parent(rows: &[LegacyMessage<'static>], m: &LegacyMessage<'static>) -> Option<Units> {
    rows.iter()
        .filter(|p| {
            p.session_id == m.session_id
                && (p.created_at < m.created_at
                    || (p.created_at == m.created_at && p.rowid < m.rowid))
        })
        .max_by_key(|p| (p.created_at, p.rowid))
        .map(|p| p.id)
}

#[test]
fn every_permutation_of_a_mixed_batch_has_the_same_correlated_predecessors() {
    fn visit(rows: &mut [LegacyMessage<'static>], i: usize) -> usize {
        if i == rows.len() {
            let result = project_29_to_30(rows).unwrap();
            assert_eq!(result.len(), rows.len());
            for m in rows.iter() {
                let edge = result.by_id(m.id).unwrap().entry.parent_id;
                assert_eq!(edge, reference_parent(rows, m));
            }
            return 1;
        }
        let mut checked = 0;
        for j in i..rows.len() {
            rows.swap(i, j);
            checked += visit(rows, i + 1);
            rows.swap(i, j);
        }
        checked
    }
    let mut rows = [
        message(&[9], &[1], i64::MIN, 7, USER, 101),
        message(&[1], &[1], 0, -9, ASSISTANT, 102),
        message(&[8], &[1], 0, 4, &[], 103),
        message(&[3], &[1], i64::MAX, -10, USER, 104),
        message(&[4], &[2], 0, -2, USER, 105),
    ];
    assert_eq!(visit(&mut rows, 0), 120);
}
