use tianxuan_agent_core::{
    approval::{args_hash, plan_claim, Claim, Context, Reply, Request, Session, Slot},
    grants::{
        can_remember, Call, Consent, Gates, SessionGrants, Settlement, MAX_GRANTS_PER_SESSION,
    },
    operation::{Lane, Operation, Owner, Snapshot},
    tool::Tool,
};

const ARGS: &str = r#"{"path":"notes/a.txt","content":"draft"}"#;
fn call() -> Call<'static> {
    Call {
        session_id: "s",
        workspace: "/work",
        tool: Tool::Write,
        raw_name: None,
        risk_level: "normal",
        arguments_json: ARGS,
    }
}

fn gates(c: Call<'_>) -> Gates<'_> {
    Gates {
        session: Some(Session {
            id: c.session_id,
            workspace: Some(c.workspace),
        }),
        blocked_by_plan: false,
        policy_requires_approval: true,
        allow_approval_request: true,
    }
}

fn request<'a>(call: Call<'a>, hash: &'a str) -> Request<'a> {
    Request {
        id: "req",
        session_id: call.session_id,
        tool_call_id: "original",
        tool_name: call.raw_name.unwrap_or(call.tool.api_name()),
        arguments_json: call.arguments_json,
        workspace: call.workspace,
        risk_level: call.risk_level,
        reason: "test",
        summary: "synthetic",
        status: "pending",
        created_at: 1,
        resolved_at: None,
        operation_id: Some("op"),
        args_hash: hash,
        expires_at: 100,
    }
}

fn claim(row: Request<'_>, reply: Reply) -> Claim<'_> {
    let lane = Lane {
        session_id: row.session_id,
        name: "main",
        current_operation_id: Some("op"),
    };
    let owner = Owner::resolve(
        lane,
        Some(Operation {
            id: "op",
            session_id: row.session_id,
            lane_name: "main",
            status: "waiting_approval",
            phase: "waiting_approval",
            pending_effect_id: Some(row.tool_call_id),
            snapshot: Some(Snapshot::waiting(2, Some(row.tool_call_id), Some(row.id))),
            replay_policy: Some("never"),
        }),
    );
    let ctx = Context {
        session: Some(Session {
            id: row.session_id,
            workspace: Some(row.workspace),
        }),
        owner,
        now_ms: 10,
    };
    plan_claim(row, Some(row), reply, Slot::Idle, ctx).unwrap()
}

fn record(cache: &mut SessionGrants, c: Call<'_>) -> bool {
    let hash = args_hash(c.arguments_json);
    let row = request(c, &hash);
    let reply = if row.tool_name == "ask_user" {
        Reply::AnswerQuestion
    } else {
        Reply::ApproveTool
    };
    cache.record_after_settlement(
        claim(row, reply),
        Consent::ForSession,
        Settlement::MarkedSuccess,
        11,
    )
}

fn hit(cache: &SessionGrants, c: Call<'_>) -> bool {
    cache.granted_by_session(c, gates(c))
}

#[test]
fn all_tool_names_both_raw_shapes_and_unknown_risks() {
    let mut seen = Vec::new();
    for line in include_str!("fixtures/grants.tsv").lines().skip(1) {
        let (name, value) = line.split_once('\t').unwrap();
        let tool = Tool::from_persisted(name).unwrap();
        seen.push(tool);
        let eligible = value.parse::<bool>().unwrap();
        for raw_name in [None, Some(name)] {
            for risk_level in [
                "normal", "", "high", " NORMAL ", "Normal", "unknown", "critical",
            ] {
                let c = Call {
                    tool,
                    raw_name,
                    risk_level,
                    ..call()
                };
                let hash = args_hash(c.arguments_json);
                let expected = eligible && risk_level == "normal";
                let mut grants = SessionGrants::default();
                assert_eq!(can_remember(request(c, &hash)), expected, "{name}");
                assert_eq!(record(&mut grants, c), expected, "{name}");
                assert_eq!(hit(&grants, c), expected, "{name}");
            }
        }
    }
    assert_eq!(seen, Tool::ALL);
}

#[test]
fn only_a_valid_approved_tool_explicit_choice_and_final_mark_are_enough() {
    assert!(Consent::default() == Consent::Once);
    let hash = args_hash(ARGS);
    for reply in [Reply::Reject, Reply::ApproveTool, Reply::AnswerQuestion] {
        let row = Request {
            tool_name: if reply == Reply::AnswerQuestion {
                "ask_user"
            } else {
                "write"
            },
            ..request(call(), &hash)
        };
        for choice in [Consent::Once, Consent::ForSession] {
            for settlement in [
                Settlement::Uncommitted,
                Settlement::ResultOnly,
                Settlement::MarkedFailure,
                Settlement::MarkedSuccess,
            ] {
                let mut cache = SessionGrants::default();
                let expected = reply == Reply::ApproveTool
                    && choice == Consent::ForSession
                    && settlement == Settlement::MarkedSuccess;
                assert_eq!(
                    cache.record_after_settlement(claim(row, reply), choice, settlement, 12),
                    expected
                );
                assert_eq!(hit(&cache, call()), expected);
            }
        }
    }
}

#[test]
fn eligibility_is_not_a_grant_and_digest_or_expiry_changes_fail_closed() {
    let hash = args_hash(ARGS);
    let row = request(call(), &hash);
    for value in ["", " ", "\u{00a0}\u{001c}"] {
        assert!(!can_remember(Request {
            session_id: value,
            ..row
        }));
        assert!(!can_remember(Request {
            workspace: value,
            ..row
        }));
        assert!(!can_remember(Request {
            args_hash: value,
            ..row
        }));
    }
    for status in [
        "failed", "approved", "executed", "rejected", "expired", "unknown",
    ] {
        assert!(!can_remember(Request { status, ..row }));
    }
    let mut cache = SessionGrants::default();
    let changed = Request {
        arguments_json: "malformed",
        ..row
    };
    assert!(can_remember(changed));
    for (candidate, now_ms) in [
        (changed, 11),
        (
            Request {
                args_hash: "",
                ..row
            },
            11,
        ),
        (
            Request {
                expires_at: 10,
                ..row
            },
            11,
        ),
        (row, 100),
        (row, 101),
    ] {
        assert!(!cache.record_after_settlement(
            claim(candidate, Reply::ApproveTool),
            Consent::ForSession,
            Settlement::MarkedSuccess,
            now_ms
        ));
    }
    assert!(!hit(&cache, call()));
    assert!(cache.record_after_settlement(
        claim(row, Reply::ApproveTool),
        Consent::ForSession,
        Settlement::MarkedSuccess,
        99
    ));
    assert!(hit(&cache, call()));
}

#[test]
fn exact_scope_never_expands_to_an_alias_other_workspace_or_session() {
    let mut grants = SessionGrants::default();
    assert!(record(&mut grants, call()));
    assert!(hit(
        &grants,
        Call {
            raw_name: Some("write"),
            ..call()
        }
    ));
    for changed in [
        Call {
            session_id: "s2",
            ..call()
        },
        Call {
            workspace: "/work/",
            ..call()
        },
        Call {
            workspace: "/other",
            ..call()
        },
        Call {
            tool: Tool::Edit,
            ..call()
        },
        Call {
            tool: Tool::Mcp,
            raw_name: Some("write"),
            ..call()
        },
        Call {
            raw_name: Some("WRITE"),
            ..call()
        },
        Call {
            raw_name: Some("renamed"),
            ..call()
        },
        Call {
            risk_level: "high",
            ..call()
        },
        Call {
            risk_level: "unknown",
            ..call()
        },
    ] {
        assert!(!hit(&grants, changed));
    }
    for value in [
        "mcp",
        "mcp__notes__view",
        "mcp__notes__view__abcd",
        "use_capability",
        "host",
        "future",
        " base ",
    ] {
        let c = Call {
            tool: Tool::legacy_lookup(value),
            raw_name: Some(value),
            ..call()
        };
        assert!(!record(&mut grants, c));
        assert!(!hit(&grants, c));
    }
    assert!(record(
        &mut grants,
        Call {
            tool: Tool::Base,
            ..call()
        }
    ));
    assert!(!hit(
        &grants,
        Call {
            tool: Tool::Base,
            raw_name: Some("future"),
            ..call()
        }
    ));
}

#[test]
fn no_path_content_parameter_order_or_command_prefix_inheritance() {
    let mut grants = SessionGrants::default();
    assert!(record(&mut grants, call()));
    for arguments_json in [
        r#"{"path":"notes/b.txt","content":"draft"}"#,
        r#"{"path":"notes/sub/a.txt","content":"draft"}"#,
        r#"{"path":"notes/a.txt","content":"revised"}"#,
        r#"{"path":"notes/a.txt", "content":"draft"}"#,
        r#"{"content":"draft","path":"notes/a.txt"}"#,
    ] {
        assert!(!hit(
            &grants,
            Call {
                arguments_json,
                ..call()
            }
        ));
    }
    let root = Call {
        arguments_json: r#"{"path":"/sdcard"}"#,
        ..call()
    };
    assert!(record(&mut grants, root));
    for arguments_json in [r#"{"path":"report.md"}"#, r#"{"path":"/sdcard/other.bin"}"#] {
        assert!(!hit(
            &grants,
            Call {
                arguments_json,
                ..root
            }
        ));
    }
    let base = Call {
        tool: Tool::Base,
        arguments_json: r#"{"command":"example render notes"}"#,
        ..call()
    };
    assert!(record(&mut grants, base));
    assert!(hit(&grants, base));
    assert!(!hit(
        &grants,
        Call {
            tool: Tool::Process,
            ..base
        }
    ));
    for arguments_json in [
        r#"{"command":"example render draft"}"#,
        r#"{"command":"FORMAT=text example render notes"}"#,
    ] {
        assert!(!hit(
            &grants,
            Call {
                arguments_json,
                ..base
            }
        ));
    }
}

#[test]
fn plan_background_and_stale_session_are_not_overridden() {
    let mut cache = SessionGrants::default();
    assert!(record(&mut cache, call()));
    for session in [
        None,
        Some(Session {
            id: "s",
            workspace: None,
        }),
        Some(Session {
            id: "s",
            workspace: Some("/moved"),
        }),
        Some(Session {
            id: "other",
            workspace: Some("/work"),
        }),
        gates(call()).session,
    ] {
        for blocked_by_plan in [true, false] {
            for allow_approval_request in [true, false] {
                for policy_requires_approval in [true, false] {
                    let expected = !blocked_by_plan
                        && policy_requires_approval
                        && allow_approval_request
                        && session.is_some_and(|s| s.id == "s" && s.workspace == Some("/work"));
                    assert_eq!(
                        cache.granted_by_session(
                            call(),
                            Gates {
                                session,
                                blocked_by_plan,
                                allow_approval_request,
                                policy_requires_approval
                            }
                        ),
                        expected
                    );
                }
            }
        }
    }
    assert!(!hit(
        &cache,
        Call {
            workspace: "/moved",
            ..call()
        }
    ));
    assert!(hit(&cache, call()));
}

#[test]
fn sixty_four_per_session_regrant_refreshes_but_read_does_not() {
    assert_eq!(MAX_GRANTS_PER_SESSION, 64);
    let mut cache = SessionGrants::default();
    let other = Call {
        session_id: "other",
        ..call()
    };
    assert!(record(&mut cache, other));
    let args: Vec<_> = (1..=65)
        .map(|index| format!(r#"{{"path":"file-{index}"}}"#))
        .collect();
    let item = |i: usize| Call {
        arguments_json: args[i - 1].as_str(),
        ..call()
    };
    for i in 1..=64 {
        assert!(record(&mut cache, item(i)));
    }
    assert!(record(&mut cache, item(1)));
    assert!(hit(&cache, item(2)));
    assert!(record(&mut cache, item(65)));
    for i in 1..=65 {
        assert_eq!(hit(&cache, item(i)), i != 2);
    }
    assert!(hit(&cache, other));
}

#[test]
fn revoke_and_restart_are_scoped_and_forget_grants() {
    let mut grants = SessionGrants::default();
    let sibling = Call {
        session_id: "other",
        ..call()
    };
    assert!(record(&mut grants, call()));
    assert!(record(&mut grants, sibling));
    assert!(!hit(&SessionGrants::default(), call()));
    grants.revoke_session("s");
    grants.revoke_session("s");
    assert!(!hit(&grants, call()));
    assert!(hit(&grants, sibling));
}
