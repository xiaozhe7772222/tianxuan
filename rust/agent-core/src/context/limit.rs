//! Legacy in-memory byte-budget projection. A smaller UTF-16 length is not
//! proof of fewer serialized bytes. Pointers and hints are inert, untrusted
//! historical data only; no file, model, command or tool is accessed.
use super::bytes::{
    estimate_projected_payload_bytes_v0460, harness_row, projected_row, ByteEstimate,
};
use super::compact::primitive_hint;
use super::giant::UserProjection;
use super::stale::{project_for_usage_v0460, tool_call_details_v0460, ToolCallDetails};
use crate::message::{HarnessMessage, ToolArguments};
use crate::task::{is_blank, jvm_whitespace};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

const HEAD: usize = 6000;
const TAIL: usize = 1500;
const KEEP: usize = HEAD + TAIL;

#[derive(Clone, Copy)]
pub(super) enum Body<'a> {
    Text(&'a str),
    Units(&'a [u16]),
}

impl Body<'_> {
    fn len(self) -> usize {
        match self {
            Self::Text(s) => s.encode_utf16().count(),
            Self::Units(s) => s.len(),
        }
    }

    fn append(self, to: &mut Vec<u16>, from: usize, count: usize) {
        match self {
            Self::Text(s) => to.extend(s.encode_utf16().skip(from).take(count)),
            Self::Units(s) => to.extend_from_slice(&s[from..from + count]),
        }
    }

    fn copy(self) -> Vec<u16> {
        match self {
            Self::Text(s) => s.encode_utf16().collect(),
            Self::Units(s) => s.to_vec(),
        }
    }
}

pub(super) struct Row<'a> {
    pub body: Body<'a>,
    pub compactable: bool,
    pub images: usize,
}

/// Replacement body for this row only. This type never holds an image,
/// executable callback, approval, model role or storage reference.
pub struct Edit {
    pub body: Vec<u16>,
    pub images_omitted: bool,
}

/// Only this pass's edits. They apply to the exact input projection at the
/// original zero-based row offsets. A residual overrun is a normal outcome.
pub struct SizePlan {
    pub limit: i32,
    pub initial: Option<ByteEstimate>,
    pub final_size: Option<ByteEstimate>,
    pub shortened: usize,
    pub stalled_at: Option<usize>,
    pub image_groups_omitted: usize,
    edits: BTreeMap<usize, Edit>,
}

impl SizePlan {
    pub fn changes(&self) -> impl ExactSizeIterator<Item = (usize, &Edit)> {
        self.edits.iter().map(|(&index, e)| (index, e))
    }
    pub fn change_at(&self, index: usize) -> Option<&Edit> {
        self.edits.get(&index)
    }
    pub fn is_unchanged(&self) -> bool {
        self.edits.is_empty()
    }
}

fn replace(total: &mut ByteEstimate, previous: ByteEstimate, next: ByteEstimate) {
    let (delta, overflow) = next.bytes.overflowing_sub(previous.bytes);
    let (bytes, wrapped) = total.bytes.overflowing_add(delta);
    total.bytes = bytes;
    total.arithmetic_wrapped |=
        overflow || wrapped || previous.arithmetic_wrapped || next.arithmetic_wrapped;
}

