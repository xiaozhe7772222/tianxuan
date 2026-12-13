//! Size projection of the given API rows only. Role strings in historical
//! records do not grant authority. No API, model, image or host access.
use super::bytes::{api_row, estimate_api_payload_bytes_v0460};
use super::limit::{compact_text, reduce, Body, Row, SizePlan};
use crate::transcript::ApiMessage;

/// Legacy lowercase "system" is exempt only from text shortening, not
/// image omission. Extra system/summary/bridge rows added elsewhere are
/// outside this calculation unless explicitly included by the caller.
pub fn shrink_api_messages_to_byte_budget_v0460(
    messages: &[ApiMessage],
    max_bytes: i32,
) -> SizePlan {
    reduce(
        messages.len(),
        max_bytes,
        || estimate_api_payload_bytes_v0460(messages),
        |i| {
            let m = &messages[i];
            Row {
                body: Body::Text(m.content.as_deref().unwrap_or("")),
                compactable: m.role != "system",
                images: m.image_urls.len(),
            }
        },
        |_, text, length| compact_text(text, length),
        |count| format!("\n\n[…… {count} 张图片因请求体体积限制已从模型上下文省略 ……]"),
        |i, edit| {
            api_row(
                &messages[i],
                edit.map(|e| e.body.as_slice()),
                edit.is_some_and(|e| e.images_omitted),
            )
        },
    )
}
