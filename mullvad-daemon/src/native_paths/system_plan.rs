//! What the Linux system has to do for a plan, given what is known about the two tunnels.

use ipnetwork::IpNetwork;
use krtek_native_paths::{Carrier, MullvadState, Path, SystemPlan, Tunnel};
use krtek_private_paths::{Destination, Live, Plan, TunnelPhase};
use std::net::IpAddr;
use talpid_core::private_paths::MullvadConnection;
use talpid_tunnel::tun_provider::SOCKS_PROXIES;
use talpid_types::net::wireguard::TunnelParameters;
use talpid_wireguard::home_native::HomeLink;

/// What is known about Mullvad's tunnel.
pub struct Mullvad {
    phase: TunnelPhase,
    /// While it is connected, with firewall and DNS set.
    pub connection: Option<MullvadConnection>,
    /// The relays, gateways and proxies that it uses, or is about to use.
    addresses: Vec<IpNetwork>,
    /// The addresses are for a connection whose first phase has not been seen yet.
    is_about_to_connect: bool,
}

impl Default for Mullvad {
    fn default() -> Self {
        Self {
            phase: TunnelPhase::Disconnected,
            connection: None,
            addresses: vec![],
            is_about_to_connect: false,
        }
    }
}

impl Mullvad {
    /// Mullvad is going to connect with these parameters. Its first packet needs a free way to
    /// the relay, and it only counts as connected once its gateway has answered.
    pub fn prepare(&mut self, parameters: &TunnelParameters) {
        self.addresses = mullvads_addresses(parameters);
        self.is_about_to_connect = true;
    }

    pub fn observe(&mut self, phase: TunnelPhase) {
        self.phase = phase;
        match phase {
            // Perhaps the end of the previous connection, which is reported late.
            TunnelPhase::Disconnected if self.is_about_to_connect => (),
            TunnelPhase::Disconnected => self.addresses.clear(),
            TunnelPhase::Disconnecting => (),
            TunnelPhase::Connecting | TunnelPhase::Connected | TunnelPhase::Error => {
                self.is_about_to_connect = false;
            }
        }
    }

    fn state(&self) -> MullvadState {
        match (&self.connection, self.phase) {
            (Some(connection), _) => MullvadState::Connected {
                interface: connection.tunnel.interface.clone(),
            },
            (None, TunnelPhase::Disconnected) => MullvadState::Off,
            (None, _) => MullvadState::Blocked,
        }
    }
}

/// Addresses that belong to Mullvad, also inside a wider private range.
fn mullvads_addresses(parameters: &TunnelParameters) -> Vec<IpNetwork> {
    let connection = &parameters.connection;
    let relays = parameters
        .get_next_hop_endpoints()
        .into_iter()
        .chain([connection.get_endpoint()])
        .chain(connection.get_exit_endpoint())
        .map(|endpoint| endpoint.address.ip().into());
    let gateways = [IpAddr::from(connection.ipv4_gateway)]
        .into_iter()
        .chain(connection.ipv6_gateway.map(IpAddr::from))
        .map(IpNetwork::from);
    let mut addresses: Vec<_> = relays.chain(gateways).chain([SOCKS_PROXIES]).collect();
    addresses.sort_unstable();
    addresses.dedup();
    addresses
}

/// `link` is the tunnel, once its engine has an interface and knows its server.
///
/// Local rules are not delivered on Linux yet, so their ranges are blocked.
pub fn system_plan(
    revision: u64,
    plan: &Plan,
    link: Option<&HomeLink>,
    mullvad: &Mullvad,
) -> SystemPlan {
    let live = Live {
        reserved: &mullvad.addresses,
        local_ready: false,
        wireguard_ready: link.is_some(),
    };
    let table = plan.ranges.table(live);
    if table.is_empty() && link.is_none() {
        // The same whatever Mullvad does, so that nothing is touched when it changes.
        return SystemPlan::off(revision);
    }
    SystemPlan {
        revision,
        paths: table
            .into_iter()
            .map(|(range, destination)| (range, path(destination)))
            .collect(),
        tunnel: link.map(tunnel),
        mullvad: mullvad.state(),
        // Split DNS is not connected to the daemon yet.
        dns: None,
    }
}

fn path(destination: Destination) -> Path {
    match destination {
        Destination::WireGuard => Path::WireGuard,
        Destination::Local | Destination::Mullvad | Destination::Blocked => Path::Blocked,
    }
}