/// Mirrors maxByOrNull: choose the first longest current candidate. Reinsert
/// shortened rows because the release can compact the same row repeatedly.
pub(super) fn reduce<'a>(
    len: usize,
    max_bytes: i32,
    estimate: impl FnOnce() -> ByteEstimate,
    row: impl Fn(usize) -> Row<'a>,
    compact: impl Fn(usize, Body<'_>, usize) -> Vec<u16>,
    image_notice: impl Fn(usize) -> String,
    charge: impl Fn(usize, Option<&Edit>) -> ByteEstimate,
) -> SizePlan {
    let mut plan = SizePlan {
        limit: max_bytes,
        initial: None,
        final_size: None,
        shortened: 0,
        stalled_at: None,
        image_groups_omitted: 0,
        edits: BTreeMap::new(),
    };
    if len == 0 || max_bytes <= 0 {
        return plan;
    }
    let mut total = estimate();
    plan.initial = Some(total);
    if total.bytes > max_bytes {
        let mut queue = BinaryHeap::new();
        for index in 0..len {
            let item = row(index);
            if item.compactable {
                let length = item.body.len();
                if length > KEEP {
                    queue.push((length, Reverse(index)));
                }
            }
        }
        while total.bytes > max_bytes {
            let Some((length, Reverse(index))) = queue.pop() else {
                break;
            };
            let previous = plan.change_at(index);
            let text = previous.map_or_else(|| row(index).body, |e| Body::Units(&e.body));
            let body = compact(index, text, length);
            if body.len() >= length {
                plan.stalled_at = Some(index);
                break;
            }
            if body.len() > KEEP {
                queue.push((body.len(), Reverse(index)));
            }
            let edit = Edit {
                body,
                images_omitted: false,
            };
            replace(
                &mut total,
                charge(index, previous),
                charge(index, Some(&edit)),
            );
            plan.edits.insert(index, edit);
            plan.shortened += 1;
        }
        for index in 0..len {
            if total.bytes <= max_bytes {
                break;
            }
            let item = row(index);
            if item.images == 0 {
                continue;
            }
            let previous = plan.change_at(index);
            let mut body = previous.map_or_else(|| item.body.copy(), |e| e.body.clone());
            body.extend(image_notice(item.images).encode_utf16());
            let edit = Edit {
                body,
                images_omitted: true,
            };
            replace(
                &mut total,
                charge(index, previous),
                charge(index, Some(&edit)),
            );
            plan.edits.insert(index, edit);
            plan.image_groups_omitted += 1;
        }
    }
    plan.final_size = Some(total);
    plan
}

pub(super) fn compact_text(output: Body<'_>, length: usize) -> Vec<u16> {
    if length <= KEEP + 80 {
        return output.copy();
    }
    let omitted = length - KEEP;
    let mut body = Vec::with_capacity(KEEP + 80);
    output.append(&mut body, 0, HEAD);
    body.extend(format!("\n... [请求体体积限制，已省略 {omitted} 字符] ...\n").encode_utf16());
    output.append(&mut body, length - TAIL, TAIL);
    body
}

fn whitespace(unit: u16) -> bool {
    char::from_u32(u32::from(unit)).is_some_and(jvm_whitespace)
}

fn active_tool(
    name: Option<&str>,
    args: Option<&ToolArguments>,
    text: Body<'_>,
    length: usize,
    success: bool,
) -> Vec<u16> {
    let mut hint = Vec::new();
    if let Some(name) = name.filter(|s| !is_blank(s)) {
        hint.extend("工具:".encode_utf16());
        hint.extend(name.encode_utf16());
        hint.push(32);
    }
    // A present but blank path suppresses the command fallback.
    let target = primitive_hint(args, "path").or_else(|| primitive_hint(args, "command"));
    if let Some(target) = target.filter(|s| !s.iter().copied().all(whitespace)) {
        hint.extend("对象:".encode_utf16());
        hint.extend(target.into_iter().take(180));
        hint.push(32);
    }
    while hint.last().is_some_and(|&unit| whitespace(unit)) {
        hint.pop();
    }
    let status = if success { "成功" } else { "失败" };
    let mut body: Vec<u16> = format!("【当前轮执行结果·状态:{status}】")
        .encode_utf16()
        .collect();
    body.extend(hint);
    body.push(10);
    body.extend(compact_text(text, length));
    body
}

pub fn enforce_request_byte_budget_v0460(messages: &[HarnessMessage], max_bytes: i32) -> SizePlan {
    let original = UserProjection::unchanged(project_for_usage_v0460(messages, false));
    enforce_projected_v0460(&original, &tool_call_details_v0460(messages), max_bytes)
}

