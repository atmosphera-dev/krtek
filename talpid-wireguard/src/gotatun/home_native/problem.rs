//! Why there is no connection, in fixed words. A name, an address or a key is never part of it.

use super::ConnectError;
use std::{io, net::IpAddr};

/// What keeps the tunnel from connecting. The engine goes on trying.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Problem {
    /// This system has no network that leads out.
    NoNetwork,
    /// Nobody knows an address for the server's name, or nobody has answered.
    ServerNotFound,
    /// The server is asked and says nothing.
    NoAnswer,
    /// The interface, the socket, the routes or the firewall.
    SystemRefused,
    /// Such as an MTU that leaves no room for a packet on this network.
    Unusable,
    /// The tunnel goes through Mullvad, whose interface is missing.
    NoMullvad,
}

/// Two addresses in the internet that nobody has. Only the way to them is looked at.
pub(super) const SOMEWHERE: [IpAddr; 2] = [
    IpAddr::V4(std::net::Ipv4Addr::new(192, 0, 2, 1)),
    IpAddr::V6(std::net::Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 1)),
];

impl Problem {
    /// `None` if it was no failure. `is_open` tells whether anything leads out of this system, or
    /// into Mullvad if the tunnel goes through it.
    pub(super) fn of(error: &ConnectError, is_open: bool, through_mullvad: bool) -> Option<Self> {
        let closed = match through_mullvad {
            true => Self::NoMullvad,
            false => Self::NoNetwork,
        };
        Some(match error {
            ConnectError::Changed => return None,
            ConnectError::NoMullvadInterface => Self::NoMullvad,
            ConnectError::Lookup(_) if !is_open => closed,
            ConnectError::Lookup(_) => Self::ServerNotFound,
            ConnectError::Socket(error) if leads_nowhere(error) => closed,
            ConnectError::Amnezia(_) | ConnectError::TooSmall => Self::Unusable,
            ConnectError::Underlay(_)
            | ConnectError::Socket(_)
            | ConnectError::Interface(_)
            | ConnectError::System(_)
            | ConnectError::Device(_) => Self::SystemRefused,
        })
    }
}

fn leads_nowhere(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::NetworkUnreachable
            | io::ErrorKind::HostUnreachable
            | io::ErrorKind::NetworkDown
            | io::ErrorKind::AddrNotAvailable
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_failure_has_a_reason() {
        use ConnectError::*;
        let refused = || io::Error::from(io::ErrorKind::PermissionDenied);
        let unreachable = || io::Error::from(io::ErrorKind::NetworkUnreachable);
        for (error, is_open, expected) in [
            (Changed, true, None),
            (Lookup(refused()), true, Some(Problem::ServerNotFound)),
            (Lookup(refused()), false, Some(Problem::NoNetwork)),
            (Socket(unreachable()), true, Some(Problem::NoNetwork)),
            (Socket(refused()), true, Some(Problem::SystemRefused)),
            (Socket(refused()), false, Some(Problem::SystemRefused)),
            (System(refused()), true, Some(Problem::SystemRefused)),
            (Underlay(refused()), true, Some(Problem::SystemRefused)),
            (TooSmall, true, Some(Problem::Unusable)),
            (NoMullvadInterface, true, Some(Problem::NoMullvad)),
        ] {
            assert_eq!(Problem::of(&error, is_open, false), expected, "{error:?}");
        }
        for (error, is_open, expected) in [
            (Lookup(refused()), true, Problem::ServerNotFound),
            (Lookup(refused()), false, Problem::NoMullvad),
            (Socket(unreachable()), true, Problem::NoMullvad),
        ] {
            assert_eq!(Problem::of(&error, is_open, true), Some(expected));
        }
    }
}
