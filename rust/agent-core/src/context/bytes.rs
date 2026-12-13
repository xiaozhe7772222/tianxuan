//! v0.46.0 request-size estimates only. They are not serialization, a
//! guaranteed upper bound, or permission to make a provider request.
use super::giant::UserProjection;
use crate::message::{text::omit_generated_images_v0460, HarnessMessage};
use crate::transcript::ApiMessage;

pub const REQUEST_BODY_HARD_LIMIT_BYTES: i32 = 4 * 1024 * 1024;
pub const JSON_FRAMING_PER_MESSAGE: i32 = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ByteEstimate {
    pub bytes: i32,
    pub arithmetic_wrapped: bool,
}
impl ByteEstimate {
    fn frame() -> Self {
        Self {
            bytes: JSON_FRAMING_PER_MESSAGE,
            arithmetic_wrapped: false,
        }
    }

    fn add(&mut self, n: i32) {
        let (next, wrapped) = self.bytes.overflowing_add(n);
        self.arithmetic_wrapped |= wrapped;
        self.bytes = next;
    }

    fn count(&mut self, n: usize) {
        self.arithmetic_wrapped |= n > i32::MAX as usize;
        self.add(n as i32);
    }

    fn merge(&mut self, amount: Self) {
        self.arithmetic_wrapped |= amount.arithmetic_wrapped;
        self.add(amount.bytes);
    }

    fn images(&mut self, urls: &[String]) {
        // Image references use Kotlin String.length, not UTF-8 byte length.
        for item in urls {
            self.count(item.encode_utf16().count());
        }
    }
}

/// The legacy JSON heuristic adds one byte per quote, backslash or C0
/// control, even when JSON serialization would need a six-byte escape.
pub fn json_text_bytes_v0460(text: &str) -> ByteEstimate {
    let mut cost = ByteEstimate::default();
    cost.count(text.len());
    cost.count(
        text.bytes()
            .filter(|&b| b == b'"' || b == b'\\' || b < b' ')
            .count(),
    );
    cost
}

/// JVM String.toByteArray(UTF_8) uses a single '?' per malformed UTF-16
/// sequence. UTF-8 loss replacement U+FFFD would overcharge by two bytes.
pub fn json_utf16_bytes_v0460(text: &[u16]) -> ByteEstimate {
    let mut cost = ByteEstimate::default();
    let (mut bytes, mut extra) = (0usize, 0usize);
    for unit in char::decode_utf16(text.iter().copied()) {
        let ch = unit.unwrap_or('?');
        bytes += ch.len_utf8();
        extra += usize::from(ch == '"' || ch == '\\' || ch < ' ');
    }
    cost.count(bytes);
    cost.count(extra);
    cost
}

fn body(original: &str, replacement: Option<&[u16]>) -> ByteEstimate {
    replacement.map_or_else(|| json_text_bytes_v0460(original), json_utf16_bytes_v0460)
}

pub(super) fn harness_row(
    row: &HarnessMessage,
    replacement: Option<&[u16]>,
    omit_images: bool,
) -> ByteEstimate {
    use HarnessMessage::*;
    let mut cost = ByteEstimate::frame();
    match row {
        UserMessage(m) => {
            cost.merge(body(&m.text, replacement));
            if !omit_images {
                cost.images(&m.image_urls);
            }
        }
        AssistantText(m) => {
            cost.merge(json_text_bytes_v0460(&omit_generated_images_v0460(&m.text)));
            cost.merge(json_text_bytes_v0460(m.reasoning.as_deref().unwrap_or("")));
        }
        ToolCall(m) => {
            cost.merge(json_text_bytes_v0460(m.args.as_json()));
            cost.merge(json_text_bytes_v0460(m.reasoning.as_deref().unwrap_or("")));
        }
        ToolResult(m) => cost.merge(body(&m.output, replacement)),
        SkillSuggestion(_) | CapabilityEvent(_) | ModelSwitchEvent(_) => {}
    }
    cost
}

pub fn harness_message_payload_bytes_v0460(row: &HarnessMessage) -> ByteEstimate {
    harness_row(row, None, false)
}

pub fn estimate_harness_payload_bytes_v0460(messages: &[HarnessMessage]) -> ByteEstimate {
    let mut total = ByteEstimate::default();
    for row in messages {
        total.merge(harness_message_payload_bytes_v0460(row));
    }
    total
}

/// Compose the R31 and R34 sparse overlays without rebuilding the original
/// messages or normalizing split surrogates in either projection.
pub fn estimate_projected_payload_bytes_v0460(view: &UserProjection<'_>) -> ByteEstimate {
    let mut total = ByteEstimate::default();
    for index in 0..view.base().original().len() {
        total.merge(projected_row(view, index));
    }
    total
}

pub(super) fn projected_row(view: &UserProjection<'_>, index: usize) -> ByteEstimate {
    let edit = view.change_at(index);
    let replacement = edit
        .map(|change| change.text.as_slice())
        .or_else(|| view.base().replacement_at(index));
    harness_row(
        &view.base().original()[index],
        replacement,
        edit.is_some_and(|c| c.images_omitted),
    )
}

pub(super) fn api_row(
    row: &ApiMessage,
    replacement: Option<&[u16]>,
    omit_images: bool,
) -> ByteEstimate {
    let mut cost = ByteEstimate::frame();
    cost.merge(body(row.content.as_deref().unwrap_or(""), replacement));
    cost.merge(json_text_bytes_v0460(
        row.reasoning_content.as_deref().unwrap_or(""),
    ));
    if !omit_images {
        cost.images(&row.image_urls);
    }
    for call in row.tool_calls.iter().flatten() {
        cost.merge(json_text_bytes_v0460(&call.function.name));
        cost.merge(json_text_bytes_v0460(&call.function.arguments));
        cost.add(JSON_FRAMING_PER_MESSAGE);
    }
    cost
}

pub fn api_message_payload_bytes_v0460(row: &ApiMessage) -> ByteEstimate {
    api_row(row, None, false)
}

pub fn estimate_api_payload_bytes_v0460(messages: &[ApiMessage]) -> ByteEstimate {
    let mut total = ByteEstimate::frame();
    for row in messages {
        total.merge(api_message_payload_bytes_v0460(row));
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn oversized_input_and_signed_wrap_are_flagged_without_allocating_gigabytes() {
        let mut count = ByteEstimate::frame();
        count.count(i32::MAX as usize);
        assert_eq!(count.bytes, i32::MIN + 63);
        assert!(count.arithmetic_wrapped);
        let mut huge = ByteEstimate::default();
        huge.count(i32::MAX as usize + 1);
        assert_eq!(huge.bytes, i32::MIN);
        assert!(huge.arithmetic_wrapped);
        let mut sum = ByteEstimate::default();
        sum.merge(huge);
        assert!(sum.arithmetic_wrapped);
    }
}
