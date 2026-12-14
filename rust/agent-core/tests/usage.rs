#[path = "support/summary.rs"]
mod support;

use serde_json::Value;
use sha2::{Digest, Sha256};
use support::{samples, select};
use tianxuan_agent_core::{
    context::{
        boundary::tokens_of_v0460,
        compact::PrimitiveError,
        stale::project_for_usage_v0460,
        summary::ArgumentField,
        usage::{
            estimate_effective_usage_v0460 as estimate,
            estimate_projected_usage_v0460 as projected, ContextUsageBreakdown as Breakdown,
            EffectiveContextUsage as Usage, UsageInputs as Inputs,
        },
    },
    message::*,
    tool::Tool,
};

const FIXTURE: &str = include_str!("fixtures/usage.tsv");
fn lines(kind: &str) -> impl Iterator<Item = Vec<&'static str>> + '_ {
    FIXTURE
        .lines()
        .map(|s| s.split('\t').collect::<Vec<_>>())
        .filter(move |row| row[0] == kind)
}

fn messages() -> Vec<HarnessMessage> {
    let mut sample = samples();
    for row in lines("extra") {
        assert_eq!(row[1], sample.len().to_string());
        let fields: Value = serde_json::from_str(row[3]).unwrap();
        let text = |i: usize| fields[i].as_str().unwrap().to_owned();
        let (id, time) = (text(0), fields[1].as_i64().unwrap());
        let m: HarnessMessage = match row[2] {
            "capability_event" => {
                assert_eq!(text(2), "MCP");
                CapabilityEvent::new(id, time, Kind::Mcp, text(3)).into()
            }
            "model_switch" => {
                ModelSwitchEvent::new(id, time, text(3), fields[5].as_i64().unwrap() as i32).into()
            }
            "user" => UserMessage {
                image_urls: serde_json::from_value(fields[3].clone()).unwrap(),
                ..UserMessage::new(id, time, text(2))
            }
            .into(),
            "assistant" => AssistantText {
                reasoning: Some(text(3)),
                ..AssistantText::new(id, time, text(2))
            }
            .into(),
            "tool_call" => {
                assert_eq!(text(2), "READ");
                ToolCall {
                    reasoning: Some(text(4)),
                    ..ToolCall::new(
                        id,
                        time,
                        Tool::Read,
                        ToolArguments::from_kotlin_object(text(3)).unwrap(),
                    )
                }
                .into()
            }
            "tool_result" => ToolResult {
                image_data_url: Some(text(11)),
                ..ToolResult::new(id, time, text(2), fields[3].as_bool().unwrap(), text(4))
            }
            .into(),
            _ => unreachable!(),
        };
        assert_eq!(m.serial_type(), row[2]);
        assert_eq!(row[4], tokens_of_v0460(&m).tokens.to_string());
        sample.push(m);
    }
    assert_eq!(sample.len(), 98);
    sample
}

fn signature(u: Usage) -> String {
    let b = u.breakdown;
    [
        u.keep_from_index as i32,
        u.conversation_tokens,
        u.tool_tokens,
        u.total_tokens,
        b.system_prompt_tokens,
        b.tool_definition_tokens,
        b.rules_tokens,
        b.skills_tokens,
        b.mcp_tokens,
        b.subagent_tokens,
        b.summarized_tokens,
        b.conversation_tokens,
        b.total_tokens_v0460().tokens,
    ]
    .map(|n| n.to_string())
    .join(",")
}

fn overhead([prompt, tools, rules, skills, mcp, agents]: [i32; 6], base: Inputs) -> Inputs {
    Inputs {
        system_prompt_tokens: prompt,
        tool_definition_tokens: tools,
        rules_tokens: rules,
        skills_tokens: skills,
        mcp_tokens: mcp,
        subagent_tokens: agents,
        ..base
    }
}

