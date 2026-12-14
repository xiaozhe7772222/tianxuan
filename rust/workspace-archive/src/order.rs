//! Only the stable ordering at WorkspaceManager.listProjects line 170.
//! Input is the second list's completed ancestor projection plus original
//! names. No reads, registration, conversion, grants or in-place changes.
//! The casing profile is the offline JRE 21 reference, not Android proof.
use crate::{
    order_ranges::{CASED, LOWER},
    projection::Projection,
};

const SIGMA: u16 = 0x03a3;

/// Original UTF-16 units, even if an old spelling contains a lone surrogate.
/// Never replace, trim, normalize, validate as a new name or persist a sort key.
#[derive(Clone, Copy)]
pub struct Name<'a> {
    pub original: &'a [u16],
    /// For names containing capital sigma: observed JRE Locale.ROOT word
    /// boundaries as ordered UTF-16 offsets, including zero and length.
    /// Only the shape can be validated here. Do not guess missing boundaries.
    pub word_boundaries: Option<&'a [usize]>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum KeyError {
    WordBoundariesRequired,
    InvalidWordBoundaries,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SortError {
    RowCount { projected: usize, names: usize },
    Key { row: usize, reason: KeyError },
}

fn points(units: &[u16]) -> impl Iterator<Item = u32> + '_ {
    char::decode_utf16(units.iter().copied())
        .map(|p| p.map_or_else(|err| u32::from(err.unpaired_surrogate()), u32::from))
}

fn is_cased(point: u32) -> bool {
    let i = CASED.partition_point(|&(_, end)| end < point);
    CASED.get(i).is_some_and(|&(start, _)| start <= point)
}

fn simple_lower(point: u32) -> u32 {
    let i = LOWER.partition_point(|&(_, end, _, _)| end < point);
    match LOWER.get(i) {
        Some(&(start, _, step, delta)) if point >= start && (point - start) % step == 0 => {
            point.wrapping_add_signed(delta)
        }
        _ => point,
    }
}

// JRE 21 final sigma: a cased predecessor but no cased successor in
// this observed word. The first cased position can never be final sigma.
fn append_word(word: &[u16], out: &mut Vec<u16>) {
    let final_position = if word.contains(&SIGMA) {
        points(word)
            .enumerate()
            .filter_map(|(i, cp)| is_cased(cp).then_some(i))
            .skip(1)
            .last()
    } else {
        None
    };
    for (index, point) in points(word).enumerate() {
        match point {
            0x0130 => out.extend_from_slice(&[0x0069, 0x0307]),
            0x03a3 if final_position == Some(index) => out.push(0x03c2),
            _ => {
                let lower = simple_lower(point);
                if lower < 0x10000 {
                    out.push(lower as u16);
                } else {
                    let offset = lower - 0x10000;
                    out.push(0xd800 | (offset >> 10) as u16);
                    out.push(0xdc00 | (offset & 0x3ff) as u16);
                }
            }
        }
    }
}

/// Historical comparison units only. This is lowercase, not case folding,
/// numeric ordering, normalization, a collation key, or an identity test.
pub fn lowercase_key(name: Name<'_>) -> Result<Vec<u16>, KeyError> {
    let units = name.original;
    let mut key = Vec::with_capacity(units.len());
    if !units.contains(&SIGMA) {
        append_word(units, &mut key);
        return Ok(key);
    }
    let boundaries = name
        .word_boundaries
        .ok_or(KeyError::WordBoundariesRequired)?;
    if boundaries.first() != Some(&0) || boundaries.last() != Some(&units.len()) {
        return Err(KeyError::InvalidWordBoundaries);
    }
    for pair in boundaries.windows(2) {
        let (start, end) = (pair[0], pair[1]);
        if end <= start
            || end > units.len()
            || (end < units.len()
                && (0xd800..=0xdbff).contains(&units[end - 1])
                && (0xdc00..=0xdfff).contains(&units[end]))
        {
            return Err(KeyError::InvalidWordBoundaries);
        }
        append_word(&units[start..end], &mut key);
    }
    Ok(key)
}

/// Return source ordinals in listProjects order, *before* mapNotNull.
/// Supply one name for every original row. Filtered rows and a sole
/// survivor need no comparator and therefore no contextual observations.
/// Never apply this ordering to observeProjects, which preserves DAO order.
pub fn sorted_rows(projection: &Projection, names: &[Name<'_>]) -> Result<Vec<usize>, SortError> {
    let projected = projection.decisions().len();
    if names.len() != projected {
        return Err(SortError::RowCount {
            projected,
            names: names.len(),
        });
    }
    let mut rows: Vec<_> = projection.retained_rows().collect();
    if rows.len() < 2 {
        return Ok(rows);
    }
    let mut keys = Vec::with_capacity(rows.len());
    for &row in &rows {
        let key = lowercase_key(names[row]).map_err(|reason| SortError::Key { row, reason })?;
        keys.push((row, key));
    }
    // Stable comparison over unsigned UTF-16 units; no secondary key.
    keys.sort_by(|a, b| a.1.cmp(&b.1));
    for (slot, (row, _)) in rows.iter_mut().zip(keys) {
        *slot = row;
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_reference_position_including_lone_surrogates_and_cased_membership() {
        let mut checksum = 0xcbf29ce484222325u64;
        let mut count = 0;
        let mut changed = 0;
        for cp in 0..=0x10ffff {
            let mut buf = [0u16; 2];
            let units: &[u16] = if let Some(c) = char::from_u32(cp) {
                c.encode_utf16(&mut buf)
            } else {
                buf[0] = cp as u16;
                &buf[..1]
            };
            let offsets = [0, units.len()];
            let key = lowercase_key(Name {
                original: units,
                word_boundaries: Some(&offsets),
            })
            .unwrap();
            let cased = is_cased(cp);
            count += usize::from(cased);
            changed += usize::from(key != units);
            // FNV-1a is just a quick regression check. The independent Node
            // verifier compares SHA-256 over the complete reference stream.
            for byte in [u8::from(cased), key.len() as u8]
                .into_iter()
                .chain(key.into_iter().flat_map(u16::to_be_bytes))
            {
                checksum = (checksum ^ u64::from(byte)).wrapping_mul(0x100000001b3);
            }
        }
        assert_eq!((count, changed, checksum), (4251, 1433, 0x8a05e6476e23cb5a));
    }
}