fn tunnel(link: &HomeLink) -> Tunnel {
    let endpoint = link.endpoint;
    Tunnel {
        interface: link.interface.clone(),
        addresses: link.addresses.clone(),
        mtu: link.mtu,
        carrier: match link.through_mullvad {
            true => Carrier::ThroughMullvad { endpoint },
            false => Carrier::Direct { endpoint },
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native_paths::fixtures::{home_policy, parameters};
    use krtek_private_paths::{OtherDns, PathInputs, WireGuardIntent};
    use mullvad_types::settings::local_network_access::{LocalBypassRule, LocalNetworkAccess};

    fn plan(policy: &LocalNetworkAccess) -> Plan {
        let mut intent = WireGuardIntent::default();
        let _ = intent.commit(policy);
        Plan::new(1, &PathInputs::new(policy), &intent, OtherDns::System)
    }

    fn link(through_mullvad: bool) -> HomeLink {
        HomeLink {
            interface: "krtek-wg".into(),
            addresses: vec!["10.50.0.2".parse().unwrap()],
            mtu: 1420,
            endpoint: "198.51.100.22:51820".parse().unwrap(),
            through_mullvad,
        }
    }

    fn path_to(plan: &SystemPlan, address: &str) -> Option<Path> {
        let address: IpAddr = address.parse().unwrap();
        let found = plan.paths.iter().find(|(range, _)| range.contains(address));
        found.map(|(_, path)| *path)
    }

    #[test]
    fn ranges_enter_the_tunnel_only_while_there_is_one() {
        let plan = plan(&home_policy(&["192.168.50.0/24"]));
        let mullvad = Mullvad::default();
        let without = system_plan(7, &plan, None, &mullvad);
        assert_eq!(without.revision, 7);
        assert_eq!(path_to(&without, "192.168.50.20"), Some(Path::Blocked));
        assert_eq!(without.tunnel, None);
        assert_eq!(without.mullvad, MullvadState::Off);

        for through_mullvad in [false, true] {
            let link = link(through_mullvad);
            let with = system_plan(8, &plan, Some(&link), &mullvad);
            assert_eq!(path_to(&with, "192.168.50.20"), Some(Path::WireGuard));
            assert_eq!(path_to(&with, "192.168.51.20"), None);
            assert_eq!(with.check(), Ok(()));
            let carrier = with.tunnel.unwrap().carrier;
            assert_eq!(carrier.endpoint(), link.endpoint);
            let nested = matches!(carrier, Carrier::ThroughMullvad { .. });
            assert_eq!(nested, through_mullvad);
        }
    }

    #[test]
    fn a_tunnel_that_is_off_and_local_rules_block_their_ranges() {
        let mut policy = home_policy(&["192.168.50.0/24"]);
        policy.home_tunnels[0].enabled = false;
        policy.enabled = true;
        policy.rules = vec![LocalBypassRule {
            id: uuid::Uuid::nil(),
            name: String::new(),
            enabled: true,
            cidrs: vec!["192.168.1.0/24".parse().unwrap()],
            ssid_ids: vec![],
        }];
        let system = system_plan(1, &plan(&policy), Some(&link(false)), &Mullvad::default());
        for address in ["192.168.50.20", "192.168.1.20"] {
            assert_eq!(path_to(&system, address), Some(Path::Blocked), "{address}");
        }
    }

    #[test]
    fn without_private_paths_mullvad_changes_nothing() {
        let plan = plan(&LocalNetworkAccess::default());
        let mut mullvad = Mullvad::default();
        for phase in [TunnelPhase::Connecting, TunnelPhase::Connected] {
            mullvad.prepare(&parameters());
            mullvad.observe(phase);
            assert_eq!(system_plan(5, &plan, None, &mullvad), SystemPlan::off(5));
        }
    }

    #[test]
    fn mullvads_own_addresses_stay_free_from_before_it_connects_until_it_is_off() {
        let plan = plan(&home_policy(&["10.0.0.0/8", "128.0.0.0/1"]));
        // Gateway, a proxy, and the relay.
        const MULLVADS: [&str; 3] = ["10.64.0.1", "10.124.1.9", "198.51.100.10"];
        let mut mullvad = Mullvad::default();
        let is_free = |mullvad: &Mullvad| {
            let system = system_plan(1, &plan, None, mullvad);
            assert_eq!(system.check(), Ok(()));
            assert_eq!(path_to(&system, "10.64.0.2"), Some(Path::Blocked));
            let free = MULLVADS.map(|address| path_to(&system, address).is_none());
            assert!(free.iter().all(|other| *other == free[0]), "{free:?}");
            free[0]
        };
        assert!(!is_free(&mullvad));
        mullvad.prepare(&parameters());
        assert!(is_free(&mullvad));
        // The end of an earlier connection, seen late.
        mullvad.observe(TunnelPhase::Disconnected);
        assert!(is_free(&mullvad));
        for phase in [
            TunnelPhase::Connecting,
            TunnelPhase::Connected,
            TunnelPhase::Error,
            TunnelPhase::Disconnecting,
        ] {
            mullvad.observe(phase);
            assert!(is_free(&mullvad), "{phase:?}");
            assert_eq!(mullvad.state(), MullvadState::Blocked);
        }
        mullvad.observe(TunnelPhase::Disconnected);
        assert!(!is_free(&mullvad));
        assert_eq!(mullvad.state(), MullvadState::Off);
    }
}
