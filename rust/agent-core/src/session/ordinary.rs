//! One offline path through the preference, route and recall gates.
//! A118–122 is a historical *label* check only. Neither that label nor
//! the ordinary numeric preview grants privileges, changes approval,
//! selects documents, confirms a write or constructs a provider request.
use super::{
    assembler::{prepare_assembly, ModelSlice, Observation, PreferenceReads, Prepared},
    recall::{check_recall, Checked, Disposition, RecallError, RecallObservations},
    route::route_prepared,
};
use crate::message::HarnessMessage;

/// Session is an already supplied nullable parameter, not a new read.
/// Value(None) means the global singleton row was absent. Unread means
/// that lookup was never observed; these must not be interchanged.
#[derive(Clone, Copy)]
pub struct IntentObservations<'a> {
    pub session: Option<&'a str>,
    pub global: Observation<Option<&'a str>>,
}

/// All observations must refer to the same unchanged caller snapshot.
/// No access to any repository or callback is needed or accepted.
pub struct OrdinaryInput<'a> {
    pub model: ModelSlice<'a>,
    pub preferences: PreferenceReads,
    pub messages: &'a [HarnessMessage],
    pub recall: RecallObservations,
    pub intent: IntentObservations<'a>,
}

/// Audit provenance, never an execution or tool policy. Unrecognized
/// session IDs also suppress the old global fallback, even the empty ID.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntentTag {
    PureChat,
    SessionPlan,
    SessionBuild,
    UnrecognizedSession,
    GlobalPlan,
    GlobalBuild,
    UnrecognizedGlobal,
    MissingGlobal,
    GlobalReadFailed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LegacyLabel {
    Plan,
    Build,
}
impl IntentTag {
    /// Label v0.46.0 would have supplied to its prompt builder, not
    /// an instruction to build a prompt or run in that mode.
    pub const fn legacy_label(self) -> Option<LegacyLabel> {
        match self {
            Self::PureChat => None,
            Self::SessionPlan | Self::GlobalPlan => Some(LegacyLabel::Plan),
            Self::SessionBuild
            | Self::UnrecognizedSession
            | Self::GlobalBuild
            | Self::UnrecognizedGlobal
            | Self::MissingGlobal
            | Self::GlobalReadFailed => Some(LegacyLabel::Build),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// Includes R43 preparation, R44 nonordinary, and R45 trace errors.
    Earlier(RecallError),
    GlobalCancelled,
    GlobalUnread,
    UnexpectedGlobal,
}

/// Only metadata: no message reference, text, identifier, path or action.
/// Does not assume a missing prompt, summary or recall layer costs zero.
#[derive(Clone, Copy, PartialEq, Eq)]
#[must_use]
pub struct OrdinaryPreview {
    checked: Checked,
    intent: IntentTag,
}
impl OrdinaryPreview {
    pub const fn prepared(&self) -> &Prepared {
        self.checked.prepared()
    }
    pub const fn recall(&self) -> Disposition {
        self.checked.disposition()
    }
    pub const fn intent(&self) -> IntentTag {
        self.intent
    }
}

fn inspect_intent(pure: bool, observations: IntentObservations<'_>) -> Result<IntentTag, Stop> {
    if pure || observations.session.is_some() {
        if observations.global != Observation::Unread {
            return Err(Stop::UnexpectedGlobal);
        }
        if pure {
            return Ok(IntentTag::PureChat);
        }
    }
    match observations.session {
        Some("plan") => Ok(IntentTag::SessionPlan),
        Some("build") => Ok(IntentTag::SessionBuild),
        Some(_) => Ok(IntentTag::UnrecognizedSession),
        None => match observations.global {
            Observation::Value(Some("plan")) => Ok(IntentTag::GlobalPlan),
            Observation::Value(Some("build")) => Ok(IntentTag::GlobalBuild),
            Observation::Value(Some(_)) => Ok(IntentTag::UnrecognizedGlobal),
            Observation::Value(None) => Ok(IntentTag::MissingGlobal),
            Observation::Failed => Ok(IntentTag::GlobalReadFailed),
            // Kotlin runCatching would report BUILD on cancellation.
            // Do not let that historical default continue this preview.
            Observation::Cancelled => Err(Stop::GlobalCancelled),
            Observation::Unread => Err(Stop::GlobalUnread),
        },
    }
}

/// Stop on the earliest reached gate. On success only ordinary metadata
/// is available; in particular Prepared.pre_fold is input to, not the
/// result of, pre_fold::plan_v0460. Its three layers remain caller inputs.
pub fn preview_ordinary(input: OrdinaryInput<'_>) -> Result<OrdinaryPreview, Stop> {
    let preparation = prepare_assembly(input.model, input.preferences);
    let routed = route_prepared(preparation, input.messages);
    let checked = check_recall(routed, input.recall).map_err(Stop::Earlier)?;
    let intent = inspect_intent(checked.prepared().pure_chat_mode, input.intent)?;
    Ok(OrdinaryPreview { checked, intent })
}
