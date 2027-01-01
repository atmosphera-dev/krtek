//! Brings the operating system to one [`SystemPlan`]: which private ranges are blocked,
//! which go into the home WireGuard tunnel, and how that tunnel reaches its server.
//!
//! This crate knows nothing about settings or policy, and starts no tunnel. The core
//! compiles its decisions into a plan. Only this layer differs between desktop systems.

#[cfg(target_os = "linux")]
mod dns;
#[cfg(target_os = "linux")]
mod linux;
pub mod names;
mod networks;
mod plan;

#[cfg(target_os = "linux")]
pub use dns::{Asker, DnsPlan, Listed, Upstream, Way};
#[cfg(target_os = "linux")]
pub use linux::{
    DnsForwarder, Error, Guard, HookError, LocalGuard, NativePaths, Result, Status, ask,
    boot_block, clear, forget_dns, has_left_dns, interface_for, restore_dns, watch_networks,
};
#[cfg(target_os = "linux")]
pub use networks::DnsManager;
pub use networks::{
    BootTime, Confirmed, Connection, InterfaceIndex, MacAddress, Network, Networks, Outlet, Route,
    RouteKind, Transport, Vpn, WifiConnection,
};
pub use plan::{
    AppGroup, Carrier, ControlGroup, DnsRedirect, ExcludedApps, HomeServer, LocalPath,
    MullvadState, Path, PlanError, ResolvedGate, SystemPlan, Tunnel,
};
pub use talpid_types::net::openings::{CarrierOpening, LocalOpening, LocalOpenings, Openings};
