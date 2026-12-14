use sha2::{Digest, Sha256};
use std::collections::HashSet;
use tianxuan_agent_core::context::folding::{
    estimate_reserved_prompt_v0460 as prompt, tool_schema_reserve, FoldingLine, Retention,
    DEFAULT_FOLDING_RATIO_PERCENT, DEFAULT_NATIVE_TOOL_TOKENS, RESERVED_OUTPUT_TOKENS,
};
use tianxuan_agent_core::context::schema::{
    separate_schema_tokens_v0460, ApiFunctionDefinition, ApiToolDefinition,
    TOOL_SCHEMA_RESERVE_TOKENS,
};
use tianxuan_agent_core::message::projector::ToolCallMode;
use tianxuan_agent_core::message::ToolArguments;

const CASES: &str = include_str!("fixtures/folding.tsv");
const AMOUNTS: [i32; 9] = [i32::MIN, -1, 0, 1, 10, 99, 100, 101, i32::MAX];

#[test]
fn both_forms_of_retention_and_their_default_match_the_jvm() {
    let mut covered = Vec::new();
    for row in CASES.lines().filter_map(|s| s.strip_prefix("retention\t")) {
        let values: Vec<i32> = row.split('\t').map(|s| s.parse().unwrap()).collect();
        let n = values[0];
        let a = Retention::Ratio(n).resolve();
        let b = Retention::Tokens(n).resolve();
        assert_eq!(
            values,
            [
                n,
                a.ratio_percent,
                a.keep_recent_tokens,
                b.ratio_percent,
                b.keep_recent_tokens
            ]
        );
        covered.push(n);
    }
    assert_eq!(covered, AMOUNTS);
    let default = Retention::default().resolve();
    let expected = CASES
        .lines()
        .find_map(|s| s.strip_prefix("default\t"))
        .unwrap();
    assert_eq!(
        expected,
        format!(
            "{}\t{}\t{}",
            default.ratio_percent,
            default.keep_recent_tokens,
            FoldingLine::new(200000).limit_v0460().tokens
        )
    );
}

#[test]
fn all_prompt_and_schema_reserve_cases_match_including_negative_costs() {
    let mut groups = HashSet::new();
    let mut covered = 0;
    for row in CASES.lines().filter_map(|s| s.strip_prefix("prompt\t")) {
        let cells: Vec<_> = row.split('\t').collect();
        let pure = cells[0].parse::<bool>().unwrap();
        let disabled = cells[1].parse::<bool>().unwrap();
        assert!(groups.insert((pure, disabled)));
        assert_eq!(
            tool_schema_reserve(pure, disabled),
            cells[2].parse::<i32>().unwrap()
        );
        assert_eq!(
            prompt(pure, disabled, 0, 0, 0).tokens,
            cells[3].parse::<i32>().unwrap()
        );
        let mut digest = Sha256::new();
        let mut count = 0;
        for skill in AMOUNTS {
            for mcp in AMOUNTS {
                for summary in AMOUNTS {
                    let r = prompt(pure, disabled, skill, mcp, summary);
                    digest.update(format!("{}\n", r.tokens));
                    count += 1;
                }
            }
        }
        assert_eq!(count, cells[4].parse::<usize>().unwrap());
        assert_eq!(format!("{:x}", digest.finalize()), cells[5]);
        covered += count;
    }
    assert_eq!((groups.len(), covered), (4, 2916));
}

#[test]
fn all_signed_folding_limits_match_budget_ratio_and_three_reserve_dimensions() {
    let ratios = [i32::MIN, -1, 0, 9, 10, 33, 70, 99, 100, 101, i32::MAX];
    let costs = [i32::MIN, -8, 0, 1, 6700, i32::MAX];
    let reserves = [
        None,
        Some(i32::MIN),
        Some(-8),
        Some(0),
        Some(1),
        Some(8192),
        Some(32000),
        Some(i32::MAX),
    ];
    let mut covered = 0;
    let mut windows = HashSet::new();
    for row in CASES.lines().filter_map(|s| s.strip_prefix("limit\t")) {
        let cells: Vec<_> = row.split('\t').collect();
        let budget = cells[0].parse::<i32>().unwrap();
        assert!(windows.insert(budget));
        let mut digest = Sha256::new();
        let mut count = 0;
        for ratio_percent in ratios {
            for system_tokens in costs {
                for reserve_tokens in reserves {
                    for tool_schema_reserve_tokens in costs {
                        let r = FoldingLine {
                            budget,
                            ratio_percent,
                            system_tokens,
                            reserve_tokens,
                            tool_schema_reserve_tokens,
                        }
                        .limit_v0460();
                        digest.update(format!("{}\n", r.tokens));
                        count += 1;
                    }
                }
            }
        }
        assert_eq!(count, cells[1].parse::<usize>().unwrap());
        assert_eq!(format!("{:x}", digest.finalize()), cells[2]);
        covered += count;
    }
    assert_eq!((windows.len(), covered), (12, 38016));
}

