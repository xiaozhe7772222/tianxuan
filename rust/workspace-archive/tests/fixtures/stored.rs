//! Only the tiny, deterministic STORED subset generated for this integration
//! test. Not exported by the library and not a ZIP decoder for external input.
use tianxuan_workspace_archive::entries::Entry;

const LOCAL: [u8; 4] = *b"PK\x03\x04";
const CENTRAL: [u8; 4] = *b"PK\x01\x02";
const END: [u8; 4] = *b"PK\x05\x06";

pub type Record<'a> = (&'a str, &'a [u8], u32);

pub fn encode(records: &[Record<'_>], comment: Option<&str>) -> Vec<u8> {
    let mut file = vec![];
    let mut central = vec![];
    for &(name, payload, crc) in records {
        let offset = file.len();
        file.extend(LOCAL);
        // version, UTF-8 flag, STORED, midnight, 1980-01-01
        for word in [10_u16, 0x0800, 0, 0, 0x21] {
            file.extend(word.to_le_bytes());
        }
        file.extend(crc.to_le_bytes());
        let size = u32::try_from(payload.len()).unwrap().to_le_bytes();
        file.extend(size);
        file.extend(size);
        file.extend(u16::try_from(name.len()).unwrap().to_le_bytes());
        file.extend([0; 2]); // no extra data
        central.extend(CENTRAL);
        central.extend(10_u16.to_le_bytes());
        central.extend(&file[offset + 4..]);
        central.extend([0; 10]); // no comment, disk split or attributes
        central.extend(u32::try_from(offset).unwrap().to_le_bytes());
        central.extend(name.as_bytes());
        file.extend(name.as_bytes());
        file.extend(payload);
    }
    let start = u32::try_from(file.len()).unwrap();
    let count = u16::try_from(records.len()).unwrap().to_le_bytes();
    file.extend(&central);
    file.extend(END);
    file.extend([0; 4]);
    file.extend(count);
    file.extend(count);
    file.extend(u32::try_from(central.len()).unwrap().to_le_bytes());
    file.extend(start.to_le_bytes());
    let comment = comment.unwrap_or_default();
    file.extend(u16::try_from(comment.len()).unwrap().to_le_bytes());
    file.extend(comment.as_bytes());
    file
}

pub struct Decoded<'a> {
    pub entries: Vec<Entry<'a>>,
    pub payloads: Vec<&'a [u8]>,
    pub comment: Option<&'a str>,
}

fn take<'a>(cursor: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
    let (part, rest) = cursor.split_at_checked(n)?;
    *cursor = rest;
    Some(part)
}

// All field offsets below index fixed headers only after take() checked their full length.
fn word(header: &[u8], i: usize) -> usize {
    u16::from_le_bytes([header[i], header[i + 1]]) as usize
}

fn dword(header: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([header[i], header[i + 1], header[i + 2], header[i + 3]])
}

/// Deliberately reject anything except this fixture shape, including extra
/// bytes, optional extensions, reordered records or mismatched headers. CRC
/// is **not** checked here: the library must verify the actual payloads.
pub fn decode(bytes: &[u8]) -> Option<Decoded<'_>> {
    let mut rest = bytes;
    let mut locals = vec![];
    while rest.starts_with(&LOCAL) {
        let offset = bytes.len() - rest.len();
        let header = take(&mut rest, 30)?;
        if word(header, 4) != 10
            || word(header, 6) != 0x0800
            || word(header, 8) != 0
            || word(header, 10) != 0
            || word(header, 12) != 0x21
            || dword(header, 18) != dword(header, 22)
            || word(header, 28) != 0
        {
            return None;
        }
        let name = take(&mut rest, word(header, 26))?;
        let data = take(&mut rest, dword(header, 18) as usize)?;
        locals.push((offset, header, name, data));
    }
    let start = bytes.len() - rest.len();
    let mut entries = vec![];
    let mut payloads = vec![];
    for (offset, local, name, payload) in locals {
        let central = take(&mut rest, 46)?;
        if central[..4] != CENTRAL
            || word(central, 4) != 10
            || central[6..32] != local[4..30]
            || central[32..42] != [0; 10]
            || dword(central, 42) as usize != offset
            || take(&mut rest, word(central, 28))? != name
        {
            return None;
        }
        entries.push(Entry {
            name: std::str::from_utf8(name).ok()?,
            crc: i64::from(dword(central, 16)),
            size: i64::from(dword(central, 24)),
        });
        payloads.push(payload);
    }
    let length = bytes.len() - rest.len() - start;
    let end = take(&mut rest, 22)?;
    if end[..4] != END
        || end[4..8] != [0; 4]
        || word(end, 8) != entries.len()
        || word(end, 10) != entries.len()
        || dword(end, 12) as usize != length
        || dword(end, 16) as usize != start
        || word(end, 20) != rest.len()
    {
        return None;
    }
    let comment = if rest.is_empty() {
        None
    } else {
        Some(std::str::from_utf8(rest).ok()?)
    };
    Some(Decoded {
        entries,
        payloads,
        comment,
    })
}
