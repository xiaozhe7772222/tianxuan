use super::{answer, assistant, disconnected, sanitize_v0460, transcript, ApiMessage, CASES};
use std::collections::HashSet;
use tianxuan_agent_core::transcript::review::{inspect, CallIssue, Finding, ResultIssue, Row};

fn finding(owner: usize, call: usize, issue: CallIssue) -> Finding {
    Finding { owner, call, issue }
}

#[test]
fn valid_results_stay_in_input_order_even_if_calls_and_results_are_permuted() {
    let history = [
        ApiMessage::new("system"),
        assistant(&["a", "b"]),
        answer(Some("b")),
        answer(Some("a")),
        assistant(&["a"]),
        answer(Some("a")),
        assistant(&[]),
        ApiMessage::new("user"),
    ];
    let report = inspect(&history);
    assert!(!report.requires_review());
    assert!(report.findings.is_empty());
    assert_eq!(
        report.rows,
        [
            Row::Other,
            Row::CompleteGroup,
            Row::Matched { owner: 1, call: 1 },
            Row::Matched { owner: 1, call: 0 },
            Row::CompleteGroup,
            Row::Matched { owner: 4, call: 0 },
            Row::Other,
            Row::Other,
        ]
    );
}

#[test]
fn the_legacy_counterexample_is_held_without_inventing_a_user_or_tool_row() {
    let mut input = [
        assistant(&["a", "b", "c"]),
        answer(Some("a")),
        answer(Some("a")),
        answer(Some("b")),
    ];
    input[2].content = Some("SYNTHETIC_UNTRUSTED_TEXT".into());
    let before = input.clone();
    let report = inspect(&input);
    assert_eq!(
        report.rows,
        [
            Row::HoldGroup,
            Row::HoldMember { owner: 0, call: 0 },
            Row::HoldResult(ResultIssue::Duplicate {
                owner: 0,
                first_result: 1
            }),
            Row::HoldMember { owner: 0, call: 1 },
        ]
    );
    assert_eq!(
        report.findings,
        [
            finding(
                0,
                0,
                CallIssue::MultipleResults {
                    first: 1,
                    second: 2
                }
            ),
            finding(0, 2, CallIssue::MissingResult),
        ]
    );
    assert!(report.requires_review());
    assert!(input == before);
    let legacy = sanitize_v0460(&input);
    assert_eq!(legacy[2].message().role, "user");
    assert_eq!(disconnected(&legacy), [3, 4]);
}

#[test]
fn unknown_extra_results_are_not_reassigned_and_the_report_has_no_raw_fields() {
    let mut input = [
        assistant(&["SYNTHETIC_OWNER"]),
        answer(Some("SYNTHETIC_UNKNOWN")),
        answer(Some("SYNTHETIC_OWNER")),
        answer(None),
        answer(Some(" ")),
    ];
    input[1].reasoning_content = Some("SYNTHETIC_REASON".into());
    input[1].content = Some("SYNTHETIC_OUTPUT".into());
    input[1].image_urls = vec!["SYNTHETIC_PICTURE".into()];
    let report = inspect(&input);
    assert_eq!(
        report.rows,
        [
            Row::CompleteGroup,
            Row::HoldResult(ResultIssue::UnknownId { owner: 0 }),
            Row::Matched { owner: 0, call: 0 },
            Row::HoldResult(ResultIssue::MissingId),
            Row::HoldResult(ResultIssue::BlankId),
        ]
    );
    assert!(report.requires_review());
    assert!(report.findings.is_empty());
    assert!(!format!("{report:?}").contains("SYNTHETIC"));
}

