//! Synthetic counterpart of WorkspaceManager.sizeOf, not a filesystem walker.
//! No paths, permissions or handles. Legacy totals are for display only, not
//! storage accounting, integrity, archive limits, or proof of accessibility.
use crate::detection::Check;

/// listFiles() == null silently ends one subtree in the old walk.
/// A thrown query is different: it aborts the entire computation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Listing {
    Listed,
    Null,
    Threw,
}

/// A successful File.length observation must fit a nonnegative Java Long.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Length {
    Bytes(u64),
    Threw,
}

/// One position in a synthetic ordered tree. The first node is the only root.
/// Parent ordinals must precede their children. Siblings use input order.
/// Unvisited observations may be deliberately hostile to test short-circuiting.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Node {
    pub parent: Option<usize>,
    pub is_directory: Check,
    pub link_on_enter: Check,
    pub is_file: Check,
    /// Independent from the earlier onEnter check if a directory changed.
    pub link_on_filter: Check,
    pub length: Length,
    pub listing: Listing,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Query {
    Directory,
    RootFile,
    EnterLink,
    FilterFile,
    FilterLink,
    Length,
    Listing,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    EmptySnapshot,
    InvalidParent {
        row: usize,
    },
    InvalidLength {
        row: usize,
    },
    /// No partial result is exposed after a thrown query.
    Threw {
        row: usize,
        query: Query,
    },
}

/// observed_bytes is the mathematical sum of counted observations, not a
/// claim of completeness. A null listing or failed metadata query can hide data.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Size {
    pub legacy_bytes: i64,
    pub observed_bytes: u128,
    pub counted_files: usize,
    pub skipped_link_directories: usize,
    pub skipped_link_files: usize,
    pub unavailable_listings: usize,
}

impl Size {
    /// A wrapped signed sum may look positive or even zero.
    pub const fn wrapped(self) -> bool {
        self.observed_bytes > i64::MAX as u128
    }
}

fn read(value: Check, row: usize, query: Query) -> Result<bool, Error> {
    match value {
        Check::No => Ok(false),
        Check::Yes => Ok(true),
        Check::Threw => Err(Error::Threw { row, query }),
    }
}

/// The Kotlin iterator has an extra isFile check only when the starting
/// node is not a directory. The later filter's isFile can disagree with it.
/// Input is already synthetic: never walk or follow a real tree to fill it.
pub fn size_of(nodes: &[Node], root_is_file: Check) -> Result<Size, Error> {
    if nodes.is_empty() {
        return Err(Error::EmptySnapshot);
    }
    let mut children = vec![Vec::<usize>::new(); nodes.len()];
    for (row, node) in nodes.iter().enumerate() {
        match node.parent {
            None if row == 0 => {}
            Some(parent) if parent < row => children[parent].push(row),
            _ => return Err(Error::InvalidParent { row }),
        }
    }

    let mut result = Size::default();
    // Explicit stack, not recursive descent. FileTreeWalk's default maximum
    // directory-state stack depth is Int.MAX_VALUE.
    let mut pending = vec![(0usize, 0u32)];
    while let Some((row, depth)) = pending.pop() {
        let node = &nodes[row];
        let directory = read(node.is_directory, row, Query::Directory)? && depth < i32::MAX as u32;
        if directory {
            if read(node.link_on_enter, row, Query::EnterLink)? {
                result.skipped_link_directories += 1;
                continue;
            }
        } else if row == 0 && !read(root_is_file, row, Query::RootFile)? {
            continue;
        }

        // The top-down iterator yields even an entered directory to filter
        // before calling listFiles. Do not combine these separate observations.
        if read(node.is_file, row, Query::FilterFile)? {
            if read(node.link_on_filter, row, Query::FilterLink)? {
                result.skipped_link_files += 1;
            } else {
                let Length::Bytes(bytes) = node.length else {
                    return Err(Error::Threw {
                        row,
                        query: Query::Length,
                    });
                };
                let length = i64::try_from(bytes).map_err(|_| Error::InvalidLength { row })?;
                result.legacy_bytes = result.legacy_bytes.wrapping_add(length);
                result.observed_bytes += u128::from(bytes);
                result.counted_files += 1;
            }
        }
        if directory {
            match node.listing {
                Listing::Listed => {
                    pending.extend(children[row].iter().rev().map(|&child| (child, depth + 1)))
                }
                Listing::Null => result.unavailable_listings += 1,
                Listing::Threw => {
                    return Err(Error::Threw {
                        row,
                        query: Query::Listing,
                    })
                }
            }
        }
    }
    Ok(result)
}
