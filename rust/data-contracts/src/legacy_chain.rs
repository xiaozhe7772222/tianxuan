//! Synthetic, read-only v29 message -> v30 parent projections. No SQL or payloads.
//! See LEGACY_CHAIN.md for the intentionally missing sequence and lane semantics.

use std::collections::{btree_map::Entry, BTreeMap, BTreeSet};

/// Opaque synthetic label for checking that payload identity stays attached to a row.
/// Not a message body, row key, file handle, pointer or capability.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct PayloadMarker(pub u32);

/// The five v29 fields (payload represented only by a marker) plus explicit rowid.
/// Neither input position nor created_at can substitute for rowid.
pub struct LegacyMessage<'a> {
    pub rowid: i64,
    pub id: &'a [u16],
    pub session_id: &'a [u16],
    pub created_at: i64,
    pub legacy_type: &'a [u16],
    pub payload_marker: PayloadMarker,
}

/// Only the seven explicitly projected fields. No generated sequence is knowable.
pub struct EntryProjection<'a> {
    pub id: &'a [u16],
    pub session_id: &'a [u16],
    pub parent_id: Option<&'a [u16]>,
    pub created_at: i64,
    pub entry_type: &'static str,
    pub custom_type: Option<&'a [u16]>,
    pub payload_marker: PayloadMarker,
}

/// Preserve source metadata separately, not as new entry fields or a guessed role.
pub struct LinkedMessage<'a> {
    pub source_rowid: i64,
    pub legacy_type: &'a [u16],
    pub entry: EntryProjection<'a>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChainError {
    DuplicateId,
    DuplicateRowid,
}

/// Keyed lookup only. Internal sorting does not model the outer insertion order.
pub struct MessageLinks<'a> {
    entries: BTreeMap<&'a [u16], LinkedMessage<'a>>,
}

impl<'a> MessageLinks<'a> {
    pub fn by_id(&self, id: &[u16]) -> Option<&LinkedMessage<'a>> {
        self.entries.get(id)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Input must be a complete synthetic snapshot. No reads, writes or lane creation.
/// Check both global identities before releasing any result. For a given session,
/// the immediate predecessor in (created_at, rowid) order is the greatest strictly
/// smaller pair, regardless of presentation order, legacy type or payload marker.
pub fn project_29_to_30<'a>(
    messages: &[LegacyMessage<'a>],
) -> Result<MessageLinks<'a>, ChainError> {
    let mut ordered: Vec<_> = messages.iter().collect();
    ordered.sort_unstable_by_key(|m| (m.session_id, m.created_at, m.rowid));

    let mut rowids = BTreeSet::new();
    let mut entries = BTreeMap::new();
    let mut previous: Option<&LegacyMessage<'a>> = None;
    for m in ordered {
        if !rowids.insert(m.rowid) {
            return Err(ChainError::DuplicateRowid);
        }
        let Entry::Vacant(slot) = entries.entry(m.id) else {
            return Err(ChainError::DuplicateId);
        };
        let parent_id = previous
            .filter(|p| p.session_id == m.session_id)
            .map(|p| p.id);
        let linked = LinkedMessage {
            source_rowid: m.rowid,
            legacy_type: m.legacy_type,
            entry: EntryProjection {
                id: m.id,
                session_id: m.session_id,
                parent_id,
                created_at: m.created_at,
                entry_type: "message",
                custom_type: None,
                payload_marker: m.payload_marker,
            },
        };
        slot.insert(linked);
        previous = Some(m);
    }
    Ok(MessageLinks { entries })
}
