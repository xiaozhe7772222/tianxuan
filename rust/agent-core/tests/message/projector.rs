use super::{
    fields, object, projected, AssistantText, CapabilityEvent, HarnessMessage, Kind,
    ModelSwitchEvent, SkillSuggestion, Tool, ToolCall, ToolResult, UserMessage,
};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use tianxuan_agent_core::message::projector::{
    project_v0460, Omission, Origin, Projection, ToolCallMode,
};

const CASES: &str = include_str!("../fixtures/projector.tsv");
type Suffixes = HashMap<String, String>;

fn mode(name: &str) -> ToolCallMode {
    match name {
        "NATIVE" => ToolCallMode::Native,
        "JSON_TEXT" => ToolCallMode::JsonText,
        "DISABLED" => ToolCallMode::Disabled,
        _ => panic!("unknown fixture mode"),
    }
}

fn fixtures() -> (Vec<HarnessMessage>, Suffixes) {
    let mut rows = vec![];
    for token in CASES
        .lines()
        .filter_map(|line| line.strip_prefix("token\t"))
    {
        let mut cols = token.split('\t');
        assert_eq!(cols.next().unwrap().parse::<usize>().unwrap(), rows.len());
        let tag = cols.next().unwrap();
        let raw = cols.next().unwrap();
        let row: Value = serde_json::from_str(raw).unwrap();
        let string = |i: usize| row[i].as_str().unwrap().to_owned();
        let optional = |i: usize| row[i].as_str().map(str::to_owned);
        let id = string(0);
        let time = row[1].as_i64().unwrap();
        let m: HarnessMessage = match tag {
            "user" => {
                let mut value = UserMessage::new(id, time, string(2));
                value.image_urls = serde_json::from_value(row[3].clone()).unwrap();
                value.into()
            }
            "assistant" => {
                let mut value = AssistantText::new(id, time, string(2));
                value.reasoning = optional(3);
                value.into()
            }
            "tool_call" => {
                let tool = Tool::ALL
                    .into_iter()
                    .find(|t| t.source_name() == row[2])
                    .unwrap();
                let mut value = ToolCall::new(id, time, tool, object(&string(3)));
                value.reasoning = optional(4);
                value.raw_tool_name = optional(5);
                value.into()
            }
            "tool_result" => {
                let mut value =
                    ToolResult::new(id, time, string(2), row[3].as_bool().unwrap(), string(4));
                value.awaiting_approval = row[6].as_bool().unwrap();
                value.approval_request_id = optional(7);
                value.approval_deferred = row[8].as_bool().unwrap();
                value.image_data_url = optional(11);
                value.into()
            }
            "skill_suggestion" => {
                SkillSuggestion::new(id, time, string(2), string(3), string(4), string(5)).into()
            }
            "capability_event" => CapabilityEvent::new(id, time, Kind::Mcp, string(3)).into(),
            "model_switch" => ModelSwitchEvent::new(
                id,
                time,
                string(3),
                i32::try_from(row[5].as_i64().unwrap()).unwrap(),
            )
            .into(),
            _ => panic!("unknown input variant"),
        };
        assert_eq!(m.serial_type(), tag);
        assert_eq!(fields(&m).to_string(), raw);
        rows.push(m);
    }
    assert_eq!(rows.len(), 22);
    let suffixes = CASES
        .lines()
        .find_map(|line| line.strip_prefix("suffixes\t"))
        .unwrap();
    let pairs: Vec<(String, String)> = serde_json::from_str(suffixes).unwrap();
    (rows, pairs.into_iter().collect())
}

fn input(tokens: &[HarnessMessage], indices: &[usize]) -> Vec<HarnessMessage> {
    indices.iter().map(|&i| tokens[i].clone()).collect()
}

fn encode(report: &Projection) -> String {
    Value::Array(
        report
            .rows()
            .iter()
            .map(|r| projected(r.message()))
            .collect(),
    )
    .to_string()
}

