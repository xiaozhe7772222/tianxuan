use std::collections::HashSet;
use tianxuan_agent_core::approval::{
    args_hash, evaluate, final_status, invalidation, invalidation_message, plan_claim,
    ttl_for_new_request, Context, FollowUp, RecheckFailure, Reply, Request, Session, Slot, State,
    REJECTION_MESSAGE,
};
use tianxuan_agent_core::operation::{Lane, Operation, Owner, Snapshot};

fn request() -> Request<'static> {
    Request {
        id: "r",
        session_id: "s",
        tool_call_id: "c",
        tool_name: "write",
        arguments_json: "{}",
        workspace: "/work",
        risk_level: "normal",
        reason: "reason",
        summary: "summary",
        status: "pending",
        created_at: 1,
        resolved_at: None,
        operation_id: Some("op"),
        args_hash: "44136fa355b3678a1146ad16f7e8649e94fb4fc21fe77e8310c060f61caaff8a",
        expires_at: 100,
    }
}

fn context(id: &'static str, lane_name: &'static str) -> Context<'static> {
    let lane = Lane {
        session_id: "s",
        name: lane_name,
        current_operation_id: Some(id),
    };
    let row = Operation {
        id,
        session_id: "s",
        lane_name,
        status: "waiting_approval",
        phase: "waiting_approval",
        snapshot: Some(Snapshot::waiting(1, Some("c"), Some("r"))),
        pending_effect_id: Some("c"),
        replay_policy: Some("never"),
    };
    Context {
        session: Some(Session {
            id: "s",
            workspace: Some("/work"),
        }),
        owner: Owner::resolve(lane, Some(row)),
        now_ms: 50,
    }
}
fn live() -> Context<'static> {
    context("op", "main")
}

#[test]
fn exact_utf8_hash_not_canonical_json_or_normalized_unicode() {
    let mut seen = HashSet::new();
    for line in include_str!("fixtures/approval-hashes.tsv").lines().skip(1) {
        let (digest, args) = line.split_once('\t').unwrap();
        assert_eq!(args_hash(args), digest);
        assert!(seen.insert(digest));
    }
    assert_eq!(seen.len(), 10);
    assert_eq!(ttl_for_new_request("write"), 600_000);
    assert_eq!(ttl_for_new_request("ask_user"), 1_800_000);
}

#[test]
fn approved_and_rejected_claims_are_not_final_execution_results() {
    for (approved, state) in [(true, State::Approved), (false, State::Rejected)] {
        let v = evaluate(request(), approved, live());
        assert!(!v.is_invalid());
        assert_eq!(v.claim_status, state);
    }
    assert_eq!(final_status(true, true), State::Executed);
    assert_eq!(final_status(true, false), State::Failed);
    assert_eq!(final_status(false, true), State::Rejected);
    assert_eq!(final_status(false, false), State::Rejected);
    assert!(invalidation_message("过期").contains("未执行"));
    assert!(REJECTION_MESSAGE.contains("用户拒绝"));
}

#[test]
fn expiry_digest_deleted_session_workspace_then_owner_is_the_observable_order() {
    for approval in [false, true] {
        let mut ctx = Context {
            now_ms: 100,
            owner: None,
            session: None,
        };
        let tampered = Request {
            arguments_json: "{\"a\":1}",
            ..request()
        };
        let expired = evaluate(tampered, approval, ctx);
        assert_eq!(expired.claim_status, State::Expired);
        assert_eq!(
            expired.invalidation_reason.as_deref(),
            Some("该审批已过期（等待超过 10 分钟）")
        );
        ctx.now_ms = 99;
        let digest = evaluate(tampered, approval, ctx);
        assert_eq!(digest.claim_status, State::Failed);
        assert!(digest.invalidation_reason.unwrap().contains("摘要"));
        assert!(invalidation(request(), ctx).unwrap().contains("已删除"));
        ctx.session = Some(Session {
            id: "s",
            workspace: None,
        });
        assert_eq!(
            invalidation(request(), ctx).as_deref(),
            Some("会话工作区已变更（审批时：/work，当前：无）")
        );
        ctx.session = live().session;
        assert!(invalidation(request(), ctx).unwrap().contains("接管"));
    }
}

#[test]
fn absent_session_and_empty_workspace_are_distinct_and_legacy_does_not_skip_live_matching() {
    let legacy = Request {
        args_hash: "",
        operation_id: None,
        workspace: "",
        expires_at: i64::MAX,
        ..request()
    };
    let ctx = Context {
        session: Some(Session {
            id: "s",
            workspace: None,
        }),
        ..live()
    };
    assert!(invalidation(legacy, ctx).is_none());
    assert!(invalidation(
        legacy,
        Context {
            session: None,
            ..ctx
        }
    )
    .is_some());
    assert!(invalidation(
        legacy,
        Context {
            session: Some(Session {
                id: "other",
                workspace: None
            }),
            ..ctx
        }
    )
    .is_some());
    assert!(invalidation(
        Request {
            tool_call_id: "sibling",
            ..legacy
        },
        ctx
    )
    .is_some());
    assert!(invalidation(
        Request {
            id: "different",
            ..legacy
        },
        ctx
    )
    .is_some());
    assert!(invalidation(
        legacy,
        Context {
            now_ms: i64::MAX,
            ..ctx
        }
    )
    .is_some());
    assert!(invalidation(request(), context("op", "child")).is_some());
}

