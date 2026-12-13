//! Only synthetic sessions, entry ids, parent ids and local row positions.
use tianxuan_data_contracts::entry_tree::{
    branch,
    BranchError::{self, Cycle, Missing, MixedSessions},
    EntryEdge,
};

fn edge<'a>(id: &'a [u16], parent_id: Option<&'a [u16]>) -> EntryEdge<'a> {
    EntryEdge {
        session_id: &[10],
        id,
        parent_id,
    }
}

#[test]
fn only_the_selected_ancestors_are_returned_in_root_to_leaf_order() {
    // root / left / leaf, and a separate right branch, in non-topological order.
    let rows = [
        edge(&[4], Some(&[2])),
        edge(&[3], Some(&[1])),
        edge(&[1], None),
        edge(&[2], Some(&[1])),
    ];
    assert_eq!(branch(&rows, Some(&[4])), Ok(vec![2, 3, 0]));
    assert_eq!(branch(&rows, Some(&[3])), Ok(vec![2, 1]));
    assert_eq!(branch(&rows, Some(&[1])), Ok(vec![2]));
}

#[test]
fn null_leaf_differs_from_an_empty_id_or_a_missing_id() {
    let rows = [edge(&[], None), edge(&[0], Some(&[]))];
    assert_eq!(branch(&[], None), Ok(vec![]));
    assert_eq!(branch(&[], Some(&[])), Err(Missing));
    assert_eq!(branch(&rows, None), Ok(vec![]));
    assert_eq!(branch(&rows, Some(&[])), Ok(vec![0]));
    assert_eq!(branch(&rows, Some(&[0])), Ok(vec![0, 1]));
    assert_eq!(branch(&rows, Some(&[32])), Err(Missing));
}

#[test]
fn a_selected_missing_parent_or_cycle_never_releases_a_partial_path() {
    let rows = [
        edge(&[1], Some(&[2])),
        edge(&[2], Some(&[1])),
        edge(&[3], Some(&[1])),
        edge(&[4], Some(&[9])),
        edge(&[5], Some(&[5])),
        edge(&[6], None),
    ];
    assert_eq!(branch(&rows, Some(&[1])), Err(Cycle));
    assert_eq!(branch(&rows, Some(&[3])), Err(Cycle));
    assert_eq!(branch(&rows, Some(&[4])), Err(Missing));
    assert_eq!(branch(&rows, Some(&[5])), Err(Cycle));
    assert_eq!(branch(&rows, Some(&[6])), Ok(vec![5]));
    assert_eq!(branch(&rows, None), Ok(vec![]));
}

#[test]
fn duplicate_ids_use_the_last_supplied_row_without_case_or_space_folding() {
    let mut rows = [
        edge(&[65], Some(&[99])),
        edge(&[97], None),
        edge(&[65, 32], Some(&[65])),
        edge(&[65], Some(&[97])),
    ];
    assert_eq!(branch(&rows, Some(&[65, 32])), Ok(vec![1, 3, 2]));
    rows.swap(0, 3);
    assert_eq!(branch(&rows, Some(&[65, 32])), Err(Missing));
}

#[test]
fn mixed_sessions_are_rejected_even_off_path_or_with_no_leaf() {
    let mut rows = [edge(&[1], None), edge(&[2], Some(&[1])), edge(&[1], None)];
    rows[2].session_id = &[10, 0];
    for leaf in [None, Some(&[1][..]), Some(&[2]), Some(&[99])] {
        assert_eq!(branch(&rows, leaf), Err(MixedSessions));
    }
    rows[2].id = &[3];
    assert_eq!(branch(&rows, Some(&[1])), Err(MixedSessions));
}

#[test]
fn deep_branch_is_iterative_and_does_not_truncate() {
    let ids: Vec<_> = (0u16..4096).map(|i| [i]).collect();
    let rows: Vec<_> = ids
        .iter()
        .enumerate()
        .map(|(i, id)| edge(id, i.checked_sub(1).map(|p| &ids[p][..])))
        .collect();
    let path = branch(&rows, Some(&ids[4095])).unwrap();
    assert!(path.into_iter().eq(0..4096));
}

// Independent small-graph reference: scan the input backwards on every hop;
// check the eventual row position rather than tracking visited id strings.
fn scan<'a>(
    rows: &[EntryEdge<'a>],
    mut leaf: Option<&'a [u16]>,
) -> Result<Vec<usize>, BranchError> {
    let mut result = Vec::new();
    while let Some(id) = leaf {
        let i = rows.iter().rposition(|row| row.id == id).ok_or(Missing)?;
        if result.contains(&i) {
            return Err(Cycle);
        }
        result.insert(0, i);
        leaf = rows[i].parent_id;
    }
    Ok(result)
}

#[test]
fn all_three_row_assignments_agree_with_a_reverse_scan() {
    let ids: [&[u16]; 3] = [&[], &[1], &[2]];
    let links = [
        None,
        Some(ids[0]),
        Some(ids[1]),
        Some(ids[2]),
        Some(&[9][..]),
    ];
    let mut checked = 0;
    for a in 0..27 {
        for b in 0..125 {
            let rows: [_; 3] = std::array::from_fn(|i| {
                edge(
                    ids[a / 3usize.pow(i as u32) % 3],
                    links[b / 5usize.pow(i as u32) % 5],
                )
            });
            for leaf in links {
                assert_eq!(branch(&rows, leaf), scan(&rows, leaf));
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 16_875);
}

#[test]
fn legacy_links_can_be_followed_without_creating_an_entry_sequence() {
    use tianxuan_data_contracts::legacy_chain::{project_29_to_30, LegacyMessage, PayloadMarker};
    let input = [(20, 5), (10, 3), (20, 4)];
    let ids = [[3], [1], [2]];
    let messages: Vec<_> = input
        .iter()
        .zip(&ids)
        .map(|(&(created_at, rowid), id)| LegacyMessage {
            id,
            session_id: &[8],
            rowid,
            created_at,
            legacy_type: &[],
            payload_marker: PayloadMarker(1),
        })
        .collect();
    let links = project_29_to_30(&messages).unwrap();
    let rows: Vec<_> = ids
        .iter()
        .map(|id| {
            let entry = &links.by_id(id).unwrap().entry;
            EntryEdge {
                id: entry.id,
                parent_id: entry.parent_id,
                session_id: entry.session_id,
            }
        })
        .collect();
    assert_eq!(branch(&rows, Some(&[3])), Ok(vec![1, 2, 0]));
}
