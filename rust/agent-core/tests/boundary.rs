use serde_json::Value;
use sha2::{Digest, Sha256};
use tianxuan_agent_core::{
    context::{
        boundary::{compute_keep_from_v0460, retain_v0460, tokens_of_v0460, Boundary, Path},
        folding::{FoldingLine, Retention},
    },
    message::*,
    tool::Tool,
};

const FIXTURE: &str = include_str!("fixtures/boundary.tsv");

fn records(kind: &str) -> impl Iterator<Item = Vec<&'static str>> + '_ {
    FIXTURE
        .lines()
        .map(|row| row.split('\t').collect::<Vec<_>>())
        .filter(move |r| r[0] == kind)
}

// Read only these pinned synthetic DTO vectors. This is not a Room codec.
fn corpus() -> Vec<HarnessMessage> {
    records("token")
        .enumerate()
        .map(|(index, r)| {
            assert_eq!(index, r[1].parse::<usize>().unwrap());
            let a: Value = serde_json::from_str(r[3]).unwrap();
            let text = |n: usize| a[n].as_str().unwrap().to_owned();
            let id = text(0);
            let time = a[1].as_i64().unwrap();
            let message: HarnessMessage = match r[2] {
                "user" => UserMessage {
                    image_urls: serde_json::from_value(a[3].clone()).unwrap(),
                    ..UserMessage::new(id, time, text(2))
                }
                .into(),
                "assistant" => AssistantText {
                    reasoning: a[3].as_str().map(str::to_owned),
                    ..AssistantText::new(id, time, text(2))
                }
                .into(),
                "tool_call" => ToolCall {
                    reasoning: a[4].as_str().map(str::to_owned),
                    ..ToolCall::new(
                        id,
                        time,
                        Tool::ALL
                            .into_iter()
                            .find(|t| t.source_name() == a[2])
                            .unwrap(),
                        ToolArguments::from_kotlin_object(text(3)).unwrap(),
                    )
                }
                .into(),
                "tool_result" => ToolResult {
                    image_data_url: a[11].as_str().map(str::to_owned),
                    ..ToolResult::new(id, time, text(2), a[3].as_bool().unwrap(), text(4))
                }
                .into(),
                "skill_suggestion" => {
                    SkillSuggestion::new(id, time, text(2), text(3), text(4), text(5)).into()
                }
                "capability_event" => {
                    assert_eq!(a[2], "SKILL");
                    CapabilityEvent::new(id, time, Kind::Skill, text(3)).into()
                }
                "model_switch" => {
                    ModelSwitchEvent::new(id, time, text(3), a[5].as_i64().unwrap() as i32).into()
                }
                _ => unreachable!(),
            };
            assert_eq!(message.serial_type(), r[2]);
            assert_eq!(message.id(), text(0));
            assert_eq!(message.created_at(), time);
            message
        })
        .collect()
}

fn cut(config: &[&str], input: &[HarnessMessage]) -> Boundary {
    let n = |i: usize| config[i].parse::<i32>().unwrap();
    let line = FoldingLine {
        budget: n(2),
        system_tokens: n(3),
        reserve_tokens: (config[5] != "null").then(|| n(5)),
        ratio_percent: n(6),
        tool_schema_reserve_tokens: n(7),
    };
    match config[8] {
        "direct" => compute_keep_from_v0460(input, line, n(4)),
        "ratio" => retain_v0460(input, line, Retention::Ratio(n(6))),
        "tokens" => retain_v0460(input, line, Retention::Tokens(n(4))),
        _ => unreachable!(),
    }
}

#[test]
fn seven_variants_use_history_cost_not_api_framing() {
    let sample = corpus();
    assert_eq!(sample.len(), 13);
    for (r, m) in records("token").zip(&sample) {
        let cost = tokens_of_v0460(m);
        assert_eq!(cost.tokens, r[4].parse::<i32>().unwrap(), "case {}", r[1]);
        assert!(!cost.arithmetic_wrapped);
    }
    assert_eq!(tokens_of_v0460(&sample[10]).tokens, 24); // keep think, omit image
    assert_eq!(tokens_of_v0460(&sample[11]).tokens, 2); // tool image ignored
    assert_eq!(tokens_of_v0460(&sample[12]).tokens, 3201); // two user images
}

#[test]
fn jvm_hashes_cover_all_74896_configured_short_histories_including_duplicates() {
    let sample = corpus();
    let mut total = 0;
    for (group, config) in records("matrix").enumerate() {
        assert_eq!(config[1], group.to_string());
        let mut digest = Sha256::new();
        let mut count = 0;
        for len in 0..=4 {
            for ordinal in 0..8usize.pow(len) {
                let input: Vec<_> = (0..len)
                    .rev()
                    .map(|pos| sample[(ordinal / 8usize.pow(pos)) % 8].clone())
                    .collect();
                let report = cut(&config, &input);
                assert!(report.keep_from <= input.len().saturating_sub(1));
                assert!(!report.arithmetic_wrapped);
                digest.update(format!("{}\n", report.keep_from));
                count += 1;
            }
        }
        assert_eq!(count, 4681);
        assert_eq!(count.to_string(), config[9]);
        assert_eq!(
            format!("{:x}", digest.finalize()),
            config[10],
            "group {group}"
        );
        total += count;
    }
    assert_eq!(total, 74_896);
}

