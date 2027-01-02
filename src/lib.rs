//! Client for the deployment endpoint of a running Atto process, on this machine
//! or, through SSH, on another.
//!
//! The process applies every change; this crate only sends requests. The wire
//! format is specified in atto-source.llvm `docs/ATTO_DEPLOY_CONTROL_V1.md`.

/// Planning which services and artifacts to deploy is not implemented in Rust yet. `plan`
/// orders the actor types of one program.
pub const RUST_PLANNER_AVAILABLE: bool = false;

#[cfg(unix)]
pub mod build;
#[cfg(unix)]
pub mod changes;
#[cfg(unix)]
pub mod control;
#[cfg(unix)]
pub mod fleet;
pub mod plan;
#[cfg(unix)]
pub mod release;
#[cfg(unix)]
pub mod service;
#[cfg(unix)]
pub mod sign;
#[cfg(unix)]
pub mod ssh;
#[cfg(unix)]
pub mod versions;
