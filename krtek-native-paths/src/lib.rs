//! Brings the operating system to one [`SystemPlan`]: which private ranges are blocked,
//! which go into the home WireGuard tunnel, and how that tunnel reaches its server.
//!
//! This crate knows nothing about settings or policy, and starts no tunnel. The core
//! compiles its decisions into a plan. Only this layer differs between desktop systems.

pub mod names;
mod plan;

pub use plan::{Carrier, MullvadState, Path, PlanError, SystemPlan, Tunnel};
pub use talpid_types::net::openings::{CarrierOpening, Openings};
