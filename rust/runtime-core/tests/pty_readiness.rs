use tianxuan_runtime_core::pty::{
    ForegroundState, PtyReadinessTracker, ReadinessConfig, ReadinessSnapshot, SanitizedChunk,
    SessionStatus::{Exited, Running},
    TerminalSanitizer,
    WaitReason::{InferredIdle, SessionExit, StdinRead},
};

fn tracker() -> PtyReadinessTracker {
    PtyReadinessTracker::new(ReadinessConfig::default(), 0)
}

fn fg(id: i32, input_waiting: bool) -> Option<ForegroundState> {
    Some(ForegroundState {
        process_group_id: id,
        input_waiting,
    })
}

fn marked(tail: &str) -> SanitizedChunk {
    SanitizedChunk {
        text: tail.into(),
        prompt: true,
        prompt_tail: Some(tail.into()),
    }
}

#[test]
fn exact_config_and_snapshot_match_the_kotlin_state() {
    let config = ReadinessConfig::default();
    assert_eq!(
        config,
        ReadinessConfig {
            poll_interval_ms: 50,
            exact_probe_after_ms: 150,
            idle_silence_ms: 3000,
            handoff_grace_ms: 500,
            prompt_tail_grace_ms: 0,
            timeout_ms: 30_000,
        }
    );
    let t = PtyReadinessTracker::new(config, 17);
    assert_eq!(
        t.snapshot(),
        ReadinessSnapshot {
            prompt_seen: false,
            prompt_text_seen: false,
            prompt_tail: String::new(),
            shell_pgid: None,
            last_output_at: 17,
            initializing: false,
        }
    );
}

#[test]
fn complete_split_prompt_and_first_matching_foreground_at_exact_threshold() {
    let mut s = TerminalSanitizer::default();
    let mut t = tracker();
    t.on_data(&s.push("some output\x1b]133;D;1\x07t"), 100);
    assert!(t.snapshot().prompt_seen);
    assert!(!t.snapshot().prompt_text_seen);
    assert_eq!(t.poll(fg(13, false), true, Running, 110), None);
    t.on_data(&s.push("x\x1b[0m> "), 145);
    assert_eq!(t.snapshot().prompt_tail, "tx> ");
    assert!(t.snapshot().prompt_text_seen);
    assert_eq!(t.poll(fg(13, false), true, Running, 149), None);
    assert_eq!(t.poll(fg(99, false), true, Running, 150), None);
    assert_eq!(t.poll(None, true, Running, 150), None);
    assert_eq!(t.poll(fg(13, false), true, Running, 150), Some(StdinRead));
    assert_eq!(t.snapshot().shell_pgid, Some(13));
}

#[test]
fn exit_takes_priority_and_does_not_claim_a_foreground_group() {
    let mut t = tracker();
    t.on_data(&marked("tx> "), 10);
    assert_eq!(t.poll(fg(9, true), true, Exited, 40_000), Some(SessionExit));
    assert_eq!(t.snapshot().shell_pgid, None);
}

#[test]
fn exact_probe_uses_operation_timer_not_the_latest_marker_or_reset() {
    let mut t = tracker();
    t.reset(147);
    t.on_data(&marked(""), 148);
    assert_eq!(t.poll(fg(1, true), true, Running, 149), None);
    assert_eq!(t.poll(fg(1, true), true, Running, 150), Some(StdinRead));
    t.reset_operation_timer(200);
    assert_eq!(t.poll(fg(8, true), true, Running, 349), None);
    assert_eq!(t.poll(fg(8, true), true, Running, 350), Some(StdinRead));
    assert_eq!(t.snapshot().last_output_at, 148);
}

