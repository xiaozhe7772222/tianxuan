//! Select a route from a caller-supplied history snapshot. This does not
//! query any document, validate a selector, call a model, authorize a tool,
//! or return historical text, IDs, image locations, or a message reference.
use super::assembler::{InputError, Prepared};
use crate::{message::HarnessMessage, task::jvm_whitespace};

/// The three branches at v0.46.0 ApiContextAssembler:80–86. Continue
/// only describes Kotlin fall-through; it does not grant any permission.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LegacyBranch {
    Continue,
    Knowledge,
    RejectImages,
}

/// No-user and empty-turn distinctions are additional diagnostics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputRoute {
    EmptyHistory,
    NoUserMessage,
    BlankUser,
    Ordinary,
    KnowledgeRequested,
    KnowledgeImageConflict,
}

impl InputRoute {
    pub const fn legacy_branch(self) -> LegacyBranch {
        match self {
            Self::EmptyHistory | Self::NoUserMessage | Self::BlankUser | Self::Ordinary => {
                LegacyBranch::Continue
            }
            Self::KnowledgeRequested => LegacyBranch::Knowledge,
            Self::KnowledgeImageConflict => LegacyBranch::RejectImages,
        }
    }
}

/// Inspect only the latest UserMessage in list order. A leading marker
/// selects the separate route even if later selector validation would fail.
/// Blank text plus an attachment is an ordinary, non-empty input.
pub fn classify_input_v0460(messages: &[HarnessMessage]) -> InputRoute {
    let Some(user) = messages.iter().rev().find_map(|message| match message {
        HarnessMessage::UserMessage(user) => Some(user),
        _ => None,
    }) else {
        return if messages.is_empty() {
            InputRoute::EmptyHistory
        } else {
            InputRoute::NoUserMessage
        };
    };
    let text = user.text.trim_start_matches(jvm_whitespace);
    if text.starts_with("@kb:") {
        if user.image_urls.is_empty() {
            InputRoute::KnowledgeRequested
        } else {
            InputRoute::KnowledgeImageConflict
        }
    } else if text.is_empty() && user.image_urls.is_empty() {
        InputRoute::BlankUser
    } else {
        InputRoute::Ordinary
    }
}

/// Only the ordinary route carries the previous stage's numeric metadata.
/// No history is retained. A new snapshot needs a new classification.
#[derive(Clone, Copy, PartialEq, Eq)]
#[must_use]
pub struct RoutedInput {
    route: InputRoute,
    ordinary: Option<Prepared>,
}
impl RoutedInput {
    pub const fn route(&self) -> InputRoute {
        self.route
    }
    pub const fn ordinary(&self) -> Option<&Prepared> {
        self.ordinary.as_ref()
    }
}

/// Consume R43 directly. Failed preparation is returned before inspecting
/// any row. Empty inputs are held rather than auto-forwarded; a knowledge
/// marker never falls back to ordinary history, even without a manager.
pub fn route_prepared(
    preparation: Result<Prepared, InputError>,
    messages: &[HarnessMessage],
) -> Result<RoutedInput, InputError> {
    let ready = preparation?;
    let route = classify_input_v0460(messages);
    Ok(RoutedInput {
        route,
        ordinary: (route == InputRoute::Ordinary).then_some(ready),
    })
}
