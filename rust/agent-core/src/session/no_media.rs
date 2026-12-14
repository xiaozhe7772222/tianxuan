//! A219 only: prove the no-media identity case. Never read an image
//! reference, convert media, change a row, issue a request or start A220.
use super::{
    assembler::Observation,
    fold::Layers,
    ordinary::OrdinaryInput,
    retained::{retained_parts, RetainedPreview, RetainedStop, ReturnedWindow},
};
use crate::{context::giant::UserProjection, message::HarnessMessage};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoMediaStop {
    Earlier(RetainedStop),
    /// Deliberately stricter than v0.46.0. Not a codec failure or a
    /// prediction about whether a given reference would be changed.
    MediaNotHandled,
}

/// A219 adds no transformation to the R49 window. This says nothing
/// about earlier projections, byte limits, storage or authorization.
#[derive(Clone, Copy, PartialEq, Eq)]
#[must_use]
pub struct NoMediaPreview(RetainedPreview);

impl NoMediaPreview {
    pub const fn retained(&self) -> &RetainedPreview {
        &self.0
    }
}

fn has_media(rows: &[HarnessMessage]) -> bool {
    rows.iter().any(|row| match row {
        HarnessMessage::UserMessage(user) => !user.image_urls.is_empty(),
        HarnessMessage::ToolResult(result) => {
            !result.image_attachments.is_empty() || result.image_data_url.is_some()
        }
        HarnessMessage::AssistantText(_)
        | HarnessMessage::ToolCall(_)
        | HarnessMessage::SkillSuggestion(_)
        | HarnessMessage::ModelSwitchEvent(_)
        | HarnessMessage::CapabilityEvent(_) => false,
    })
}

/// Run the original gates first so errors and cancellation stay visible.
/// Check both observed snapshots, not just the latest user or remaining
/// image count: neither a cut nor an earlier omission is proof that there
/// was no media. The Kotlin A219 helper itself only visits user images.
pub fn preview_no_media(
    input: OrdinaryInput<'_>,
    layers: Layers<'_>,
    returned: Observation<ReturnedWindow<'_>>,
) -> Result<NoMediaPreview, NoMediaStop> {
    no_media_parts(input, layers, returned).map(|(report, _)| report)
}

// Only this checked, unaltered projection may reach the next stage.
pub(super) fn no_media_parts<'m>(
    input: OrdinaryInput<'m>,
    layers: Layers<'_>,
    returned: Observation<ReturnedWindow<'m>>,
) -> Result<(NoMediaPreview, UserProjection<'m>), NoMediaStop> {
    let initial = input.messages;
    let (retained, view) = retained_parts(input, layers, returned).map_err(NoMediaStop::Earlier)?;
    if has_media(initial) || matches!(returned, Observation::Value(v) if has_media(v.rows)) {
        return Err(NoMediaStop::MediaNotHandled);
    }
    Ok((NoMediaPreview(retained), view))
}
