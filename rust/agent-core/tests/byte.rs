use serde_json::Value;
use sha2::{Digest, Sha256};
use tianxuan_agent_core::{
    context::{bytes::*, giant::truncate_projected_v0460, stale::project_for_usage_v0460},
    message::*,
    tool::Tool,
    transcript::{ApiFunctionCall, ApiMessage, ApiToolCall},
};

fn rows(kind: &str) -> impl Iterator<Item = Vec<&'static str>> + '_ {
    include_str!("fixtures/byte.tsv")
        .lines()
        .map(|s| s.split('\t').collect::<Vec<_>>())
        .filter(move |r| r[0] == kind)
}
fn object(raw: &str) -> ToolArguments {
    ToolArguments::from_kotlin_object(raw.into()).unwrap()
}

fn history() -> Vec<HarnessMessage> {
    rows("harness")
        .enumerate()
        .map(|(index, r)| {
            assert_eq!(r[1], index.to_string());
            let a: Value = serde_json::from_str(r[3]).unwrap();
            let text = |i: usize| a[i].as_str().unwrap().to_owned();
            let optional = |i: usize| a[i].as_str().map(str::to_owned);
            let id = text(0);
            let time = a[1].as_i64().unwrap();
            let row: HarnessMessage = match r[2] {
                "user" => UserMessage {
                    image_urls: serde_json::from_value(a[3].clone()).unwrap(),
                    ..UserMessage::new(id, time, text(2))
                }
                .into(),
                "assistant" => AssistantText {
                    reasoning: optional(3),
                    ..AssistantText::new(id, time, text(2))
                }
                .into(),
                "tool_call" => ToolCall {
                    reasoning: optional(4),
                    raw_tool_name: optional(5),
                    ..ToolCall::new(
                        id,
                        time,
                        Tool::ALL
                            .into_iter()
                            .find(|tool| tool.source_name() == a[2])
                            .unwrap(),
                        object(&text(3)),
                    )
                }
                .into(),
                "tool_result" => ToolResult {
                    image_data_url: optional(11),
                    ..ToolResult::new(id, time, text(2), a[3].as_bool().unwrap(), text(4))
                }
                .into(),
                "skill_suggestion" => {
                    SkillSuggestion::new(id, time, text(2), text(3), text(4), text(5)).into()
                }
                "capability_event" => CapabilityEvent::new(id, time, Kind::Skill, text(3)).into(),
                "model_switch" => {
                    ModelSwitchEvent::new(id, time, text(3), a[5].as_i64().unwrap() as i32).into()
                }
                _ => unreachable!(),
            };
            assert_eq!(row.serial_type(), r[2]);
            row
        })
        .collect()
}
fn api() -> Vec<ApiMessage> {
    rows("api")
        .enumerate()
        .map(|(i, r)| {
            assert_eq!(r[1], i.to_string());
            let a: Value = serde_json::from_str(r[2]).unwrap();
            let optional = |index: usize| a[index].as_str().map(str::to_owned);
            ApiMessage {
                role: optional(0).unwrap(),
                content: optional(1),
                reasoning_content: optional(2),
                tool_calls: a[3].as_array().map(|calls| {
                    calls
                        .iter()
                        .map(|call| ApiToolCall {
                            id: call[0].as_str().unwrap().into(),
                            r#type: call[1].as_str().unwrap().into(),
                            function: ApiFunctionCall {
                                name: call[2][0].as_str().unwrap().into(),
                                arguments: call[2][1].as_str().unwrap().into(),
                            },
                        })
                        .collect()
                }),
                tool_call_id: optional(4),
                image_urls: serde_json::from_value(a[5].clone()).unwrap(),
            }
        })
        .collect()
}

#[test]
fn all_65536_jvm_code_units_and_three_surrogate_neighborhoods_match() {
    let mut digest = Sha256::new();
    let mut count = 0;
    for unit in u16::MIN..=u16::MAX {
        for text in [
            &[unit][..],
            &[0xd83d, unit],
            &[unit, 0xde00],
            &[0xd83d, unit, 0xde00],
        ] {
            let size = json_utf16_bytes_v0460(text);
            assert!(!size.arithmetic_wrapped);
            digest.update([u8::try_from(size.bytes).unwrap()]);
            count += 1;
        }
    }
    assert_eq!(count, 262144);
    assert_eq!(
        format!("{:x}", digest.finalize()),
        rows("units").next().unwrap()[1]
    );
}

#[test]
fn explicit_scalars_distinguish_java_malformed_replacement_and_json_heuristic() {
    assert_eq!(rows("scalar").count(), 10);
    for row in rows("scalar") {
        let units: Vec<_> = row[1]
            .as_bytes()
            .chunks_exact(4)
            .map(|chunk| u16::from_str_radix(std::str::from_utf8(chunk).unwrap(), 16).unwrap())
            .collect();
        let size = json_utf16_bytes_v0460(&units);
        assert_eq!(size.bytes.to_string(), row[2]);
        if let Ok(valid) = String::from_utf16(&units) {
            assert_eq!(json_text_bytes_v0460(&valid), size);
        }
    }
    assert_eq!(json_utf16_bytes_v0460(&[0xd83d]).bytes, 1);
    assert_eq!(json_text_bytes_v0460("\0").bytes, 2);
    assert_eq!(serde_json::to_string("\0").unwrap().len() - 2, 6);
    assert_eq!(json_text_bytes_v0460("😀").bytes, 4);
}

