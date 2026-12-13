use std::collections::BTreeSet;
use tianxuan_workspace_archive::entries::{
    preflight, Entry, Rejected, FORMAT, MAX_COMPRESSED_BYTES, MAX_DEPTH, MAX_ENTRIES,
    MAX_ENTRY_BYTES, MAX_NAME_UNITS, MAX_PATH_BYTES, MAX_TOTAL_BYTES,
};

fn decode(hex: &str) -> String {
    assert_eq!(hex.len() % 2, 0);
    String::from_utf8(
        (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect(),
    )
    .unwrap()
}

fn add_tree(paths: &mut BTreeSet<(bool, String)>, directory: bool, path: &str) {
    assert!(!path.is_empty());
    for (i, _) in path.match_indices('/') {
        paths.insert((true, path[..i].to_string()));
    }
    paths.insert((directory, path.to_string()));
}

#[test]
fn match_every_original_extraction_and_all_promoted_paths() {
    let mut accepted = 0;
    let mut rejected = 0;
    for line in include_str!("../evidence/layouts.tsv").lines().skip(1) {
        let fields: Vec<_> = line.split('\t').collect();
        assert_eq!(fields.len(), 6);
        let file_name = decode(fields[1]);
        let comment = (fields[2] != "-").then(|| decode(fields[2]));
        let compressed: u64 = fields[3].parse().unwrap();
        let inputs: Vec<_> = fields[4]
            .split(',')
            .filter(|s| *s != "-")
            .map(|s| {
                let parts: Vec<_> = s.split(':').collect();
                assert_eq!(parts.len(), 3);
                (
                    decode(parts[0]),
                    parts[1].parse::<i64>().unwrap(),
                    parts[2].parse::<i64>().unwrap(),
                )
            })
            .collect();
        let entries: Vec<_> = inputs
            .iter()
            .map(|(name, size, crc)| Entry {
                name,
                size: *size,
                crc: *crc,
            })
            .collect();
        let plan = preflight(&file_name, compressed, comment.as_deref(), &entries);
        if fields[5] == "ERR" {
            assert!(plan.is_err(), "{}", fields[0]);
            rejected += 1;
            continue;
        }
        let plan = plan.unwrap_or_else(|e| panic!("{}: {:?}", fields[0], e));
        assert_eq!(plan.members.len(), entries.len());
        assert_eq!(plan.tagged, comment.as_deref() == Some(FORMAT));
        assert_eq!(
            plan.declared_total,
            entries.iter().map(|e| e.size as u64).sum()
        );
        let mut expected = BTreeSet::new();
        if fields[5] != "EMPTY" {
            for path in fields[5].split(',') {
                let (kind, hex) = path.split_once(':').unwrap();
                assert!(matches!(kind, "D" | "F"));
                add_tree(&mut expected, kind == "D", &decode(hex));
            }
        }
        let mut actual = BTreeSet::new();
        for member in &plan.members {
            if let Some(path) = &member.relative_path {
                add_tree(&mut actual, member.is_directory, path);
            }
        }
        assert_eq!(actual, expected, "{}", fields[0]);
        accepted += 1;
    }
    assert_eq!((accepted, rejected), (29, 27));
}

fn file(name: &str) -> Entry<'_> {
    Entry {
        name,
        size: 0,
        crc: 0,
    }
}

#[test]
fn check_exact_inclusive_budgets_without_allocating_payloads() {
    let mut entries = ["a", "b", "c", "d"].map(|name| Entry {
        size: MAX_ENTRY_BYTES as i64,
        ..file(name)
    });
    let plan = preflight("x.zip", MAX_COMPRESSED_BYTES, None, &entries).unwrap();
    assert_eq!(plan.declared_total, MAX_TOTAL_BYTES);
    assert_eq!(
        preflight("x.zip", MAX_COMPRESSED_BYTES + 1, None, &entries).err(),
        Some(Rejected::CompressedLimit)
    );
    let mut over = entries.to_vec();
    over.push(Entry {
        size: 1,
        ..file("e")
    });
    assert_eq!(
        preflight("x.zip", 1, None, &over).err(),
        Some(Rejected::Size)
    );
    entries[0].size += 1;
    assert_eq!(
        preflight("x.zip", 1, None, &entries).err(),
        Some(Rejected::Size)
    );
    let mut many = vec![file("./"); MAX_ENTRIES - 1];
    many.push(file("a"));
    assert_eq!(
        preflight("x.zip", 1, None, &many).unwrap().members.len(),
        MAX_ENTRIES
    );
    many.push(file("./"));
    assert_eq!(
        preflight("x.zip", 1, None, &many).err(),
        Some(Rejected::EntryCount)
    );
}

