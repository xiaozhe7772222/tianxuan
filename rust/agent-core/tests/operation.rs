use tianxuan_agent_core::operation::{
    ApprovalRef, Kind, Lane, Operation, Owner, Phase, ReplayPolicy, Snapshot, Status, MAIN_LANE,
};

fn lane() -> Lane<'static> {
    Lane {
        session_id: "session",
        name: MAIN_LANE,
        current_operation_id: Some("op"),
    }
}
fn operation() -> Operation<'static> {
    Operation {
        id: "op",
        session_id: "session",
        lane_name: "main",
        status: "waiting_approval",
        phase: "waiting_approval",
        snapshot: Some(Snapshot::waiting(4, Some("call"), Some("request"))),
        pending_effect_id: Some("call"),
        replay_policy: Some("never"),
    }
}
fn request() -> ApprovalRef<'static> {
    ApprovalRef {
        id: "request",
        session_id: "session",
        tool_call_id: "call",
        status: "pending",
        operation_id: Some("op"),
        expires_at: i64::MAX,
    }
}
fn owner(op: Operation<'static>) -> Owner<'static> {
    Owner::resolve(lane(), Some(op)).unwrap()
}

#[test]
fn all_fifteen_persisted_tags_round_trip_with_exact_spelling() {
    let mut count = 0;
    for row in include_str!("fixtures/operation.tsv").lines().skip(1) {
        let fields: Vec<_> = row.split('\t').collect();
        if fields[5] != "id" {
            continue;
        }
        let code = fields[3];
        let returned = match fields[4] {
            "Kind" => Kind::from_id(code).unwrap().id(),
            "Status" => Status::from_id(code).unwrap().id(),
            "Phase" => Phase::from_id(code).unwrap().id(),
            "ReplayPolicy" => ReplayPolicy::from_id(code).unwrap().id(),
            _ => panic!("unknown id group"),
        };
        assert_eq!(returned, code);
        count += 1;
    }
    assert_eq!(count, 15);
    assert_eq!(ReplayPolicy::from_id("SAFE"), None);
    assert_eq!(Phase::from_id("unknown"), None);
    assert_eq!(Status::from_id("WAITING_APPROVAL"), None);
}

#[test]
fn fresh_approval_snapshot_has_all_fields_and_no_previous_arguments() {
    let waiting = Snapshot::waiting(4, Some("call"), Some("request"));
    assert_eq!(waiting.phase, "waiting_approval");
    assert_eq!(waiting.round, 4);
    assert_eq!(waiting.effect_kind, Some("tool"));
    assert_eq!(waiting.effect_id, Some("call"));
    assert_eq!(waiting.effect_payload_json, None);
    assert_eq!(waiting.replay_policy, Some("never"));
    assert_eq!(waiting.reserved_entry_id, None);
    assert_eq!(waiting.attempt, 0);
    assert_eq!(waiting.max_attempts, 1);
    assert_eq!(waiting.last_error, None);
    assert_eq!(waiting.approval_request_id, Some("request"));
    assert!(!waiting.requires_review);
    assert_eq!(Snapshot::new("checkpoint").round, 0);
    assert!(Snapshot::new("checkpoint").replay_policy.is_none());
}

#[test]
fn missing_history_foreign_session_sibling_lane_and_replacement_never_own_a_run() {
    assert!(Owner::resolve(lane(), None).is_none());
    for invalid in [
        Lane {
            session_id: "other",
            ..lane()
        },
        Lane {
            name: "sibling",
            ..lane()
        },
        Lane {
            current_operation_id: None,
            ..lane()
        },
        Lane {
            current_operation_id: Some("replacement"),
            ..lane()
        },
    ] {
        assert!(Owner::resolve(invalid, Some(operation())).is_none());
    }
    assert!(owner(operation()).matches_approval(request()));
}

#[test]
fn every_combination_of_ten_ownership_mismatches_fails_closed() {
    for mismatches in 0..1024 {
        let mut op = operation();
        let mut req = request();
        let mut snapshot = op.snapshot.unwrap();
        if mismatches & 1 != 0 {
            op.status = "running";
        }
        if mismatches & 2 != 0 {
            op.phase = "tool_intent";
        }
        if mismatches & 4 != 0 {
            req.session_id = "other";
        }
        if mismatches & 8 != 0 {
            req.tool_call_id = "\u{3000}";
        }
        if mismatches & 16 != 0 {
            req.operation_id = Some("old");
        }
        if mismatches & 32 != 0 {
            op.pending_effect_id = Some("sibling");
        }
        if mismatches & 64 != 0 {
            snapshot.phase = "checkpoint";
        }
        if mismatches & 128 != 0 {
            snapshot.effect_id = Some("call-2");
        }
        if mismatches & 256 != 0 {
            snapshot.approval_request_id = Some("prior");
        }
        op.snapshot = (mismatches & 512 == 0).then_some(snapshot);
        assert_eq!(
            owner(op).matches_approval(req),
            mismatches == 0,
            "mask {mismatches}"
        );
    }
}

#[test]
fn blank_call_is_rejected_even_if_all_three_ids_match() {
    for blank in ["", " ", "\u{1c}", "\u{3000}"] {
        let op = Operation {
            pending_effect_id: Some(blank),
            snapshot: Some(Snapshot::waiting(0, Some(blank), None)),
            ..operation()
        };
        assert!(!owner(op).matches_approval(ApprovalRef {
            tool_call_id: blank,
            operation_id: None,
            ..request()
        }));
    }
}

#[test]
fn legacy_rows_require_the_exact_call_and_one_unexpired_pending_row() {
    let legacy_owner = owner(Operation {
        snapshot: Some(Snapshot::waiting(4, Some("call"), None)),
        ..operation()
    });
    let legacy = ApprovalRef {
        operation_id: None,
        ..request()
    };
    assert!(legacy_owner.matches_approval(legacy));
    assert!(!legacy_owner.matches_approval(ApprovalRef {
        tool_call_id: "other",
        ..legacy
    }));
    let stale = ApprovalRef {
        expires_at: 10,
        ..legacy
    };
    let rejected = ApprovalRef {
        status: "rejected",
        ..legacy
    };
    let duplicate = ApprovalRef {
        id: "other-request",
        ..legacy
    };
    assert!(legacy_owner.matches_approval(stale));
    assert!(legacy_owner
        .single_pending(&[rejected, stale], 10)
        .is_none());
    assert!(legacy_owner
        .single_pending(&[legacy, duplicate], 10)
        .is_none());
    assert!(legacy_owner.single_pending(&[stale, rejected, legacy], 10) == Some(legacy));
    assert!(legacy_owner.single_pending(&[stale], 9) == Some(stale));
    assert!(legacy_owner.single_pending(&[legacy], i64::MAX).is_none());
    assert!(owner(operation()).single_pending(&[legacy, duplicate], 10) == Some(legacy));
}

#[test]
fn malformed_snapshot_requires_review_and_cannot_match() {
    let malformed = owner(Operation {
        snapshot: None,
        ..operation()
    });
    assert!(malformed.requires_review());
    assert!(!malformed.matches_approval(request()));
    assert!(!owner(operation()).requires_review());
    let mut flagged = operation();
    flagged.snapshot.as_mut().unwrap().requires_review = true;
    assert!(owner(flagged).requires_review());
}

#[test]
fn late_parallel_tool_results_cannot_clear_a_different_live_approval() {
    let waiting = owner(operation());
    assert!(waiting.keep_waiting("tool_settled", Some("sibling")));
    assert!(waiting.keep_waiting("tool_settled", None));
    assert!(!waiting.keep_waiting("tool_settled", Some("call")));
    assert!(!waiting.keep_waiting("provider_settled", Some("sibling")));
    assert!(!owner(Operation {
        status: "running",
        ..operation()
    })
    .keep_waiting("tool_settled", None));
}
