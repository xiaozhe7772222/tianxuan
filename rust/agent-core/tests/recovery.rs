use tianxuan_agent_core::event::Payload;
use tianxuan_agent_core::operation::{ApprovalRef, Lane, Operation, Owner, Snapshot};
use tianxuan_agent_core::recovery::{
    plan_lane, Branch, ForeignBranch, Interruption, Plan, Suspension,
};
use tianxuan_agent_core::replay::{Call, Entry, Notice};
use tianxuan_agent_core::tool::Tool;

const WAIT: &str = "waiting_approval";
const INTENT: &str = "tool_intent";
const SETTLED: &str = "tool_settled";

fn op(phase: &'static str) -> Operation<'static> {
    let snapshot = if phase == WAIT {
        Snapshot::waiting(4, Some("c"), Some("r"))
    } else {
        Snapshot {
            round: 4,
            effect_id: Some("c"),
            replay_policy: Some("never"),
            ..Snapshot::new(phase)
        }
    };
    Operation {
        id: "op",
        session_id: "s",
        lane_name: "main",
        status: if phase == WAIT { WAIT } else { "running" },
        phase,
        snapshot: Some(snapshot),
        pending_effect_id: Some("c"),
        replay_policy: Some("never"),
    }
}
fn owner(row: Operation<'static>) -> Owner<'static> {
    Owner::resolve(
        Lane {
            session_id: "s",
            name: "main",
            current_operation_id: Some("op"),
        },
        Some(row),
    )
    .unwrap()
}
fn request() -> ApprovalRef<'static> {
    ApprovalRef {
        id: "r",
        session_id: "s",
        tool_call_id: "c",
        status: "pending",
        operation_id: Some("op"),
        expires_at: 100,
    }
}
fn call(tool: Tool) -> Entry<'static> {
    Entry::Call(Call {
        id: "c",
        tool,
        raw_name: None,
    })
}
fn result(awaiting_approval: bool, approval_request_id: Option<&'static str>) -> Entry<'static> {
    Entry::Result {
        call_id: "c",
        awaiting_approval,
        approval_request_id,
    }
}
fn plan(
    row: Operation<'static>,
    pending: Option<&[ApprovalRef<'static>]>,
    entries: &[Entry<'static>],
) -> Plan<'static> {
    plan_lane(
        Some(owner(row)),
        pending,
        Branch {
            session_id: "s",
            lane_name: "main",
            entries,
        },
        50,
    )
    .unwrap()
}

#[test]
fn clean_has_no_event_and_cross_session_or_sibling_history_is_rejected() {
    let empty = Branch {
        session_id: "s",
        lane_name: "main",
        entries: &[],
    };
    let clean = plan_lane(None, None, empty, 0).unwrap();
    assert!(matches!(clean, Plan::Clean));
    assert!(clean.event_after_commit().is_none());
    for (session_id, lane_name) in [("other", "main"), ("s", "sibling")] {
        let history = Branch {
            session_id,
            lane_name,
            entries: &[],
        };
        assert!(matches!(
            plan_lane(Some(owner(op(INTENT))), Some(&[]), history, 50),
            Err(ForeignBranch)
        ));
    }
}

#[test]
fn existing_review_takes_precedence_even_over_a_matching_wait() {
    let mut row = op(WAIT);
    let snapshot = row.snapshot.as_mut().unwrap();
    snapshot.requires_review = true;
    snapshot.last_error = Some("verify");
    assert!(matches!(
        plan(row, Some(&[request()]), &[]),
        Plan::KeepReview {
            operation_id: "op",
            reason: "verify"
        }
    ));
    row.snapshot.as_mut().unwrap().last_error = None;
    assert!(matches!(
        plan(row, None, &[]),
        Plan::KeepReview {
            reason: "等待人工核验",
            ..
        }
    ));
}

#[test]
fn a_late_sibling_result_does_not_answer_a_pending_question() {
    let entries = [
        call(Tool::AskUser),
        result(true, Some("r")),
        Entry::Result {
            call_id: "other",
            awaiting_approval: false,
            approval_request_id: None,
        },
    ];
    for approved in [
        request(),
        ApprovalRef {
            operation_id: None,
            ..request()
        },
    ] {
        let waiting = plan(op(WAIT), Some(&[approved]), &entries);
        assert!(matches!(waiting, Plan::KeepWaiting { operation_id: "op" }));
        assert!(
            matches!(waiting.event_after_commit(),Some(Payload::RecoveryApplied{operation_id:None,outcome,..}) if outcome=="WaitingApproval")
        );
    }
    assert!(matches!(
        plan(op(WAIT), None, &[]),
        Plan::KeepWaiting { .. }
    ));
    assert!(matches!(
        plan(op(WAIT), Some(&[]), &[]),
        Plan::EndInvalidWait { notice: None, .. }
    ));
}

#[test]
fn expired_wait_points_to_one_notice_only_for_an_unanswered_call() {
    let expired = ApprovalRef {
        expires_at: 50,
        ..request()
    };
    let others = [
        expired,
        ApprovalRef {
            id: "wrong",
            ..request()
        },
        ApprovalRef {
            tool_call_id: "other",
            ..request()
        },
        ApprovalRef {
            operation_id: Some("other"),
            ..request()
        },
        ApprovalRef {
            session_id: "other",
            ..request()
        },
    ];
    let placeholder = [call(Tool::AskUser), result(true, Some("r"))];
    let interrupted = plan(op(WAIT), Some(&others), &placeholder);
    assert!(matches!(
        interrupted,
        Plan::EndInvalidWait {
            operation_id: "op",
            notice: Some(Interruption {
                call_id: "c",
                round: 4,
                notice: Notice::ApprovalUnavailable
            })
        }
    ));
    let answered = [
        call(Tool::AskUser),
        result(true, Some("r")),
        result(false, None),
    ];
    assert!(matches!(
        plan(op(WAIT), Some(&others), &answered),
        Plan::EndInvalidWait { notice: None, .. }
    ));
    let malformed = Operation {
        snapshot: None,
        ..op(WAIT)
    };
    assert!(matches!(
        plan(malformed, Some(&[]), &placeholder),
        Plan::EndInvalidWait {
            notice: Some(Interruption { round: 0, .. }),
            ..
        }
    ));
}

#[test]
fn restore_pending_request_before_receipt_or_after_a_sibling_overwrote_the_wait() {
    for phase in [INTENT, SETTLED] {
        let mut row = op(phase);
        if phase == SETTLED {
            row.pending_effect_id = None;
            row.snapshot.as_mut().unwrap().effect_id = None;
        }
        for entries in [
            vec![call(Tool::AskUser)],
            vec![call(Tool::AskUser), result(true, None)],
            vec![call(Tool::AskUser), result(true, Some("r"))],
        ] {
            let recovered = plan(row, Some(&[request()]), &entries);
            assert!(
                matches!(recovered,Plan::RestoreWait{operation_id:"op",snapshot}
                if snapshot==Snapshot::waiting(4,Some("c"),Some("r")))
            );
        }
    }
}

#[test]
fn answered_conflicting_ambiguous_or_unbound_sibling_requests_do_not_revive() {
    let row = op(SETTLED);
    let candidate = call(Tool::AskUser);
    for history in [
        vec![candidate, result(false, None)],
        vec![candidate, result(true, Some("different"))],
        vec![Entry::Other],
    ] {
        assert!(matches!(
            plan(row, Some(&[request()]), &history),
            Plan::Suspend {
                reason: Suspension::Other,
                ..
            }
        ));
    }
    for requests in [
        vec![
            request(),
            ApprovalRef {
                id: "r2",
                ..request()
            },
        ],
        vec![ApprovalRef {
            operation_id: Some("stale"),
            ..request()
        }],
        vec![ApprovalRef {
            expires_at: 49,
            ..request()
        }],
        vec![ApprovalRef {
            status: "approved",
            ..request()
        }],
    ] {
        assert!(matches!(
            plan(row, Some(&requests), &[candidate]),
            Plan::Suspend { .. }
        ));
    }
    let legacy = ApprovalRef {
        operation_id: None,
        ..request()
    };
    assert!(matches!(
        plan(row, Some(&[legacy]), &[candidate]),
        Plan::RestoreWait { .. }
    ));
    assert!(matches!(
        plan(
            Operation {
                pending_effect_id: None,
                ..row
            },
            Some(&[legacy]),
            &[candidate]
        ),
        Plan::Suspend { .. }
    ));
}

#[test]
fn all_992_replay_flag_and_tool_combinations_require_three_positive_signals() {
    let flags = [None, Some("unknown"), Some("never"), Some("safe")];
    let mut checked = 0;
    for tool in Tool::ALL {
        for raw_name in [None, Some("mcp__fixture__read")] {
            for row_flag in flags {
                for snapshot_flag in flags {
                    let mut row = op(INTENT);
                    row.replay_policy = row_flag;
                    row.snapshot.as_mut().unwrap().replay_policy = snapshot_flag;
                    let history = [Entry::Call(Call {
                        id: "c",
                        tool,
                        raw_name,
                    })];
                    let decision = plan(row, Some(&[]), &history);
                    let safe = matches!(tool, Tool::Read | Tool::HistoryRead | Tool::HistorySearch)
                        && raw_name.is_none()
                        && row_flag == Some("safe")
                        && snapshot_flag == Some("safe");
                    if safe {
                        assert!(matches!(
                            decision,
                            Plan::Suspend {
                                reason: Suspension::ToolIntent,
                                ..
                            }
                        ));
                    } else {
                        assert!(matches!(
                            decision,
                            Plan::RecordUnknown {
                                operation_id: "op",
                                interruption: Interruption {
                                    call_id: "c",
                                    round: 4,
                                    notice: Notice::OutcomeUnknown
                                }
                            }
                        ));
                    }
                    checked += 1;
                }
            }
        }
    }
    assert_eq!(checked, 992);
}

#[test]
fn interrupted_approved_write_is_not_a_pending_approval_or_an_automatic_retry() {
    let approved = ApprovalRef {
        status: "approved",
        ..request()
    };
    let entries = [call(Tool::Write), result(true, Some("r"))];
    let unknown = plan(op(INTENT), Some(&[approved]), &entries);
    assert!(matches!(unknown, Plan::RecordUnknown { .. }));
    assert!(
        matches!(unknown.event_after_commit(),Some(Payload::RecoveryApplied{operation_id:Some(id),outcome,..}) if id=="op"&&outcome=="ToolInterrupted")
    );
    let mut reviewed = op(SETTLED);
    reviewed.snapshot.as_mut().unwrap().requires_review = true;
    assert!(matches!(
        plan(reviewed, Some(&[]), &entries),
        Plan::KeepReview { .. }
    ));
}

#[test]
fn corrupt_and_conflicting_states_request_manual_review() {
    for row in [
        Operation {
            snapshot: None,
            ..op(INTENT)
        },
        Operation {
            phase: SETTLED,
            ..op(INTENT)
        },
    ] {
        assert!(matches!(
            plan(row, None, &[]),
            Plan::Suspend {
                reason: Suspension::CorruptSnapshot,
                ..
            }
        ));
    }
    assert!(Suspension::CorruptSnapshot.requires_review());
    assert_ne!(
        Suspension::CorruptSnapshot.display_reason(),
        Suspension::CorruptSnapshot.stored_reason()
    );
    assert!(Suspension::ConflictingCall.requires_review());
    for entries in [vec![], vec![call(Tool::Write), result(false, None)]] {
        assert!(matches!(
            plan(op(INTENT), None, &entries),
            Plan::Suspend {
                reason: Suspension::ConflictingCall,
                ..
            }
        ));
    }
    let mut mismatch = op(INTENT);
    mismatch.snapshot.as_mut().unwrap().effect_id = Some("other");
    assert!(matches!(
        plan(mismatch, None, &[call(Tool::Read)]),
        Plan::Suspend {
            reason: Suspension::ConflictingCall,
            ..
        }
    ));
    let later = [result(false, None), call(Tool::Write)];
    assert!(matches!(
        plan(op(INTENT), None, &later),
        Plan::RecordUnknown { .. }
    ));
}

#[test]
fn provider_intent_is_a_suspension_not_a_billing_prediction() {
    let provider = plan(op("provider_intent"), None, &[]);
    assert!(matches!(
        provider,
        Plan::Suspend {
            reason: Suspension::ProviderIntent,
            ..
        }
    ));
    assert!(
        matches!(provider.event_after_commit(),Some(Payload::RecoveryApplied{outcome,detail:Some(detail),..})
        if outcome=="Suspended"&&detail.contains("费用无法确定"))
    );
    for phase in ["checkpoint", "provider_settled", "future"] {
        assert!(matches!(
            plan(op(phase), None, &[]),
            Plan::Suspend {
                reason: Suspension::Other,
                ..
            }
        ));
    }
}
