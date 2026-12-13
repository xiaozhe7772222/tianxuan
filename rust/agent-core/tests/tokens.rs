use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use tianxuan_agent_core::context::tokens::{
    estimate_api_messages_v0460 as estimate, estimate_text_v0460 as text,
    estimate_utf16_v0460 as units, normalize_output_tokens, output_budget_v0460 as budget,
    ESTIMATED_IMAGE_TOKENS,
};
use tianxuan_agent_core::context::{ModelWindow, MAX_CONTEXT_BUDGET};
use tianxuan_agent_core::transcript::{ApiFunctionCall, ApiMessage, ApiToolCall};

const DATA: &str = include_str!("fixtures/tokens.tsv");

fn messages() -> Vec<(ApiMessage, i32)> {
    let mut output = vec![];
    for row in DATA
        .lines()
        .filter_map(|line| line.strip_prefix("message\t"))
    {
        let mut columns = row.split('\t');
        assert_eq!(
            columns.next().unwrap().parse::<usize>().unwrap(),
            output.len()
        );
        let fields: Value = serde_json::from_str(columns.next().unwrap()).unwrap();
        let actual = columns.next().unwrap().parse().unwrap();
        let mut message = ApiMessage::new(fields[0].as_str().unwrap());
        message.content = fields[1].as_str().map(str::to_owned);
        message.reasoning_content = fields[2].as_str().map(str::to_owned);
        message.tool_calls = fields[3].as_array().map(|calls| {
            calls
                .iter()
                .map(|call| ApiToolCall {
                    id: call[0].as_str().unwrap().into(),
                    r#type: call[1].as_str().unwrap().into(),
                    function: ApiFunctionCall {
                        name: call[2].as_str().unwrap().into(),
                        arguments: call[3].as_str().unwrap().into(),
                    },
                })
                .collect()
        });
        message.tool_call_id = fields[4].as_str().map(str::to_owned);
        message.image_urls = fields[5]
            .as_array()
            .unwrap()
            .iter()
            .map(|spec| {
                let n = spec[2].as_u64().unwrap() as usize;
                format!(
                    "{}{}",
                    spec[0].as_str().unwrap(),
                    spec[1].as_str().unwrap().repeat(n)
                )
            })
            .collect();
        output.push((message, actual));
    }
    assert_eq!(output.len(), 11);
    output
}

#[test]
fn every_jvm_char_unit_including_surrogates_matches_in_homogeneous_and_mixed_text() {
    let expected = DATA
        .lines()
        .find_map(|s| s.strip_prefix("units\t"))
        .unwrap();
    let mut hash = Sha256::new();
    for unit in 0..=u16::MAX {
        let repeated = [unit; 36];
        let a = units(repeated);
        let b = units(repeated.into_iter().chain([u16::from(b'z')]));
        hash.update(format!("{a}\t{b}\n"));
    }
    assert_eq!(format!("{:x}", hash.finalize()), expected);
}

#[test]
fn utf16_surrogates_float_truncation_whitespace_and_original_cjk_ranges_match_jvm() {
    let mut covered = 0;
    for row in DATA.lines().filter_map(|line| line.strip_prefix("text\t")) {
        let mut fields = row.split('\t');
        let literal: String = serde_json::from_str(fields.next().unwrap()).unwrap();
        let count = fields.next().unwrap().parse::<usize>().unwrap();
        assert_eq!(
            text(&literal.repeat(count)),
            fields.next().unwrap().parse::<i32>().unwrap()
        );
        covered += 1;
    }
    assert_eq!(covered, 105);
    assert_eq!(text(&"\u{3000}".repeat(36)), 0);
    assert_eq!(text(&format!("{}z", "\u{3000}".repeat(36))), 20);
    assert_eq!(text(&"🌙".repeat(14)), 10);
    assert_eq!(text(&"²".repeat(14)), 5);
    assert_eq!(text(&"٣".repeat(15)), 6);
}

#[test]
fn every_jvm_message_shape_matches_and_unmeasured_fields_remain_excluded() {
    for (mut m, expected) in messages() {
        assert_eq!(estimate(std::slice::from_ref(&m), 0).tokens, expected);
        m.role = "x".repeat(9000);
        m.tool_call_id = Some("y".repeat(9000));
        for call in m.tool_calls.iter_mut().flatten() {
            call.id = "z".repeat(9000);
            call.r#type = "t".repeat(9000);
        }
        assert_eq!(estimate(&[m], -100).tokens, expected);
    }
}

#[test]
fn data_images_use_jvm_case_and_utf16_length_not_decoded_size_or_network_uri_size() {
    for (prefix, tail, expected) in [
        ("data:image/", "A".repeat(4791), ESTIMATED_IMAGE_TOKENS),
        ("data:image/", "A".repeat(4792), 1601),
        ("DATA:İMAGE/", "🌙".repeat(2500), 1670),
        (" data:image/", "A".repeat(9000), 1600),
        ("fixture:", "A".repeat(9000), 1600),
        ("", "".into(), 1600),
    ] {
        let mut message = ApiMessage::new("user");
        message.image_urls.push(format!("{prefix}{tail}"));
        assert_eq!(estimate(&[message], 0).tokens, 4 + expected);
    }
}

