use tianxuan_workspace_archive::{
    detection::Check,
    size::{size_of, Error, Length, Listing, Node, Query, Size},
};
use Check::{No, Threw, Yes};

fn bit(c: u8) -> Check {
    match c {
        b'0' => No,
        b'1' => Yes,
        b'!' => Threw,
        _ => panic!("invalid flag"),
    }
}

fn parse(token: &str) -> Node {
    let parts: Vec<_> = token.split(':').collect();
    assert_eq!(parts.len(), 3);
    let flags = parts[1].as_bytes();
    assert_eq!(flags.len(), 5);
    Node {
        parent: (parts[0] != "-").then(|| parts[0].parse().unwrap()),
        is_directory: bit(flags[0]),
        link_on_enter: bit(flags[1]),
        is_file: bit(flags[2]),
        link_on_filter: bit(flags[3]),
        listing: match flags[4] {
            b'L' => Listing::Listed,
            b'N' => Listing::Null,
            b'!' => Listing::Threw,
            _ => panic!("invalid list"),
        },
        length: match parts[2] {
            "!" => Length::Threw,
            raw => Length::Bytes(raw.parse().unwrap()),
        },
    }
}

fn event(token: &str) -> (usize, Query) {
    let query = match token.as_bytes()[0] {
        b'D' => Query::Directory,
        b'R' => Query::RootFile,
        b'E' => Query::EnterLink,
        b'F' => Query::FilterFile,
        b'S' => Query::FilterLink,
        b'B' => Query::Length,
        b'L' => Query::Listing,
        _ => panic!("invalid query"),
    };
    (token[1..].parse().unwrap(), query)
}

fn failed((row, query): (usize, Query)) -> Result<Size, Error> {
    Err(Error::Threw { row, query })
}

fn inject(nodes: &[Node], start: Check, failures: &[(usize, Query)]) -> Result<Size, Error> {
    let mut copy = nodes.to_vec();
    let mut first = start;
    for &(row, query) in failures {
        let node = &mut copy[row];
        match query {
            Query::Directory => node.is_directory = Threw,
            Query::RootFile => first = Threw,
            Query::EnterLink => node.link_on_enter = Threw,
            Query::FilterFile => node.is_file = Threw,
            Query::FilterLink => node.link_on_filter = Threw,
            Query::Length => node.length = Length::Threw,
            Query::Listing => node.listing = Listing::Threw,
        }
    }
    size_of(&copy, first)
}

fn from_kotlin_trace(
    nodes: &[Node],
    trace: &[(usize, Query)],
    result: &str,
) -> Result<Size, Error> {
    if let Some(token) = result.strip_prefix('!') {
        assert_eq!(trace.last(), Some(&event(token)));
        return failed(event(token));
    }
    let mut report = Size {
        legacy_bytes: result.parse().unwrap(),
        ..Default::default()
    };
    for &(row, query) in trace {
        let node = nodes[row];
        match query {
            Query::Length => {
                let Length::Bytes(bytes) = node.length else {
                    panic!("length failure in success trace")
                };
                report.observed_bytes += u128::from(bytes);
                report.counted_files += 1;
            }
            Query::EnterLink if node.link_on_enter == Yes => report.skipped_link_directories += 1,
            Query::FilterLink if node.link_on_filter == Yes => report.skipped_link_files += 1,
            Query::Listing if node.listing == Listing::Null => report.unavailable_listings += 1,
            _ => {}
        }
    }
    Ok(report)
}

#[test]
fn replay_original_tree_walk_and_verify_every_query_boundary() {
    let (mut cases, mut rows, mut steps, mut failures, mut wrapped, mut probes, mut pairs) =
        (0, 0, 0, 0, 0, 0, 0);
    let (mut files, mut dirs_skipped, mut files_skipped, mut unavailable) = (0, 0, 0, 0);
    for line in include_str!("../evidence/size.tsv").lines().skip(1) {
        let cells: Vec<_> = line.split('\t').collect();
        assert_eq!(cells.len(), 4);
        let start = bit(cells[0].as_bytes()[0]);
        let nodes: Vec<_> = cells[1].split(';').map(parse).collect();
        let trace: Vec<_> = cells[2].split(',').map(event).collect();
        let expected = from_kotlin_trace(&nodes, &trace, cells[3]);
        let report = size_of(&nodes, start);
        assert_eq!(report, expected, "{line}");
        cases += 1;
        rows += nodes.len();
        steps += trace.len();
        if let Ok(report) = report {
            wrapped += usize::from(report.wrapped());
            files += report.counted_files;
            dirs_skipped += report.skipped_link_directories;
            files_skipped += report.skipped_link_files;
            unavailable += report.unavailable_listings;
        } else {
            failures += 1;
        }
        // Every observable query is forced to throw. Skipped subtrees and
        // unchecked predicates must still be ignored.
        for row in 0..nodes.len() {
            for query in [
                Query::Directory,
                Query::RootFile,
                Query::EnterLink,
                Query::FilterFile,
                Query::FilterLink,
                Query::Length,
                Query::Listing,
            ] {
                if row != 0 && query == Query::RootFile {
                    continue;
                }
                let site = (row, query);
                let result = if trace.contains(&site) {
                    failed(site)
                } else {
                    expected
                };
                assert_eq!(inject(&nodes, start, &[site]), result, "{line} {site:?}");
                probes += 1;
            }
        }
        // Adjacent original queries forced to fail together must return the
        // earlier failure. This detects breadth-first or sorted traversal.
        for pair in trace.windows(2) {
            assert_eq!(
                inject(&nodes, start, pair),
                failed(pair[0]),
                "{line} {pair:?}"
            );
            pairs += 1;
        }
    }
    assert_eq!(
        (cases, rows, steps, failures, wrapped),
        (794, 2897, 7557, 475, 19)
    );
    assert_eq!(
        (files, dirs_skipped, files_skipped, unavailable),
        (372, 79, 53, 79)
    );
    assert_eq!((probes, pairs), (18176, 6763));
}

