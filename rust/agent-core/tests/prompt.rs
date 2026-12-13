use sha2::{Digest, Sha256};
use tianxuan_agent_core::context::{
    pre_fold::{plan_v0460, Inputs},
    prompt::{fit_system_prompt_v0460 as fit, FitPath},
    tokens::estimate_utf16_v0460,
};

const FIXTURE: &str = include_str!("fixtures/prompt.tsv");
const MARKER: &str = "\n\n[系统提示因上下文预算受限已截断；请优先遵守以上核心规则]";

fn utf16(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}
fn charge(text: &[u16]) -> i32 {
    estimate_utf16_v0460(text.iter().copied())
}

#[test]
fn all_2184_synthetic_jvm_results_match_paths_lengths_costs_and_exact_units() {
    let mut patterns = vec![];
    let mut rows = FIXTURE.lines();
    let budgets: Vec<i32> = rows
        .next()
        .unwrap()
        .split('\t')
        .skip(1)
        .map(|s| s.parse().unwrap())
        .collect();
    assert_eq!(budgets.len(), 12);
    let mut count = 0;
    for line in rows {
        let row: Vec<_> = line.split('\t').collect();
        let i = row[1].parse::<usize>().unwrap();
        if row[0] == "pattern" {
            assert_eq!(patterns.len(), i);
            patterns.push(utf16(&serde_json::from_str::<String>(row[2]).unwrap()));
            continue;
        }
        assert_eq!(row[0], "row");
        assert_eq!(row.len(), 16);
        let len = row[2].parse::<usize>().unwrap();
        let input: Vec<_> = patterns[i].iter().copied().cycle().take(len).collect();
        let mut hash = Sha256::new();
        for (position, &budget) in budgets.iter().enumerate() {
            let report = fit(&input, budget).unwrap();
            let status = match report.path {
                FitPath::Blank => "B",
                FitPath::NonPositiveBudget => "N",
                FitPath::Fits => "F",
                FitPath::Clipped => "C",
            };
            let output = report.units();
            assert_eq!(
                format!("{status}:{}:{}", output.len(), charge(output)),
                row[position + 3],
                "pattern {i} length {len} budget {budget}"
            );
            assert_eq!(
                &output[..report.retained_prefix],
                &input[..report.retained_prefix]
            );
            if report.path == FitPath::Clipped {
                assert_eq!(&output[report.retained_prefix..], utf16(MARKER));
            } else {
                assert!(std::ptr::eq(output, input.as_slice()));
            }
            hash.update(format!("{}:", output.len()));
            hash.update(
                output
                    .iter()
                    .flat_map(|unit| unit.to_be_bytes())
                    .collect::<Vec<_>>(),
            );
            count += 1;
        }
        assert_eq!(
            format!("{:x}", hash.finalize()),
            row[15],
            "pattern {i} length {len}"
        );
    }
    assert_eq!((patterns.len(), count), (12, 2184));
}

#[test]
fn blank_precedes_budget_and_jvm_whitespace_excludes_nel() {
    let blank = utf16("\u{1c} \n\u{3000}\t");
    let nel = utf16("\u{85}");
    assert_eq!(fit(&blank, -1).unwrap().path, FitPath::Blank);
    assert_eq!(fit(&nel, 0).unwrap().path, FitPath::NonPositiveBudget);
    assert_eq!(fit(&nel, 1).unwrap().path, FitPath::Fits);
    assert_eq!(fit(&[], 1).unwrap().max_tokens, None);
}

#[test]
fn legacy_floor_and_exact_charge_use_strict_overflow_not_greater_or_equal() {
    let exact = utf16(&"x".repeat(1282));
    let over = utf16(&"x".repeat(1283));
    assert_eq!((charge(&exact), charge(&over)), (512, 513));
    for budget in [1, 853, 854] {
        let fits = fit(&exact, budget).unwrap();
        assert_eq!(fits.max_tokens, Some(512));
        assert_eq!(fits.path, FitPath::Fits);
        assert_eq!(fit(&over, budget).unwrap().path, FitPath::Clipped);
    }
    let next = fit(&over, 855).unwrap();
    assert_eq!((next.path, next.max_tokens), (FitPath::Fits, Some(513)));
}

#[test]
fn ascii_and_cjk_prefix_search_charges_the_marker_together_with_the_text() {
    let marker = utf16(MARKER);
    for source in ["x".repeat(100_000), "系统规则行".repeat(4000)] {
        let units = utf16(&source);
        let fit = fit(&units, 8000).unwrap();
        assert_eq!(fit.path, FitPath::Clipped);
        assert_eq!(fit.max_tokens, Some(4800));
        assert!(charge(fit.units()) <= 4800);
        let next = units[..=fit.retained_prefix].iter().chain(&marker).copied();
        assert!(estimate_utf16_v0460(next) > 4800);
        assert!(charge(&units[..4800 * 4 - marker.len()]) > 4800);
    }
}

#[test]
fn split_surrogate_survives_into_the_pre_fold_accounting_without_lossy_conversion() {
    let source = utf16(&"😀".repeat(3501));
    let fit = [854, 855]
        .into_iter()
        .map(|budget| fit(&source, budget).unwrap())
        .find(|r| r.retained_prefix % 2 == 1)
        .unwrap();
    assert_eq!(fit.units()[fit.retained_prefix - 1], 0xd83d);
    assert!(String::from_utf16(fit.units()).is_err());
    let config = Inputs {
        compaction_enabled: true,
        budget_tokens: 855,
        folding_ratio_percent: 100,
        tool_schema_reserve_tokens: 0,
        compaction_keep_recent_tokens: None,
        compaction_reserve_tokens: Some(0),
    };
    let plan = plan_v0460(&[], config, fit.units(), &[], &[]);
    assert_eq!(plan.system_tokens.unwrap().tokens, charge(fit.units()));
    assert_eq!(plan.keep_from(), 0);
}