#[test]
fn raw_utf8_utf16_and_filtered_depth_are_distinct_bounds() {
    let name = "🌌".repeat(MAX_PATH_BYTES / 4);
    assert!(preflight("x.zip", 1, None, &[file(&name)]).is_ok());
    assert_eq!(
        preflight("x.zip", 1, None, &[file(&(name + "a"))]).err(),
        Some(Rejected::Path)
    );
    let name = "./a/".repeat(MAX_DEPTH - 1) + "x";
    assert!(preflight("x.zip", 1, None, &[file(&name)]).is_ok());
    assert_eq!(
        preflight("x.zip", 1, None, &[file(&(name + "/b"))]).err(),
        Some(Rejected::Path)
    );
    // Repeated empty directory placeholders count against both budgets before being skipped.
    let placeholder = "./".repeat(MAX_PATH_BYTES / 2);
    let leaf = "./".repeat(MAX_PATH_BYTES / 2 - 1) + "xy";
    let mut names = vec![file(&placeholder); MAX_NAME_UNITS / MAX_PATH_BYTES - 1];
    names.push(file(&leaf));
    assert_eq!(
        preflight("x.zip", 1, None, &names)
            .unwrap()
            .members
            .last()
            .unwrap()
            .relative_path
            .as_deref(),
        Some("xy")
    );
    names.push(file("a"));
    assert_eq!(
        preflight("x.zip", 1, None, &names).err(),
        Some(Rejected::NameBudget)
    );
}

#[test]
fn declared_length_and_crc_domains_cover_ignored_entries_too() {
    for size in [-1, i64::MIN, i64::MAX] {
        assert_eq!(
            preflight("x.zip", 1, None, &[Entry { size, ..file("a") }]).err(),
            Some(Rejected::Size)
        );
    }
    for crc in [-1, i64::from(u32::MAX) + 1] {
        assert_eq!(
            preflight("x.zip", 1, None, &[Entry { crc, ..file("a") }]).err(),
            Some(Rejected::InvalidCrcField)
        );
    }
    assert_eq!(
        preflight(
            "x.zip",
            1,
            None,
            &[Entry {
                crc: 1,
                ..file("repo/")
            }]
        )
        .err(),
        Some(Rejected::DirectoryPayload)
    );
    let ignored = Entry {
        size: 4,
        crc: i64::from(u32::MAX),
        ..file("__MACOSX/ignored")
    };
    let result = preflight(
        "x.zip",
        1,
        None,
        &[
            ignored,
            file("README"),
            Entry {
                crc: 123,
                ..file("./")
            },
        ],
    )
    .unwrap();
    assert_eq!(result.declared_total, 4);
    assert!(result.members[0].relative_path.is_none());
    assert!(result.members[2].relative_path.is_none());
    assert_eq!(
        preflight(
            "x.zip",
            1,
            None,
            &[
                Entry {
                    size: MAX_ENTRY_BYTES as i64 + 1,
                    ..ignored
                },
                file("README")
            ]
        )
        .err(),
        Some(Rejected::Size)
    );
}

#[test]
fn file_conflicts_are_not_limited_to_adjacent_names() {
    for entries in [
        [file("a"), file("a!"), file("a/b")],
        [file("a.b"), file("a/b"), file("a")],
        [file("__MACOSX/a"), file("__MACOSX/a/b"), file("ok")],
    ] {
        assert_eq!(
            preflight("x.zip", 1, None, &entries).err(),
            Some(Rejected::FileAsDirectory)
        );
    }
    // This is not an extension allowlist: ordinary leading-dot files remain visible.
    let entries = [file("repo/src/"), file("repo/.hidden"), file("repo/src/X")];
    let plan = preflight("x.zip", 1, None, &entries).unwrap();
    assert_eq!(plan.wrapper.as_deref(), Some("repo"));
    assert_eq!(plan.members[0].relative_path.as_deref(), Some("src"));
    assert!(plan.members[0].is_directory);
    assert_eq!(plan.members[1].relative_path.as_deref(), Some(".hidden"));
    assert_eq!(plan.members[2].relative_path.as_deref(), Some("src/X"));
}
