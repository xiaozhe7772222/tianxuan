use sha2::{Digest, Sha256};
use tianxuan_agent_core::{
    context::{
        boundary::tokens_of_v0460,
        giant::{
            truncate_oversized_user_messages_v0460 as truncate, truncate_projected_v0460,
            UserProjection,
        },
        stale::project_for_usage_v0460,
    },
    message::*,
};

const FIXTURE: &str = include_str!("fixtures/giant.tsv");
fn rows(kind: &str) -> impl Iterator<Item = Vec<&'static str>> + '_ {
    FIXTURE
        .lines()
        .map(|s| s.split('\t').collect::<Vec<_>>())
        .filter(move |r| r[0] == kind)
}
fn sample() -> Vec<HarnessMessage> {
    let patterns: Vec<String> = rows("pattern")
        .map(|r| serde_json::from_str(r[2]).unwrap())
        .collect();
    rows("sample")
        .enumerate()
        .map(|(i, row)| {
            assert_eq!(i.to_string(), row[1]);
            let num = |n: usize| row[n].parse::<usize>().unwrap();
            let text = patterns[num(3)].repeat(num(4));
            let id = format!("m-{i}");
            let message: HarnessMessage = match row[2] {
                "u" => UserMessage {
                    image_urls: (0..num(5))
                        .map(|index| format!("fixture:{index}"))
                        .collect(),
                    ..UserMessage::new(id, i as i64, text)
                }
                .into(),
                "a" => AssistantText::new(id, i as i64, text).into(),
                "r" => ToolResult::new(id, i as i64, "missing".into(), false, text).into(),
                _ => unreachable!(),
            };
            assert_eq!(tokens_of_v0460(&message).tokens.to_string(), row[6]);
            message
        })
        .collect()
}
fn history(ids: &[usize]) -> Vec<HarnessMessage> {
    let sample = sample();
    ids.iter().map(|&i| sample[i].clone()).collect()
}
fn total(view: &UserProjection<'_>) -> i32 {
    (0..view.base().original().len())
        .map(|index| view.tokens_at_v0460(index).unwrap().tokens)
        .sum()
}
fn changes(view: &UserProjection<'_>) -> (String, String) {
    let mut digest = Sha256::new();
    let mut result = vec![];
    for (i, change) in view.changes() {
        let HarnessMessage::UserMessage(user) = &view.base().original()[i] else {
            unreachable!()
        };
        let n = if change.images_omitted {
            0
        } else {
            user.image_urls.len()
        };
        result.push(format!("{i}:{}:{n}", change.text.len()));
        digest.update(format!("{}:", change.text.len()));
        digest.update(
            change
                .text
                .iter()
                .flat_map(|unit| unit.to_be_bytes())
                .collect::<Vec<_>>(),
        );
    }
    let list = if result.is_empty() {
        "-".into()
    } else {
        result.join(",")
    };
    (list, format!("{:x}", digest.finalize()))
}

#[test]
fn all_528_jvm_histories_verify_reuse_fields_order_exact_units_and_cost() {
    let sample = sample();
    assert_eq!(sample.len(), 24);
    let (mut count, mut unchanged_copy, mut still_over) = (0, 0, 0);
    for row in rows("row") {
        let history: Vec<_> = row[2]
            .split(',')
            .filter(|&s| s != "-")
            .map(|s| sample[s.parse::<usize>().unwrap()].clone())
            .collect();
        let stale = row[3].parse().unwrap();
        let limit = row[4].parse().unwrap();
        let prior = project_for_usage_v0460(&history, stale);
        let view = truncate_projected_v0460(prior, limit).unwrap();
        assert!(std::ptr::eq(view.base().original(), history.as_slice()));
        assert!(!view.arithmetic_wrapped);
        if limit > 0 && !history.is_empty() {
            assert_eq!(view.original_total.unwrap().tokens.to_string(), row[5]);
        } else {
            assert!(view.original_total.is_none());
        }
        assert_eq!(
            view.nominal_overage.is_none(),
            row[6].parse::<bool>().unwrap()
        );
        let (positions, hash) = changes(&view);
        assert_eq!(positions, row[7], "history {} limit {limit}", row[1]);
        let actual = total(&view);
        assert_eq!(actual.to_string(), row[8]);
        assert_eq!(hash, row[9], "history {} limit {limit}", row[1]);
        count += 1;
        if view.nominal_overage.is_some() {
            unchanged_copy += usize::from(view.changes().len() == 0);
            still_over += usize::from(actual > limit);
        }
    }
    assert_eq!((count, unchanged_copy, still_over), (528, 35, 112));
}

