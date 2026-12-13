//! V1 is a new synthetic summary envelope, not a Room file or archive.
//! All numeric fields are big-endian. No path/name or permission field.
use crate::Summary;

pub const VERSION: u8 = 1;
pub const SCHEMA: u16 = 57;
pub const MAX_RECORDS: usize = 256;
const SOURCE_SYNTHETIC: u8 = 1;
const HEADER: usize = 16;
const RECORD: usize = 12;
pub const MAX_BYTES: usize = HEADER + MAX_RECORDS * RECORD;

/// No row index, value or payload is disclosed on failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameError {
    Header,
    Magic,
    Version,
    Source,
    Schema,
    Context,
    Count,
    Length,
    Slot,
    Duplicate,
    Ownership,
    Reserved,
    TimeOrder,
}

// Private: the public entry always checks the host decision first.
pub(super) fn validate(bytes: &[u8], binding: u32, round: u16) -> Result<Summary, FrameError> {
    let (head, records) = bytes
        .split_first_chunk::<HEADER>()
        .ok_or(FrameError::Header)?;
    let [m0, m1, m2, m3, version, source, s0, s1, b0, b1, b2, b3, r0, r1, n0, n1] = *head;
    if [m0, m1, m2, m3] != *b"TXWI" {
        return Err(FrameError::Magic);
    }
    if version != VERSION {
        return Err(FrameError::Version);
    }
    if source != SOURCE_SYNTHETIC {
        return Err(FrameError::Source);
    }
    if u16::from_be_bytes([s0, s1]) != SCHEMA {
        return Err(FrameError::Schema);
    }
    if u32::from_be_bytes([b0, b1, b2, b3]) != binding || u16::from_be_bytes([r0, r1]) != round {
        return Err(FrameError::Context);
    }
    let rows = u16::from_be_bytes([n0, n1]);
    let count = usize::from(rows);
    if count > MAX_RECORDS {
        return Err(FrameError::Count);
    }
    if records.len() != count * RECORD {
        return Err(FrameError::Length);
    }
    let mut seen = [false; MAX_RECORDS];
    let mut last = None;
    let mut marked_owned = 0;
    let mut adjacent_ties = 0;
    for record in records.chunks_exact(RECORD) {
        let &[hi, lo, t0, t1, t2, t3, t4, t5, t6, t7, owns, reserved] = record else {
            return Err(FrameError::Length);
        };
        // A batch-local anonymous ordinal, not the original primary key.
        let slot = u16::from_be_bytes([hi, lo]);
        if slot == 0 || slot > rows {
            return Err(FrameError::Slot);
        }
        let Some(used) = seen.get_mut(usize::from(slot - 1)) else {
            return Err(FrameError::Slot);
        };
        if *used {
            return Err(FrameError::Duplicate);
        }
        *used = true;
        if owns > 1 {
            return Err(FrameError::Ownership);
        }
        if reserved != 0 {
            return Err(FrameError::Reserved);
        }
        // Preserve all signed Long values and tie order; never sort or
        // subtract timestamps, since the span may exceed i64::MAX.
        let time = i64::from_be_bytes([t0, t1, t2, t3, t4, t5, t6, t7]);
        if let Some(previous) = last {
            if time < previous {
                return Err(FrameError::TimeOrder);
            }
            adjacent_ties += u16::from(time == previous);
        }
        marked_owned += u16::from(owns);
        last = Some(time);
    }
    Ok(Summary {
        rows,
        marked_owned,
        adjacent_ties,
    })
}
