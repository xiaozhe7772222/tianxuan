#[path = "support/stale.rs"]
mod support;
use serde_json::Value;
use support::{corpus, project, select};
use tianxuan_agent_core::{
    context::{
        boundary::compute_keep_from_v0460,
        folding::FoldingLine,
        pre_fold::{plan_v0460, Decision, Inputs},
        stale::Projection,
    },
    message::HarnessMessage,
};

const FIXTURE: &str = include_str!("fixtures/pre-fold.tsv");
struct Case {
    inputs: Inputs,
    prompt: Vec<u16>,
    summary: Vec<u16>,
    blocks: Vec<String>,
    recall: i32,
    overhead: Option<i32>,
}
impl Case {
    fn plan<'a>(&self, history: &'a [HarnessMessage]) -> Decision<'a> {
        let blocks: Vec<_> = self.blocks.iter().map(String::as_str).collect();
        plan_v0460(history, self.inputs, &self.prompt, &self.summary, &blocks)
    }
    fn unprojected_cut(&self, history: &[HarnessMessage]) -> usize {
        let Some(system_tokens) = self.overhead else {
            return 0;
        };
        let line = FoldingLine {
            budget: self.inputs.budget_tokens,
            ratio_percent: self.inputs.folding_ratio_percent,
            tool_schema_reserve_tokens: self.inputs.tool_schema_reserve_tokens,
            reserve_tokens: self.inputs.compaction_reserve_tokens,
            system_tokens,
        };
        compute_keep_from_v0460(
            history,
            line,
            self.inputs.compaction_keep_recent_tokens.unwrap_or(0),
        )
        .keep_from
    }
}
fn settings() -> Vec<Case> {
    FIXTURE
        .lines()
        .filter(|line| line.starts_with("config\t"))
        .enumerate()
        .map(|(i, line)| {
            let r: Vec<_> = line.split('\t').collect();
            assert_eq!(r[1], i.to_string());
            let data: Value = serde_json::from_str(r[2]).unwrap();
            let int = |n: usize| serde_json::from_value::<Option<i32>>(data[n].clone()).unwrap();
            let units = |n: usize| data[n].as_str().unwrap().encode_utf16().collect();
            Case {
                inputs: Inputs {
                    budget_tokens: int(0).unwrap(),
                    compaction_enabled: data[1].as_bool().unwrap(),
                    folding_ratio_percent: int(2).unwrap(),
                    tool_schema_reserve_tokens: int(3).unwrap(),
                    compaction_keep_recent_tokens: int(4),
                    compaction_reserve_tokens: int(5),
                },
                prompt: units(6),
                summary: units(7),
                blocks: serde_json::from_value(data[8].clone()).unwrap(),
                recall: r[3].parse().unwrap(),
                overhead: serde_json::from_str(r[4]).unwrap(),
            }
        })
        .collect()
}
fn sum(projection: &Projection<'_>) -> i32 {
    (0..projection.original().len())
        .map(|index| projection.tokens_at_v0460(index).unwrap().tokens)
        .sum()
}

#[test]
fn all_4720_assembler_decisions_match_jvm_including_control_without_projection() {
    let sample = corpus();
    let configs = settings();
    assert_eq!(configs.len(), 16);
    let mut paths = [0; 5];
    for (id, line) in FIXTURE
        .lines()
        .filter(|line| line.starts_with("history\t"))
        .enumerate()
    {
        let row: Vec<_> = line.split('\t').collect();
        assert_eq!(row.len(), 19);
        assert_eq!(row[1], id.to_string());
        let ids: Vec<usize> = row[2]
            .split(',')
            .filter(|&s| s != "-")
            .map(|n| n.parse().unwrap())
            .collect();
        let history = select(&sample, &ids);
        let projected = project(&history, "on", 4);
        let original = project(&history, "off", 4);
        let (old_cost, new_cost) = (sum(&original), sum(&projected));
        for (i, config) in configs.iter().enumerate() {
            let plan = config.plan(&history);
            assert_eq!(plan.recall_tokens, config.recall);
            assert_eq!(plan.system_tokens.map(|n| n.tokens), config.overhead);
            assert_eq!(plan.boundary.is_some(), config.inputs.compaction_enabled);
            let (reference, cost) = if config.inputs.compaction_enabled {
                (&projected, new_cost)
            } else {
                (&original, old_cost)
            };
            assert!(plan.projection.replacements().eq(reference.replacements()));
            let cut = plan.keep_from();
            let raw = config.unprojected_cut(&history);
            let n = plan.projection.replacements().len();
            assert_eq!(
                format!("{cut}:{raw}:{n}:{cost}"),
                row[3 + i],
                "history {id} config {i}"
            );
            let path = if cut == raw {
                0
            } else if cut == 0 {
                1
            } else if raw == 0 {
                2
            } else if cut < raw {
                3
            } else {
                4
            };
            paths[path] += 1;
        }
    }
    assert_eq!(paths, [4566, 92, 7, 52, 3]);
}

