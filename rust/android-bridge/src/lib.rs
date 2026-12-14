//! Pointer-free task policy, synthetic examples and local budget preview.
//! This is not a general JNI bridge, storage migration or runtime session API.
mod builtin_chat;

use tianxuan_agent_core::{
    context::{folding::FoldingLine, tokens::Estimate, Source},
    message::projector::ToolCallMode,
    session::assembler::{prepare_assembly, ModelSlice, PreferenceReads},
    status::Status,
};

fn decode(code: u32) -> Option<Status> {
    use Status::*;
    match code {
        0 => Some(Queued),
        1 => Some(Running),
        2 => Some(WaitingApproval),
        3 => Some(Recovering),
        4 => Some(Suspended),
        5 => Some(Failed),
        6 => Some(Completed),
        7 => Some(Cancelled),
        _ => None,
    }
}

/// Version of the public numeric-code and result-code contract.
#[no_mangle]
pub extern "C" fn tianxuan_bridge_abi_version() -> u32 {
    1
}

/// Return 1 for allowed, 0 for denied, or -1 for unknown input code.
#[no_mangle]
pub extern "C" fn tianxuan_task_transition(from: u32, to: u32) -> i32 {
    match (decode(from), decode(to)) {
        (Some(from), Some(to)) => i32::from(from.allows(to)),
        _ => -1,
    }
}

/// 内置合成自检 (built-in synthetic samples), never a live workspace check.
/// No paths, permissions, user data or pointers cross this boundary.
/// 1: three rows, 2: empty, 3: failed re-read, 4: false result rejected,
/// 5: interrupted registration. Passing 3..=5 verifies fault handling only.
/// Only a sample's own exact code passes. -1: unknown ID; -2: mismatch
/// or caught unwind. Process aborts (including OOM) cannot be caught.
#[no_mangle]
pub extern "C" fn tianxuan_builtin_workspace_selftest_v1(id: u32) -> i32 {
    checked_sample(id, tianxuan_workspace_archive::samples::workspace_sample_v1)
}

fn checked_sample(id: u32, replay: impl FnOnce(u32) -> i32 + std::panic::UnwindSafe) -> i32 {
    let expected = match id {
        1 => 101,
        2 => 102,
        3 => 103,
        4 => 104,
        5 => 105,
        _ => return -1,
    };
    match std::panic::catch_unwind(|| replay(id)) {
        Ok(actual) if actual == expected => actual,
        _ => -2,
    }
}

// Wire limits are fixed for this optional v1 symbol, independent of
// the wider domain accepted by the historical settings reader.
const HISTORY_BIAS: i32 = 0x0100_0000;
const HISTORY_MIN: i32 = -14_492;
const HISTORY_MAX: i32 = 1_991_808;

/// Local empty-layer configuration preview only. Always assume token
/// folding is enabled, with no model override and no current transcript.
/// No model, task, workspace, storage, permission or tool is activated.
///
/// window: 4,000..=2,000,000; ratio: 10..=100 (integer percent);
/// reserve_policy: 0 = pure chat, 1 = include the protocol reserve.
/// Reject invalid values BEFORE any FFI narrowing on the caller side.
/// -1 = invalid input, -2 = unavailable, arithmetic wrap or caught unwind.
/// A process abort (including OOM) cannot be caught.
/// Otherwise ONLY 16,762,724..=18,769,024 is valid. Subtract 16,777,216
/// to recover signed tokens. A zero or negative result is meaningful.
/// Not a provider quota, charge, current usage or permission to send.
#[no_mangle]
pub extern "C" fn tianxuan_session_history_limit_v1(
    window: u32,
    ratio: u32,
    reserve_policy: u32,
) -> i32 {
    checked_limit(window, ratio, reserve_policy, local_limit)
}

fn checked_limit(
    window: u32,
    ratio: u32,
    policy: u32,
    measure: impl FnOnce(i32, i32, bool) -> Option<Estimate> + std::panic::UnwindSafe,
) -> i32 {
    if !(4_000..=2_000_000).contains(&window) || !(10..=100).contains(&ratio) || policy > 1 {
        return -1;
    }
    match std::panic::catch_unwind(|| measure(window as i32, ratio as i32, policy == 0)) {
        Ok(Some(value))
            if !value.arithmetic_wrapped && (HISTORY_MIN..=HISTORY_MAX).contains(&value.tokens) =>
        {
            HISTORY_BIAS + value.tokens
        }
        _ => -2,
    }
}