#[test]
fn all_output_budget_combinations_match_pinned_jvm_normalization_and_results() {
    let corpus = messages();
    let windows = [
        (None, None, None),
        (None, Some("deepseek-v4"), Some("google")),
        (None, Some("unknown"), Some("anthropic")),
        (None, Some("unknown"), Some("unknown")),
        (Some(-1), Some("gemini"), None),
        (Some(0), None, Some("claude")),
        (Some(1), None, None),
        (Some(32), None, None),
        (Some(2048), None, None),
        (Some(64000), None, None),
        (Some(2000001), None, None),
        (Some(i32::MAX), None, None),
    ];
    let configs = [
        None,
        Some(-1),
        Some(0),
        Some(1),
        Some(8192),
        Some(1000000),
        Some(i32::MAX),
    ];
    let mut groups = HashSet::new();
    let mut covered = 0;
    for line in DATA.lines().filter_map(|s| s.strip_prefix("matrix\t")) {
        let mut columns = line.split('\t');
        let group = columns.next().unwrap();
        let input: Vec<_> = columns
            .next()
            .unwrap()
            .split(',')
            .filter(|p| !p.is_empty())
            .map(|s| corpus[s.parse::<usize>().unwrap()].0.clone())
            .collect();
        let schema = columns.next().unwrap().parse::<i32>().unwrap();
        assert!(groups.insert((group, schema)));
        assert_eq!(
            estimate(&input, schema).tokens,
            columns.next().unwrap().parse::<i32>().unwrap()
        );
        let mut hash = Sha256::new();
        let mut count = 0;
        for (context, model_id, provider_id) in windows {
            let model = ModelWindow {
                model_id,
                provider_id,
            };
            for config in configs {
                for default in [-7, 0, 1, 8192] {
                    let result = budget(config, default, &input, context, model, schema);
                    assert_eq!(result.requested, normalize_output_tokens(config, default));
                    assert!((1..=result.requested).contains(&result.effective));
                    hash.update(format!("{}\t{}\n", result.requested, result.effective));
                    count += 1;
                }
            }
        }
        assert_eq!(count, columns.next().unwrap().parse::<usize>().unwrap());
        assert_eq!(
            format!("{:x}", hash.finalize()),
            columns.next().unwrap(),
            "{group} {schema}"
        );
        covered += count;
    }
    assert_eq!((groups.len(), covered), (25, 8400));
}

#[test]
fn unknown_or_nonpositive_context_returns_requested_without_estimating() {
    let present = ModelWindow {
        model_id: Some("gemini"),
        provider_id: None,
    };
    for (context, model) in [
        (None, ModelWindow::default()),
        (Some(0), present),
        (Some(-1), present),
    ] {
        let result = budget(
            Some(0),
            8192,
            &[ApiMessage::new("assistant")],
            context,
            model,
            i32::MAX,
        );
        assert_eq!(result.context, None);
        assert_eq!(result.input, None);
        assert_eq!(result.available, None);
        assert_eq!(result.effective, 8192);
        assert!(!result.arithmetic_wrapped);
    }
}

#[test]
fn schema_is_charged_once_and_oversized_input_leaves_the_legacy_minimum_one() {
    let messages = [ApiMessage::new("assistant"), ApiMessage::new("user")];
    let model = ModelWindow::default();
    let result = budget(None, 8192, &messages, Some(7000), model, 6700);
    assert_eq!(result.input.unwrap().tokens, 6708);
    assert_eq!(result.available, Some(292));
    assert_eq!(result.effective, 292);
    assert_eq!(
        budget(None, 8192, &messages, Some(6000), model, 6700).effective,
        1
    );
    let cap = budget(Some(i32::MAX), 8192, &[], Some(i32::MAX), model, -99);
    assert_eq!(cap.context, Some(MAX_CONTEXT_BUDGET));
    assert_eq!(cap.effective, MAX_CONTEXT_BUDGET);
}

#[test]
fn kotlin_signed_overflow_is_reproduced_but_never_hidden_in_the_diagnostics() {
    let messages = [ApiMessage::new("user")];
    let input = estimate(&messages, i32::MAX);
    assert!(input.arithmetic_wrapped);
    assert_eq!(input.tokens, i32::MIN + 3);
    let result = budget(
        None,
        8192,
        &messages,
        Some(8192),
        ModelWindow::default(),
        i32::MAX,
    );
    assert!(result.arithmetic_wrapped);
    assert_eq!(result.effective, 1);
    assert!(!estimate(&[], i32::MAX).arithmetic_wrapped);
}
