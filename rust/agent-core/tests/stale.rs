#[path = "support/stale.rs"]
mod support;
use sha2::{Digest, Sha256};
use support::{corpus, project, records, select};
use tianxuan_agent_core::{
    context::{boundary::tokens_of_v0460, stale::*, tokens::estimate_utf16_v0460},
    message::*,
};

fn mix(hash: &mut Sha256, input: &[HarnessMessage], config: &[&str]) -> String {
    let view = project(input, config[2], config[3].parse().unwrap());
    assert!(std::ptr::eq(input, view.original()));
    hash.update([u8::from(!view.is_unchanged()), input.len() as u8]);
    let mut changed = Vec::new();
    for (index, output) in view.replacements() {
        assert!(matches!(input[index], HarnessMessage::ToolResult(_)));
        assert!(view.replacement_at(index) == Some(output));
        changed.push(format!("{index}:{}", output.len()));
        hash.update([(index + 1) as u8]);
        hash.update(format!("{}:", output.len()));
        hash.update(
            output
                .iter()
                .flat_map(|unit| unit.to_be_bytes())
                .collect::<Vec<_>>(),
        );
    }
    hash.update([0]);
    assert_eq!(changed.is_empty(), view.is_unchanged());
    if changed.is_empty() {
        "-".into()
    } else {
        changed.join(",")
    }
}

#[test]
fn all_46810_configured_short_histories_match_jvm_changes_and_code_units() {
    let sample = corpus();
    assert_eq!(sample.len(), 25);
    let mut total = 0;
    for (group, row) in records("matrix").enumerate() {
        assert_eq!(group.to_string(), row[1]);
        let mut hash = Sha256::new();
        let mut count = 0;
        for len in 0..=4 {
            for ordinal in 0..8usize.pow(len) {
                let input: Vec<_> = (0..len)
                    .rev()
                    .map(|k| sample[(ordinal / 8usize.pow(k)) % 8].clone())
                    .collect();
                mix(&mut hash, &input, &row);
                count += 1;
            }
        }
        assert_eq!(count, 4681);
        assert_eq!(count.to_string(), row[4]);
        assert_eq!(format!("{:x}", hash.finalize()), row[5], "group {group}");
        total += count;
    }
    assert_eq!(total, 46_810);
}

#[test]
fn all_160_jvm_examples_verify_replacement_positions_lengths_and_exact_content() {
    let sample = corpus();
    let settings: Vec<_> = records("matrix").collect();
    assert_eq!(settings.len(), 10);
    let mut counts = [0; 10];
    for row in records("example") {
        let group = row[1].parse::<usize>().unwrap();
        let ids: Vec<usize> = row[2].split(',').map(|v| v.parse().unwrap()).collect();
        let input = select(&sample, &ids);
        let mut hash = Sha256::new();
        let positions = mix(&mut hash, &input, &settings[group]);
        assert_eq!(positions, row[3], "group {group} ids {}", row[2]);
        assert_eq!(
            format!("{:x}", hash.finalize()),
            row[4],
            "group {group} ids {}",
            row[2]
        );
        counts[group] += 1;
    }
    assert_eq!(counts, [16; 10]);
}

#[test]
fn active_turn_union_with_last_four_matches_original_regression() {
    let sample = corpus();
    let input = select(
        &sample,
        &[0, 16, 17, 18, 19, 20, 21, 22, 23, 24, 0, 3, 4, 5],
    );
    let before = input.clone();
    let active = project_for_usage_v0460(&input, true);
    assert_eq!(KEEP_RECENT_TOOL_RESULTS, 4);
    // 17 is at threshold. 24 is protected by floor together with 3,4,5.
    assert_eq!(
        active.replacements().map(|(i, _)| i).collect::<Vec<_>>(),
        [3, 4, 5, 6, 7, 8]
    );
    assert!(active.replacement_at(9).is_none());
    let disabled = project_for_usage_v0460(&input, false);
    assert!(disabled.is_unchanged());
    assert!(std::ptr::eq(disabled.original(), input.as_slice()));
    assert!(input == before);
    let current = select(&sample, &[16, 18, 0, 19, 20, 21, 22, 23, 24]);
    let view = project(&current, "details", 0);
    assert_eq!(view.replacements().map(|(i, _)| i).collect::<Vec<_>>(), [1]);
}

