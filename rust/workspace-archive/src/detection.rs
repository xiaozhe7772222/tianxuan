//! Historical project *display type* from supplied observations only.
//! No paths are resolved and no file, registry or archive is opened. Neither
//! a marker nor a structural match establishes ownership or access.
use crate::{MetadataProbe, ProjectType};

/// Result of a legacy File.exists, File.isFile or File.isDirectory query.
/// Exceptions outside the bounded marker probe do not behave as false.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Check {
    #[default]
    No,
    Yes,
    Threw,
}

/// One direct child in the order returned by listFiles, not a relative path.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Child<'a> {
    name: &'a str,
    is_file: Check,
}

impl<'a> Child<'a> {
    /// Reject faulty synthetic observations instead of rewriting them.
    /// On Android a backslash is a literal character, not File.separator.
    pub fn new(name: &'a str, is_file: Check) -> Option<Self> {
        if matches!(name, "" | "." | "..") || name.contains(['/', '\0']) {
            return None;
        }
        Some(Self { name, is_file })
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Listing<'a> {
    /// listFiles returned null. The old classifier uses orEmpty(), unlike
    /// the separate pending-import check which uses a different observation.
    #[default]
    Null,
    Entries(&'a [Child<'a>]),
    Threw,
}

#[derive(Clone, Copy, Default)]
pub struct Observations<'a> {
    /// None for an absent, unreadable, unsafe or otherwise unprobed marker.
    /// Only an already bounded in-project probe belongs here.
    pub metadata: Option<&'a MetadataProbe>,
    pub pubspec_yaml_exists: Check,
    pub settings_gradle_kts_exists: Check,
    pub app_build_gradle_kts_exists: Check,
    pub build_gradle_exists: Check,
    pub apk_info_properties_is_file: Check,
    pub root_children: Listing<'a>,
    pub unpacked_is_directory: Check,
    pub unpacked_children: Listing<'a>,
}

/// The original query, including zero-based positions in the relevant listing.
/// A thrown query stops the classifier; it is not a GENERAL fallback.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Query {
    PubspecYaml,
    SettingsGradleKts,
    AppBuildGradleKts,
    BuildGradle,
    ApkInfoProperties,
    RootListing,
    RootFile(usize),
    UnpackedDirectory,
    UnpackedListing,
    UnpackedFile(usize),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Basis {
    Metadata,
    Structure(Query),
    Fallback,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Detection {
    pub kind: ProjectType,
    pub basis: Basis,
}

impl Check {
    fn read(self, query: Query) -> Result<bool, Query> {
        match self {
            Self::Yes => Ok(true),
            Self::No => Ok(false),
            Self::Threw => Err(query),
        }
    }
}

impl<'a> Listing<'a> {
    fn read(self, query: Query) -> Result<&'a [Child<'a>], Query> {
        match self {
            Self::Null => Ok(&[]),
            Self::Entries(children) => Ok(children),
            Self::Threw => Err(query),
        }
    }
}

fn apk_name(name: &str) -> bool {
    let Some((_, suffix)) = name.rsplit_once('.') else {
        return false;
    };
    // Kotlin String.equals("apk", ignoreCase = true) also accepts Kelvin
    // sign for the last character. See the exhaustive JVM position check.
    suffix.eq_ignore_ascii_case("apk")
        || suffix
            .strip_suffix('\u{212a}')
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("ap"))
}

/// Reproduce WorkspaceManager.detectProjectType *after* directory and pending
/// import checks. This does not authorize the observations, run those checks,
/// or parse a package name. Even an explicit GENERAL marker wins over structure.
pub fn detect_project_type(input: &Observations<'_>) -> Result<Detection, Query> {
    use ProjectType::{Android, Flutter, General, Reverse};
    use Query::*;
    if let Some(kind) = input.metadata.and_then(MetadataProbe::recognized_type) {
        return Ok(Detection {
            kind,
            basis: Basis::Metadata,
        });
    }
    let matched = |kind, query| {
        Ok(Detection {
            kind,
            basis: Basis::Structure(query),
        })
    };
    for (check, query, kind) in [
        (input.pubspec_yaml_exists, PubspecYaml, Flutter),
        (input.settings_gradle_kts_exists, SettingsGradleKts, Android),
        (
            input.app_build_gradle_kts_exists,
            AppBuildGradleKts,
            Android,
        ),
        (input.build_gradle_exists, BuildGradle, Android),
        (
            input.apk_info_properties_is_file,
            ApkInfoProperties,
            Reverse,
        ),
    ] {
        if check.read(query)? {
            return matched(kind, query);
        }
    }
    for (index, child) in input.root_children.read(RootListing)?.iter().enumerate() {
        let query = RootFile(index);
        if child.is_file.read(query)? && apk_name(child.name) {
            return matched(Reverse, query);
        }
    }
    if input.unpacked_is_directory.read(UnpackedDirectory)? {
        for (index, child) in input
            .unpacked_children
            .read(UnpackedListing)?
            .iter()
            .enumerate()
        {
            let query = UnpackedFile(index);
            if child.is_file.read(query)?
                && child.name.starts_with("classes")
                && child.name.ends_with(".dex")
            {
                return matched(Reverse, query);
            }
        }
    }
    Ok(Detection {
        kind: General,
        basis: Basis::Fallback,
    })
}