fn modifications(r: Request<'static>) -> [Request<'static>; 15] {
    [
        Request { id: "other", ..r },
        Request {
            session_id: "other",
            ..r
        },
        Request {
            tool_call_id: "other",
            ..r
        },
        Request {
            tool_name: "edit",
            ..r
        },
        Request {
            arguments_json: "{ }",
            ..r
        },
        Request {
            workspace: "/other",
            ..r
        },
        Request {
            risk_level: "high",
            ..r
        },
        Request {
            reason: "changed",
            ..r
        },
        Request {
            summary: "changed",
            ..r
        },
        Request {
            status: "rejected",
            ..r
        },
        Request { created_at: 2, ..r },
        Request {
            resolved_at: Some(99),
            ..r
        },
        Request {
            operation_id: None,
            ..r
        },
        Request { args_hash: "", ..r },
        Request {
            expires_at: 101,
            ..r
        },
    ]
}

#[test]
fn every_frozen_field_is_compared_before_claim_and_only_resolution_time_may_vary_after_approval() {
    let original = request();
    let claim = plan_claim(
        original,
        Some(original),
        Reply::ApproveTool,
        Slot::Idle,
        live(),
    )
    .unwrap();
    assert_eq!(claim.owner_id(), "op");
    assert_eq!(claim.follow_up(), FollowUp::RecheckTool);
    for mut changed in modifications(original) {
        assert!(plan_claim(
            original,
            Some(changed),
            Reply::ApproveTool,
            Slot::Idle,
            live()
        )
        .is_none());
        assert!(!claim.compare_and_claim(&mut changed, 50));
    }
    let mut claimed = original;
    assert!(claim.compare_and_claim(&mut claimed, 50));
    assert_eq!(claimed.status, "approved");
    assert_eq!(claimed.resolved_at, Some(50));
    assert!(!claim.compare_and_claim(&mut claimed, 51));
    assert_eq!(claimed.resolved_at, Some(50));
    assert!(claim.recheck_tool(Some(claimed), live()).is_ok());
    for (i, changed) in modifications(claimed).into_iter().enumerate() {
        assert_eq!(claim.recheck_tool(Some(changed), live()).is_ok(), i == 11);
    }
    assert_eq!(
        claim.recheck_tool(None, live()),
        Err(RecheckFailure::ChangedRecord)
    );
}

#[test]
fn cancellation_removed_jobs_or_wrong_request_kinds_never_turn_an_answer_into_a_tool_grant() {
    let tool = request();
    let question = Request {
        tool_name: "ask_user",
        ..tool
    };
    for slot in [Slot::Cancelling, Slot::Tombstoned, Slot::Occupied] {
        assert!(plan_claim(tool, Some(tool), Reply::ApproveTool, slot, live()).is_none());
    }
    assert!(plan_claim(tool, None, Reply::ApproveTool, Slot::Idle, live()).is_none());
    assert!(plan_claim(tool, Some(tool), Reply::AnswerQuestion, Slot::Idle, live()).is_none());
    assert!(plan_claim(
        question,
        Some(question),
        Reply::ApproveTool,
        Slot::Idle,
        live()
    )
    .is_none());
    for (request, reply, expected) in [
        (question, Reply::AnswerQuestion, FollowUp::FormatAnswer),
        (question, Reply::Reject, FollowUp::RecordRejection),
        (tool, Reply::Reject, FollowUp::RecordRejection),
    ] {
        let plan = plan_claim(request, Some(request), reply, Slot::Idle, live()).unwrap();
        assert_eq!(plan.follow_up(), expected);
        assert_eq!(
            plan.recheck_tool(Some(request), live()),
            Err(RecheckFailure::NotAToolApproval)
        );
    }
}

#[test]
fn no_longer_pending_or_foreign_owner_is_ignored_not_claimed_as_a_failure() {
    for status in [
        "approved", "rejected", "executed", "failed", "expired", "unknown",
    ] {
        let row = Request {
            status,
            ..request()
        };
        assert!(plan_claim(row, Some(row), Reply::ApproveTool, Slot::Idle, live()).is_none());
    }
    let row = request();
    for ctx in [
        context("new", "main"),
        context("op", "other"),
        Context {
            owner: None,
            ..live()
        },
    ] {
        assert!(plan_claim(row, Some(row), Reply::ApproveTool, Slot::Idle, ctx).is_none());
    }
    for (bad, state) in [
        (
            Request {
                expires_at: 50,
                ..row
            },
            State::Expired,
        ),
        (
            Request {
                args_hash: "incorrect",
                ..row
            },
            State::Failed,
        ),
    ] {
        let plan = plan_claim(bad, Some(bad), Reply::ApproveTool, Slot::Idle, live()).unwrap();
        assert_eq!(plan.verdict().claim_status, state);
        assert_eq!(plan.follow_up(), FollowUp::RecordInvalid);
    }
}

#[test]
fn mutation_lock_boundary_rechecks_time_workspace_and_the_original_owner_of_an_unbound_row() {
    let observed = Request {
        operation_id: None,
        ..request()
    };
    let claim = plan_claim(
        observed,
        Some(observed),
        Reply::ApproveTool,
        Slot::Idle,
        live(),
    )
    .unwrap();
    let mut row = observed;
    assert!(claim.compare_and_claim(&mut row, 50));
    assert_eq!(
        claim.recheck_tool(
            Some(row),
            Context {
                now_ms: 100,
                ..live()
            }
        ),
        Err(RecheckFailure::Invalidated)
    );
    let moved = Context {
        session: Some(Session {
            id: "s",
            workspace: Some("/other"),
        }),
        ..live()
    };
    assert_eq!(
        claim.recheck_tool(Some(row), moved),
        Err(RecheckFailure::Invalidated)
    );
    assert_eq!(
        claim.recheck_tool(Some(row), context("replacement", "main")),
        Err(RecheckFailure::ReplacedOwner)
    );
}