#[test]
fn projection_can_avoid_folding_or_add_cost_and_trigger_it() {
    let sample = corpus();
    let configs = settings();
    let history = select(&sample, &[0, 2, 15, 0, 3, 4, 5, 9, 10, 7]);
    let compressed = configs[4].plan(&history);
    assert_eq!(configs[4].unprojected_cut(&history), 1);
    assert_eq!(compressed.keep_from(), 0);
    assert_eq!(sum(&compressed.projection), 788);
    assert_eq!(compressed.boundary.unwrap().limit, Some(820));
    let short_base = select(&sample, &[0, 16, 18, 0, 3, 4, 5, 9]);
    let expanded = configs[11].plan(&short_base);
    assert_eq!(configs[11].unprojected_cut(&short_base), 0);
    assert_eq!(expanded.keep_from(), 3);
    assert_eq!(sum(&expanded.projection), 814);
    assert_eq!(expanded.boundary.unwrap().limit, Some(796));
}

#[test]
fn disabled_skips_estimates_except_recall_and_preserves_all_rows() {
    let input = corpus();
    let disabled = settings()[0].plan(&input);
    assert_eq!(disabled.recall_tokens, 1); // "a\nb", not two minimum charges
    assert_eq!(disabled.system_tokens, None);
    assert_eq!(disabled.boundary, None);
    assert_eq!(disabled.keep_from(), 0);
    assert!(disabled.projection.is_unchanged());
    assert!(std::ptr::eq(
        disabled.projection.original(),
        input.as_slice()
    ));
}

#[test]
fn projection_and_fitted_text_preserve_unpaired_units_before_budgeting() {
    let input = select(&corpus(), &[6, 10, 9, 0, 17, 18, 19, 20]);
    let inputs = settings()[4].inputs;
    let plan = plan_v0460(&input, inputs, &[0xd83d], &[0xde00], &["a", "b"]);
    assert_eq!(plan.recall_tokens, 1);
    assert_eq!(plan.system_tokens.unwrap().tokens, 3);
    assert_eq!(plan.boundary.unwrap().limit, Some(817));
    let override_units = plan.projection.replacement_at(1).unwrap();
    assert!(String::from_utf16(override_units).is_err());
    let retained: i32 = (plan.keep_from()..input.len())
        .map(|i| plan.projection.tokens_at_v0460(i).unwrap().tokens)
        .sum();
    assert_eq!(plan.boundary.unwrap().kept_tokens, Some(retained));
}

#[test]
fn signed_model_overrides_keep_old_diagnostics_and_never_change_the_source() {
    let input = corpus();
    let before = input.clone();
    let configs = settings();
    let wrapped = configs[14].plan(&input).boundary.unwrap();
    assert!(wrapped.arithmetic_wrapped);
    assert_eq!(wrapped.limit, Some(i32::MIN));
    let ample = configs[13].plan(&input).boundary.unwrap();
    assert_eq!(ample.limit, Some(128_020));
    assert_eq!(ample.keep_from, 0);
    assert!(!ample.cap_tightened);
    assert!(input == before);
}
