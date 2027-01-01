//! What Krtek's private paths need open in the main firewall table, the one Mullvad's code writes.

use ipnetwork::IpNetwork;
use std::{fmt, net::SocketAddr};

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
    /// Ranges of the networks that this machine is on.
    pub local: LocalOpenings,
}

/// Apps may reach these ranges, and answers may come back. What Mullvad decides about DNS stays as
/// it is.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct LocalOpenings {
    pub ranges: Vec<LocalOpening>,
    /// The mark of queries that may go to a DNS server in one of the ranges. All other queries are
    /// left to Mullvad's rules. Zero: there are none that may.
    pub dns_fwmark: u32,
    /// DNS servers that only queries with `dns_servers_fwmark` may reach. For all other packets
    /// their addresses are like any other.
    pub dns_servers: Vec<LocalOpening>,
    /// Zero opens none of them.
    pub dns_servers_fwmark: u32,
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub struct LocalOpening {
    /// The number of the interface. Another one can get the same name, on another network.
    pub interface: u32,
    pub range: IpNetwork,
}

/// The ranges are private, so they stay out of logs.
impl fmt::Debug for LocalOpening {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LocalOpening")
            .field("interface", &self.interface)
            .finish_non_exhaustive()
    }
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
