use sha2::{Digest, Sha256};
use tianxuan_agent_core::{
    context::compact::{
        compact_threshold_for_v0460 as threshold, compact_tool_output_v0460 as compact,
    },
    message::ToolArguments,
};

const FIXTURE: &str = include_str!("fixtures/compact.tsv");

fn records(kind: &str) -> impl Iterator<Item = Vec<&'static str>> + '_ {
    FIXTURE
        .lines()
        .map(|line| line.split('\t').collect::<Vec<_>>())
        .filter(move |r| r[0] == kind)
}

fn inputs(kind: &str) -> Vec<Option<String>> {
    records(kind)
        .enumerate()
        .map(|(index, row)| {
            assert_eq!(index.to_string(), row[1]);
            serde_json::from_str(row[2]).unwrap()
        })
        .collect()
}

fn object(json: &str) -> ToolArguments {
    ToolArguments::from_kotlin_object(json.into()).unwrap()
}

fn args() -> Vec<Option<ToolArguments>> {
    inputs("args")
        .iter()
        .map(|s| s.as_deref().map(object))
        .collect()
}

fn text(units: Vec<u16>) -> String {
    String::from_utf16(&units).unwrap()
}

#[test]
fn names_follow_kotlin_whitespace_and_root_lowercase_not_alias_lookup() {
    let names = inputs("name");
    assert_eq!(names.len(), 15);
    for (row, name) in records("name").zip(names) {
        assert_eq!(threshold(name.as_deref()), row[3].parse::<usize>().unwrap());
    }
    assert_eq!(threshold(Some("\u{1c}READ\u{3000}")), 800);
    assert_eq!(threshold(Some("\u{85}read")), 240);
    assert_eq!(threshold(Some("mcp__read")), 240);
    assert_eq!(threshold(Some("wrİte")), 240);
}

#[test]
fn all_18360_jvm_output_sequences_match_by_exact_unit_digest() {
    let names = inputs("name");
    let arguments = args();
    let history = inputs("output");
    assert_eq!((arguments.len(), history.len()), (12, 51));
    let mut total = 0;
    for (i, row) in records("matrix").enumerate() {
        assert_eq!(row[1], i.to_string());
        let mut hash = Sha256::new();
        let mut count = 0;
        for arg in &arguments {
            for output in &history {
                for success in [false, true] {
                    let units = compact(
                        names[i].as_deref(),
                        arg.as_ref(),
                        output.as_deref().unwrap(),
                        success,
                    );
                    hash.update(format!("{}:", units.len()));
                    hash.update(
                        units
                            .iter()
                            .flat_map(|u| u.to_be_bytes())
                            .collect::<Vec<_>>(),
                    );
                    count += 1;
                }
            }
        }
        assert_eq!(count.to_string(), row[2]);
        assert_eq!(format!("{:x}", hash.finalize()), row[3], "name {i}");
        total += count;
    }
    assert_eq!(total, 18_360);
}

#[test]
fn explicit_rows_match_jvm_for_shortcuts_path_hints_headers_and_mixed_line_breaks() {
    let names = inputs("name");
    let arguments = args();
    let history = inputs("output");
    assert_eq!(records("exact").count(), 41);
    for row in records("exact") {
        let i = |n: usize| row[n].parse::<usize>().unwrap();
        let output = compact(
            names[i(1)].as_deref(),
            arguments[i(2)].as_ref(),
            history[i(3)].as_deref().unwrap(),
            row[4].parse().unwrap(),
        );
        let expected: Vec<_> = row[5]
            .as_bytes()
            .chunks_exact(4)
            .map(|hex| u16::from_str_radix(std::str::from_utf8(hex).unwrap(), 16).unwrap())
            .collect();
        assert_eq!(expected.len() * 4, row[5].len());
        assert!(
            output == expected,
            "name {}, args {}, input {}, success {}",
            i(1),
            i(2),
            i(3),
            row[4]
        );
    }
}

#[test]
fn utf16_prefixes_keep_split_surrogate_and_exact_legacy_suffix() {
    for (name, limit, tail) in [
        ("read", 600, ""),
        ("write", 160, "…[文件操作结果已压缩]"),
        ("edit", 160, "…[文件操作结果已压缩]"),
        ("process", 300, ""),
        ("base", 500, ""),
        ("download", 500, ""),
        ("unknown", 180, "... [已自动压缩]"),
    ] {
        let mut input = "a".repeat(limit - 1);
        let mut expected: Vec<_> = format!("【历史执行结果·状态:失败】\n{input}")
            .encode_utf16()
            .collect();
        input.push('😀');
        expected.push(0xd83d);
        expected.extend(tail.encode_utf16());
        let output = compact(Some(name), None, &input, false);
        assert!(output == expected, "family {name}");
        assert!(String::from_utf16(&output).is_err());
    }
}

#[test]
fn paths_are_untrusted_scalar_text_only_on_the_long_read_branch() {
    let long = "x\n".repeat(12);
    let hint = |s: &str| text(compact(Some("read"), Some(&object(s)), &long, true));
    assert!(hint(r#"{"path":false}"#).contains("（文件: false）"));
    assert!(hint(r#"{"path":1.20e+03}"#).contains("（文件: 1.20e+03）"));
    assert!(hint(r#"{"path":""}"#).contains("（文件: ）"));
    assert!(
        hint(r#"{"path":"\f\b\r\t\/\n\ud83d\ude00"}"#).contains("（文件: \u{0c}\u{08}\r\t/\n😀）")
    );
    for args in ["{}", r#"{"path":{}}"#, r#"{"path":null}"#, r#"{"path":[]}"#] {
        assert!(!hint(args).contains("（文件: "));
    }
    let arg = object(r#"{"path":"fixture:untrusted"}"#);
    for (name, input) in [("read", "short"), ("process", &long), ("download", &long)] {
        let body = text(compact(Some(name), Some(&arg), input, true));
        assert!(!body.contains("fixture:untrusted"));
    }
}

#[test]
fn trailing_empty_line_can_trigger_reformatting_but_short_output_keeps_delimiters() {
    let short = "1\r\n2\r3\n4\r\n5\n6";
    let long = format!("{short}\r");
    assert_eq!(
        text(compact(None, None, short, true)),
        format!("【历史执行结果·状态:成功】\n{short}... [已自动压缩]")
    );
    assert_eq!(
        text(compact(None, None, &long, true)),
        "【历史执行结果·状态:成功】\n1\n2\n3\n... [历史工具输出已压缩，已略去 2 行日志] ...\n6\n"
    );
    let huge = "x".repeat(5000);
    let retained = format!("{huge}{}", "\n".repeat(12));
    let body = text(compact(Some("read"), None, &retained, true));
    assert!(body.contains(&huge)); // not a hard length bound
}

#[test]
fn legacy_long_output_regression_and_short_mutation_header() {
    let sample = (1..=10)
        .map(|i| format!("line-{i}"))
        .collect::<Vec<_>>()
        .join("\n");
    let result = text(compact(None, None, &sample, true));
    assert!(result.contains("line-1\n") && result.ends_with("line-10"));
    assert!(result.contains("已略去 5 行"));
    assert_eq!(
        text(compact(Some("edit"), None, "", false)),
        "【历史执行结果·状态:失败】\n…[文件操作结果已压缩]"
    );
}