/// Only ToolResult bodies are candidates for text shortening here; only
/// UserMessage image references can be stripped. No prior turn exemption.
pub fn enforce_projected_v0460(
    view: &UserProjection<'_>,
    details: &ToolCallDetails<'_>,
    max_bytes: i32,
) -> SizePlan {
    let messages = view.base().original();
    reduce(
        messages.len(),
        max_bytes,
        || estimate_projected_payload_bytes_v0460(view),
        |i| match &messages[i] {
            HarnessMessage::ToolResult(result) => Row {
                body: view
                    .base()
                    .replacement_at(i)
                    .map_or(Body::Text(&result.output), Body::Units),
                compactable: true,
                images: 0,
            },
            HarnessMessage::UserMessage(user) => {
                let prior = view.change_at(i);
                Row {
                    body: prior.map_or(Body::Text(&user.text), |e| Body::Units(&e.text)),
                    compactable: false,
                    images: if prior.is_some_and(|e| e.images_omitted) {
                        0
                    } else {
                        user.image_urls.len()
                    },
                }
            }
            _ => Row {
                body: Body::Text(""),
                compactable: false,
                images: 0,
            },
        },
        |i, text, length| {
            let HarnessMessage::ToolResult(result) = &messages[i] else {
                unreachable!()
            };
            let (name, args) = details
                .get(result.tool_call_id.as_str())
                .map_or((None, None), |&(n, a)| (Some(n), Some(a)));
            let mut body = active_tool(name, args, text, length, result.success);
            body.extend("\n[工具输出因请求体体积限制已压缩；全文在会话记录中，需要细节时调用 history_read(message_id=\"".encode_utf16());
            body.extend(result.id.encode_utf16());
            body.extend("\") 回读]".encode_utf16());
            body
        },
        |count| {
            format!("\n\n[…… 本消息携带的 {count} 张图片因请求体体积限制已从模型上下文省略 ……]")
        },
        |i, edit| match edit {
            Some(edit) => harness_row(&messages[i], Some(&edit.body), edit.images_omitted),
            None => projected_row(view, i),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    #[test]
    fn exact_active_hints_match_880_synthetic_jvm_cases() {
        let mut count = 0;
        for row in include_str!("../../tests/fixtures/harness-limit.tsv")
            .lines()
            .filter(|s| s.starts_with("hint\t"))
        {
            let row: Vec<_> = row.split('\t').collect();
            let args = serde_json::from_str::<Option<String>>(row[2])
                .unwrap()
                .map(|s| ToolArguments::from_kotlin_object(s).unwrap());
            let mut hash = Sha256::new();
            for name in [
                None,
                Some(""),
                Some(" \u{3000}"),
                Some("base"),
                Some("  odd name  "),
            ] {
                for n in [0, 7500, 7501, 7580, 7581, 7620, 7800, 9000] {
                    for success in [false, true] {
                        let value = active_tool(
                            name,
                            args.as_ref(),
                            Body::Text(&"x".repeat(n)),
                            n,
                            success,
                        );
                        hash.update(format!("{}:", value.len()));
                        hash.update(
                            value
                                .iter()
                                .flat_map(|u| u.to_be_bytes())
                                .collect::<Vec<_>>(),
                        );
                        count += 1;
                    }
                }
            }
            assert_eq!(
                format!("{:x}", hash.finalize()),
                row[3],
                "fixture {}",
                row[1]
            );
        }
        assert_eq!(count, 880);
    }

    #[test]
    fn row_delta_detects_signed_underflow_and_overflow() {
        let base = |bytes| ByteEstimate {
            bytes,
            arithmetic_wrapped: false,
        };
        let mut sum = base(i32::MAX);
        replace(&mut sum, base(0), base(1));
        assert!(sum.arithmetic_wrapped);
        assert_eq!(sum.bytes, i32::MIN);
        let mut other = base(0);
        replace(&mut other, base(i32::MAX), base(i32::MIN));
        assert!(other.arithmetic_wrapped);
        assert_eq!(other.bytes, 1);
    }
}
