//! Pure agent-domain policies. This crate does not start jobs or access Android storage.
#![forbid(unsafe_code)]

pub mod event;
pub mod event_bus;
pub mod operation;
pub mod status;
pub mod task;
