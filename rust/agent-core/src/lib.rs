//! Pure agent-domain policies. This crate does not start jobs or access Android storage.
#![forbid(unsafe_code)]

pub mod approval;
pub mod context;
pub mod event;
pub mod event_bus;
pub mod grants;
pub mod message;
pub mod operation;
pub mod provider_http;
pub mod provider_pool;
pub mod provider_response;
pub mod provider_retry;
pub mod provider_sse;
pub mod provider_stream;
pub mod recovery;
pub mod replay;
pub mod session;
pub mod status;
pub mod task;
pub mod tool;
pub mod transcript;
