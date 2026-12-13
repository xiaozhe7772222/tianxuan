//! Snapshot-only WorkspaceProjectIndex.discover compatibility.
//! Keys are opaque identifiers inside a virtual root, never usable path handles.
//! A candidate confers no access, permission, registration or ownership.
use crate::{entries::is_staging, Field, MetadataProbe, SelectedName, METADATA, UNLINKED};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Bound::{Included, Unbounded};

pub const DISCOVERY_DEPTH: usize = 3;

/// Only positive, no-follow observations may be represented as Directory.
/// A verified directory can have two distinct listing observations: list()
/// checks for pending imports; listFiles() enumerates children during recursion.
#[derive(Clone, Copy)]
pub enum Kind<'a> {
    Directory,
    /// list() returned null. The old hasPendingImport treats this as blocked.
    NamesUnavailable,
    /// list() succeeded, but the later listFiles() returned null.
    ChildrenUnavailable,
    NonCanonical,
    CanonicalLookupFailed,
    Link,
    /// Ordinary files, special files and metadata without a trustworthy probe.
    Other,
    /// A bounded probe of an ordinary, no-follow, in-project metadata file.
    /// Never use this for a linked, inaccessible or out-of-tree marker.
    Metadata(&'a MetadataProbe),
}

#[derive(Clone, Copy)]
pub struct Item<'a> {
    /// Exact root-relative key, including all ancestor names. No path rewriting.
    pub key: &'a str,
    pub kind: Kind<'a>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SnapshotError {
    InvalidKey,
    DuplicateKey,
    MissingParent,
    NotADirectory,
    MisplacedProbe,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NameSource {
    MarkerAlias,
    MarkedDirectoryName,
    UnmarkedTopLevel,
}

#[derive(Debug, Eq, PartialEq)]
pub struct Candidate<'a> {
    pub name: String,
    pub key: &'a str,
    pub source: NameSource,
}

impl Candidate<'_> {
    /// Mirrors the explicit false in WorkspaceManager.listProjects. Discovery
    /// never turns an existing directory into an app-owned one.
    pub const fn owns_directory(&self) -> bool {
        false
    }
}

#[derive(Clone, Copy)]
struct Child<'a> {
    leaf: &'a str,
    item: Item<'a>,
}

type Children<'a> = BTreeMap<&'a str, Vec<Child<'a>>>;

fn key_parts(key: &str) -> Result<(&str, &str), SnapshotError> {
    // Android File.separator is '/'. Spaces and literal backslashes are not
    // normalized: a snapshot key is neither ZIP syntax nor a caller-supplied path.
    if key.contains('\0') || key.split('/').any(|s| matches!(s, "" | "." | "..")) {
        return Err(SnapshotError::InvalidKey);
    }
    Ok(key.rsplit_once('/').unwrap_or(("", key)))
}

fn group<'a>(items: &[Item<'a>]) -> Result<Children<'a>, SnapshotError> {
    let mut kinds = BTreeMap::new();
    let mut children = Children::new();
    for &item in items {
        let (parent, leaf) = key_parts(item.key)?;
        if matches!(item.kind, Kind::Metadata(_)) && leaf != METADATA {
            return Err(SnapshotError::MisplacedProbe);
        }
        if kinds.insert(item.key, item.kind).is_some() {
            return Err(SnapshotError::DuplicateKey);
        }
        children
            .entry(parent)
            .or_default()
            .push(Child { leaf, item });
    }
    for (&parent, siblings) in &mut children {
        if !parent.is_empty() {
            match kinds.get(parent) {
                None => return Err(SnapshotError::MissingParent),
                Some(Kind::Other | Kind::Link | Kind::Metadata(_)) => {
                    return Err(SnapshotError::NotADirectory)
                }
                Some(_) => {}
            }
        }
        // Kotlin String.compareTo compares UTF-16 code units. UTF-8 ordering
        // changes which alias wins when supplementary characters are present.
        siblings.sort_unstable_by(|a, b| a.leaf.encode_utf16().cmp(b.leaf.encode_utf16()));
    }
    Ok(children)
}