#[test]
fn matches_all_projected_and_unprojected_jvm_rows_including_prefix_failures() {
    let sample = messages();
    let histories: Vec<_> = lines("history")
        .enumerate()
        .map(|(i, row)| {
            assert_eq!(row[1], i.to_string());
            let ids = if row[2] == "-" {
                vec![]
            } else {
                row[2].split(',').map(|s| s.parse().unwrap()).collect()
            };
            select(&sample, &ids)
        })
        .collect();
    let configs: Vec<_> = lines("config")
        .enumerate()
        .map(|(i, row)| {
            assert_eq!(row[1], i.to_string());
            type Config = (i32, i32, bool, [i32; 6], i32, i32);
            let (budget, system, enabled, d, ratio, schema): Config =
                serde_json::from_str(row[2]).unwrap();
            overhead(
                d,
                Inputs {
                    folding_ratio_percent: ratio,
                    tool_schema_reserve_tokens: schema,
                    ..Inputs::new(budget, system, enabled)
                },
            )
        })
        .collect();
    assert_eq!((configs.len(), histories.len()), (15, 20));
    let mut cases = lines("row");
    let mut errors = 0;
    for (i, &config) in configs.iter().enumerate() {
        for (j, rows) in histories.iter().enumerate() {
            for stale in [false, true] {
                let row = cases.next().unwrap();
                assert_eq!(row[1..4], [i.to_string(), j.to_string(), stale.to_string()]);
                let view = project_for_usage_v0460(rows, stale);
                let usage = projected(&view, config);
                if !stale {
                    assert_eq!(usage, estimate(rows, config));
                }
                match usage {
                    Ok(u) => assert_eq!(
                        signature(u),
                        row[4],
                        "config={i} history={j} projected={stale}"
                    ),
                    Err(e) => {
                        assert_eq!(row[4], "nonprimitive");
                        assert_eq!(e.reason, PrimitiveError::Composite);
                        errors += 1;
                    }
                }
            }
        }
    }
    assert_eq!(errors, 16);
    assert!(cases.next().is_none());
}

fn digits<const N: usize>(mut i: usize, values: &[i32]) -> [i32; N] {
    let mut d = [0; N];
    for slot in d.iter_mut().rev() {
        *slot = values[i % values.len()];
        i /= values.len();
    }
    d
}

fn compare_digest(kind: &str, count: usize, digest: Sha256) {
    let mut rows = lines(kind);
    let row = rows.next().unwrap();
    assert_eq!(row[1], count.to_string());
    assert_eq!(row[2], format!("{:x}", digest.finalize()));
    assert!(rows.next().is_none());
}

#[test]
fn signed_breakdown_sums_match_all_five_to_the_eighth_power_combinations() {
    let values = [i32::MIN, -1, 0, 1, i32::MAX];
    let mut digest = Sha256::new();
    let count = values.len().pow(8);
    for i in 0..count {
        let d = digits::<8>(i, &values);
        let b = Breakdown {
            system_prompt_tokens: d[0],
            tool_definition_tokens: d[1],
            rules_tokens: d[2],
            skills_tokens: d[3],
            mcp_tokens: d[4],
            subagent_tokens: d[5],
            summarized_tokens: d[6],
            conversation_tokens: d[7],
        };
        let total = b.total_tokens_v0460();
        digest.update(format!("{}\n", total.tokens));
        // Check wrap diagnostics at each intermediate sum, not just the last one.
        let mut wide = 0_i64;
        let mut overflow = false;
        for n in d {
            wide += i64::from(n);
            overflow |= i32::try_from(wide).is_err();
        }
        assert_eq!(total.arithmetic_wrapped, overflow);
    }
    compare_digest("sums", count, digest);
}

#[test]
fn six_component_inference_and_fallback_match_all_2187_signed_cases() {
    let mut digest = Sha256::new();
    for i in 0..729 {
        let d = digits(i, &[-1, 0, 1]);
        for system in [-5, 0, 50] {
            let u = estimate(&[], overhead(d, Inputs::new(128000, system, true))).unwrap();
            assert_eq!(u.system_prompt_inferred, d == [0; 6] && system > 0);
            assert_eq!(
                u.used_total_fallback,
                u.breakdown.total_tokens_v0460().tokens <= 0
            );
            digest.update(format!("{}\n", signature(u)));
        }
    }
    compare_digest("fallback", 2187, digest);
}

