//! Two fixed R56 display snapshots. This module has no input path for a
//! session ID, project, message, native pointer, callback or user content.
use std::panic::{catch_unwind, UnwindSafe};
use tianxuan_agent_core::{
    message::{HarnessMessage, ToolArguments, ToolCall, ToolResult, UserMessage},
    replay::Notice,
    session::{
        assembler::Observation,
        chat::{project_flat, FlatChat, Phase, Role, Snapshot},
    },
    tool::Tool,
};

// Closed v1 frames, used only as integrity checks. Never serve these on a
// failed or partial projection. Validate ALL rows even for a header request.
const PARALLEL: &[i32] = &[0x53034120, 0x53111000, 0x53223100, 0x53334650, 0x53443200];
const VERIFY: &[i32] = &[0x57032000, 0x57111000, 0x57223530];

pub(super) fn item(sample: u32, slot: u32) -> i32 {
    checked_item(sample, slot, project)
}

fn checked_item(
    sample: u32,
    slot: u32,
    read: impl FnOnce(u32) -> Option<FlatChat> + UnwindSafe,
) -> i32 {
    let expected = match sample {
        3 => PARALLEL,
        7 => VERIFY,
        _ => return -1,
    };
    if slot >= expected.len() as u32 {
        return -1;
    }
    catch_unwind(|| {
        let frame = encode(sample, read(sample)?)?;
        if frame.as_slice() != expected {
            return None;
        }
        frame.get(slot as usize).copied()
    })
    .ok()
    .flatten()
    .unwrap_or(-2)
}

// UABCR with pending display hint c; UAQ stopped. These are the synthetic
// timelines in agent-core/tests/fixtures/chat.tsv, not task state changes.
fn project(sample: u32) -> Option<FlatChat> {
    let args = ToolArguments::from_kotlin_object("{}".into()).ok()?;
    let call = |id: &str, tool| ToolCall::new(id.into(), 2, tool, args.clone()).into();
    let mut messages: Vec<HarnessMessage> = vec![
        UserMessage::new("u".into(), 5, String::new()).into(),
        call("a", Tool::Read),
    ];
    let (running, waiting): (bool, &[&str]) = match sample {
        3 => {
            messages.push(call("b", Tool::Subagent));
            messages.push(call("c", Tool::Read));
            messages.push(ToolResult::new("r".into(), 4, "b".into(), true, "ok".into()).into());
            (true, &["c"])
        }
        7 => {
            let mut result = ToolResult::new("r".into(), i64::MAX, "a".into(), false, "??".into());
            result
                .metadata
                .insert("errorCode".into(), Notice::OutcomeUnknown.code().into());
            messages.push(result.into());
            (false, &[])
        }
        _ => return None,
    };
    project_flat(Observation::Value(Snapshot {
        messages: &messages,
        running,
        initializing: false,
        waiting_call_ids: waiting,
        hidden_suggestion_ids: &[],
    }))
    .ok()
}

// Do not mask an oversized field down to a valid-looking position.
fn word(fields: [usize; 6]) -> Option<i32> {
    let mut value = 5;
    for field in fields {
        if field > 15 {
            return None;
        }
        value = (value << 4) | field as i32;
    }
    Some(value << 4)
}

fn position(index: Option<usize>) -> Option<usize> {
    match index {
        Some(i) => i.checked_add(1),
        None => Some(0),
    }
}

