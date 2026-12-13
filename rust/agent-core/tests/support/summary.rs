// Test-only synthetic vectors exported from the isolated Kotlin declarations.
use serde_json::Value;
use tianxuan_agent_core::{message::*, tool::Tool};

pub fn samples() -> Vec<HarnessMessage> {
    include_str!("../fixtures/summary.tsv")
        .lines()
        .filter(|s| s.starts_with("sample\t"))
        .enumerate()
        .map(|(i, line)| {
            let row: Vec<_> = line.split('\t').collect();
            assert_eq!(i.to_string(), row[1]);
            let values: Value = serde_json::from_str(row[3]).unwrap();
            let text = |n: usize| values[n].as_str().unwrap().to_owned();
            let (id, time) = (text(0), values[1].as_i64().unwrap());
            let m: HarnessMessage = match row[2] {
                "user" => UserMessage::new(id, time, text(2)).into(),
                "assistant" => AssistantText::new(id, time, text(2)).into(),
                "skill_suggestion" => {
                    SkillSuggestion::new(id, time, text(2), text(3), text(4), text(5)).into()
                }
                "tool_call" => ToolCall {
                    raw_tool_name: values[5].as_str().map(str::to_owned),
                    ..ToolCall::new(
                        id,
                        time,
                        Tool::ALL
                            .into_iter()
                            .find(|tool| tool.source_name() == values[2])
                            .unwrap(),
                        ToolArguments::from_kotlin_object(text(3)).unwrap(),
                    )
                }
                .into(),
                "tool_result" => {
                    ToolResult::new(id, time, text(2), values[3].as_bool().unwrap(), text(4)).into()
                }
                _ => unreachable!(),
            };
            assert_eq!(m.serial_type(), row[2]);
            m
        })
        .collect()
}

pub fn select(sample: &[HarnessMessage], ids: &[usize]) -> Vec<HarnessMessage> {
    ids.iter().map(|&index| sample[index].clone()).collect()
}
