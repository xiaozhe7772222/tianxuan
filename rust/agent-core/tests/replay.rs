use tianxuan_agent_core::operation::ReplayPolicy;
use tianxuan_agent_core::replay::{plan_dangling, Call, Entry, Notice, Repair};
use tianxuan_agent_core::tool::Tool;

fn call(id: &'static str, tool: Tool) -> Call<'static> {
    Call {
        id,
        tool,
        raw_name: None,
    }
}

#[test]
fn all_tool_ids_timeout_exemptions_and_replay_flags_come_from_the_pinned_code() {
    let rows: Vec<_> = include_str!("fixtures/tool-policy.tsv")
        .lines()
        .skip(1)
        .collect();
    assert_eq!(rows.len(), Tool::ALL.len());
    for (row, tool) in rows.into_iter().zip(Tool::ALL) {
        let columns: Vec<_> = row.split('\t').collect();
        assert_eq!(tool.source_name(), columns[0]);
        assert_eq!(Tool::from_persisted(columns[1]), Some(tool));
        assert_eq!(tool.api_name(), columns[2]);
        assert_eq!(tool.timeout_ms(), columns[3].parse::<i64>().unwrap());
        assert_eq!(tool.enforce_tool_timeout(), columns[4] == "true");
        assert_eq!(tool.replay_policy(None).id(), columns[5]);
        assert_eq!(
            tool.replay_policy(Some("mcp__synthetic__read")),
            ReplayPolicy::Never
        );
        let from_api = if tool == Tool::Mcp { Tool::Base } else { tool };
        assert_eq!(Tool::legacy_lookup(tool.api_name()), from_api);
        assert_eq!(
            Tool::legacy_lookup(&tool.api_name().to_uppercase()),
            from_api
        );
    }
}

#[test]
fn storage_identity_and_legacy_name_dispatch_are_not_interchangeable() {
    assert_eq!(Tool::from_persisted("unknown_tool"), None);
    assert_eq!(Tool::from_persisted("mcp"), Some(Tool::Mcp));
    assert_eq!(Tool::from_persisted("Write"), None);
    for (raw, expected) in [
        ("history.search", Tool::HistorySearch),
        ("history.read", Tool::HistoryRead),
        ("subagent", Tool::Subagent),
        ("invoke_dual_agent", Tool::Subagent),
        ("USE_CAPABILITY", Tool::Mcp),
        (" mcp__fixture__name ", Tool::Mcp),
        ("MCP__fixture__name", Tool::Base),
        ("mcp", Tool::Base),
        ("execute", Tool::Base),
        ("unknown_tool", Tool::Base),
        ("\u{1d}WriTe\u{3000}", Tool::Write),
        ("\u{85}read", Tool::Base),
    ] {
        assert_eq!(Tool::legacy_lookup(raw), expected, "{raw}");
    }
}

#[test]
fn notice_codes_and_body_text_match_including_the_shared_unknown_code() {
    let rows: Vec<_> = include_str!("fixtures/recovery-notices.tsv")
        .lines()
        .skip(1)
        .collect();
    assert_eq!(rows.len(), 4);
    for row in rows {
        let fields: Vec<_> = row.split('\t').collect();
        let notice = match fields[0] {
            "APPROVAL_UNAVAILABLE" => Notice::ApprovalUnavailable,
            "OUTCOME_UNKNOWN" => Notice::OutcomeUnknown,
            "STOPPED_UNKNOWN" => Notice::StoppedUnknown,
            "STOPPED_READ" => Notice::StoppedRead,
            _ => panic!("unknown recovery notice"),
        };
        assert_eq!(notice.code(), fields[1]);
        assert_eq!(notice.output(), fields[2]);
    }
}

#[test]
fn user_stop_never_replays_a_call_unknown_effects_are_never_silently_retried() {
    for tool in Tool::ALL {
        for raw_name in [None, Some("mcp__fixture__read")] {
            let original = Call {
                id: "c",
                tool,
                raw_name,
            };
            let history = [Entry::Call(original)];
            let safe = raw_name.is_none()
                && matches!(tool, Tool::Read | Tool::HistoryRead | Tool::HistorySearch);
            let stopped = plan_dangling(&history, true);
            let after_crash = plan_dangling(&history, false);
            let expected = if safe {
                Notice::StoppedRead
            } else {
                Notice::StoppedUnknown
            };
            assert!(
                stopped
                    == [Repair::Stub {
                        call: original,
                        notice: expected
                    }]
            );
            if safe {
                assert!(after_crash == [Repair::ReadCandidate(original)]);
            } else {
                assert!(
                    after_crash
                        == [Repair::Stub {
                            call: original,
                            notice: Notice::OutcomeUnknown
                        }]
                );
            }
        }
    }
}

#[test]
fn pending_placeholder_counts_as_an_answer_for_dangling_repair_and_order_is_stable() {
    let first = call("first", Tool::Write);
    let second = call("second", Tool::HistoryRead);
    let rows = [
        Entry::Other,
        Entry::Call(first),
        Entry::Call(call("first", Tool::Read)),
        Entry::Call(call("pending", Tool::Read)),
        Entry::Result {
            call_id: "pending",
            awaiting_approval: true,
            approval_request_id: Some("request"),
        },
        Entry::Result {
            call_id: "answered",
            awaiting_approval: false,
            approval_request_id: None,
        },
        Entry::Call(call("answered", Tool::Read)),
        Entry::Call(second),
        Entry::Call(second),
    ];
    assert!(
        plan_dangling(&rows, false)
            == [
                Repair::Stub {
                    call: first,
                    notice: Notice::OutcomeUnknown
                },
                Repair::ReadCandidate(second),
            ]
    );
    assert!(plan_dangling(&[], true).is_empty());
}
