//! Pure ZIP preflight, byte-stream checks and project-marker compatibility for TianXuan v0.46.0.
//! No ZIP extraction, directory operations, URL/URI access, mounts or registration.
//! Marker input never grants access, identifies a trusted path or establishes ownership.
#![forbid(unsafe_code)]

pub mod detection;
pub mod discovery;
pub mod entries;
pub mod first_read;
pub mod guest_display;
pub mod list;
mod name_units;
pub mod observe;
pub mod order;
mod order_ranges;
pub mod package_label;
pub mod pipeline;
pub mod progress;
pub mod project;
pub mod projection;
pub mod receipts;
pub mod reconciliation;
pub mod replay;
pub mod samples;
pub mod size;
pub mod streams;
pub mod transaction;

pub const METADATA: &str = ".tianxuan-project.properties";
pub const UNLINKED: &str = ".tianxuan-unlinked-project";
pub const MAX_METADATA_UNITS: usize = 8192;
pub const MAX_PROJECT_NAME_UNITS: usize = 64;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProjectType {
    Android,
    Flutter,
    Reverse,
    General,
}

impl ProjectType {
    pub const ALL: [Self; 4] = [Self::Android, Self::Flutter, Self::Reverse, Self::General];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Android => "ANDROID",
            Self::Flutter => "FLUTTER",
            Self::Reverse => "REVERSE",
            Self::General => "GENERAL",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ImportSource {
    LocalArchive,
    Github,
    Template,
}

impl ImportSource {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::LocalArchive => "LOCAL_ARCHIVE",
            Self::Github => "GITHUB",
            Self::Template => "TEMPLATE",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NameError {
    Empty,
    TooLong,
    InvalidCharacter,
    Reserved,
}

/// Host-selected project label. This is not the destination directory.
/// Input is trimmed per Kotlin and then checked using the pinned JRE 21 Char classification.
/// A validated label alone does not establish user intent or a unique registration.
#[derive(Clone, Copy)]
pub struct SelectedName<'a>(&'a str);

impl<'a> SelectedName<'a> {
    pub fn parse(raw: &'a str) -> Result<Self, NameError> {
        let name = raw.trim_matches(|c: char| is_kotlin_space(u32::from(c)));
        if name.is_empty() {
            return Err(NameError::Empty);
        }
        if name == "sdcard" {
            return Err(NameError::Reserved);
        }
        if name.encode_utf16().take(MAX_PROJECT_NAME_UNITS + 1).count() > MAX_PROJECT_NAME_UNITS {
            return Err(NameError::TooLong);
        }
        if !name.encode_utf16().enumerate().all(|(index, unit)| {
            name_units::letter_or_digit(unit) || (index != 0 && matches!(unit, 0x2e | 0x5f | 0x2d))
        }) {
            return Err(NameError::InvalidCharacter);
        }
        Ok(Self(name))
    }

    pub const fn as_str(self) -> &'a str {
        self.0
    }
}

/// Write all four fields in the order used by WorkspaceProjectIndex.write.
/// Obtain imported_at_ms from the host's clock, not from the old project or ZIP.
/// Callers importing a local ZIP must choose LocalArchive independently of its contents.
pub fn encode_marker(
    name: SelectedName<'_>,
    project_type: ProjectType,
    source: ImportSource,
    imported_at_ms: i64,
) -> Vec<u8> {
    format!(
        "name={}\ntype={}\nsource={}\nimportedAt={}\n",
        name.as_str(),
        project_type.as_str(),
        source.as_str(),
        imported_at_ms
    )
    .into_bytes()
}

/// A separate unlink marker, not an extra project property.
pub fn encode_unlink(unlinked_at_ms: i64) -> Vec<u8> {
    format!("unlinkedAt={unlinked_at_ms}\n").into_bytes()
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Field {
    Name,
    Type,
    Source,
    ImportedAt,
}

impl Field {
    const fn prefix(self) -> &'static [u8] {
        match self {
            Self::Name => b"name=",
            Self::Type => b"type=",
            Self::Source => b"source=",
            Self::ImportedAt => b"importedAt=",
        }
    }
}

/// Bounded, private text. Working in UTF-16 preserves even a high surrogate cut off
/// at the exact probe limit. Never substitute a replacement character for an identity.
pub struct MetadataProbe {
    units: Vec<u16>,
}

impl MetadataProbe {
    /// For valid Unicode text. The host must bound file access independently.
    pub fn from_text(input: &str) -> Self {
        Self {
            units: input.encode_utf16().take(MAX_METADATA_UNITS).collect(),
        }
    }

    /// For a bounded JVM-compatible reader, including a truncated UTF-16 unit pair.
    pub fn from_utf16(input: &[u16]) -> Self {
        Self {
            units: input[..input.len().min(MAX_METADATA_UNITS)].to_vec(),
        }
    }

    /// First case-sensitive key at column zero. CRLF may yield an extra empty line;
    /// it cannot start with a nonempty key. Empty values remain distinct from missing.
    /// No Java Properties unescaping, continuation, comment handling or BOM removal.
    pub fn field(&self, field: Field) -> Option<&[u16]> {
        let key = field.prefix();
        self.units.split(|&c| c == 10 || c == 13).find_map(|line| {
            let prefix = line.get(..key.len())?;
            prefix
                .iter()
                .copied()
                .eq(key.iter().copied().map(u16::from))
                .then(|| trim_units(&line[key.len()..]))
        })
    }

    /// Discovery checks for a present type field; even an unknown value is present.
    /// This is not authorization to register the directory.
    pub fn has_type_marker(&self) -> bool {
        self.field(Field::Type).is_some()
    }

    /// Only an exact enum name suppresses the host's structure-based fallback.
    pub fn recognized_type(&self) -> Option<ProjectType> {
        let raw = self.field(Field::Type)?;
        ProjectType::ALL
            .into_iter()
            .find(|kind| raw.iter().copied().eq(kind.as_str().encode_utf16()))
    }
}

// Kotlin Char.isWhitespace() is not Rust str::trim (notably U+001C..1F and U+0085).
fn is_kotlin_space(code: u32) -> bool {
    matches!(code, 0x09..=0x0d | 0x1c..=0x20 | 0xa0 | 0x1680 | 0x2000..=0x200a
        | 0x2028 | 0x2029 | 0x202f | 0x205f | 0x3000)
}

fn trim_units(mut units: &[u16]) -> &[u16] {
    while units
        .first()
        .is_some_and(|&u| is_kotlin_space(u32::from(u)))
    {
        units = &units[1..];
    }
    while units.last().is_some_and(|&u| is_kotlin_space(u32::from(u))) {
        units = &units[..units.len() - 1];
    }
    units
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reference_classifier_covers_every_jvm_char_and_no_surrogate() {
        let mut count = 0;
        for unit in 0..=u16::MAX {
            let valid = name_units::letter_or_digit(unit);
            if let Some(c) = char::from_u32(u32::from(unit)) {
                assert_eq!(SelectedName::parse(&c.to_string()).is_ok(), valid);
                // A terminal whitespace character is trimmed by the host before validation.
                let interior = format!("A{c}B");
                assert_eq!(
                    SelectedName::parse(&interior).is_ok(),
                    valid || matches!(c, '.' | '_' | '-')
                );
            } else {
                assert!(!valid);
            }
            count += usize::from(valid);
        }
        assert_eq!(count, 49335);
    }
}