fn check_provenance(source: &[HarnessMessage], report: &Projection) {
    let mut origins = vec![0; source.len()];
    for reason in report.omissions() {
        let index = match *reason {
            Omission::UiOnly { input } => {
                assert!(source[input].ui_only());
                input
            }
            Omission::UnansweredCall { input } => {
                assert!(matches!(source[input], HarnessMessage::ToolCall(_)));
                input
            }
        };
        origins[index] += 1;
    }
    for row in report.rows() {
        let role = row.message().role.as_str();
        match row.origin() {
            Origin::User { input, .. } => {
                assert_eq!(role, "user");
                assert!(matches!(source[*input], HarnessMessage::UserMessage(_)));
                origins[*input] += 1;
            }
            Origin::Assistant {
                text_from,
                calls_from,
                reasoning_from,
            } => {
                assert_eq!(role, "assistant");
                if let Some(index) = text_from {
                    assert!(matches!(source[*index], HarnessMessage::AssistantText(_)));
                    origins[*index] += 1;
                }
                for &index in calls_from {
                    assert!(matches!(source[index], HarnessMessage::ToolCall(_)));
                    origins[index] += 1;
                }
                assert_eq!(
                    reasoning_from.is_some(),
                    row.message().reasoning_content.is_some()
                );
                assert_eq!(
                    calls_from.len(),
                    row.message()
                        .tool_calls
                        .as_deref()
                        .unwrap_or_default()
                        .len()
                );
            }
            Origin::EncodedCall { input } => {
                assert_eq!(role, "assistant");
                assert!(matches!(source[*input], HarnessMessage::ToolCall(_)));
                origins[*input] += 1;
            }
            Origin::ToolResult { input, as_text, .. } => {
                assert_eq!(role, if *as_text { "user" } else { "tool" });
                assert!(matches!(source[*input], HarnessMessage::ToolResult(_)));
                origins[*input] += 1;
            }
            Origin::ToolImage { input } => {
                assert_eq!(role, "user");
                assert_eq!(row.message().image_urls.len(), 1);
                assert!(matches!(source[*input], HarnessMessage::ToolResult(_)));
            }
        }
    }
    assert!(origins.iter().all(|&n| n == 1));
}

#[test]
fn all_seventy_two_jvm_examples_match_with_position_only_provenance() {
    let (tokens, suffixes) = fixtures();
    let mut count = 0;
    for row in CASES
        .lines()
        .filter_map(|line| line.strip_prefix("example\t"))
    {
        let mut cols = row.split('\t');
        let mode = mode(cols.next().unwrap());
        let vision = cols.next().unwrap().parse::<bool>().unwrap();
        let sequence: Vec<_> = cols
            .next()
            .unwrap()
            .split(',')
            .map(|i| i.parse().unwrap())
            .collect();
        let source = input(&tokens, &sequence);
        let report = project_v0460(&source, mode, vision, &suffixes);
        let output = encode(&report);
        assert_eq!(output, cols.next().unwrap());
        assert!(!output.contains("private-"));
        assert!(cols.next().is_none());
        check_provenance(&source, &report);
        count += 1;
    }
    assert_eq!(count, 72);
}

#[test]
fn all_six_mode_and_vision_combinations_match_the_complete_bounded_jvm_matrix() {
    let (tokens, suffixes) = fixtures();
    let mut covered = 0;
    let mut unique = HashSet::new();
    for row in CASES
        .lines()
        .filter_map(|line| line.strip_prefix("matrix\t"))
    {
        let mut cols = row.split('\t');
        let mode_name = cols.next().unwrap();
        let mode = mode(mode_name);
        let vision = cols.next().unwrap().parse::<bool>().unwrap();
        let len = cols.next().unwrap().parse::<u32>().unwrap();
        assert!(len <= 4);
        assert!(unique.insert((mode_name, vision, len)));
        let count = 10usize.pow(len);
        assert_eq!(cols.next().unwrap().parse::<usize>().unwrap(), count);
        let mut digest = Sha256::new();
        for ordinal in 0..count {
            let source: Vec<_> = (0..len)
                .rev()
                .map(|p| tokens[ordinal / 10usize.pow(p) % 10].clone())
                .collect();
            let report = project_v0460(&source, mode, vision, &suffixes);
            check_provenance(&source, &report);
            digest.update(encode(&report));
            digest.update(b"\n");
        }
        assert_eq!(
            format!("{:x}", digest.finalize()),
            cols.next().unwrap(),
            "{mode_name} {vision} {len}"
        );
        assert!(cols.next().is_none());
        covered += count;
    }
    assert_eq!((covered, unique.len()), (66666, 30));
}

