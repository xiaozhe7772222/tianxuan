// Parser only for the isolated synthetic Kotlin fixture. No persistence.
use serde_json::Value;
use tianxuan_agent_core::{context::stale::*, message::*, tool::Tool};

const FIXTURE: &str = include_str!("../fixtures/stale.tsv");

pub fn records(kind: &str) -> impl Iterator<Item = Vec<&'static str>> + '_ {
    FIXTURE
        .lines()
        .map(|r| r.split('\t').collect::<Vec<_>>())
        .filter(move |r| r[0] == kind)
}

pub fn corpus() -> Vec<HarnessMessage> {
    records("sample")
        .enumerate()
        .map(|(index, r)| {
            assert_eq!(index.to_string(), r[1]);
            let values: Value = serde_json::from_str(r[3]).unwrap();
            let text = |i: usize| values[i].as_str().unwrap().to_owned();
            let id = text(0);
            let time = values[1].as_i64().unwrap();
            let message: HarnessMessage = match r[2] {
                "user" => UserMessage::new(id, time, text(2)).into(),
                "assistant" => AssistantText::new(id, time, text(2)).into(),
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
                "skill_suggestion" => {
                    SkillSuggestion::new(id, time, text(2), text(3), text(4), text(5)).into()
                }
                _ => unreachable!(),
            };
            assert_eq!(message.serial_type(), r[2]);
            message
        })
        .collect()
}

pub fn select(sample: &[HarnessMessage], ids: &[usize]) -> Vec<HarnessMessage> {
    ids.iter().map(|&i| sample[i].clone()).collect()
}

pub fn project<'a>(input: &'a [HarnessMessage], mode: &str, keep: i32) -> Projection<'a> {
    if matches!(mode, "on" | "off") {
        return project_for_usage_v0460(input, mode == "on");
    }
    let path = ToolArguments::from_kotlin_object(r#"{"path":"fixture:opaque"}"#.into()).unwrap();
    let details = match mode {
        "details" => tool_call_details_v0460(input),
        "empty" => ToolCallDetails::new(),
        "explicit" => ToolCallDetails::from([("c", ("edit", &path)), ("missing", ("read", &path))]),
        _ => unreachable!(),
    };
    truncate_stale_tool_results_v0460(input, &details, keep)
}