#[test]
fn all_legacy_fields_and_per_row_framing_match_kotlin() {
    assert_eq!(
        REQUEST_BODY_HARD_LIMIT_BYTES.to_string(),
        rows("limit").next().unwrap()[1]
    );
    assert_eq!(estimate_harness_payload_bytes_v0460(&[]).bytes, 0);
    assert_eq!(estimate_api_payload_bytes_v0460(&[]).bytes, 64);
    let sample = history();
    assert_eq!(sample.len(), 11);
    for (r, row) in rows("harness").zip(&sample) {
        let size = harness_message_payload_bytes_v0460(row);
        assert_eq!(size.bytes.to_string(), r[4]);
        if row.ui_only() {
            assert_eq!(size.bytes, 64);
        }
    }
    let wire = api();
    assert_eq!(wire.len(), 9);
    for (r, row) in rows("api").zip(&wire) {
        assert_eq!(api_message_payload_bytes_v0460(row).bytes.to_string(), r[3]);
    }
}

fn subset_digest<T: Clone>(corpus: &[T], estimate: fn(&[T]) -> ByteEstimate) -> (usize, String) {
    let count = 1usize << corpus.len();
    let mut hash = Sha256::new();
    for mask in 0..count {
        let subset: Vec<_> = corpus
            .iter()
            .enumerate()
            .filter(|(i, _)| mask & (1 << i) != 0)
            .map(|(_, m)| m.clone())
            .collect();
        let size = estimate(&subset);
        assert!(!size.arithmetic_wrapped);
        hash.update(format!("{}\n", size.bytes));
    }
    (count, format!("{:x}", hash.finalize()))
}

#[test]
fn all_subsets_of_11_harness_and_9_api_rows_match_jvm() {
    let mut cases = 0;
    for r in rows("matrix") {
        let (count, digest) = match r[1] {
            "harness" => subset_digest(&history(), estimate_harness_payload_bytes_v0460),
            "api" => subset_digest(&api(), estimate_api_payload_bytes_v0460),
            _ => unreachable!(),
        };
        assert_eq!(count.to_string(), r[2]);
        assert_eq!(digest, r[3]);
        cases += count;
    }
    assert_eq!(cases, 2560);
}

#[test]
fn images_use_utf16_lengths_and_only_selected_api_fields_are_counted() {
    let mut row = ApiMessage::new("system");
    row.image_urls = vec!["中".into(), "😀".into()];
    assert_eq!(api_message_payload_bytes_v0460(&row).bytes, 67);
    row.role = "ignored".repeat(3000);
    row.tool_call_id = Some("ignored".repeat(3000));
    row.tool_calls = Some(vec![ApiToolCall {
        id: "ignored".repeat(3000),
        r#type: "ignored".repeat(3000),
        function: ApiFunctionCall {
            name: "x".into(),
            arguments: "{}".into(),
        },
    }]);
    assert_eq!(api_message_payload_bytes_v0460(&row).bytes, 134);
    row.reasoning_content = Some("\n".into());
    assert_eq!(api_message_payload_bytes_v0460(&row).bytes, 136);
}

#[test]
fn generated_image_omission_is_harness_only_and_tool_image_metadata_is_not_charged() {
    let sample = history();
    let HarnessMessage::AssistantText(assistant) = &sample[1] else {
        unreachable!()
    };
    let full = api_message_payload_bytes_v0460(&sample[1].to_api_message_v0460());
    let removed = harness_message_payload_bytes_v0460(&sample[1]);
    assert!(assistant.text.contains("data:image/"));
    assert_ne!(removed, full);
    let HarnessMessage::ToolResult(mut tool) = sample[3].clone() else {
        unreachable!()
    };
    let original = harness_message_payload_bytes_v0460(&sample[3]);
    tool.image_data_url = Some("fixture".repeat(4000));
    tool.metadata.insert("x".into(), "z".repeat(20000));
    tool.image_attachments
        .push(ToolImageRef::new("sample".into(), "fixture:opaque".into()));
    assert_eq!(original, harness_message_payload_bytes_v0460(&tool.into()));
}

#[test]
fn exact_overlay_sizes_cross_stale_and_giant_cuts_without_rebuilding_strings() {
    let mut input: Vec<HarnessMessage> = vec![
        ToolCall::new("write".into(), 1, Tool::Write, object("{}")).into(),
        ToolResult::new(
            "previous".into(),
            2,
            "write".into(),
            true,
            format!("{}😀{}", "x".repeat(159), "y".repeat(80)),
        )
        .into(),
        UserMessage {
            image_urls: vec!["fixture:中".into()],
            ..UserMessage::new("last".into(), 3, "😀".repeat(3450))
        }
        .into(),
    ];
    for i in 0..4 {
        input.push(
            ToolResult::new(
                format!("current{i}"),
                4 + i,
                "missing".into(),
                false,
                String::new(),
            )
            .into(),
        );
    }
    assert_eq!(rows("overlay").count(), 14);
    for row in rows("overlay") {
        let enabled: bool = row[1].parse().unwrap();
        let limit: i32 = row[2].parse().unwrap();
        let fitted =
            truncate_projected_v0460(project_for_usage_v0460(&input, enabled), limit).unwrap();
        let bytes = estimate_projected_payload_bytes_v0460(&fitted);
        assert_eq!(
            bytes.bytes.to_string(),
            row[3],
            "stale {enabled} limit {limit}"
        );
        if enabled {
            assert!(String::from_utf16(fitted.base().replacement_at(1).unwrap()).is_err());
        }
        if !enabled && limit == 0 {
            assert_eq!(bytes, estimate_harness_payload_bytes_v0460(&input));
        }
    }
}
