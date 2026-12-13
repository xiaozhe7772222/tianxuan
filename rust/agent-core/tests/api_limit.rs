use sha2::{Digest, Sha256};
use tianxuan_agent_core::{
    context::{
        api_limit::shrink_api_messages_to_byte_budget_v0460 as shrink,
        bytes::estimate_api_payload_bytes_v0460,
    },
    transcript::{ApiFunctionCall, ApiMessage, ApiToolCall},
};

const FIXTURE: &str = include_str!("fixtures/api-limit.tsv");
type Spec = (
    String,
    Option<String>,
    usize,
    Vec<usize>,
    usize,
    usize,
    bool,
);

fn sample() -> Vec<ApiMessage> {
    FIXTURE
        .lines()
        .filter(|s| s.starts_with("sample\t"))
        .enumerate()
        .map(|(i, line)| {
            let row: Vec<_> = line.split('\t').collect();
            assert_eq!(i.to_string(), row[1]);
            let (role, pattern, n, images, reasoning, arguments, wrap): Spec =
                serde_json::from_str(row[2]).unwrap();
            let content = pattern.map(|s| s.repeat(n));
            ApiMessage {
                role,
                content: if wrap {
                    Some(format!("a{}b", content.unwrap()))
                } else {
                    content
                },
                reasoning_content: (reasoning > 0).then(|| "r".repeat(reasoning)),
                tool_calls: (arguments > 0).then(|| {
                    vec![ApiToolCall {
                        id: "id".into(),
                        r#type: "opaque".into(),
                        function: ApiFunctionCall {
                            name: "label".into(),
                            arguments: "q".repeat(arguments),
                        },
                    }]
                }),
                tool_call_id: Some(format!("row-{i}")),
                image_urls: images
                    .into_iter()
                    .map(|length| "x".repeat(length))
                    .collect(),
            }
        })
        .collect()
}

fn select(ids: &[usize]) -> Vec<ApiMessage> {
    let all = sample();
    ids.iter().map(|&i| all[i].clone()).collect()
}

#[test]
fn all_392_jvm_cases_verify_reuse_offsets_content_units_image_counts_and_size() {
    let sample = sample();
    assert_eq!(sample.len(), 22);
    let (mut cases, mut altered, mut residual, mut empty_residual) = (0, 0, 0, 0);
    for line in FIXTURE.lines().filter(|s| s.starts_with("row\t")) {
        let r: Vec<_> = line.split('\t').collect();
        let rows: Vec<_> = r[2]
            .split(',')
            .filter(|&id| id != "-")
            .map(|id| sample[id.parse::<usize>().unwrap()].clone())
            .collect();
        let before = rows.clone();
        let limit: i32 = r[3].parse().unwrap();
        let plan = shrink(&rows, limit);
        assert_eq!(plan.limit, limit);
        assert_eq!(plan.is_unchanged(), r[5].parse::<bool>().unwrap());
        assert!(rows == before);
        if rows.is_empty() || limit <= 0 {
            assert_eq!(plan.initial, None);
            assert_eq!(plan.final_size, None);
            // The oracle measures every output separately, including the
            // 64-byte framing of an empty list. The actual reduction skips it.
            let unmodified = estimate_api_payload_bytes_v0460(&rows).bytes;
            assert_eq!(unmodified.to_string(), r[4]);
            assert_eq!(unmodified.to_string(), r[7]);
            empty_residual += usize::from(limit > 0 && unmodified > limit);
        } else {
            let size = plan.final_size.unwrap();
            assert_eq!(plan.initial.unwrap().bytes.to_string(), r[4]);
            assert_eq!(size.bytes.to_string(), r[7], "case {} limit {limit}", r[1]);
            assert!(!size.arithmetic_wrapped);
            residual += usize::from(size.bytes > limit);
        }
        let mut hash = Sha256::new();
        let mut changes = vec![];
        for (index, edit) in plan.changes() {
            let count = if edit.images_omitted {
                0
            } else {
                rows[index].image_urls.len()
            };
            changes.push(format!("{index}:{}:{count}", edit.body.len()));
            hash.update(format!("{}:", edit.body.len()));
            hash.update(
                edit.body
                    .iter()
                    .flat_map(|u| u.to_be_bytes())
                    .collect::<Vec<_>>(),
            );
        }
        let description = if changes.is_empty() {
            "-".to_owned()
        } else {
            changes.join(",")
        };
        assert_eq!(description, r[6], "case {} limit {limit}", r[1]);
        assert_eq!(
            format!("{:x}", hash.finalize()),
            r[8],
            "case {} limit {limit}",
            r[1]
        );
        cases += 1;
        altered += usize::from(!plan.is_unchanged());
    }
    assert_eq!(
        (cases, altered, residual, empty_residual),
        (392, 150, 135, 2)
    );
}

