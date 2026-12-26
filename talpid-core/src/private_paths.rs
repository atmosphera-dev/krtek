//! What the tunnel state machine shares with Krtek's private paths on Linux.

pub use crate::firewall::linux::SharedOpenings;

/// Both sides hold a clone. Nothing happens until private paths use it.
#[derive(Clone, Default)]
pub struct Hooks {
    /// What private paths need open in Mullvad's firewall table.
    pub openings: SharedOpenings,
}