/// Return additions in discovery order, not a replacement registry or UI list.
/// None means root.listFiles() returned null. Supply every direct child,
/// including hidden and non-directory items, with an explicit parent row.
/// Registered keys include canonical descendants even if absent in the snapshot.
/// Reserve all registered names, including external or unresolved associations
/// whose paths cannot be represented beneath this virtual root.
pub fn discover<'a>(
    items: Option<&[Item<'a>]>,
    registered_keys: &[&str],
    registered_names: &[&str],
) -> Result<Vec<Candidate<'a>>, SnapshotError> {
    let Some(items) = items else {
        return Ok(Vec::new());
    };
    let mut index = Index {
        paths: BTreeSet::new(),
        used: registered_names.iter().map(|s| (*s).to_owned()).collect(),
        additions: Vec::new(),
    };
    for &key in registered_keys {
        key_parts(key)?;
        index.paths.insert(key.to_owned());
    }
    index.scan(&group(items)?, "", 1);
    Ok(index.additions)
}

struct Index<'a> {
    paths: BTreeSet<String>,
    used: BTreeSet<String>,
    additions: Vec<Candidate<'a>>,
}

impl<'a> Index<'a> {
    // True means some child is or was a project, including a blocked one.
    // This differs from "at least one addition was successful".
    fn scan(&mut self, tree: &Children<'a>, parent: &str, depth: usize) -> bool {
        let mut container = false;
        for &child in tree.get(parent).into_iter().flatten() {
            let Item { key, kind } = child.item;
            if child.leaf.starts_with('.')
                || child.leaf == "sdcard"
                || !matches!(
                    kind,
                    Kind::Directory | Kind::NamesUnavailable | Kind::ChildrenUnavailable
                )
            {
                continue;
            }
            let contents = tree.get(key).map_or(&[][..], Vec::as_slice);
            // The no-follow unlink test and staging-name test are based on
            // presence, not the type, readability or contents of those items.
            if self.paths.contains(key)
                || matches!(kind, Kind::NamesUnavailable)
                || contents
                    .iter()
                    .any(|c| c.leaf == UNLINKED || is_staging(c.leaf))
            {
                container = true;
                continue;
            }
            let probe = contents.iter().find_map(|c| match c.item.kind {
                Kind::Metadata(probe) if probe.has_type_marker() => Some(probe),
                _ => None,
            });
            if let Some(probe) = probe {
                container = true;
                self.add(child, Some(probe));
            } else if depth < DISCOVERY_DEPTH
                && !matches!(kind, Kind::ChildrenUnavailable)
                && self.scan(tree, key, depth + 1)
            {
                container = true;
            } else if depth == 1 {
                self.add(child, None);
            }
        }
        container
    }

    fn add(&mut self, child: Child<'a>, probe: Option<&MetadataProbe>) {
        let preferred = probe
            .and_then(|m| m.field(Field::Name))
            .and_then(|units| String::from_utf16(units).ok());
        let usable = |name: &str| {
            // The marker's field() already trims; the raw directory name MUST
            // NOT be trimmed. SelectedName also implements the sdcard exclusion.
            SelectedName::parse(name).is_ok_and(|n| n.as_str() == name) && !self.used.contains(name)
        };
        let (name, source) = if let Some(alias) = preferred.as_deref().filter(|s| usable(s)) {
            (alias, NameSource::MarkerAlias)
        } else if usable(child.leaf) {
            let source = if probe.is_some() {
                NameSource::MarkedDirectoryName
            } else {
                NameSource::UnmarkedTopLevel
            };
            (child.leaf, source)
        } else {
            return;
        };
        let key = child.item.key;
        // Test a full segment boundary, not just a textual prefix. Look at the
        // lower bound instead of scanning every known path for every candidate.
        let prefix = format!("{key}/");
        if self
            .paths
            .range::<str, _>((Included(prefix.as_str()), Unbounded))
            .next()
            .is_some_and(|p| p.starts_with(&prefix))
        {
            return;
        }
        self.additions.push(Candidate {
            name: name.to_owned(),
            key,
            source,
        });
        self.used.insert(name.to_owned());
        self.paths.insert(key.to_owned());
    }
}
