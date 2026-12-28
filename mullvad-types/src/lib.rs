pub mod access_method;
pub mod account;
pub mod auth_failed;
pub mod constraints;
pub mod custom_list;
pub mod device;
pub mod endpoint;
pub mod features;
pub mod location;
pub mod relay_constraints;
pub mod relay_list;
pub mod relay_selector;
pub mod settings;
pub mod states;
pub mod version;
pub mod wireguard;

mod custom_tunnel;
pub use crate::custom_tunnel::*;

/// Krtek's own, because the Mullvad VPN app runs beside it. `krtek_native_paths::names` tests that
/// they mean nothing to others.
#[cfg(target_os = "linux")]
pub const TUNNEL_TABLE_ID: u32 = 0x306b;
#[cfg(target_os = "linux")]
pub const TUNNEL_FWMARK: u32 = 0x306b;

pub use constraints::Intersection;
pub use intersection_derive::Intersection;
