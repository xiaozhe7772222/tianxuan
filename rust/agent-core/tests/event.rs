use std::collections::BTreeSet;
use tianxuan_agent_core::event::{Event, Payload};

fn values() -> [Payload; 12] {
    [
        Payload::OperationStarted {
            operation_id: "op".into(),
            lane_name: "main".into(),
        },
        Payload::operation_finished("op".into(), "main".into(), "aborted".into()),
        Payload::provider_round_started("op".into(), i32::MAX, 0),
        Payload::ProviderRoundSettled {
            operation_id: "op".into(),
            round: 17,
            entry_id: None,
            input_tokens: i64::MAX,
            output_tokens: 9_007_199_254_740_993,
        },
        Payload::ToolCallStarted {
            operation_id: "op".into(),
            tool_call_id: "call".into(),
            tool_name: "read".into(),
        },
        Payload::tool_call_settled("op".into(), "call".into(), "read".into(), false),
        Payload::ApprovalRequested {
            operation_id: None,
            approval_request_id: "stored".into(),
            tool_name: "edit".into(),
            risk_level: "normal".into(),
        },
        Payload::recovery_applied(None, "checkpoint_incomplete".into()),
        Payload::PermissionRequired {
            permission: "WRITE_SETTINGS".into(),
            reason: "授权提示".into(),
        },
        Payload::plan_step_progress("step".into(), "编译".into(), "RUNNING".into()),
        Payload::approval_asked("audit".into(), "edit".into()),
        Payload::ApprovalDecided {
            request_id: "audit".into(),
            outcome: "ALLOWED_ONCE".into(),
        },
    ]
}

#[test]
fn every_event_routes_without_coercing_its_source_name_or_timestamp() {
    let mut names = Vec::new();
    let mut columns = BTreeSet::new();
    for row in include_str!("fixtures/harness-events.tsv").lines().skip(1) {
        let fields: Vec<_> = row.split('\t').collect();
        assert!(columns.insert((fields[0], fields[2])));
        if names.last() != Some(&fields[0]) {
            names.push(fields[0]);
        }
    }
    assert_eq!(columns.len(), 67);
    assert_eq!(names.len(), 12);
    for (payload, name) in values().into_iter().zip(names) {
        let event = Event::new("会话-1", i64::MAX, payload);
        assert_eq!(event.session_id, "会话-1");
        assert_eq!(event.timestamp, i64::MAX);
        assert_eq!(event.payload.kind(), name);
        assert!(event == event.clone());
    }
}

#[test]
fn eight_source_defaults_stay_distinct_from_explicit_optional_values() {
    let events = values();
    assert!(matches!(
        events[1],
        Payload::OperationFinished { detail: None, .. }
    ));
    assert!(matches!(
        events[2],
        Payload::ProviderRoundStarted { model_id: None, .. }
    ));
    assert!(matches!(
        events[5],
        Payload::ToolCallSettled {
            duration_ms: None,
            success: false,
            ..
        }
    ));
    assert!(matches!(
        events[7],
        Payload::RecoveryApplied {
            operation_id: None,
            detail: None,
            ..
        }
    ));
    assert!(
        matches!(&events[9], Payload::PlanStepProgress {dependencies, result_summary:None, ..} if dependencies.is_empty())
    );
    assert!(
        matches!(&events[10], Payload::ApprovalAsked {tool_call_id:None, reason, ..} if reason.is_empty())
    );
    let explicit = Payload::ToolCallSettled {
        operation_id: "op".into(),
        tool_call_id: "call".into(),
        tool_name: "read".into(),
        success: false,
        duration_ms: Some(0),
    };
    assert!(events[5] != explicit);
}

#[test]
fn provider_counters_and_required_nullable_ids_do_not_get_synthetic_values() {
    let events = values();
    assert!(matches!(
        &events[3],
        Payload::ProviderRoundSettled {
            entry_id: None,
            input_tokens: i64::MAX,
            output_tokens: 9_007_199_254_740_993,
            ..
        }
    ));
    assert!(matches!(&events[6], Payload::ApprovalRequested {
        operation_id:None, approval_request_id, ..
    } if approval_request_id == "stored"));
    assert!(matches!(&events[10], Payload::ApprovalAsked {
        request_id, ..
    } if request_id == "audit"));
    assert!(matches!(&events[11], Payload::ApprovalDecided {
        outcome, ..
    } if outcome == "ALLOWED_ONCE"));
}

#[test]
fn planner_dependencies_remain_ordered_and_keep_duplicates() {
    let event = Event::new(
        "s",
        0,
        Payload::PlanStepProgress {
            step_id: "step".into(),
            title: "title".into(),
            status: "PENDING".into(),
            dependencies: vec!["b".into(), "a".into(), "b".into()],
            result_summary: Some(String::new()),
        },
    );
    let copy = event.clone();
    assert!(matches!(&copy.payload, Payload::PlanStepProgress {
        dependencies, result_summary: Some(summary), ..
    } if dependencies == &["b","a","b"] && summary.is_empty()));
}