#[test]
fn omitted_ui_messages_still_break_groups_and_suffixes_are_user_only() {
    let (tokens, suffixes) = fixtures();
    let source = input(&tokens, &[0, 1, 8, 3, 6, 12, 10, 11, 16]);
    let report = project_v0460(&source, ToolCallMode::Native, false, &suffixes);
    assert_eq!(
        report.omissions(),
        [
            Omission::UiOnly { input: 2 },
            Omission::UiOnly { input: 6 },
            Omission::UiOnly { input: 7 }
        ]
    );
    let rows = report.rows();
    assert_eq!(rows.len(), 6);
    assert_eq!(
        rows[0].origin(),
        &Origin::User {
            input: 0,
            recalled: true,
            images_suppressed: true
        }
    );
    assert_eq!(
        rows[0].message().content.as_deref(),
        Some("question\n\n \n召回🌙 ")
    );
    assert_eq!(
        rows[1].origin(),
        &Origin::Assistant {
            text_from: Some(1),
            calls_from: vec![],
            reasoning_from: None
        }
    );
    assert_eq!(
        rows[2].origin(),
        &Origin::Assistant {
            text_from: None,
            calls_from: vec![3],
            reasoning_from: Some(3)
        }
    );
    assert_eq!(rows[4].message().content.as_deref(), Some("blank suffix"));
    assert_eq!(rows[5].message().content.as_deref(), Some(""));
    assert!(!encode(&report).contains("private-"));
}

#[test]
fn unanswered_and_empty_reasoning_keep_the_exact_legacy_precedence() {
    let (tokens, suffixes) = fixtures();
    for (ids, expected, index) in [
        (vec![2, 15, 4, 7], Some("unanswered-reason"), Some(1)),
        (vec![15, 4, 7], Some("r-b"), Some(1)),
        (vec![17, 4, 7], Some(""), Some(0)),
        (vec![2, 15, 15], None, None),
    ] {
        let history = input(&tokens, &ids);
        let report = project_v0460(&history, ToolCallMode::Native, false, &suffixes);
        let row = &report.rows()[0];
        assert_eq!(row.message().reasoning_content.as_deref(), expected);
        let Origin::Assistant { reasoning_from, .. } = row.origin() else {
            panic!()
        };
        assert_eq!(*reasoning_from, index);
    }
}

#[test]
fn json_tool_output_and_image_user_roles_do_not_gain_a_user_origin() {
    let (tokens, suffixes) = fixtures();
    let history = input(&tokens, &[6, 3, 6, 5, 6, 9]);
    let report = project_v0460(&history, ToolCallMode::JsonText, true, &suffixes);
    let rows = report.rows();
    for (output, source, name_index) in [(0, 0, 3), (3, 2, 1), (6, 4, 3)] {
        assert_eq!(
            rows[output].origin(),
            &Origin::ToolResult {
                input: source,
                as_text: true,
                name_from: Some(name_index)
            }
        );
        assert_eq!(
            rows[output + 1].origin(),
            &Origin::ToolImage { input: source }
        );
    }
    assert_eq!(
        rows[8].origin(),
        &Origin::ToolResult {
            input: 5,
            as_text: true,
            name_from: None
        }
    );
    assert!(rows[8]
        .message()
        .content
        .as_deref()
        .unwrap()
        .contains("工具 工具 执行结果·失败"));
    assert!(rows
        .iter()
        .all(|r| !matches!(r.origin(), Origin::User { .. })));
}

#[test]
fn vision_requires_non_null_payload_success_and_enabled_but_not_a_nonempty_string() {
    let (tokens, suffixes) = fixtures();
    let history = input(&tokens, &[6, 7, 13, 20]);
    for mode in [
        ToolCallMode::Native,
        ToolCallMode::Disabled,
        ToolCallMode::JsonText,
    ] {
        for vision in [false, true] {
            let report = project_v0460(&history, mode, vision, &suffixes);
            let images: Vec<_> = report
                .rows()
                .iter()
                .flat_map(|r| &r.message().image_urls)
                .map(String::as_str)
                .collect();
            if vision {
                assert_eq!(images, ["fixture:image", ""]);
            } else {
                assert!(images.is_empty());
            }
        }
    }
}

#[test]
fn disabled_history_and_approval_flags_are_not_tool_permissions() {
    let (tokens, suffixes) = fixtures();
    let history = input(&tokens, &[3, 18, 19, 21]);
    let normal = project_v0460(&history, ToolCallMode::Native, false, &suffixes);
    let disabled = project_v0460(&history, ToolCallMode::Disabled, false, &suffixes);
    assert_eq!(encode(&normal), encode(&disabled));
    assert_eq!(disabled.rows().len(), 4);
    assert!(disabled.rows()[0].message().tool_calls.is_some());
    assert!(!encode(&disabled).contains("private-id"));
    let HarnessMessage::ToolResult(pending) = &history[1] else {
        panic!()
    };
    let HarnessMessage::ToolResult(deferred) = &history[3] else {
        panic!()
    };
    assert!(pending.awaiting_approval);
    assert!(deferred.approval_deferred);
}
