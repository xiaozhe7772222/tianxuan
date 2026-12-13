//! Single-session, synthetic EntryTree.branch projection. See ENTRY_TREE.md.
//! No payload, database, lane, permission or model runtime is involved.

use std::collections::{BTreeMap, BTreeSet};

/// Borrow only the identity fields needed for scope and direct ancestry.
pub struct EntryEdge<'a> {
    pub session_id: &'a [u16],
    pub id: &'a [u16],
    pub parent_id: Option<&'a [u16]>,
}

/// Never put a private cursor id into diagnostics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BranchError {
    /// Extra input guard, not an error emitted by legacy EntryTree.branch.
    MixedSessions,
    Missing,
    Cycle,
}

/// Return positions in this exact slice, from the selected root through the leaf.
/// Positions are neither database sequence numbers nor a durable identity.
/// Mixed sessions are rejected before even a null leaf can short-circuit.
pub fn branch<'a>(
    entries: &[EntryEdge<'a>],
    leaf_id: Option<&'a [u16]>,
) -> Result<Vec<usize>, BranchError> {
    if entries
        .windows(2)
        .any(|pair| pair[0].session_id != pair[1].session_id)
    {
        return Err(BranchError::MixedSessions);
    }
    if leaf_id.is_none() {
        return Ok(Vec::new());
    }

    let mut by_id = BTreeMap::new();
    for (position, entry) in entries.iter().enumerate() {
        // Kotlin associateBy retains the last value for a repeated key.
        by_id.insert(entry.id, position);
    }
    let mut visited = BTreeSet::new();
    let mut path = Vec::new();
    let mut cursor = leaf_id;
    while let Some(id) = cursor {
        if !visited.insert(id) {
            return Err(BranchError::Cycle);
        }
        let &position = by_id.get(id).ok_or(BranchError::Missing)?;
        path.push(position);
        cursor = entries[position].parent_id;
    }
    path.reverse();
    Ok(path)
}
