//! Offline audit of the v0.46.0 ordinary-turn gate (ApiContextAssembler:93–113).
//! No IDs, blocks, owners, paths, callbacks, store handles or request bodies.
//! The caller must derive all observations from one unchanged snapshot.
//! Even a reported true is neither proof of persistence nor an instruction
//! to attach, fetch, write or execute anything.
use super::{
    assembler::{InputError, Observation, Prepared},
    route::{InputRoute, RoutedInput},
};

/// The host has already classified the returned block with Kotlin isBlank.
/// Its bytes never enter this boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockShape {
    Blank,
    NonBlank,
}

/// A trace of *observed* stages, not a list of pending operations.
/// Unvisited stages must be Unread. The key test is membership, regardless
/// of the mapped value. Failed for append means an exception escaped the
/// call; a failure converted to false by the store is Value(false).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecallObservations {
    pub latest_key_present: Observation<bool>,
    pub selector: Observation<BlockShape>,
    pub append: Observation<bool>,
}
impl RecallObservations {
    pub const UNREAD: Self = Self {
        latest_key_present: Observation::Unread,
        selector: Observation::Unread,
        append: Observation::Unread,
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Membership,
    Selector,
    Append,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecallError {
    Preparation(InputError),
    NotOrdinary(InputRoute),
    Cancelled(Stage),
    Failed(Stage),
    Unread(Stage),
    Unexpected(Stage),
}

/// A93 skips work in pure chat; it does not clear the existing map.
/// Only AppendReturnedTrue describes a local map copy in the old source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Disposition {
    PureChat,
    ExistingKey,
    SelectorFailed,
    BlankBlock,
    AppendReturnedFalse,
    AppendReturnedTrue,
}

/// Numeric metadata survives successful audit. No claim about storage,
/// historical identity, recall contents, privileges or live cancellation.
#[derive(Clone, Copy, PartialEq, Eq)]
#[must_use]
pub struct Checked {
    prepared: Prepared,
    disposition: Disposition,
}
impl Checked {
    pub const fn disposition(&self) -> Disposition {
        self.disposition
    }
    pub const fn prepared(&self) -> &Prepared {
        &self.prepared
    }
}

fn observed<T>(value: Observation<T>, stage: Stage) -> Result<T, RecallError> {
    match value {
        Observation::Value(v) => Ok(v),
        Observation::Cancelled => Err(RecallError::Cancelled(stage)),
        Observation::Failed => Err(RecallError::Failed(stage)),
        Observation::Unread => Err(RecallError::Unread(stage)),
    }
}

fn skipped<T>(value: Observation<T>, stage: Stage) -> Result<(), RecallError> {
    match value {
        Observation::Unread => Ok(()),
        _ => Err(RecallError::Unexpected(stage)),
    }
}

/// Accept the direct output of route_prepared. Reject extraneous results
/// from skipped stages as inconsistent evidence (an extra Rust check).
/// A non-cancellation selector failure alone is a recoverable empty result.
/// A thrown append failure is *not* interchangeable with a false return.
pub fn check_recall(
    prior: Result<RoutedInput, InputError>,
    trace: RecallObservations,
) -> Result<Checked, RecallError> {
    let routed = prior.map_err(RecallError::Preparation)?;
    let prepared = *routed
        .ordinary()
        .ok_or(RecallError::NotOrdinary(routed.route()))?;
    let finish = |disposition| {
        Ok(Checked {
            prepared,
            disposition,
        })
    };
    let no_append = |disposition| {
        skipped(trace.append, Stage::Append)?;
        finish(disposition)
    };
    let no_selection = |disposition| {
        skipped(trace.selector, Stage::Selector)?;
        no_append(disposition)
    };

    if prepared.pure_chat_mode {
        skipped(trace.latest_key_present, Stage::Membership)?;
        return no_selection(Disposition::PureChat);
    }
    if observed(trace.latest_key_present, Stage::Membership)? {
        return no_selection(Disposition::ExistingKey);
    }
    match observed(trace.selector, Stage::Selector) {
        Err(RecallError::Failed(Stage::Selector)) => no_append(Disposition::SelectorFailed),
        Err(err) => Err(err),
        Ok(BlockShape::Blank) => no_append(Disposition::BlankBlock),
        Ok(BlockShape::NonBlank) => {
            if observed(trace.append, Stage::Append)? {
                finish(Disposition::AppendReturnedTrue)
            } else {
                finish(Disposition::AppendReturnedFalse)
            }
        }
    }
}
