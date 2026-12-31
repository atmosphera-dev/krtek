//! Decisions about Krtek's private paths: Local, WireGuard ("Home") and split
//! DNS. Every platform uses the same ones.
//!
//! This crate only decides. It has no platform conditions, sockets, tasks or
//! gRPC types. Whatever watches networks, moves packets or stores keys calls it.

mod changes;
mod credentials;
mod decision;
mod dns;
pub mod holding;
pub mod import;
mod intent;
mod pause;
mod phase;
mod plan;
mod ranges;
mod recovery;
mod status;
mod table;
pub mod tools;
mod wireguard_status;

#[cfg(test)]
mod fixtures;

pub use changes::{
    DeletionRefusal, deletable_profile, import_candidate, import_replaces_a_change, replace_policy,
    switched_on,
};
pub use credentials::{CredentialRef, Credentials, KeyError, StoreError, Unavailable, Vault};
pub use decision::{Destination, PathInputs, RangesAtHome, is_reserved};
pub use dns::{
    ListedPath, OtherDns, TcpVerdict, UdpVerdict, listed_path, other_dns, tcp_verdict, udp_verdict,
};
pub use intent::{IntentChange, WireGuardIntent, WireGuardTarget};
pub use phase::TunnelPhase;
pub use plan::{
    Applied, Cause, Dns, ImplementationStatus, LocalServer, Plan, PrivatePaths, WireGuard,
    WireGuardSpec,
};
pub use ranges::{needs_policy_observation, private_capture_routes};
pub use recovery::Recovery;
pub use status::{OwnerState, availability, publish_status};
pub use table::{Delivery, Live, LocalWay, Ranges};
