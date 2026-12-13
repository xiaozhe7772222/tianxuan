//! Pointer-free task policy and independent built-in synthetic self-test.
//! This is not a general JNI bridge, storage migration or runtime session API.
use tianxuan_agent_core::status::Status;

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
}