#[test]
fn all_longer_mixed_histories_match_explicit_jvm_indices() {
    let sample = corpus();
    let configs: Vec<_> = records("matrix").collect();
    assert_eq!(configs.len(), 16);
    let mut count = [0; 16];
    for row in records("example") {
        let group = row[1].parse::<usize>().unwrap();
        let messages: Vec<_> = row[2]
            .split(',')
            .map(|id| sample[id.parse::<usize>().unwrap()].clone())
            .collect();
        let report = cut(&configs[group], &messages);
        assert_eq!(
            report.keep_from,
            row[3].parse::<usize>().unwrap(),
            "group {group} history {}",
            row[2]
        );
        count[group] += 1;
    }
    assert_eq!(count, [12; 16]);
}

#[test]
fn recent_cap_only_tightens_after_budget_triggers() {
    let mut messages = vec![];
    for i in 0..100 {
        messages.push(
            UserMessage::new(
                format!("u-{i}"),
                i * 2,
                format!("request {i} {}", "a".repeat(300)),
            )
            .into(),
        );
        messages.push(
            AssistantText::new(
                format!("a-{i}"),
                i * 2 + 1,
                format!("answer {i} {}", "b".repeat(300)),
            )
            .into(),
        );
    }
    let line = FoldingLine {
        system_tokens: 10,
        ..FoldingLine::new(18_000)
    };
    assert_eq!(records("cap").count(), 2);
    for row in records("cap") {
        let cap = row[1].parse::<i32>().unwrap();
        let direct = compute_keep_from_v0460(&messages, line, cap);
        let typed = retain_v0460(
            &messages,
            FoldingLine {
                ratio_percent: 10,
                ..line
            },
            Retention::Tokens(cap),
        );
        assert_eq!(direct, typed);
        assert_eq!(direct.keep_from, row[2].parse::<usize>().unwrap());
        assert_eq!(direct.cap_tightened, cap > 0);
    }
    let fits = retain_v0460(&messages, FoldingLine::new(128_000), Retention::Tokens(1));
    assert_eq!(
        (fits.path, fits.keep_from, fits.cap_tightened),
        (Path::Fits, 0, false)
    );
}

#[test]
fn nonpositive_threshold_skips_costs_and_resolves_transitive_pairs_like_kotlin() {
    let sample = corpus();
    let run = |ids: &[usize], budget| {
        let history: Vec<_> = ids.iter().map(|&i| sample[i].clone()).collect();
        compute_keep_from_v0460(&history, FoldingLine::new(budget), 1)
    };
    for ids in [&[][..], &[7]] {
        let tiny = run(ids, 0);
        assert_eq!(
            (tiny.path, tiny.keep_from, tiny.limit, tiny.kept_tokens),
            (Path::AtMostOne, 0, None, None)
        );
    }
    let closed = run(&[0, 2, 4, 3, 0, 5], 0);
    assert_eq!(
        (
            closed.path,
            closed.keep_from,
            closed.limit,
            closed.kept_tokens
        ),
        (Path::NonPositiveBudget, 1, None, None)
    );
    let again = run(&[0, 2, 4, 3, 0, 5], 1);
    assert_eq!(
        (again.path, again.keep_from, again.limit, again.kept_tokens),
        (Path::NonPositiveLimit, 1, Some(-14_891), None)
    );
    // A later duplicate issuer wins even though it follows the result.
    assert_eq!(run(&[2, 0, 3, 2], 0).keep_from, 1);
    assert_eq!(run(&[2, 0, 3], 0).keep_from, 0);
    assert_eq!(run(&[2, 3], 0).keep_from, 0);
}

#[test]
fn oversized_turn_splits_while_two_oversized_messages_may_still_exceed_limit() {
    let mut messages = vec![
        UserMessage::new("u0".into(), 1, "start".into()).into(),
        AssistantText::new("a0".into(), 2, "ok".into()).into(),
        UserMessage::new("u1".into(), 3, "huge task".into()).into(),
    ];
    for i in 0..10 {
        messages.push(
            AssistantText::new(
                format!("a-{i}"),
                4 + i,
                format!("step {i} {}", "x".repeat(2000)),
            )
            .into(),
        );
    }
    let line = FoldingLine {
        system_tokens: 10,
        ..FoldingLine::new(24_000)
    };
    let report = retain_v0460(&messages, line, Retention::Ratio(70));
    assert_eq!(
        (report.path, report.keep_from, report.limit),
        (Path::SplitTurn, 11, Some(1898))
    );
    assert!(report.kept_tokens.unwrap() <= report.limit.unwrap());
    let sample = corpus();
    let tiny = FoldingLine {
        reserve_tokens: Some(0),
        tool_schema_reserve_tokens: 0,
        ..FoldingLine::new(1)
    };
    let over = compute_keep_from_v0460(&[sample[7].clone(), sample[7].clone()], tiny, 1);
    assert_eq!(
        (over.path, over.keep_from, over.kept_tokens),
        (Path::AlignedTurn, 0, Some(3200))
    );
    assert!(!over.cap_tightened);
}

#[test]
fn arithmetic_wrap_is_diagnosed_even_when_it_routes_to_minimal_retention() {
    let sample = corpus();
    let line = FoldingLine {
        reserve_tokens: Some(i32::MIN),
        tool_schema_reserve_tokens: 0,
        ..FoldingLine::new(1)
    };
    let report = compute_keep_from_v0460(&sample, line, 0);
    assert!(report.arithmetic_wrapped);
    assert_eq!(report.path, Path::NonPositiveLimit);
    assert_eq!(report.kept_tokens, None);
    assert_eq!(report.limit, Some(i32::MIN + 1));
}
