use sha2::{Digest, Sha256};
use tianxuan_agent_core::{
    context::signals::{
        collect_signals_v0460 as extract, Candidate, HistoricalRole, Position, Signals,
    },
    message::{AssistantText, HarnessMessage, SkillSuggestion, ToolResult, UserMessage},
};

fn rows(kind: &str) -> impl Iterator<Item = Vec<&'static str>> + '_ {
    include_str!("fixtures/signals.tsv")
        .lines()
        .map(|line| line.split('\t').collect::<Vec<_>>())
        .filter(move |r| r[0] == kind)
}
fn sample() -> Vec<HarnessMessage> {
    rows("sample")
        .enumerate()
        .map(|(i, r)| {
            assert_eq!(r[1], i.to_string());
            let text: String = serde_json::from_str(r[3]).unwrap();
            let id = format!("{}-{i}", r[2]);
            let time = i as i64;
            match r[2] {
                "u" => UserMessage::new(id, time, text).into(),
                "a" => AssistantText::new(id, time, text).into(),
                "r" => ToolResult::new(id, time, "none".into(), false, text).into(),
                "s" => SkillSuggestion::new(
                    id,
                    time,
                    "none".into(),
                    "local".into(),
                    "opaque".into(),
                    text,
                )
                .into(),
                _ => unreachable!(),
            }
        })
        .collect()
}
fn labels(ids: &[usize]) -> Signals {
    let all = sample();
    extract(&ids.iter().map(|&i| all[i].clone()).collect::<Vec<_>>())
}
fn mix(hash: &mut Sha256, labels: &Signals) -> String {
    let mut counts = vec![];
    for group in [&labels.constraints, &labels.decisions, &labels.files] {
        hash.update([u8::try_from(group.len()).unwrap()]);
        counts.push(group.len().to_string());
        for item in group {
            hash.update(format!("{}:", item.text.len()));
            hash.update(
                item.text
                    .iter()
                    .flat_map(|u| u.to_be_bytes())
                    .collect::<Vec<_>>(),
            );
        }
    }
    counts.join(",")
}
fn text(item: &Candidate) -> String {
    String::from_utf16(&item.text).unwrap()
}

#[test]
fn all_1111_short_jvm_histories_and_67_explicit_cases_match_exact_ordered_signals() {
    let all = sample();
    assert_eq!(all.len(), 56);
    let mut digest = Sha256::new();
    let mut count = 0;
    for len in 0..=3 {
        for ordinal in 0..10usize.pow(len) {
            let messages: Vec<_> = (0..len)
                .rev()
                .map(|p| all[ordinal / 10usize.pow(p) % 10].clone())
                .collect();
            mix(&mut digest, &extract(&messages));
            count += 1;
        }
    }
    let matrix = rows("matrix").next().unwrap();
    assert_eq!(count, 1111);
    assert_eq!(count.to_string(), matrix[1]);
    assert_eq!(format!("{:x}", digest.finalize()), matrix[2]);
    assert_eq!(rows("case").count(), 67);
    for row in rows("case") {
        let ids: Vec<usize> = row[1]
            .split(',')
            .filter(|&s| s != "-")
            .map(|n| n.parse().unwrap())
            .collect();
        let mut hash = Sha256::new();
        let counts = mix(&mut hash, &labels(&ids));
        assert_eq!(counts, row[2], "input {}", row[1]);
        assert_eq!(format!("{:x}", hash.finalize()), row[3], "input {}", row[1]);
    }
}

#[test]
fn same_text_from_two_roles_keeps_first_provenance_not_user_authority() {
    let a = labels(&[23, 24]);
    let u = labels(&[24, 23]);
    assert_eq!(a.constraints.len(), 1);
    assert_eq!(u.constraints.len(), 1);
    assert_eq!(text(&a.constraints[0]), text(&u.constraints[0]));
    assert_eq!(a.constraints[0].role, HistoricalRole::Assistant);
    assert_eq!(u.constraints[0].role, HistoricalRole::User);
    let mixed = labels(&[8, 7, 5, 6]);
    assert_eq!(mixed.constraints[0].row, 2);
    assert_eq!(mixed.constraints[0].role, HistoricalRole::Assistant);
    assert_eq!(mixed.decisions[0].position, Position::Line(1));
    assert_eq!(mixed.files[0].row, 2);
}

#[test]
fn marker_search_precedes_whitespace_normalization_and_is_not_a_word_match() {
    let loose = labels(&[4]);
    assert!(loose.constraints.is_empty()); // two spaces in "should  not"
    assert_eq!(
        loose.decisions.iter().map(text).collect::<Vec<_>>(),
        ["because", "user", "UſE"]
    );
    let folded = labels(&[2, 10]);
    assert_eq!(text(&folded.constraints[0]), "MUſT stay");
    assert_eq!(text(&folded.constraints[1]), "never skip");
    assert_eq!(text(&folded.constraints[2]), "Should not disappear");
    assert_eq!(text(&folded.constraints[3]), "must\u{a0}\u{a0}keep inner");
}

#[test]
fn ui_tool_and_assistant_binary_text_do_not_supply_candidates_but_think_tags_survive() {
    let ignored = labels(&[7, 8, 19]);
    assert!(
        ignored.constraints.is_empty() && ignored.decisions.is_empty() && ignored.files.is_empty()
    );
    let tags = labels(&[9]);
    assert_eq!(tags.constraints.len(), 1);
    let line = text(&tags.constraints[0]);
    assert!(line.starts_with("<think>never hide</think>"));
    assert!(!line.contains("data:image/"));
}

#[test]
fn distinct_precedes_the_tail_limits_and_retains_the_earliest_position() {
    let ids: Vec<_> = (26..56).chain([26, 55]).collect();
    let group = labels(&ids);
    assert_eq!(
        (
            group.constraints.len(),
            group.decisions.len(),
            group.files.len()
        ),
        (16, 16, 24)
    );
    assert_eq!(group.constraints.first().unwrap().row, 14);
    assert_eq!(group.decisions.last().unwrap().row, 29);
    assert_eq!(group.files.first().unwrap().row, 6);
    assert_eq!(group.files.last().unwrap().row, 29);
}

#[test]
fn path_matching_is_case_sensitive_greedy_and_not_a_filesystem_lookup() {
    let hints = labels(&[11]);
    assert_eq!(
        hints.files.iter().map(text).collect::<Vec<_>>(),
        ["B:/x", "D:\\file", "/workspaceSuffix"]
    );
    assert_eq!(hints.files[0].position, Position::Utf16Offset(5));
    let punctuation = labels(&[12]);
    assert_eq!(punctuation.files.len(), 7);
    let space = labels(&[13]);
    assert_eq!(space.files.len(), 1);
    assert_eq!(text(&space.files[0]), "X:/a\u{a0}b\u{85}c");
}

#[test]
fn independent_220_180_and_4000_unit_limits_keep_exact_half_surrogates() {
    let line = labels(&[14]);
    assert_eq!(line.constraints[0].text.len(), 220);
    assert_eq!(line.constraints[0].text.last(), Some(&0xd83d));
    let path = labels(&[15]);
    assert_eq!(path.files[0].text.len(), 180);
    assert_eq!(path.files[0].text.last(), Some(&0xd83d));
    let cut = labels(&[16]);
    assert_eq!(cut.files[0].text.len(), 11);
    assert_eq!(cut.files[0].position, Position::Utf16Offset(3989));
    assert_eq!(cut.files[0].text.last(), Some(&0xd83d));
    let beyond = labels(&[17, 18]);
    assert!(beyond.files.is_empty());
    assert_eq!(beyond.constraints.len(), 1);
}
