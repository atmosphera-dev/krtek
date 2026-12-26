//! What Krtek's private paths need open in the main firewall table, the one Mullvad's code writes.

use std::net::SocketAddr;

/// Everything that is open for private paths at one time. The default is nothing.
///
/// An opening only stops the main table from blocking. The private paths' own table decides
/// separately, and both have to agree before a packet passes.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Openings {
    /// The private tunnel's interface. Apps may use it, and answers may come back.
    /// By name, since it may not exist yet.
    pub tunnel_interface: Option<String>,
    /// The private tunnel's encrypted packets, when they travel outside of Mullvad.
    ///
    /// `None` for a tunnel through Mullvad: Mullvad lets those into its own tunnel, and nowhere
    /// else.
    pub carrier: Option<CarrierOpening>,
}

/// The way of a private tunnel's encrypted packets to its server.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CarrierOpening {
    /// The WireGuard server, over UDP.
    pub endpoint: SocketAddr,
    /// The mark on the tunnel's socket. Unmarked packets to the server stay blocked, so zero opens
    /// nothing.
    pub fwmark: u32,
}
