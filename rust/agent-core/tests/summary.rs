#[path = "support/summary.rs"]
mod support;
use sha2::{Digest, Sha256};
use support::{samples, select};
use tianxuan_agent_core::{
    context::{
        compact::PrimitiveError,
        signals::Position,
        stale::{project_for_usage_v0460, tool_call_details_v0460, ToolCallDetails},
        summary::{
            build_history_summary_v0460 as summarize, build_with_details_v0460 as explicit,
            projected_prefix_v0460 as prefix, ArgumentField, CallSource, HistoricalSummary, Origin,
            Section, SummaryError,
        },
        tokens::estimate_utf16_v0460,
    },
    message::*,
};
const FIXTURE: &str = include_str!("fixtures/summary.tsv");
fn bytes(summary: &HistoricalSummary) -> Vec<u8> {
    summary
        .untrusted_units()
        .iter()
        .flat_map(|unit| unit.to_be_bytes())
        .collect()
}
fn read(summary: &HistoricalSummary) -> String {
    String::from_utf16(summary.untrusted_units()).unwrap()
}
fn source_rows(summary: &HistoricalSummary, section: Section) -> Vec<usize> {
    summary
        .evidence()
        .iter()
        .filter(|entry| entry.section == section)
        .map(|entry| entry.row)
        .collect()
}
fn verify_spans(summary: &HistoricalSummary, rows: &[HarnessMessage]) {
    let mut end = 0;
    for item in summary.evidence() {
        assert!(item.output_units.start >= end);
        assert!(!item.output_units.is_empty());
        end = item.output_units.end;
        assert!(end <= summary.untrusted_units().len());
        match item.origin {
            Origin::User => assert!(matches!(rows[item.row], HarnessMessage::UserMessage(_))),
            Origin::Assistant => {
                assert!(matches!(rows[item.row], HarnessMessage::AssistantText(_)))
            }
            Origin::ToolFailure => {
                assert!(matches!(&rows[item.row],HarnessMessage::ToolResult(m) if !m.success))
            }
            Origin::ToolState(source) => {
                let HarnessMessage::ToolResult(result) = &rows[item.row] else {
                    unreachable!()
                };
                if let CallSource::Historical(index) = source {
                    assert!(
                        matches!(&rows[index],HarnessMessage::ToolCall(m) if m.id==result.tool_call_id)
                    );
                }
            }
        }
    }
}

#[test]
fn all_1111_short_sequences_match_the_original_summary_bytes() {
    let sample = samples();
    assert_eq!(sample.len(), 92);
    let mut hash = Sha256::new();
    let mut count = 0;
    for len in 0..=3 {
        for n in 0..10usize.pow(len) {
            let ids: Vec<_> = (0..len)
                .rev()
                .map(|pos| n / 10usize.pow(pos) % 10)
                .collect();
            let input = select(&sample, &ids);
            let summary = summarize(&input).unwrap();
            verify_spans(&summary, &input);
            hash.update(format!("{}:", summary.untrusted_units().len()));
            hash.update(bytes(&summary));
            count += 1;
        }
    }
    let row: Vec<_> = FIXTURE
        .lines()
        .find(|s| s.starts_with("matrix\t"))
        .unwrap()
        .split('\t')
        .collect();
    assert_eq!(count, 1111);
    assert_eq!(row[1], count.to_string());
    assert_eq!(row[2], format!("{:x}", hash.finalize()));
}

#[test]
fn all_196_explicit_jvm_cases_verify_eager_errors_text_limits_and_projected_prefixes() {
    let sample = samples();
    let (mut count, mut errors, mut capped, mut projected, mut external) = (0, 0, 0, 0, 0);
    for line in FIXTURE.lines().filter(|s| s.starts_with("row\t")) {
        let r: Vec<_> = line.split('\t').collect();
        let ids: Vec<usize> = r[1]
            .split(',')
            .filter(|s| *s != "-")
            .map(|v| v.parse().unwrap())
            .collect();
        let input = select(&sample, &ids);
        let keep: usize = r[3].parse().unwrap();
        let summary = match r[2] {
            "raw" => summarize(&input),
            "empty" => {
                external += 1;
                explicit(&input, &ToolCallDetails::new())
            }
            "stale" => {
                projected += 1;
                prefix(&project_for_usage_v0460(&input, true), keep)
            }
            _ => unreachable!(),
        };
        count += 1;
        if r[4] == "nonprimitive" {
            assert_eq!(summary.err().unwrap().reason, PrimitiveError::Composite);
            errors += 1;
            continue;
        }
        let summary = summary.unwrap();
        verify_spans(&summary, &input[..keep]);
        let body = summary.untrusted_units();
        assert_eq!(
            body.len().to_string(),
            r[5],
            "input {} mode {} keep {keep}",
            r[1],
            r[2]
        );
        assert_eq!(estimate_utf16_v0460(body.iter().copied()).to_string(), r[6]);
        assert_eq!(body.last() == Some(&10), r[7].parse::<bool>().unwrap());
        assert_eq!(
            format!("{:x}", Sha256::digest(bytes(&summary))),
            r[8],
            "input {} mode {} keep {keep}",
            r[1],
            r[2]
        );
        capped += usize::from(body.len() == 8000);
    }
    assert_eq!(
        (count, errors, capped, projected, external),
        (196, 6, 2, 25, 39)
    );
}

