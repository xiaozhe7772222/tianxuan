// This checks the committed index, not Kotlin behavior. The optional PSI
// refresh and the replay of executable synthetic fixtures are separate.
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

const DATA: &str = include_str!("fixtures/context-inventory.tsv");
type Row = Vec<&'static str>;
fn records(tag: &str) -> impl Iterator<Item = Row> + '_ {
    DATA.lines()
        .filter(move |s| s.starts_with(tag) && s.as_bytes().get(tag.len()) == Some(&b'\t'))
        .map(|line| line.split('\t').collect())
}
fn nodes(tag: &str) -> Vec<Row> {
    records("node").filter(|row| row[1] == tag).collect()
}
fn n(text: &str) -> usize {
    text.parse().unwrap()
}

#[test]
fn pinned_sources_and_preorder_parent_chains_are_closed() {
    let base = records("baseline").next().unwrap();
    assert_eq!(
        base[1..],
        ["v0.46.0", "4fd6a503b33ec1888824957bfdbbd71735716024"]
    );
    let sources: Vec<_> = records("source").collect();
    assert_eq!(sources.len(), 2);
    for (i, (tag, lines, count, oid)) in [
        ("P", 1109, 768, "74699144a22016b363ffcd11bd8f8a1ad9803a1e"),
        ("T", 893, 561, "6cc9e454f8aa152a7835a66109f6fce13d12beb8"),
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(sources[i][1], tag);
        assert_eq!(sources[i][3], oid);
        assert_eq!(n(sources[i][4]), lines);
        assert_eq!(sources[i][5].len(), 64);
        let rows = nodes(tag);
        assert_eq!(rows.len(), count);
        let mut by_kind = BTreeMap::new();
        for (index, row) in rows.iter().enumerate() {
            assert_eq!(row.len(), 16);
            let (id, parent) = (n(row[2]), n(row[3]));
            assert_eq!(id, index + 1);
            assert!(parent < id);
            let (start, at, end) = (n(row[4]), n(row[5]), n(row[6]));
            assert!(start > 0 && start <= at && at <= end && end <= lines);
            if parent > 0 {
                let owner = &rows[parent - 1];
                assert!(n(owner[4]) <= start && end <= n(owner[6]));
            }
            *by_kind.entry(row[7]).or_insert(0) += 1;
            if row[15] == "container" {
                assert_eq!(row[12..15], ["-", "-", "-"]);
                assert!(matches!(row[7], "package" | "import" | "class"));
            } else {
                let route = n(row[12].strip_prefix(tag).unwrap());
                assert!(route > 0);
                let mut cursor = id;
                while cursor > route {
                    cursor = n(rows[cursor - 1][3]);
                }
                assert_eq!(cursor, route);
                assert_eq!(rows[route - 1][13], row[13]);
                assert_eq!(row[15] == "syntax-only", id != route);
                assert_eq!(row[14] == "-", id != route);
            }
        }
        let declared: BTreeMap<_, _> = records("count")
            .filter(|r| r[1] == tag)
            .map(|r| (r[2], n(r[3])))
            .collect();
        assert_eq!(declared, by_kind);
    }
}

#[test]
fn each_policy_member_field_and_argument_is_bound_not_just_inherited() {
    let rows = nodes("P");
    let mut bound = 0;
    let mut defaults = 0;
    let mut inputs = BTreeSet::new();
    for row in &rows {
        let member = matches!(
            row[7],
            "object"
                | "class"
                | "companion"
                | "constructor"
                | "constant"
                | "property"
                | "field"
                | "computed"
                | "getter"
                | "function"
                | "param"
        );
        if !member {
            continue;
        }
        assert_eq!(row[12], format!("P{}", row[2]));
        bound += 1;
        if row[7] == "param" {
            assert_eq!(rows[n(row[3]) - 1][7], "function");
            assert_eq!(row[15], "argument");
            assert!(inputs.insert((row[3], row[8])));
            assert_ne!(row[9], "-");
            defaults += usize::from(row[10] != "-");
        } else {
            let (file, anchor) = row[14].split_once('#').unwrap();
            assert!(!anchor.is_empty());
            let (path, line) = file.split_once(':').unwrap();
            assert!(path.starts_with("src/") && path.ends_with(".rs") && n(line) > 0);
        }
    }
    assert_eq!((bound, inputs.len(), defaults), (217, 118, 35));
    for (kind, count) in [
        ("constant", 21),
        ("field", 15),
        ("function", 45),
        ("property", 5),
        ("constructor", 4),
        ("computed", 1),
        ("getter", 1),
    ] {
        assert_eq!(rows.iter().filter(|r| r[7] == kind).count(), count);
    }
    let mut declared = 0;
    let mut control = 0;
    for r in rows {
        if matches!(
            r[7],
            "if" | "when" | "case" | "loop" | "short" | "safe" | "return" | "break" | "continue"
        ) {
            assert_eq!(r[15], "syntax-only");
            control += 1;
        } else if !matches!(r[7], "package" | "import") {
            declared += 1;
        }
    }
    assert_eq!((declared, control), (451, 313));
}