#[test]
fn links_skip_whole_subtrees_and_file_lengths_but_not_later_siblings() {
    let root = parse("-:100!L:!");
    let nodes = [
        root,
        parse("0:11!!!:!"),
        parse("1:!!!!!:!"),
        parse("0:0!11!:!"),
        parse("0:0!10!:12"),
        parse("0:0!10!:12"),
    ];
    let result = size_of(&nodes, Threw).unwrap();
    assert_eq!((result.counted_files, result.legacy_bytes), (2, 24));
    assert_eq!(
        (result.skipped_link_directories, result.skipped_link_files),
        (1, 1)
    );
    assert_eq!(result.unavailable_listings, 0);
}

#[test]
fn null_directory_listing_is_not_an_exception_or_a_complete_estimate() {
    let mut nodes = [
        parse("-:100!L:!"),
        parse("0:0!10!:9"),
        parse("0:100!N:!"),
        parse("2:!!!!!:!"),
        parse("0:0!10!:1"),
    ];
    let report = size_of(&nodes, Threw).unwrap();
    assert_eq!(report.unavailable_listings, 1);
    assert_eq!(report.observed_bytes, 10);
    nodes[2].listing = Listing::Threw;
    assert_eq!(size_of(&nodes, Threw), failed((2, Query::Listing)));
    nodes[2].listing = Listing::Listed;
    assert_eq!(size_of(&nodes, Threw), failed((3, Query::Directory)));
}

#[test]
fn multiple_wraps_can_produce_a_small_positive_or_zero_legacy_total() {
    let max = parse("0:0!10!:9223372036854775807");
    let mut nodes = vec![parse("-:100!L:!"), max];
    let largest = size_of(&nodes, Threw).unwrap();
    assert_eq!(largest.legacy_bytes, i64::MAX);
    assert!(!largest.wrapped());
    nodes.push(parse("0:0!10!:1"));
    let negative = size_of(&nodes, Threw).unwrap();
    assert_eq!(negative.legacy_bytes, i64::MIN);
    assert!(negative.wrapped());
    nodes.push(max);
    nodes.push(parse("0:0!10!:1"));
    let zero = size_of(&nodes, Threw).unwrap();
    assert_eq!(zero.legacy_bytes, 0);
    assert!(zero.wrapped());
    assert_eq!(zero.observed_bytes, 1u128 << 64);
    nodes.push(parse("0:0!10!:15"));
    let positive = size_of(&nodes, Threw).unwrap();
    assert_eq!(positive.legacy_bytes, 15);
    assert_eq!(positive.observed_bytes, (1u128 << 64) + 15);
    assert!(positive.wrapped());
}

#[test]
fn root_file_probe_and_directory_filter_are_separate_observations() {
    let file = parse("-:0!10!:18");
    assert_eq!(size_of(&[file], No), Ok(Size::default()));
    assert_eq!(size_of(&[file], Yes).unwrap().legacy_bytes, 18);
    assert_eq!(size_of(&[file], Threw), failed((0, Query::RootFile)));
    assert_eq!(size_of(&[parse("-:0!0!!:!")], Yes), Ok(Size::default()));
    let changed = [parse("-:1010L:2"), parse("0:0!10!:3")];
    assert_eq!(size_of(&changed, Threw).unwrap().legacy_bytes, 5);
    let changed_link = [parse("-:1011L:!"), parse("0:0!10!:3")];
    let report = size_of(&changed_link, Threw).unwrap();
    assert_eq!(report.legacy_bytes, 3);
    assert_eq!(report.skipped_link_files, 1);
}

#[test]
fn reject_not_a_tree_or_a_length_outside_java_long() {
    assert_eq!(size_of(&[], Threw), Err(Error::EmptySnapshot));
    let root = parse("-:100!L:!");
    let invalid = parse("0:0!10!:9223372036854775808");
    assert_eq!(
        size_of(&[invalid], No),
        Err(Error::InvalidParent { row: 0 })
    );
    for bad in [root, parse("1:0!10!:7"), parse("2:0!10!:8")] {
        assert_eq!(
            size_of(&[root, bad], No),
            Err(Error::InvalidParent { row: 1 })
        );
    }
    assert_eq!(
        size_of(&[root, invalid], No),
        Err(Error::InvalidLength { row: 1 })
    );
    let blocked = parse("-:11!!!:!");
    assert_eq!(size_of(&[blocked, invalid], No).unwrap().legacy_bytes, 0);
}

#[test]
fn deep_memory_only_tree_uses_no_recursive_walk() {
    let dir = parse("-:100!L:!");
    let mut nodes = vec![dir];
    for parent in 0..32_768 {
        nodes.push(Node {
            parent: Some(parent),
            ..dir
        });
    }
    nodes.push(Node {
        parent: Some(nodes.len() - 1),
        ..parse("0:0!10!:19")
    });
    let result = size_of(&nodes, Threw).unwrap();
    assert_eq!(result.legacy_bytes, 19);
    assert_eq!(result.counted_files, 1);
}