#[test]
fn constraint_label_never_changes_the_source_role_and_tool_values_remain_historical() {
    let input = select(&samples(), &[0, 1, 2, 4, 6, 7, 8]);
    let report = summarize(&input).unwrap();
    let candidate = report
        .evidence()
        .iter()
        .find(|item| item.section == Section::ConstraintCandidates && item.row == 1)
        .unwrap();
    assert_eq!(candidate.origin, Origin::Assistant);
    assert_eq!(candidate.position, Some(Position::Line(0)));
    let body =
        String::from_utf16(&report.untrusted_units()[candidate.output_units.clone()]).unwrap();
    assert_eq!(body, "must use /workspace/fixture.txt");
    assert!(report
        .evidence()
        .iter()
        .any(|e| e.origin == Origin::ToolState(CallSource::Historical(2))));
    assert!(!report.evidence().iter().any(|e| e.row == 6));
    let text = read(&report);
    assert!(!text.contains("must not be included"));
    assert!(text.contains("fixture:label") && !text.contains("fixture:path"));
    assert!(text.contains("error\r failed"));
    assert!(!text.contains("data:image/"));
}

#[test]
fn default_call_detail_lookup_is_prefix_scoped_and_explicit_mapping_is_distinguished() {
    let input = select(&samples(), &[2, 4, 3, 11]);
    let view = project_for_usage_v0460(&input, true);
    let shorter = prefix(&view, 3).unwrap();
    assert!(read(&shorter).contains("fixture:label"));
    assert_eq!(source_rows(&shorter, Section::ToolStates), [2, 1]);
    assert!(shorter
        .evidence()
        .iter()
        .any(|e| e.origin == Origin::ToolState(CallSource::Historical(0))));
    let complete = prefix(&view, usize::MAX).unwrap();
    assert!(read(&complete).contains("fixture:other"));
    let direct = explicit(&input, &tool_call_details_v0460(&input)).unwrap();
    assert!(direct.untrusted_units() == complete.untrusted_units());
    assert!(direct
        .evidence()
        .iter()
        .any(|e| e.origin == Origin::ToolState(CallSource::ExplicitMapping)));
    let missing = explicit(&input, &ToolCallDetails::new()).unwrap();
    assert!(missing
        .evidence()
        .iter()
        .any(|e| e.origin == Origin::ToolState(CallSource::Missing)));
}

#[test]
fn only_last_24_results_are_eagerly_checked_and_command_precedes_path() {
    let sample = samples();
    for (id, field) in [(13, ArgumentField::Command), (14, ArgumentField::Path)] {
        let input = select(&sample, &[id, 4, 3]);
        assert_eq!(
            summarize(&input).err(),
            Some(SummaryError {
                result_row: 1,
                field,
                reason: PrimitiveError::Composite
            })
        );
    }
    let ignored = select(&sample, &[15, 26]);
    assert!(read(&summarize(&ignored).unwrap()).contains("fixture:first"));
    let empty = select(&sample, &[12, 4]);
    assert!(!read(&summarize(&empty).unwrap()).contains("fixture:other"));
    let mut ids = vec![13, 4];
    ids.extend([30; 24]);
    assert!(summarize(&select(&sample, &ids)).is_ok());
    ids.pop();
    assert!(summarize(&select(&sample, &ids)).is_err());
}

#[test]
fn recent_and_unresolved_use_opposite_order_and_failure_window_is_independent() {
    let sample = samples();
    let users = select(&sample, &(32..62).collect::<Vec<_>>());
    let summary = summarize(&users).unwrap();
    assert_eq!(source_rows(&summary, Section::FirstRequest), [0]);
    assert_eq!(
        source_rows(&summary, Section::RecentRequests),
        [29, 28, 27, 26, 25, 24, 23, 22]
    );
    assert_eq!(
        source_rows(&summary, Section::UnresolvedCandidates),
        [26, 27, 28, 29]
    );
    let failed = select(&sample, &(62..92).collect::<Vec<_>>());
    let summary = summarize(&failed).unwrap();
    assert_eq!(
        source_rows(&summary, Section::ToolStates),
        (6..30).rev().collect::<Vec<_>>()
    );
    assert_eq!(
        source_rows(&summary, Section::Failures),
        (18..30).rev().collect::<Vec<_>>()
    );
}

#[test]
fn cap_stops_evidence_at_live_output_end_and_isolated_surrogates_remain_exact() {
    let sample = samples();
    let mut ids = vec![24];
    ids.extend([25; 24]);
    ids.push(23);
    let input = select(&sample, &ids);
    let capped = summarize(&input).unwrap();
    assert_eq!(capped.untrusted_units().len(), 8000);
    verify_spans(&capped, &input);
    assert!(source_rows(&capped, Section::LastAssistant).is_empty());
    let cut = summarize(&select(&sample, &[22, 23])).unwrap();
    assert!(String::from_utf16(cut.untrusted_units()).is_err());
    assert_eq!(cut.untrusted_units().last(), Some(&0xd83d));
    let no_rows = summarize(&[]).unwrap();
    assert!(no_rows.untrusted_units().is_empty() && no_rows.evidence().is_empty());
    let ui_only = summarize(&select(&sample, &[8])).unwrap();
    assert_eq!(read(&ui_only), "[早期历史摘要，共折叠 1 条消息]\n");
}