#[test]
fn distinct_invalid_calls_and_repeated_outputs_keep_every_input_position() {
    let input = [
        assistant(&["x", "", "x", " ", "y"]),
        answer(Some("x")),
        answer(Some("x")),
        answer(Some("x")),
        answer(Some("")),
        answer(Some("\u{a0}")),
        answer(None),
    ];
    let report = inspect(&input);
    assert_eq!(
        report.findings,
        [
            finding(
                0,
                0,
                CallIssue::MultipleResults {
                    first: 1,
                    second: 2
                }
            ),
            finding(0, 1, CallIssue::Blank),
            finding(0, 2, CallIssue::Duplicate { first: 0 }),
            finding(0, 3, CallIssue::Blank),
            finding(0, 4, CallIssue::MissingResult),
        ]
    );
    assert_eq!(report.rows.len(), input.len());
    assert!(report.rows.iter().all(|row| row.held()));
    assert_eq!(report.rows[2], report.rows[3]);
    assert_eq!(report.rows[4], Row::HoldResult(ResultIssue::BlankId));
    assert_eq!(report.rows[4], report.rows[5]);
    assert_eq!(report.rows[6], Row::HoldResult(ResultIssue::MissingId));
}

#[test]
fn no_owner_crosses_a_boundary_and_nonblank_ids_are_not_trimmed() {
    for boundary in [
        assistant(&[]),
        ApiMessage::new("Tool"),
        ApiMessage::new("user"),
        ApiMessage::new("system"),
        ApiMessage::new("assistant"),
    ] {
        let input = [
            assistant(&["a"]),
            boundary,
            answer(Some("a")),
            answer(None),
            assistant(&[" b "]),
            answer(Some("b")),
            answer(Some(" b ")),
        ];
        let report = inspect(&input);
        assert_eq!(
            report.rows,
            [
                Row::HoldGroup,
                Row::Other,
                Row::HoldResult(ResultIssue::NoOwner),
                Row::HoldResult(ResultIssue::MissingId),
                Row::CompleteGroup,
                Row::HoldResult(ResultIssue::UnknownId { owner: 4 }),
                Row::Matched { owner: 4, call: 0 },
            ]
        );
        assert_eq!(report.findings, [finding(0, 0, CallIssue::MissingResult)]);
    }
}

// This independent scanner does not use the production review's groups or
// matching table. It is restricted to the JVM fixture's ASCII ID alphabet.
fn complete(input: &[ApiMessage]) -> bool {
    let mut waiting = HashSet::new();
    for message in input {
        if message.role == "tool" {
            let Some(id) = message.tool_call_id.as_deref() else {
                return false;
            };
            if id.trim().is_empty() || !waiting.remove(id) {
                return false;
            }
        } else {
            if !waiting.is_empty() {
                return false;
            }
            if message.role == "assistant" {
                for call in message.tool_calls.iter().flatten() {
                    if call.id.trim().is_empty() || !waiting.insert(call.id.as_str()) {
                        return false;
                    }
                }
            }
        }
    }
    waiting.is_empty()
}

#[test]
fn every_bounded_sequence_flags_exactly_the_invalid_inputs_and_leaves_no_detached_subset() {
    let tokens = transcript(
        CASES
            .lines()
            .find_map(|line| line.strip_prefix("tokens\t"))
            .unwrap(),
    );
    assert_eq!(tokens.len(), 11);
    let mut totals = (0, 0, 0);
    for length in 0..=4 {
        for ordinal in 0..tokens.len().pow(length) {
            let history: Vec<_> = (0..length)
                .rev()
                .map(|position| tokens[ordinal / tokens.len().pow(position) % tokens.len()].clone())
                .collect();
            let report = inspect(&history);
            assert_eq!(report.rows.len(), history.len());
            assert_eq!(report.requires_review(), !complete(&history));
            let remaining: Vec<_> = history
                .iter()
                .zip(&report.rows)
                .filter(|(_, row)| !row.held())
                .map(|(m, _)| m.clone())
                .collect();
            assert!(complete(&remaining));
            assert!(!inspect(&remaining).requires_review());
            assert!(disconnected(&sanitize_v0460(&remaining)).is_empty());
            if !disconnected(&sanitize_v0460(&history)).is_empty() {
                assert!(report.requires_review());
                totals.1 += 1;
            }
            totals.2 += usize::from(report.requires_review());
            totals.0 += 1;
        }
    }
    assert_eq!(totals.0, 16105);
    assert_eq!(totals.1, 3955);
    assert_eq!(totals.2, 15970);
}
