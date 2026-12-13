//! Bounded, untrusted workspace display labels from supplied text.
//! This is the old Kotlin/JVM first-match behavior, NOT package validation,
//! application identity, a script interpreter, a path resolver or permission.
use crate::{detection::Check, trim_units, ProjectType};

pub const MAX_PROBE_UNITS: usize = 256 * 1024;

/// In-memory analogue of a successful WorkspaceProjectIndex.probe.
/// A host must independently bound and secure any eventual reading. Unsafe,
/// unreadable or unavailable inputs are represented by None, never guessed.
pub struct TextProbe(Vec<u16>);

impl TextProbe {
    /// Valid UTF-8 has at least as many bytes as UTF-16 units. Stop encoding
    /// at the historical unit cap even if that leaves an unpaired surrogate.
    pub fn from_text(text: &str) -> Self {
        Self(text.encode_utf16().take(MAX_PROBE_UNITS).collect())
    }

    /// Preserve the reader's units and the separate reported byte length.
    /// A short read is never padded. No replacement character is introduced.
    pub fn from_utf16(units: &[u16], reported_bytes: i64) -> Self {
        let capacity = reported_bytes.clamp(1, MAX_PROBE_UNITS as i64) as usize;
        Self(units[..units.len().min(capacity)].to_owned())
    }
}

/// Existence has different semantics from an available text probe. In
/// particular an existing, unreadable KTS file suppresses Groovy fallback.
#[derive(Clone, Copy, Default)]
pub struct Candidate<'a> {
    pub exists: Check,
    pub probe: Option<&'a TextProbe>,
}

#[derive(Clone, Copy, Default)]
pub struct Inputs<'a> {
    pub app_build_gradle_kts: Candidate<'a>,
    pub app_build_gradle: Candidate<'a>,
    pub pubspec_yaml: Candidate<'a>,
    /// The old REVERSE branch probes directly, with no separate exists call.
    pub apk_info_properties: Option<&'a TextProbe>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Source {
    AppBuildGradleKts,
    AppBuildGradle,
    PubspecYaml,
    ApkInfoProperties,
}

/// Diagnostics only. All non-matches return the same empty legacy display
/// value. Even a matched value can be empty after the REVERSE branch's trim.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Status {
    General,
    Missing,
    ExistsThrew(Source),
    NoProbe(Source),
    NoMatch(Source),
    Matched {
        source: Source,
        /// UTF-16 offset of the first matched key, not the capture.
        key_offset: usize,
    },
}

#[derive(Clone, Copy)]
pub struct DisplayLabel<'a> {
    status: Status,
    units: &'a [u16],
}

impl<'a> DisplayLabel<'a> {
    pub const fn status(self) -> Status {
        self.status
    }

    /// Untrusted text, which can include control characters, malformed UTF-16,
    /// comments or interpolation syntax. Never use it as an application ID.
    pub const fn as_utf16(self) -> &'a [u16] {
        self.units
    }

    fn empty(status: Status) -> Self {
        Self { status, units: &[] }
    }
}

fn select(kind: ProjectType, input: &Inputs<'_>) -> Result<Source, Status> {
    use Source::*;
    let (source, check) = match kind {
        ProjectType::General => return Err(Status::General),
        ProjectType::Reverse => return Ok(ApkInfoProperties),
        ProjectType::Flutter => (PubspecYaml, input.pubspec_yaml.exists),
        ProjectType::Android if input.app_build_gradle_kts.exists == Check::No => {
            (AppBuildGradle, input.app_build_gradle.exists)
        }
        ProjectType::Android => (AppBuildGradleKts, input.app_build_gradle_kts.exists),
    };
    match check {
        Check::Yes => Ok(source),
        Check::No => Err(Status::Missing),
        Check::Threw => Err(Status::ExistsThrew(source)),
    }
}

fn after<'a>(units: &'a [u16], key: &[u8]) -> Option<&'a [u16]> {
    let (front, remainder) = units.split_at_checked(key.len())?;
    front
        .iter()
        .copied()
        .eq(key.iter().copied().map(u16::from))
        .then_some(remainder)
}

// Kotlin/JVM's default regex \s is not Kotlin trim and is not Unicode \s.
fn skip_space(mut units: &[u16]) -> &[u16] {
    while matches!(units.first(), Some(9..=13 | 32)) {
        units = &units[1..];
    }
    units
}

fn rhs(units: &[u16]) -> Option<&[u16]> {
    after(skip_space(units), b"=")
}

fn android(units: &[u16]) -> Option<&[u16]> {
    let key = after(units, b"namespace").or_else(|| after(units, b"applicationId"))?;
    let (first, body) = skip_space(rhs(key)?).split_first()?;
    let quote = |unit: &u16| matches!(*unit, 0x22 | 0x27);
    if !quote(first) {
        return None;
    }
    // Independent quote classes, not a backreference. Either quote closes
    // the group and there is no escape syntax or trimming.
    let end = body.iter().position(quote)?;
    (end != 0).then_some(&body[..end])
}

fn flutter(units: &[u16]) -> Option<&[u16]> {
    let body = skip_space(after(units, b"name:")?);
    let end = body
        .iter()
        .take_while(|&&ch| {
            matches!(ch,
        0x30..=0x39 | 0x41..=0x5a | 0x5f | 0x61..=0x7a)
        })
        .count();
    (end != 0).then_some(&body[..end])
}

fn reverse(units: &[u16]) -> Option<&[u16]> {
    let value = rhs(after(units, b"packageName")?)?;
    let body = skip_space(value);
    // JVM regex dot excludes LF, CR, NEL, LINE SEPARATOR and PARAGRAPH SEPARATOR.
    let dot = |unit: u16| !matches!(unit, 0x0a | 0x0d | 0x85 | 0x2028 | 0x2029);
    let end = body.iter().take_while(|&&ch| dot(ch)).count();
    if end != 0 {
        return Some(trim_units(&body[..end]));
    }
    // In \s*(.+), a greedy whitespace prefix can backtrack to leave a
    // dot-compatible whitespace character. That match trims to empty and
    // prevents a later packageName from becoming the first match.
    value[..value.len() - body.len()]
        .iter()
        .copied()
        .any(dot)
        .then_some(&[])
}

/// Use the type already selected by the caller (for example by detection).
/// Only the first successful unanchored match contributes the display label.
/// This is not a Gradle, YAML, Java properties, or package-identity parser.
pub fn extract_package_name<'a>(kind: ProjectType, input: &Inputs<'a>) -> DisplayLabel<'a> {
    let source = match select(kind, input) {
        Ok(source) => source,
        Err(status) => return DisplayLabel::empty(status),
    };
    let probe = match source {
        Source::AppBuildGradleKts => input.app_build_gradle_kts.probe,
        Source::AppBuildGradle => input.app_build_gradle.probe,
        Source::PubspecYaml => input.pubspec_yaml.probe,
        Source::ApkInfoProperties => input.apk_info_properties,
    };
    let Some(probe) = probe else {
        return DisplayLabel::empty(Status::NoProbe(source));
    };
    for (key_offset, &first) in probe.0.iter().enumerate() {
        let tail = &probe.0[key_offset..];
        let value = match (kind, first) {
            (ProjectType::Android, 0x6e | 0x61) => android(tail),
            (ProjectType::Flutter, 0x6e) => flutter(tail),
            (ProjectType::Reverse, 0x70) => reverse(tail),
            _ => continue,
        };
        if let Some(units) = value {
            return DisplayLabel {
                status: Status::Matched { source, key_offset },
                units,
            };
        }
    }
    DisplayLabel::empty(Status::NoMatch(source))
}
