//! Central-directory preflight only; never a ZIP reader, extractor, or permission check.
//! The host must verify the actual raw stream, CRCs, filesystem and final destination.
use super::{is_kotlin_space, UNLINKED};

pub const FORMAT: &str = "TianXuan workspace ZIP v1";
pub const MAX_ENTRIES: usize = 100_000;
pub const MAX_ENTRY_BYTES: u64 = 1024 * 1024 * 1024;
pub const MAX_TOTAL_BYTES: u64 = 4 * MAX_ENTRY_BYTES;
pub const MAX_COMPRESSED_BYTES: u64 = MAX_TOTAL_BYTES + 256 * 1024 * 1024;
pub const MAX_PATH_BYTES: usize = 4096;
pub const MAX_DEPTH: usize = 128;
pub const MAX_NAME_UNITS: usize = 8 * 1024 * 1024;

const LEGACY_STAGE: &str = ".tianxuan-import-staging";
const STAGE_PREFIX: &str = ".tianxuan-import-staging-";
const MACOS: &str = "__MACOSX";

pub(crate) fn is_staging(name: &str) -> bool {
    name == LEGACY_STAGE || name.starts_with(STAGE_PREFIX)
}

/// Use the ZIP reader's decoded entry name (before normalization), declared length and CRC.
/// Java ZipEntry uses -1 for missing size and CRC; do not convert it to an unsigned value.
#[derive(Clone, Copy)]
pub struct Entry<'a> {
    pub name: &'a str,
    pub size: i64,
    pub crc: i64,
}

/// In the same order as the input. None means do not promote. It does NOT mean
/// skip verification of the entry: ignored platform metadata also consumes budgets.
pub struct Member {
    pub is_directory: bool,
    pub relative_path: Option<String>,
}

