//! Brings the operating system to one [`SystemPlan`]: which private ranges are blocked,
//! which go into the home WireGuard tunnel, and how that tunnel reaches its server.
//!
//! This crate knows nothing about settings or policy, and starts no tunnel. The core
//! compiles its decisions into a plan. Only this layer differs between desktop systems.

#[cfg(target_os = "linux")]
mod linux;
pub mod names;
mod plan;

#[cfg(target_os = "linux")]
pub use linux::{
    Error, NativePaths, OpeningsError, Result, Status, boot_block, clear, routing_rules,
};
pub use plan::{Carrier, MullvadState, Path, PlanError, SystemPlan, Tunnel};
pub use talpid_types::net::openings::{CarrierOpening, Openings};
