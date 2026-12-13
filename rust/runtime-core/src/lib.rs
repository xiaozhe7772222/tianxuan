//! Runtime boundaries that can be tested independently of Android and the PTY transport.
#![forbid(unsafe_code)]

pub mod pty;
pub mod shell;

pub mod chroot_probe;

pub mod read_only_request;

pub mod preview_report;

pub mod preview_wire;

pub mod registered_target;

pub mod saved_modes;

pub mod setup_abi;
