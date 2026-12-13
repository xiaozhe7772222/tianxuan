//! Versioned, pointer-free boundary for the first migrated task-state policy.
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
}
