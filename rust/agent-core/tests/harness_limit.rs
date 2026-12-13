use sha2::{Digest, Sha256};
use tianxuan_agent_core::{
    context::{
        giant::truncate_projected_v0460,
        limit::{enforce_projected_v0460, enforce_request_byte_budget_v0460 as enforce},
        stale::{project_for_usage_v0460, tool_call_details_v0460, ToolCallDetails},
    },
    message::*,
    tool::Tool,
};

fn call(id: &str, time: i64, tool: Tool, args: &str, raw: Option<&str>) -> HarnessMessage {
    ToolCall {
        raw_tool_name: raw.map(str::to_owned),
        ..ToolCall::new(
            id.into(),
            time,
            tool,
            ToolArguments::from_kotlin_object(args.into()).unwrap(),
        )
    }
    .into()
}
fn result(id: &str, time: i64, issuer: &str, success: bool, output: String) -> HarnessMessage {
    ToolResult::new(id.into(), time, issuer.into(), success, output).into()
}
fn user(id: &str, time: i64, text: &str, image_urls: Vec<String>) -> HarnessMessage {
    UserMessage {
        image_urls,
        ..UserMessage::new(id.into(), time, text.into())
    }
    .into()
}
fn samples() -> Vec<HarnessMessage> {
    vec![
        user("u", 0, "q", vec![]),
        call("c", 1, Tool::Read, r#"{"path":"fixture:value"}"#, None),
        result("small", 2, "c", true, "x".repeat(7500)),
        result("edge", 3, "c", true, "x".repeat(7501)),
        result("edge2", 4, "c", true, "x".repeat(7580)),
        result("near", 5, "c", true, "x".repeat(7581)),
        result("r1", 6, "c", true, "x".repeat(9000)),
        result("r2", 7, "c", false, "y".repeat(9000)),
        result("r3", 8, "missing", true, "中".repeat(8800)),
        result("r4\"\n", 9, "c", false, format!("a{}b", "😀".repeat(4999))),
        user("u1", 10, "u1", vec!["x".repeat(11000), "中".into()]),
        user("u2", 11, "u2", vec!["y".repeat(9000)]),
        AssistantText::new("a".into(), 12, "w".repeat(12000)).into(),
        call(
            "c",
            13,
            Tool::Mcp,
            r#"{"command":"fixture:other"}"#,
            Some(" raw "),
        ),
        result("r5", 14, "c", true, "q\n".repeat(12000)),
        user("tiny", 15, "", vec!["x".into()]),
        result(
            &format!("long-id-{}", "i".repeat(1800)),
            16,
            "c",
            true,
            "x".repeat(9100),
        ),
        result("r6", 17, "c", true, "z".repeat(13000)),
        result("empty", 18, "missing", true, String::new()),
        user("giant", 19, &"😀".repeat(3450), vec!["y".repeat(11000)]),
        call("c", 20, Tool::Base, "{}", None),
    ]
}
fn select(ids: &[usize]) -> Vec<HarnessMessage> {
    let sample = samples();
    ids.iter().map(|&i| sample[i].clone()).collect()
}

#[test]
fn all_348_jvm_cases_match_size_reuse_changed_offsets_and_exact_bodies() {
    let sample = samples();
    let (mut count, mut altered, mut over) = (0, 0, 0);
    for line in include_str!("fixtures/harness-limit.tsv")
        .lines()
        .filter(|r| r.starts_with("row\t"))
    {
        let r: Vec<_> = line.split('\t').collect();
        let input: Vec<_> = r[2]
            .split(',')
            .filter(|&id| id != "-")
            .map(|id| sample[id.parse::<usize>().unwrap()].clone())
            .collect();
        let mode = r[3];
        let limit: i32 = r[4].parse().unwrap();
        let prior = project_for_usage_v0460(&input, mode != "raw");
        let view = truncate_projected_v0460(prior, if mode == "both" { 2300 } else { 0 }).unwrap();
        let plan = enforce_projected_v0460(&view, &tool_call_details_v0460(&input), limit);
        assert_eq!(plan.limit, limit);
        if limit <= 0 || input.is_empty() {
            assert_eq!(plan.initial, None);
            assert_eq!(plan.final_size, None);
        } else {
            let before = plan.initial.unwrap();
            let after = plan.final_size.unwrap();
            assert_eq!(before.bytes.to_string(), r[5]);
            assert_eq!(after.bytes.to_string(), r[8], "case {} limit {limit}", r[1]);
            assert!(!before.arithmetic_wrapped && !after.arithmetic_wrapped);
            over += usize::from(after.bytes > limit);
        }
        assert_eq!(plan.is_unchanged(), r[6].parse::<bool>().unwrap());
        let mut digest = Sha256::new();
        let mut edits = vec![];
        for (index, edit) in plan.changes() {
            assert_eq!(
                edit.images_omitted,
                matches!(input[index], HarnessMessage::UserMessage(_))
            );
            edits.push(format!("{index}:{}", edit.body.len()));
            digest.update(format!("{}:", edit.body.len()));
            digest.update(
                edit.body
                    .iter()
                    .flat_map(|u| u.to_be_bytes())
                    .collect::<Vec<_>>(),
            );
        }
        let changed = if edits.is_empty() {
            "-".to_owned()
        } else {
            edits.join(",")
        };
        assert_eq!(changed, r[7], "case {} limit {limit}", r[1]);
        assert_eq!(
            format!("{:x}", digest.finalize()),
            r[9],
            "case {} limit {limit}",
            r[1]
        );
        altered += usize::from(!plan.is_unchanged());
        count += 1;
    }
    assert_eq!((count, altered, over), (348, 136, 126));
}

#[test]
fn length_threshold_and_first_non_decreasing_candidate_stop_the_whole_text_loop() {
    assert_eq!(enforce(&select(&[0, 1, 2]), 1).stalled_at, None);
    for item in [3, 4, 5] {
        let plan = enforce(&select(&[0, 1, item]), 1);
        assert!(plan.is_unchanged());
        assert_eq!(plan.stalled_at, Some(2));
    }
    let prevented = enforce(&select(&[1, 6, 16]), 1);
    assert!(prevented.is_unchanged());
    assert_eq!(prevented.stalled_at, Some(2));
    assert!(!enforce(&select(&[1, 6]), 1).is_unchanged());
    let fallback = enforce(&select(&[1, 6, 16, 10]), 1);
    assert_eq!(fallback.stalled_at, Some(2));
    assert_eq!(fallback.image_groups_omitted, 1);
}

#[test]
fn first_longest_wins_by_utf16_length_not_bytes_and_rows_can_be_reconsidered() {
    let plan = enforce(&select(&[0, 1, 6, 7]), 17200);
    assert_eq!(plan.changes().map(|(i, _)| i).collect::<Vec<_>>(), [2]);
    assert_eq!(plan.shortened, 1);
    let again = enforce(&select(&[0, 1, 6, 7]), 1);
    assert_eq!(again.shortened, 4);
    assert_eq!(again.stalled_at, Some(2));
    let mixed = select(&[1, 6, 8]);
    let limit = enforce(&mixed, 1).initial.unwrap().bytes - 1;
    let by_length = enforce(&mixed, limit);
    assert!(by_length.change_at(1).is_some());
    assert!(by_length.change_at(2).is_none());
}

#[test]
fn images_fall_back_oldest_first_even_if_the_notice_increases_bytes() {
    let plan = enforce(&select(&[10, 11]), 12000);
    assert_eq!(plan.image_groups_omitted, 1);
    assert!(plan.change_at(0).unwrap().images_omitted);
    assert!(plan.change_at(1).is_none());
    let small = enforce(&select(&[0, 15]), 1);
    assert_eq!(
        (
            small.initial.unwrap().bytes,
            small.final_size.unwrap().bytes
        ),
        (130, 230)
    );
    assert!(enforce(&select(&[12]), 1).is_unchanged()); // not a ToolResult
}

#[test]
fn explicit_details_and_raw_names_only_affect_inert_hints() {
    let input = select(&[1, 6, 13]);
    let before = input.clone();
    let max = enforce(&input, 1).initial.unwrap().bytes - 1;
    let plan = enforce(&input, max);
    let body = String::from_utf16(&plan.change_at(1).unwrap().body).unwrap();
    assert!(body.starts_with("【当前轮执行结果·状态:成功】工具: raw  对象:fixture:other\n"));
    assert!(body.ends_with("history_read(message_id=\"r1\") 回读]"));
    let prior = truncate_projected_v0460(project_for_usage_v0460(&input, false), 0).unwrap();
    let none = enforce_projected_v0460(&prior, &ToolCallDetails::new(), max);
    let plain = String::from_utf16(&none.change_at(1).unwrap().body).unwrap();
    assert!(plain.starts_with("【当前轮执行结果·状态:成功】\n"));
    assert!(input == before);
}

#[test]
fn head_and_tail_can_split_emoji_and_message_id_is_not_interpreted() {
    let input = select(&[1, 9]);
    let max = enforce(&input, 1).initial.unwrap().bytes - 1;
    let plan = enforce(&input, max);
    let body = &plan.change_at(1).unwrap().body;
    assert!(String::from_utf16(body).is_err());
    let end: Vec<_> = "history_read(message_id=\"r4\"\n\") 回读]"
        .encode_utf16()
        .collect();
    assert!(body.ends_with(&end));
}

#[test]
fn three_original_byte_budget_regressions_are_repeated_without_loading_resources() {
    let huge = vec![
        user("u1", 1, "请排查", vec![]),
        call("c1", 2, Tool::Base, "{}", None),
        result("r1", 3, "c1", true, "错误日志\n".repeat(80000)),
    ];
    let plan = enforce(&huge, 32000);
    assert!(plan.initial.unwrap().bytes > 200000);
    assert!(plan.final_size.unwrap().bytes <= 32000);
    let body = String::from_utf16(&plan.change_at(2).unwrap().body).unwrap();
    assert!(body.contains("请求体体积限制") && body.contains("history_read(message_id=\"r1\")"));
    let image = vec![
        user(
            "u1",
            1,
            "看图",
            vec![format!("data:image/png;base64,{}", "A".repeat(80000))],
        ),
        AssistantText::new("a1".into(), 2, "ok".into()).into(),
    ];
    let fitted = enforce(&image, 8000);
    assert!(fitted.change_at(0).unwrap().images_omitted);
    assert!(fitted.final_size.unwrap().bytes <= 8000);
    let small = vec![
        user("u1", 1, "hello", vec![]),
        AssistantText::new("a1".into(), 2, "hi".into()).into(),
    ];
    assert!(enforce(&small, 64000).is_unchanged());
}