pub struct Plan {
    pub tagged: bool,
    pub wrapper: Option<String>,
    pub declared_total: u64,
    pub members: Vec<Member>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Rejected {
    Extension,
    CompressedLimit,
    EntryCount,
    NameBudget,
    Path,
    Duplicate,
    FileAsDirectory,
    Size,
    DirectoryPayload,
    InvalidCrcField,
    MissingWrapper,
    NoContents,
    UnlinkMarker,
}

/// Preflight an already decoded central directory. Compressed bytes must be a measured
/// count for the whole archive, not a sum of untrusted per-entry declarations.
/// Recheck actual lengths and CRC32 while streaming, including entries never promoted.
/// This pure check cannot detect a replaced path, a malformed container or a dishonest host.
pub fn preflight(
    file_name: &str,
    compressed_bytes: u64,
    comment: Option<&str>,
    entries: &[Entry<'_>],
) -> Result<Plan, Rejected> {
    if !zip_suffix(file_name) {
        return Err(Rejected::Extension);
    }
    if compressed_bytes > MAX_COMPRESSED_BYTES {
        return Err(Rejected::CompressedLimit);
    }
    if entries.is_empty() || entries.len() > MAX_ENTRIES {
        return Err(Rejected::EntryCount);
    }
    let tagged = comment == Some(FORMAT);
    let mut declared_total = 0;
    let mut name_units = 0;
    let mut members = Vec::with_capacity(entries.len());
    for entry in entries {
        // Count even ignored entries and directory placeholders. Cap work on a huge input.
        name_units += entry
            .name
            .encode_utf16()
            .take(MAX_NAME_UNITS - name_units + 1)
            .count();
        if name_units > MAX_NAME_UNITS {
            return Err(Rejected::NameBudget);
        }
        let path = normalized(entry.name)?;
        let is_directory = entry.name.ends_with(['/', '\\']);
        if path.is_empty() && is_directory && entry.size == 0 {
            // The original skips ./ before deduplication or CRC inspection.
            members.push(Member {
                is_directory,
                relative_path: None,
            });
            continue;
        }
        if path.chars().all(|c| is_kotlin_space(u32::from(c))) {
            return Err(Rejected::Path);
        }
        let size = u64::try_from(entry.size).map_err(|_| Rejected::Size)?;
        if size > MAX_ENTRY_BYTES || size > MAX_TOTAL_BYTES - declared_total {
            return Err(Rejected::Size);
        }
        if is_directory {
            if size != 0 || entry.crc != 0 {
                return Err(Rejected::DirectoryPayload);
            }
        } else {
            // A non-u32 CRC could never equal Java CRC32.value at the end of a read.
            u32::try_from(entry.crc).map_err(|_| Rejected::InvalidCrcField)?;
            declared_total += size;
        }
        members.push(Member {
            is_directory,
            relative_path: Some(path),
        });
    }
    let wrapper = choose_wrapper(&members, tagged)?;
    let mut any = false;
    for member in &mut members {
        let Some(mut path) = member.relative_path.take() else {
            continue;
        };
        if !tagged && first(&path) == MACOS {
            continue;
        }
        if let Some(base) = wrapper.as_deref() {
            if path == base {
                continue;
            }
            // choose_wrapper established that every visible path has this exact first component.
            path.drain(..base.len() + 1);
            if !tagged && first(&path) == MACOS {
                continue;
            }
        }
        if first(&path) == UNLINKED {
            return Err(Rejected::UnlinkMarker);
        }
        member.relative_path = Some(path);
        any = true;
    }
    if !tagged && !any {
        return Err(Rejected::NoContents);
    }
    Ok(Plan {
        tagged,
        wrapper,
        declared_total,
        members,
    })
}

// JVM endsWith(".zip", ignoreCase = true) additionally treats the dotted and dotless
// upper/lower I as equivalent. Tested separately across all 65,536 units per position.
pub(crate) fn zip_suffix(name: &str) -> bool {
    let mut chars = name.chars().rev();
    matches!(chars.next(), Some('p' | 'P'))
        && matches!(chars.next(), Some('i' | 'I' | 'İ' | 'ı'))
        && matches!(chars.next(), Some('z' | 'Z'))
        && chars.next() == Some('.')
}

fn normalized(raw: &str) -> Result<String, Rejected> {
    if raw.len() > MAX_PATH_BYTES || raw.starts_with(['/', '\\']) || raw.contains('\0') {
        return Err(Rejected::Path);
    }
    let mut path = String::new();
    for (i, component) in raw
        .split(['/', '\\'])
        .filter(|s| !s.is_empty() && *s != ".")
        .enumerate()
    {
        let bytes = component.as_bytes();
        if i >= MAX_DEPTH
            || component == ".."
            || is_staging(component)
            || (bytes[0].is_ascii_alphabetic() && bytes.get(1) == Some(&b':'))
        {
            return Err(Rejected::Path);
        }
        if i != 0 {
            path.push('/');
        }
        path.push_str(component);
    }
    Ok(path)
}

fn first(path: &str) -> &str {
    path.split_once('/').map_or(path, |(prefix, _)| prefix)
}

fn choose_wrapper(members: &[Member], tagged: bool) -> Result<Option<String>, Rejected> {
    // Index borrowed names, not a full tree with potentially millions of implicit directories.
    let mut paths: Vec<_> = members
        .iter()
        .filter_map(|m| {
            m.relative_path
                .as_deref()
                .map(|path| (path, m.is_directory))
        })
        .collect();
    paths.sort_unstable_by_key(|&(path, _)| path);
    if paths.windows(2).any(|w| w[0].0 == w[1].0) {
        return Err(Rejected::Duplicate);
    }
    // Explicit directory entries can follow their children. A file cannot be a directory.
    // Search the lower bound of "name/" because punctuation can sort between "name" and "name/".
    for &(file, is_directory) in &paths {
        if !is_directory {
            let prefix = format!("{file}/");
            let start = paths.partition_point(|&(path, _)| path < prefix.as_str());
            if paths
                .get(start)
                .is_some_and(|(path, _)| path.starts_with(&prefix))
            {
                return Err(Rejected::FileAsDirectory);
            }
        }
    }
    let mut visible = paths
        .iter()
        .copied()
        .filter(|&(path, _)| tagged || first(path) != MACOS);
    if let Some((path, is_directory)) = visible.next() {
        let root = first(path);
        if (is_directory || root != path) && visible.all(|(name, _)| first(name) == root) {
            return Ok(Some(root.to_owned()));
        }
    }
    if tagged {
        Err(Rejected::MissingWrapper)
    } else {
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn suffix_matches_jvm_each_unit_per_position() {
        let expected: [&[u32]; 4] = [&[46], &[90, 122], &[73, 105, 304, 305], &[80, 112]];
        for (index, allowed) in expected.into_iter().enumerate() {
            for code in 0..=u32::from(u16::MAX) {
                if let Some(ch) = char::from_u32(code) {
                    let mut suffix = ['.', 'z', 'i', 'p'];
                    suffix[index] = ch;
                    assert_eq!(
                        zip_suffix(&suffix.iter().collect::<String>()),
                        allowed.contains(&code)
                    );
                } else {
                    assert!(!allowed.contains(&code));
                }
            }
        }
    }
}