fn encode(sample: u32, view: FlatChat) -> Option<Vec<i32>> {
    let FlatChat::Rows {
        prompt_index,
        latest_call_index,
        items,
    } = view
    else {
        return None;
    };
    if !(1..=4).contains(&items.len()) {
        return None;
    }
    let mut frame = Vec::with_capacity(items.len() + 1);
    frame.push(word([
        sample as usize,
        0,
        3,
        items.len(),
        position(prompt_index)?,
        position(latest_call_index)?,
    ])?);
    for row in items {
        let (card, phase, result) = match row.role {
            Role::User => (1, 0, 0),
            Role::Tool {
                subagent,
                phase,
                result_index,
            } => {
                let phase = match phase {
                    Phase::Running => 1,
                    Phase::Waiting => 2,
                    Phase::Unknown => 5,
                    Phase::Success => 6,
                    Phase::NoResult | Phase::Interrupted | Phase::Failure => return None,
                };
                (if subagent { 4 } else { 3 }, phase, position(result_index)?)
            }
            _ => return None,
        };
        frame.push(word([
            sample as usize,
            frame.len(),
            row.raw_index.checked_add(1)?,
            card,
            phase,
            result,
        ])?);
    }
    Some(frame)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tianxuan_builtin_chat_item_v1 as read;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use tianxuan_agent_core::session::chat::Row;

    // Decode public values independently of the bridge's packing helpers.
    // The reference is the original Kotlin differential fixture, not a
    // second call to the Rust projector or the internal frame constants.
    fn display(sample: u32, count: u32) -> String {
        let index = |n: i32| {
            if n == 0 {
                "-".to_string()
            } else {
                (n - 1).to_string()
            }
        };
        let mut result = String::new();
        for slot in 0..=count {
            let wire = read(sample, slot);
            assert!(wire > 0);
            let [tag, id, offset, a, b, c, d, zero]: [i32; 8] =
                std::array::from_fn(|i| (wire >> (28 - 4 * i)) & 15);
            assert_eq!([tag, id, offset, zero], [5, sample as i32, slot as i32, 0]);
            if slot == 0 {
                assert_eq!([a, b], [3, count as i32]);
                result = format!("{}/{}|", index(c), index(d));
            } else {
                if slot > 1 {
                    result.push(',');
                }
                assert!(a > 0);
                result.push_str(&index(a));
                match b {
                    1 => {
                        assert_eq!([c, d], [0, 0]);
                        result.push('U');
                    }
                    3 | 4 => {
                        result.push(if b == 3 { 'T' } else { 'B' });
                        result.push_str(&index(d));
                        result.push(':');
                        result.push_str(match c {
                            1 => "RUNNING",
                            2 => "WAITING",
                            5 => "UNKNOWN",
                            6 => "SUCCESS",
                            _ => panic!("unexpected phase"),
                        });
                    }
                    _ => panic!("unexpected card"),
                }
            }
        }
        result
    }

    #[test]
    fn all_eight_addresses_decode_to_the_pinned_jvm_items() {
        let _: extern "C" fn(u32, u32) -> i32 = read;
        let fixture = include_str!("../../agent-core/tests/fixtures/chat.tsv");
        for (id, count, prefix, column) in [
            (3, 4, "case\tUABCR\t-1\tc\tfalse\t", 6),
            (7, 2, "case\tUAQ\t-1\t-\tfalse\t", 5),
        ] {
            let mut cases = fixture.lines().filter(|line| line.starts_with(prefix));
            let expected = cases.next().unwrap().split('\t').nth(column).unwrap();
            assert_eq!(cases.next(), None);
            assert_eq!(display(id, count), expected);
        }
    }

    #[test]
    fn invalid_ids_and_slots_never_project_or_alias_valid_requests() {
        let reached = AtomicBool::new(false);
        let reject = |id, slot| {
            if matches!((id, slot), (3, 0..=4) | (7, 0..=2)) {
                return;
            }
            assert_eq!(read(id, slot), -1);
            assert_eq!(
                checked_item(id, slot, |_| {
                    reached.store(true, Ordering::Relaxed);
                    None
                }),
                -1
            );
        };
        for n in 0..=u32::from(u16::MAX) {
            reject(n, 0);
            reject(3, n);
            reject(7, n);
        }
        for bit in 0..32 {
            for id in [3, 7] {
                for slot in 0..=4 {
                    reject(id | (1 << bit), slot);
                    reject(id, slot | (1 << bit));
                    reject(!(id | (1 << bit)), slot);
                    reject(id, !(slot | (1 << bit)));
                }
            }
        }
        assert!(!reached.load(Ordering::Relaxed));
    }

    fn rejects_whole_frame(id: u32, view: FlatChat) {
        for slot in 0..=if id == 3 { 4 } else { 2 } {
            assert_eq!(checked_item(id, slot, |_| Some(view.clone())), -2);
        }
    }

    #[test]
    fn a_missing_stopped_swapped_or_unwinding_view_is_not_a_report() {
        for (id, other) in [(3, 7), (7, 3)] {
            rejects_whole_frame(id, FlatChat::Initializing);
            rejects_whole_frame(id, FlatChat::Empty);
            rejects_whole_frame(id, project(other).unwrap());
            for slot in 0..=if id == 3 { 4 } else { 2 } {
                let calls = AtomicUsize::new(0);
                let failed = checked_item(id, slot, |_| {
                    calls.fetch_add(1, Ordering::Relaxed);
                    None
                });
                assert_eq!((failed, calls.load(Ordering::Relaxed)), (-2, 1));
                #[cfg(panic = "unwind")]
                assert_eq!(checked_item(id, slot, |_| panic!("synthetic failure")), -2);
            }
        }
    }

    fn corrupt(change: impl FnOnce(&mut Option<usize>, &mut Option<usize>, &mut Vec<Row>)) {
        let mut view = project(3).unwrap();
        let FlatChat::Rows {
            prompt_index,
            latest_call_index,
            items,
        } = &mut view
        else {
            unreachable!()
        };
        change(prompt_index, latest_call_index, items);
        rejects_whole_frame(3, view);
    }

    #[test]
    fn even_a_header_read_rejects_corrupt_later_rows_and_out_of_range_positions() {
        for bad in [4, 15, 16, usize::MAX] {
            corrupt(|prompt, _, _| *prompt = Some(bad));
            corrupt(|_, latest, _| *latest = Some(bad));
            corrupt(|_, _, rows| rows[3].raw_index = bad);
        }
        corrupt(|_, _, rows| rows.clear());
        corrupt(|_, _, rows| {
            rows.pop();
        });
        corrupt(|_, _, rows| rows.push(rows[0]));
        corrupt(|_, _, rows| rows.swap(1, 2));
        corrupt(|_, _, rows| rows[0].role = Role::Assistant);
        corrupt(|_, _, rows| {
            rows[1].role = Role::Tool {
                subagent: true,
                phase: Phase::Running,
                result_index: None,
            }
        });
        for phase in [
            Phase::Running,
            Phase::Waiting,
            Phase::Failure,
            Phase::NoResult,
            Phase::Interrupted,
            Phase::Unknown,
        ] {
            corrupt(|_, _, rows| {
                rows[2].role = Role::Tool {
                    subagent: true,
                    phase,
                    result_index: Some(4),
                }
            });
        }
        for result_index in [None, Some(0), Some(20), Some(usize::MAX)] {
            corrupt(|_, _, rows| {
                rows[2].role = Role::Tool {
                    subagent: true,
                    phase: Phase::Success,
                    result_index,
                }
            });
        }
    }

    #[test]
    fn repeated_interleaving_never_moves_a_cursor_or_changes_the_old_abi() {
        for _ in 0..8 {
            assert_eq!(read(3, 4), 0x53443200);
            assert_eq!(read(7, 2), 0x57223530);
            assert_eq!(read(3, 0), 0x53034120);
            assert_eq!(read(7, 0), 0x57032000);
            assert_eq!(read(7, 3), -1);
            assert_eq!(read(3, 4), 0x53443200);
            assert_eq!(crate::tianxuan_bridge_abi_version(), 1);
            assert_eq!(crate::tianxuan_task_transition(6, 1), 0);
            assert_eq!(crate::tianxuan_builtin_workspace_selftest_v1(1), 101);
            assert_eq!(
                crate::tianxuan_session_history_limit_v1(16384, 90, 1),
                16_777_216 - 147
            );
        }
    }
}