#[test]
fn inline_schema_has_a_folding_reserve_but_no_separate_request_charge() {
    let budget = FoldingLine::new(128_000);
    let native = budget.for_mode(false, ToolCallMode::Native);
    let inline = budget.for_mode(false, ToolCallMode::JsonText);
    assert_eq!(inline, native);
    assert_eq!(
        inline.tool_schema_reserve_tokens,
        TOOL_SCHEMA_RESERVE_TOKENS
    );
    let probe = [ApiToolDefinition::new(ApiFunctionDefinition {
        name: "fixture".into(),
        description: "synthetic".into(),
        parameters: ToolArguments::from_kotlin_object("{}".into()).unwrap(),
    })];
    assert!(separate_schema_tokens_v0460(false, ToolCallMode::Native, &probe).tokens > 0);
    assert_eq!(
        separate_schema_tokens_v0460(false, ToolCallMode::JsonText, &probe).tokens,
        0
    );
    for mode in [
        ToolCallMode::Native,
        ToolCallMode::JsonText,
        ToolCallMode::Disabled,
    ] {
        assert_eq!(budget.for_mode(true, mode).tool_schema_reserve_tokens, 0);
    }
    let disabled = budget.for_mode(false, ToolCallMode::Disabled);
    assert_eq!(
        disabled.limit_v0460().tokens - native.limit_v0460().tokens,
        TOOL_SCHEMA_RESERVE_TOKENS
    );
    assert_eq!(prompt(false, false, 0, 0, 0).tokens, 3076);
    assert_eq!(DEFAULT_NATIVE_TOOL_TOKENS, 3600);
    assert_eq!(prompt(true, false, 999, 999, -7).tokens, -7);
}

#[test]
fn negative_lines_and_explicit_zero_reserves_do_not_disappear() {
    assert_eq!(FoldingLine::new(0).limit_v0460().tokens, 0);
    assert!(FoldingLine::new(1).limit_v0460().tokens < 0);
    let mut line = FoldingLine::new(20000);
    line.ratio_percent = 80;
    line.system_tokens = 200;
    assert_eq!(line.limit_v0460().tokens, 908);
    line.reserve_tokens = Some(0);
    assert_eq!(line.limit_v0460().tokens, 908 + RESERVED_OUTPUT_TOKENS);
    line.reserve_tokens = Some(-20);
    assert_eq!(line.limit_v0460().tokens, 908 + RESERVED_OUTPUT_TOKENS + 20);
    line.system_tokens = -500;
    line.tool_schema_reserve_tokens = -7000;
    assert_eq!(line.limit_v0460().tokens, 16020);
}

#[test]
fn scaling_widens_before_multiplication_and_the_legacy_subtraction_exposes_overflow() {
    let mut line = FoldingLine::new(i32::MAX);
    line.reserve_tokens = Some(0);
    line.tool_schema_reserve_tokens = 0;
    assert_eq!(line.ratio_percent, DEFAULT_FOLDING_RATIO_PERCENT);
    assert_eq!(line.limit_v0460().tokens, i32::MAX);
    assert!(!line.limit_v0460().arithmetic_wrapped);
    line.ratio_percent = 33;
    assert_eq!(line.limit_v0460().tokens, 708_669_603);
    line.reserve_tokens = Some(i32::MIN);
    assert!(line.limit_v0460().arithmetic_wrapped);
    assert!(prompt(false, false, i32::MAX, 0, 0).arithmetic_wrapped);
    assert!(!prompt(true, false, i32::MAX, i32::MAX, i32::MAX).arithmetic_wrapped);
}