#[test]
fn strict_giant_threshold_and_noop_copy_are_distinct_from_no_work() {
    let exact = history(&[4]);
    let over = truncate(&exact, 1).unwrap();
    assert_eq!(over.original_total.unwrap().tokens, 2000);
    assert_eq!(over.nominal_overage, Some(1999));
    assert_eq!(over.changes().len(), 0);
    assert_eq!(truncate(&exact, 2000).unwrap().nominal_overage, None);
    assert_eq!(truncate(&exact, 0).unwrap().original_total, None);
    let next = history(&[5]);
    let fitted = truncate(&next, 1).unwrap();
    assert!(fitted.change_at(0).unwrap().body_shortened);
    assert_eq!(total(&fitted), 502); // 800 target is a floor, not a guarantee
}

#[test]
fn ranking_is_stable_and_counts_images_but_fitting_only_targets_text() {
    for ids in [[6, 18], [18, 6]] {
        let input = history(&ids);
        let view = truncate(&input, 3300).unwrap();
        assert!(view.change_at(0).is_some());
        assert!(view.change_at(1).is_none());
    }
    let with_images = history(&[7, 13]); // 4800 text versus 2800 text plus 3200 images
    let view = truncate(&with_images, 10000).unwrap();
    assert!(view.change_at(0).is_none());
    let priority = view.change_at(1).unwrap();
    assert!(priority.body_shortened && !priority.images_omitted);
}

#[test]
fn low_and_high_surrogates_are_both_retained_at_three_to_one_cut_points() {
    let input = history(&[8]);
    let view = truncate(&input, 803).unwrap();
    let text = &view.change_at(0).unwrap().text;
    assert_eq!(text.len(), 1258);
    assert_eq!(text[902], 0xd83d);
    assert_eq!(text[text.len() - 301], 0xde00);
    assert!(String::from_utf16(text).is_err());
    assert_eq!(total(&view), 452);
}

#[test]
fn image_savings_use_oldest_first_and_do_not_charge_for_notice() {
    let both = history(&[11, 10]);
    let view = truncate(&both, 2500).unwrap();
    let first = view.change_at(0).unwrap();
    assert!(!first.body_shortened && first.images_omitted);
    assert!(view.change_at(1).is_none());
    assert_eq!(total(&view), 1655);
    let only_image = history(&[10]);
    let tiny = truncate(&only_image, 1).unwrap();
    assert_eq!(tiny.nominal_overage, Some(-1));
    assert_eq!(total(&tiny), 15); // added notice still costs tokens
    let already_fitted = history(&[13]);
    let both_phases = truncate(&already_fitted, 803).unwrap();
    let change = both_phases.change_at(0).unwrap();
    assert!(change.images_omitted && change.body_shortened);
    let text = String::from_utf16(&change.text).unwrap();
    assert!(text.contains("消息过长已截断") && text.contains("2 张图片"));
}

#[test]
fn prior_stale_result_overlays_participate_in_the_user_overage() {
    let history = history(&[1, 19, 6, 20, 20, 20, 20]);
    let original = history.clone();
    let raw = truncate(&history, 2500).unwrap();
    let view = truncate_projected_v0460(project_for_usage_v0460(&history, true), 2500).unwrap();
    assert_eq!(view.base().replacements().len(), 1);
    assert_eq!(
        (
            raw.original_total.unwrap().tokens,
            view.original_total.unwrap().tokens
        ),
        (4122, 3474)
    );
    assert_eq!((total(&raw), total(&view)), (2224, 1952));
    assert!(history == original);
    assert_eq!(view.tokens_at_v0460(history.len()), None);
}

#[test]
fn legacy_last_user_case_retains_both_ends_and_only_overlays_the_original() {
    let input = history(&[1, 2, 0]);
    let original = input.clone();
    let fitted = truncate(&input, 4000).unwrap();
    let text = String::from_utf16(&fitted.change_at(2).unwrap().text).unwrap();
    assert!(text.starts_with("文档内容行。") && text.ends_with("文档内容行。"));
    assert!(text.contains("消息过长已截断"));
    assert!(total(&fitted) <= 4000);
    assert!(input == original);
    assert_eq!(truncate(&input, 100000).unwrap().changes().len(), 0);
}