#[test]
fn every_original_case_has_its_own_assertion_and_reference_index() {
    let rows = nodes("T");
    let mut cases = BTreeSet::new();
    let mut assertions = 0;
    for case in records("case") {
        let id = n(case[1].strip_prefix('T').unwrap());
        assert!(cases.insert(case[1]));
        let root = &rows[id - 1];
        assert_eq!(root[7], "test");
        assert_eq!(
            (root[5], root[6], root[13], root[15], root[8]),
            (case[2], case[3], case[4], case[5], case[8])
        );
        let mut checks = vec![];
        let mut refs = vec![];
        for r in rows.iter().filter(|r| r[12] == case[1]) {
            match r[7] {
                "assert" => checks.push(r[5]),
                "reference" => refs.push(format!("{}:{}", r[5], r[8])),
                _ => {}
            }
        }
        assert!(!checks.is_empty());
        assert_eq!(case[6], checks.join(","));
        assert_eq!(
            case[7],
            if refs.is_empty() {
                "-".to_owned()
            } else {
                refs.join(",")
            }
        );
        assertions += checks.len();
    }
    assert_eq!((cases.len(), assertions), (42, 130));
    assert_eq!(rows.iter().filter(|r| r[7] == "assert").count(), 130);
    assert_eq!(
        rows.iter()
            .filter(|r| r[7] == "reference" && r[9] == "member")
            .count(),
        20
    );
    assert_eq!(rows.iter().filter(|r| r[7] == "local-fn").count(), 2);
    assert_eq!(rows.iter().filter(|r| r[7] == "function").count(), 1);
}

#[test]
fn references_distinguish_overloads_private_helpers_and_unreferenced_public_functions() {
    let policy = nodes("P");
    let mut actual: Vec<_> = nodes("T")
        .into_iter()
        .filter(|r| r[7] == "reference" && r[9] == "call")
        .map(|r| (r[5], r[8]))
        .collect();
    assert_eq!(actual.len(), 102);
    let mut linked = vec![];
    let mut public = vec![];
    let mut private = 0;
    let mut named = 0;
    let mut functions = BTreeSet::new();
    for row in records("reference-check") {
        let id = n(row[1].strip_prefix('P').unwrap());
        assert!(functions.insert(id));
        let item = &policy[id - 1];
        assert_eq!(item[7], "function");
        assert_eq!((item[5], item[8], item[13]), (row[2], row[3], row[6]));
        match row[4] {
            "named-in-test-source" => {
                named += 1;
                assert_ne!(row[5], "-");
                linked.extend(row[5].split(',').map(|at| (at, row[3])));
                if row[3] == "computeKeepFromIndex" {
                    assert_eq!(row[2], "501");
                }
            }
            "public-no-direct-call" => {
                assert_eq!(item[11], "-");
                assert_eq!(row[5], "-");
                public.push(n(row[2]));
            }
            "private-no-direct-call" => {
                assert_eq!(item[11], "private");
                assert_eq!(row[5], "-");
                private += 1;
            }
            _ => unreachable!(),
        }
    }
    assert_eq!((functions.len(), named, private), (45, 18, 18));
    assert_eq!(public, [64, 134, 321, 338, 346, 403, 754, 819, 1044]);
    actual.sort_unstable();
    linked.sort_unstable();
    assert_eq!(actual, linked);
}

#[test]
fn legacy_fixture_bytes_and_case_ownership_stay_in_sync_without_starting_java() {
    macro_rules! files {
        ($($name:literal),+ $(,)?)=>{[
            $((concat!("tests/fixtures/",$name,".tsv"),
                include_bytes!(concat!("fixtures/",$name,".tsv")).as_slice())),+
        ]}
    }
    let fixed = files![
        "message-text",
        "model-window",
        "tokens",
        "tool-schema-audit",
        "folding",
        "boundary",
        "compact",
        "stale",
        "pre-fold",
        "prompt",
        "giant",
        "byte",
        "harness-limit",
        "api-limit",
        "signals",
        "summary",
        "usage",
        "dynamic"
    ];
    let mut owners = BTreeMap::new();
    let mut steps = BTreeSet::new();
    let mut total = 0;
    for (index, item) in records("evidence").enumerate() {
        assert!(steps.insert(item[1]));
        assert!(item[2].starts_with("tools/") && item[2].ends_with("-fixture.mjs"));
        assert!(item[4].starts_with("tests/") && item[4].ends_with(".rs"));
        let (name, bytes) = fixed[index];
        assert_eq!(item[3], name);
        assert_eq!(n(item[6]), bytes.len());
        assert_eq!(item[7], format!("{:x}", Sha256::digest(bytes)));
        total += bytes.len();
        if item[5] != "-" {
            for line in item[5].split(',') {
                assert!(owners.insert(line, item[1]).is_none());
            }
        }
    }
    assert_eq!((steps.len(), owners.len(), total), (18, 42, 553493));
    for case in records("case") {
        assert_eq!(owners.remove(case[2]), Some(case[4]));
    }
    assert!(owners.is_empty());
    for row in records("node").filter(|r| r[13] != "-") {
        assert!(steps.contains(row[13]));
    }
}