#[test]
fn splits_tool_costs_from_text_and_excludes_ui_and_tool_result_images() {
    let rows = select(&messages(), &[92, 93, 8, 94, 95, 96, 97]);
    let config = overhead(
        [576, 3600, 1400, 500, 800, 1100],
        Inputs::new(128000, 5000, true),
    );
    let u = estimate(&rows, config).unwrap();
    assert_eq!(
        (u.keep_from_index, u.conversation_tokens, u.tool_tokens),
        (0, 3225, 5)
    );
    assert_eq!(u.breakdown.conversation_tokens, 3230);
    assert_eq!(u.total_tokens, 11206);
    assert!(!u.arithmetic_wrapped && !u.used_total_fallback && !u.system_prompt_inferred);
}

#[test]
fn projection_is_caller_selected_and_does_not_mutate_input() {
    let mut ids = vec![0, 18];
    ids.extend([19; 12]);
    ids.extend([6, 4, 3, 5, 30]);
    let rows = select(&messages(), &ids);
    let config = Inputs::new(128000, 5000, true);
    let before = rows.clone();
    let raw = estimate(&rows, config).unwrap();
    let view = project_for_usage_v0460(&rows, true);
    let reduced = projected(&view, config).unwrap();
    assert_eq!((raw.keep_from_index, reduced.keep_from_index), (0, 0));
    assert_eq!((raw.tool_tokens, reduced.tool_tokens), (4090, 1270));
    assert_eq!((raw.total_tokens, reduced.total_tokens), (9100, 6280));
    assert!(before == rows);
}

#[test]
fn only_a_folded_prefix_requires_a_valid_summary_and_the_budget_is_not_a_ceiling() {
    let sample = messages();
    let tiny = Inputs::new(1, 0, true);
    let off = Inputs::new(1, 0, false);
    let malformed = select(&sample, &[13, 4, 6]);
    assert_eq!(
        estimate(&malformed, tiny).unwrap_err().field,
        ArgumentField::Command
    );
    assert_eq!(
        estimate(&malformed, off)
            .unwrap()
            .breakdown
            .summarized_tokens,
        0
    );
    let rows = select(&sample, &[0, 1, 2, 3, 4, 6, 7]);
    let usage = estimate(&rows, tiny).unwrap();
    assert_eq!(
        (usage.keep_from_index, usage.breakdown.summarized_tokens),
        (5, 139)
    );
    assert_eq!(
        (
            usage.conversation_tokens,
            usage.tool_tokens,
            usage.total_tokens
        ),
        (23, 0, 162)
    );
    assert!(usage.total_tokens > tiny.budget);
}

#[test]
fn nonpositive_totals_do_not_clamp_and_fallback_preserves_both_overflow_paths() {
    let base = Inputs::new(128000, 300, false);
    let u = estimate(&[], overhead([i32::MAX, 1, 0, 0, 0, 0], base)).unwrap();
    assert_eq!(u.breakdown.total_tokens_v0460().tokens, i32::MIN);
    assert!(u.used_total_fallback && u.arithmetic_wrapped);
    assert_eq!(u.total_tokens, 300);
    let rows = select(&messages(), &[0]);
    let u = estimate(
        &rows,
        overhead([-6, 0, 0, 0, 0, 0], Inputs::new(128000, i32::MAX, false)),
    )
    .unwrap();
    assert_eq!(u.breakdown.total_tokens_v0460().tokens, 0);
    assert!(u.used_total_fallback && u.arithmetic_wrapped);
    assert_eq!(u.total_tokens, i32::MIN + 5);
    let negative = estimate(&[], Inputs::new(128000, -7, true)).unwrap();
    assert_eq!(negative.total_tokens, -7);
    assert!(!negative.arithmetic_wrapped);
}

#[test]
fn standalone_record_defaults_are_distinct_from_estimation_defaults() {
    let row = lines("defaults").next().unwrap();
    let dto = Usage::new(2, 3, 4, 5);
    assert_eq!(row[1], signature(dto));
    assert_eq!(dto.breakdown, Breakdown::default());
    assert!(!dto.used_total_fallback && !dto.system_prompt_inferred && !dto.arithmetic_wrapped);
    let inputs = Inputs::new(128000, 9, true);
    assert_eq!(
        (
            inputs.folding_ratio_percent,
            inputs.tool_schema_reserve_tokens
        ),
        (100, 6700)
    );
    let u = estimate(&[], inputs).unwrap();
    assert_eq!(row[2], signature(u));
    assert!(u.system_prompt_inferred);
}
