//! The core components of the talpidaemon VPN client.

#![warn(missing_docs)]
#![recursion_limit = "1024"]

/// Window API wrappers and utilities
#[cfg(target_os = "windows")]
pub mod window;

mod offline;

/// Default-off WireGuard observation barriers; no routing authority.
#[cfg(all(feature = "public-dns-diagnostics", target_os = "android"))]
pub use talpid_wireguard::public_dns_diagnostics;

/// Split tunneling
pub mod split_tunnel;

/// Helper function to preserve previous log files.
pub mod logging;

/// Abstractions and extra features on `std::mpsc`
pub mod mpsc;

/// Abstractions over operating system firewalls.
pub mod firewall;

/// State machine to handle tunnel configuration.
pub mod tunnel_state_machine;

/// Misc utilities for the Linux platform.
#[cfg(target_os = "linux")]
mod linux;

/// Hooks for Krtek's private paths
#[cfg(target_os = "linux")]
pub mod private_paths;

/// A resolver that's controlled by the tunnel state machine
#[cfg(target_os = "macos")]
pub(crate) mod resolver;

/// Connectivity monitor for Android
#[cfg(target_os = "android")]
pub mod connectivity_listener;
