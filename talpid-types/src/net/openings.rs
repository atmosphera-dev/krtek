//! What a private tunnel beside the VPN tunnel needs from the VPN's own firewall.

use std::net::SocketAddr;

/// What the VPN's firewall has to let through for the private tunnel, in every state it
/// has rules in. With nothing set, the firewall is what it would be without private paths.
///
/// These rules come first, also before the ones that stop DNS: names are asked over the
/// private tunnel, and its server may listen on port 53. They allow no more than what is
/// written here. Which addresses may use the private tunnel is not decided here, but in a
/// table that belongs to the private paths. Traffic passes when both agree.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Openings {
    /// The private tunnel's interface. Rules match it by name, because it comes and goes.
    /// Out, for this machine and for what it forwards: everything. In, for both: only
    /// what belongs to a connection that exists (established or related).
    pub tunnel: Option<String>,
    /// The private tunnel's outer packets, when they do not travel inside the VPN tunnel.
    pub carrier: Option<CarrierOpening>,
}

/// UDP between this machine and one server, outside the VPN tunnel.
///
/// Out: to `endpoint`, only with `mark`. In: from `endpoint`, only established.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CarrierOpening {
    pub endpoint: SocketAddr,
    /// The mark on the tunnel's outer socket.
    pub mark: u32,
}

impl Openings {
    /// Nothing is let through.
    pub fn is_empty(&self) -> bool {
        self.tunnel.is_none() && self.carrier.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_open_by_default() {
        assert!(Openings::default().is_empty());
    }

    #[test]
    fn either_part_is_an_opening() {
        let tunnel = Openings {
            tunnel: Some("private0".to_owned()),
            carrier: None,
        };
        let carrier = Openings {
            tunnel: None,
            carrier: Some(CarrierOpening {
                endpoint: "198.51.100.22:51820".parse().unwrap(),
                mark: 1,
            }),
        };
        assert!(!tunnel.is_empty());
        assert!(!carrier.is_empty());
    }
}