#[test]
fn no_user_means_all_active_and_recent_protection_uses_result_ids_not_unique_count() {
    let sample = corpus();
    for ids in [&[][..], &[2, 4, 15], &[6, 3, 0, 5], &[3, 4, 3, 4, 0]] {
        let input = select(&sample, ids);
        let view = project(&input, "details", 2);
        assert!(view.is_unchanged());
    }
    // Both final results have id r. They still consume two floor positions.
    let input = select(&sample, &[6, 4, 3, 5, 0]);
    assert_eq!(
        project(&input, "details", 2)
            .replacements()
            .map(|(i, _)| i)
            .collect::<Vec<_>>(),
        [1]
    );
    let same_id = select(&sample, &[6, 3, 0, 5]);
    assert!(project(&same_id, "details", -1).is_unchanged());
}

#[test]
fn last_call_raw_blank_override_threshold_equality_and_verbatim_ids_are_preserved() {
    let sample = corpus();
    let input = select(&sample, &[2, 11, 12, 0, 6]);
    let details = tool_call_details_v0460(&input);
    assert_eq!(details["c"].0, " WRITE ");
    let view = truncate_stale_tool_results_v0460(&input, &details, 0);
    assert!(view.replacement_at(1).is_none());
    assert!(view.replacement_at(2).is_some());
    let blank = select(&sample, &[8, 9, 0]);
    assert_eq!(tool_call_details_v0460(&blank)["d"].0, "");
    let blank_view = project(&blank, "details", 0);
    let text = String::from_utf16(blank_view.replacement_at(1).unwrap()).unwrap();
    assert!(text.ends_with("history_read(message_id=\"quote\"\n☁\") 回读]"));
    assert!(text.contains("已自动压缩"));
}

#[test]
fn split_surrogate_output_cost_uses_raw_units_without_mutating_the_tool_result() {
    let sample = corpus();
    let input = select(&sample, &[6, 10, 0]);
    let view = project(&input, "details", 0);
    let units = view.replacement_at(1).unwrap();
    assert!(String::from_utf16(units).is_err());
    assert!(units.contains(&0xd83d));
    assert_eq!(
        view.tokens_at_v0460(1).unwrap().tokens,
        estimate_utf16_v0460(units.iter().copied())
    );
    assert_eq!(view.tokens_at_v0460(0), Some(tokens_of_v0460(&input[0])));
    assert_eq!(view.tokens_at_v0460(3), None);
    assert!(input[1] == sample[10]);
}

#[test]
fn unrelated_local_fields_remain_on_the_borrowed_row_not_in_the_output_override() {
    let sample = corpus();
    let mut input = select(&sample, &[6, 3, 0]);
    let HarnessMessage::ToolResult(m) = &mut input[1] else {
        unreachable!()
    };
    m.awaiting_approval = true;
    m.approval_deferred = true;
    m.approval_request_id = Some("local-id".into());
    m.duration_ms = Some(i64::MAX);
    m.image_data_url = Some("local-data".into());
    m.image_attachments.push(ToolImageRef::new(
        "local-img".into(),
        "fixture:local".into(),
    ));
    m.metadata.insert("diff".into(), "local-diff".into());
    let before = input.clone();
    let view = project(&input, "details", 0);
    assert!(view.original() == before);
    let body = String::from_utf16(view.replacement_at(1).unwrap()).unwrap();
    assert!(!body.contains("local"));
    assert!(body.contains("history_read(message_id=\"r\")"));
}
