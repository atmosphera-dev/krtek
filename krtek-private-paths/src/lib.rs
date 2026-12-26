//! Decisions about Krtek's private paths: Local, WireGuard ("Home") and split
//! DNS. Every platform uses the same ones.
//!
//! This crate only decides. It has no platform conditions, sockets, tasks or
//! gRPC types. Whatever watches networks, moves packets or stores keys calls it.

mod changes;
mod credentials;
pub mod import;
mod pause;
mod phase;
mod ranges;
mod status;

#[cfg(test)]
mod fixtures;

pub use changes::{
    DeletionRefusal, deletable_profile, deletable_profile_by_id, import_candidate,
    import_candidate_for, replace_policy,
};
pub use credentials::{CredentialRef, Credentials, Unavailable, Vault};
pub use pause::home_decision_after_observation;
pub use phase::TunnelPhase;
pub use ranges::{needs_policy_observation, partial_capture_routes, private_capture_routes};
pub use status::{OwnerState, availability, publish_status};