#[test]
fn system_match_is_exact_and_only_exempts_text_not_image_fallback() {
    assert!(shrink(&select(&[0]), 1).is_unchanged());
    for index in [1, 2, 21] {
        assert_eq!(shrink(&select(&[index]), 1).shortened, 1);
    }
    let original = select(&[18]);
    let plan = shrink(&original, 1);
    assert_eq!(plan.shortened, 0);
    let edit = plan.change_at(0).unwrap();
    assert!(edit.images_omitted);
    let text = String::from_utf16(&edit.body).unwrap();
    assert!(text.starts_with(original[0].content.as_deref().unwrap()));
    assert!(text.ends_with("1 张图片因请求体体积限制已从模型上下文省略 ……]"));
}

#[test]
fn null_content_becomes_a_notice_and_omitting_a_tiny_reference_can_increase_cost() {
    let input = select(&[19]);
    let plan = shrink(&input, 1);
    assert_eq!(
        (plan.initial.unwrap().bytes, plan.final_size.unwrap().bytes),
        (129, 210)
    );
    let text = String::from_utf16(&plan.change_at(0).unwrap().body).unwrap();
    assert!(text.starts_with("\n\n[…… 1 张图片"));
    assert!(input[0].content.is_none());
}

#[test]
fn first_maximum_and_strict_7580_boundary_match_original() {
    let none = shrink(&select(&[3]), 1);
    assert_eq!(none.stalled_at, None);
    for index in [4, 5] {
        let stuck = shrink(&select(&[index]), 1);
        assert_eq!(stuck.stalled_at, Some(0));
        assert!(stuck.is_unchanged());
    }
    assert_eq!(shrink(&select(&[6]), 1).shortened, 1);
    for ids in [[7, 8], [8, 7]] {
        let plan = shrink(&select(&ids), 17200);
        assert_eq!(plan.changes().map(|(i, _)| i).collect::<Vec<_>>(), [0]);
        assert_eq!(plan.final_size.unwrap().bytes, 16751);
    }
}

#[test]
fn image_pass_appends_to_already_shortened_content_and_keeps_local_fields() {
    let input = select(&[14]);
    let original = input.clone();
    let plan = shrink(&input, 1);
    assert_eq!((plan.shortened, plan.image_groups_omitted), (1, 1));
    let text = String::from_utf16(&plan.change_at(0).unwrap().body).unwrap();
    assert!(text.contains("已省略 6500 字符"));
    assert!(text.ends_with("1 张图片因请求体体积限制已从模型上下文省略 ……]"));
    assert!(!text.contains("history_read"));
    assert!(input == original);
    assert_eq!(plan.final_size.unwrap().bytes, 11848);
    let first = shrink(&select(&[12, 11, 13]), 17200);
    assert_eq!(first.image_groups_omitted, 1);
    assert!(first.change_at(0).unwrap().images_omitted);
}

#[test]
fn large_reasoning_or_arguments_alone_remain_over_limit_and_invalid_units_survive() {
    for i in [15, 16] {
        let plan = shrink(&select(&[i]), 1);
        assert!(plan.is_unchanged());
        assert!(plan.final_size.unwrap().bytes > 1);
    }
    let plan = shrink(&select(&[10]), 1);
    assert!(String::from_utf16(&plan.change_at(0).unwrap().body).is_err());
}

#[test]
fn projection_is_not_a_limit_on_the_whole_envelope() {
    let projected = select(&[17]);
    let plan = shrink(&projected, 180);
    assert!(plan.is_unchanged());
    assert_eq!(plan.final_size.unwrap().bytes, 139);
    let complete = select(&[0, 17]);
    assert!(estimate_api_payload_bytes_v0460(&complete).bytes > 180);
    assert_eq!(shrink(&[], 1).initial, None);
    assert_eq!(shrink(&complete, 0).initial, None);
}