fn local_limit(window: i32, ratio: i32, pure_chat: bool) -> Option<Estimate> {
    // Blank identifiers deliberately select the explicit fallback budget;
    // protocol shape affects accounting only, never tool registration.
    let model = ModelSlice {
        pure_chat_mode: pure_chat,
        vision_enabled: false,
        tool_call_mode: ToolCallMode::Native,
        ..ModelSlice::new("", "")
    };
    let prepared = prepare_assembly(model, PreferenceReads::values(true, ratio, window)).ok()?;
    let input = prepared.pre_fold;
    if prepared.budget_source != Source::Fallback
        || input.budget_tokens != window
        || !input.compaction_enabled
        || input.folding_ratio_percent != ratio
        || input.compaction_reserve_tokens.is_some()
    {
        return None;
    }
    Some(
        FoldingLine {
            budget: input.budget_tokens,
            ratio_percent: input.folding_ratio_percent,
            system_tokens: 0, // Explicit empty-layer scenario, not a missing session read.
            reserve_tokens: input.compaction_reserve_tokens,
            tool_schema_reserve_tokens: input.tool_schema_reserve_tokens,
        }
        .limit_v0460(),
    )
}

/// Read one word of an immutable built-in chat example, never a live session.
/// Only (sample=3, slot=0..=4) and (sample=7, slot=0..=2) exist. Both inputs
/// must be validated before any FFI narrowing. -1: invalid address. -2: no
/// complete matching projection or caught unwind. Aborts cannot be caught.
///
/// Eight hexadecimal digits, high to low. All positions are raw transcript
/// indices plus one, with 0 for absent. No text, IDs or permissions cross FFI.
/// Header: 5, sample, 0, 3 (rows), row count, prompt, latest active call, 0.
/// Item:   5, sample, slot, position, card, phase, receipt position, 0.
/// Card: 1 user, 3 ordinary call, 4 subagent call. Phase: 0 not applicable,
/// 1 running, 2 waiting, 5 unknown, 6 success. Other values are not returned
/// by these two examples. No state represents authorization, execution or
/// permission to retry. Validate the entire frame before displaying any row.
#[no_mangle]
pub extern "C" fn tianxuan_builtin_chat_item_v1(sample: u32, slot: u32) -> i32 {
    builtin_chat::item(sample, slot)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_wire_codes_match_the_policy() {
        let statuses = [
            Status::Queued,
            Status::Running,
            Status::WaitingApproval,
            Status::Recovering,
            Status::Suspended,
            Status::Failed,
            Status::Completed,
            Status::Cancelled,
        ];
        assert_eq!(tianxuan_bridge_abi_version(), 1);
        for (f, &from) in statuses.iter().enumerate() {
            for (t, &to) in statuses.iter().enumerate() {
                assert_eq!(
                    tianxuan_task_transition(f as u32, t as u32),
                    i32::from(from.allows(to))
                );
            }
        }
    }

    #[test]
    fn malformed_ids_never_allow_transition() {
        assert_eq!(tianxuan_task_transition(8, 0), -1);
        assert_eq!(tianxuan_task_transition(0, u32::MAX), -1);
        assert_eq!(tianxuan_task_transition(u32::MAX, 8), -1);
    }

    #[test]
    fn synthetic_v1_is_scalar_and_preserves_the_task_contract() {
        let version: extern "C" fn() -> u32 = tianxuan_bridge_abi_version;
        let task: extern "C" fn(u32, u32) -> i32 = tianxuan_task_transition;
        let check: extern "C" fn(u32) -> i32 = tianxuan_builtin_workspace_selftest_v1;
        for (id, expected) in [(1, 101), (2, 102), (3, 103), (4, 104), (5, 105)] {
            assert_eq!(check(id), expected);
            assert_eq!(version(), 1);
            assert_eq!(task(0, 1), 1);
            assert_eq!(task(6, 0), 0);
            assert_eq!(task(8, 7), -1);
        }
    }

    #[test]
    fn no_aliasing_or_execution_for_unknown_ids() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let called = AtomicBool::new(false);
        let reject = |id| {
            if !(1..=5).contains(&id) {
                assert_eq!(tianxuan_builtin_workspace_selftest_v1(id), -1);
                let result = checked_sample(id, |_| {
                    called.store(true, Ordering::Relaxed);
                    101
                });
                assert_eq!(result, -1);
            }
        };
        for id in 0..=u32::from(u16::MAX) {
            reject(id);
        }
        for bit in 0..32 {
            for id in 0..=5 {
                reject((1 << bit) | id);
                reject(!((1 << bit) | id));
            }
        }
        assert!(!called.load(Ordering::Relaxed));
    }

    #[test]
    fn wrong_positive_codes_and_failed_replays_never_pass() {
        for (id, expected) in [(1, 101), (2, 102), (3, 103), (4, 104), (5, 105)] {
            for code in [
                i32::MIN,
                -2,
                -1,
                0,
                1,
                100,
                101,
                102,
                103,
                104,
                105,
                106,
                i32::MAX,
            ] {
                let actual = checked_sample(id, |_| code);
                assert_eq!(actual, if code == expected { expected } else { -2 });
            }
            #[cfg(panic = "unwind")]
            assert_eq!(checked_sample(id, |_| panic!("synthetic fault")), -2);
        }
    }

    #[test]
    fn history_wire_preserves_signed_limits_without_reusing_existing_codes() {
        let preview: extern "C" fn(u32, u32, u32) -> i32 = tianxuan_session_history_limit_v1;
        for (window, ratio, policy, tokens) in [
            (4000, 10, 1, -14_492),
            (2_000_000, 100, 0, 1_991_808),
            (8190, 100, 0, -2),
            (8191, 100, 0, -1),
            (8192, 100, 0, 0),
            (8193, 100, 0, 1),
            (14891, 100, 1, -1),
            (14892, 100, 1, 0),
            (14893, 100, 1, 1),
            (16384, 90, 0, 6553),
            (16384, 90, 1, -147),
            (16384, 91, 1, 17),
        ] {
            let wire = preview(window, ratio, policy);
            assert_eq!(wire, 16_777_216 + tokens);
            assert!((16_762_724..=18_769_024).contains(&wire));
            assert_eq!(tianxuan_bridge_abi_version(), 1);
            assert_eq!(tianxuan_task_transition(0, 1), 1);
            assert_eq!(tianxuan_task_transition(6, 1), 0);
            assert_eq!(tianxuan_builtin_workspace_selftest_v1(1), 101);
        }
    }

    #[test]
    fn every_ratio_and_policy_matches_integer_rounding_across_the_zero_crossing() {
        for ratio in 10..=100 {
            for (policy, reserved) in [(0, 8192u32), (1, 14892)] {
                let zero = (100 * reserved).div_ceil(ratio);
                for window in [
                    4000,
                    4001,
                    zero - 1,
                    zero,
                    zero + 1,
                    128000,
                    1_999_999,
                    2_000_000,
                ] {
                    let expected = (window * ratio / 100) as i32 - reserved as i32;
                    let result = tianxuan_session_history_limit_v1(window, ratio, policy);
                    assert_eq!(result, 16_777_216 + expected, "{window}/{ratio}/{policy}");
                }
            }
        }
    }

    #[test]
    fn invalid_scalar_inputs_never_reach_the_calculator() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let called = AtomicBool::new(false);
        let reject = |w, r, p| {
            assert_eq!(tianxuan_session_history_limit_v1(w, r, p), -1);
            assert_eq!(
                checked_limit(w, r, p, |_, _, _| {
                    called.store(true, Ordering::Relaxed);
                    Some(Estimate::default())
                }),
                -1
            );
        };
        for w in [0, 1, 3999, 2_000_001, u32::MAX] {
            reject(w, 90, 1);
        }
        for r in [0, 1, 9, 101, u32::MAX] {
            reject(16384, r, 1);
        }
        for p in [2, 3, 43, 51, u32::MAX] {
            reject(16384, 90, p);
        }
        for bit in 1..32 {
            let high = 1u32 << bit;
            reject(16384, 90, high | 1);
            if bit >= 7 {
                reject(16384, high | 90, 0);
            }
            if bit >= 21 {
                reject(high | 16384, 90, 0);
            }
        }
        assert!(!called.load(Ordering::Relaxed));
    }

    #[test]
    fn no_estimate_bad_domain_wrap_or_unwind_is_not_a_valid_budget() {
        assert_eq!(checked_limit(16384, 90, 1, |_, _, _| None), -2);
        for (tokens, arithmetic_wrapped) in [
            (0, true),
            (-147, true),
            (i32::MIN, false),
            (-14_493, false),
            (1_991_809, false),
            (i32::MAX, false),
        ] {
            assert_eq!(
                checked_limit(16384, 90, 1, |_, _, _| Some(Estimate {
                    tokens,
                    arithmetic_wrapped
                })),
                -2
            );
        }
        #[cfg(panic = "unwind")]
        assert_eq!(
            checked_limit(16384, 90, 1, |_, _, _| panic!("synthetic fault")),
            -2
        );
    }
}
