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
pub use dns::{Asker, DnsPlan, ServersOfLink, Upstream, Way, first_positive, is_positive};
#[cfg(target_os = "linux")]
pub use linux::{
    DnsForwarder, Error, Guard, HookError, LocalGuard, NativePaths, Result, Status, ask,
    boot_block, clear, interface_for, restore_dns, watch_networks,
};
pub use networks::{
    BootTime, Confirmed, Connection, EVERY_NAME, InterfaceIndex, MacAddress, Network, Networks,
    Outlet, Route, RouteKind, Transport, Vpn, WifiConnection,
};
pub use plan::{
    AppGroup, Carrier, DnsRedirect, ExcludedApps, LocalPath, MullvadState, Path, PlanError,
    SystemPlan, Tunnel,
};
pub use talpid_types::net::openings::{CarrierOpening, LocalOpening, LocalOpenings, Openings};