#[test]
fn startup_gate_only_applies_to_probe_and_idle_not_to_the_full_prompt() {
    let mut t = tracker();
    t.set_initializing(true);
    assert_eq!(t.poll(fg(1, true), false, Running, 99999), None);
    assert_eq!(t.poll(fg(1, true), true, Running, 99999), Some(StdinRead));
    assert_eq!(t.poll(None, true, Running, 99999), Some(InferredIdle));
    t.on_data(&marked("tx> "), 100_000);
    assert_eq!(
        t.poll(fg(1, false), false, Running, 100_050),
        Some(StdinRead)
    );
}

#[test]
fn reset_preserves_group_and_initialization_but_clears_all_prompt_evidence() {
    let mut t = tracker();
    t.set_initializing(true);
    t.on_data(&marked("tx> "), 1);
    t.poll(fg(123, false), false, Running, 2);
    let before = t.snapshot();
    t.reset(27);
    let after = t.snapshot();
    assert_eq!(before.prompt_tail, "tx> ");
    assert_eq!(after.shell_pgid, Some(123));
    assert!(after.initializing);
    assert_eq!(after.last_output_at, 27);
    assert!(!after.prompt_seen && !after.prompt_text_seen && after.prompt_tail.is_empty());
    t.on_data(&marked("tx> "), 35);
    assert_eq!(t.poll(fg(999, false), false, Running, 100), None);
}

#[test]
fn async_tail_without_a_marker_is_ignored_and_normal_output_does_not_start_a_new_timer() {
    let mut t = tracker();
    let chunk = SanitizedChunk {
        text: "progress".into(),
        prompt: false,
        prompt_tail: Some("tx> ".into()),
    };
    t.on_data(&chunk, 2999);
    assert_eq!(t.snapshot().prompt_tail, "");
    assert_eq!(t.poll(None, true, Running, 2999), None);
    assert_eq!(t.poll(None, true, Running, 3000), Some(InferredIdle));
}

#[test]
fn handoff_and_partial_prompt_graces_are_distinct_even_without_foreground() {
    let config = ReadinessConfig {
        prompt_tail_grace_ms: 90,
        ..Default::default()
    };
    for (tail, wait) in [
        ("", 3590),
        ("t", 3590),
        ("tx>", 3590),
        ("tx> ", 3500),
        ("other", 3500),
    ] {
        let mut t = PtyReadinessTracker::new(config, 0);
        t.on_data(&marked(tail), 20);
        assert_eq!(t.poll(None, true, Running, 20 + wait - 1), None, "{tail:?}");
        assert_eq!(
            t.poll(None, true, Running, 20 + wait),
            Some(InferredIdle),
            "{tail:?}"
        );
    }
}

#[test]
fn tail_budget_counts_utf16_units_and_never_retains_a_long_payload() {
    let mut t = tracker();
    t.on_data(&marked("abc🚀"), 0);
    assert_eq!(t.snapshot().prompt_tail, "abc🚀"); // 5 UTF-16 units, 7 bytes
    t.on_data(&marked("abcd🚀"), 2);
    assert_eq!(t.snapshot().prompt_tail, "tx> \0");
    assert!(!t.snapshot().prompt_text_seen);
    t.on_data(&marked("tx> "), 3);
    assert!(t.snapshot().prompt_text_seen);
    t.on_data(
        &SanitizedChunk {
            prompt_tail: Some("x".repeat(32768)),
            ..Default::default()
        },
        4,
    );
    assert!(!t.snapshot().prompt_text_seen);
    assert_eq!(t.snapshot().prompt_tail, "tx> \0");
    t.on_data(&marked("tx> "), 5);
    assert!(t.snapshot().prompt_text_seen);
}

#[test]
fn configured_timeout_is_not_an_extra_poll_decision_in_the_source() {
    let mut t = PtyReadinessTracker::new(
        ReadinessConfig {
            timeout_ms: 1,
            ..Default::default()
        },
        100,
    );
    assert_eq!(t.poll(None, true, Running, 101), None);
    assert_eq!(t.poll(None, true, Running, 3100), Some(InferredIdle));
    assert_eq!(t.poll(None, true, Running, 99), None);
}
