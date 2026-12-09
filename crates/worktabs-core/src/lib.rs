//! The domain of zellij-worktabs: every decision the tool makes, as pure code.
//!
//! This crate does no I/O and never starts a process. It reads the outside world only through the
//! [`ports`] traits and returns [`plan::Plan`]s that the binary executes. It builds for
//! `wasm32-wasip1`, so a Zellij plugin could reuse it.

pub mod branch;
pub mod config;
pub mod paths;
pub mod plan;
pub mod ports;
pub mod tabname;
pub mod workspace;

#[cfg(test)]
pub(crate) mod fakes;
