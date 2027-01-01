//! What the Linux system has to do for a plan, given what is known about the two tunnels.

use ipnetwork::IpNetwork;
use krtek_native_paths::{
    AppGroup, Carrier, ExcludedApps, InterfaceIndex, LocalPath, MullvadState, Network, Networks,
    Path, SystemPlan, Tunnel,
};
use krtek_private_paths::{Delivery, Live, LocalWay, Plan, TunnelPhase};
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

    /// Whether it is on its way from one state to another. Names have no answer until it is there.
    pub fn is_changing(&self) -> bool {
        let is_connected = self.connection.is_some();
        match self.phase {
            TunnelPhase::Connecting | TunnelPhase::Disconnecting => true,
            TunnelPhase::Connected => !is_connected,
            TunnelPhase::Disconnected => is_connected || self.is_about_to_connect,
            // It stays like that.
            TunnelPhase::Error => false,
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

/// `link` is the tunnel, once its engine has an interface and knows its server. `networks` are those
/// that `plan` was made from. `None`: no local network may be open, not yet or not any more.
///
/// What the DNS forwarder needs comes on top.
pub fn system_plan(
    revision: u64,
    plan: &Plan,
    link: Option<&HomeLink>,
    networks: Option<&Networks>,
    mullvad: &Mullvad,
    apps: Option<AppGroup>,
) -> SystemPlan {
    let live = Live {
        reserved: &mullvad.addresses,
        local_ready: networks.is_some(),
        wireguard_ready: link.is_some(),
    };
    let table = plan.ranges.deliveries(live).into_iter();
    SystemPlan {
        revision,
        paths: table
            .map(|(range, delivery)| (range, path(delivery, networks)))
            .collect(),
        tunnel: link.map(tunnel),
        mullvad: mullvad.state(),
        dns: None,
        excluded_apps: excluded_apps(plan.excluded_apps_skip, mullvad, apps),
    }
}

/// As on Android: while Mullvad is on, excluded apps use no private path. While it is off, that is the
/// user's choice, and nobody else marks them.
fn excluded_apps(skip: bool, mullvad: &Mullvad, apps: Option<AppGroup>) -> Option<ExcludedApps> {
    let is_off = mullvad.state() == MullvadState::Off;
    (skip || !is_off).then(|| ExcludedApps {
        to_mark: apps.filter(|_| is_off),
    })
}

/// A plan without private paths is the same whatever Mullvad does, so that nothing is touched when
/// that changes.
pub fn or_off(plan: SystemPlan) -> SystemPlan {
    match plan.is_off() {
        true => SystemPlan::off(plan.revision),
        false => plan,
    }
}

fn path(delivery: Delivery, networks: Option<&Networks>) -> Path {
    match delivery {
        Delivery::WireGuard => Path::WireGuard,
        Delivery::Local(way) => {
            let local = networks.and_then(|networks| local_path(way, networks));
            local.map_or(Path::Blocked, Path::Local)
        }
        Delivery::Blocked => Path::Blocked,
    }
}

/// For the one connection that the interface has in `networks`.
pub fn local_path(way: LocalWay, networks: &Networks) -> Option<LocalPath> {
    let interface = InterfaceIndex(way.interface_index.try_into().ok()?);
    Some(LocalPath {
        connection: networks.get(interface).and_then(Network::confirmed)?,
        gateway: way.gateway,
    })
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
    use crate::native_paths::{
        fixtures::{
            self, condition, home_link as link, home_policy, local_rule, network, networks,
            parameters,
        },
        observation::observed,
        policy::Policy,
        split_dns::path_to as path_of,
    };
    use krtek_native_paths::{Route, RouteKind, Transport};
    use krtek_private_paths::{OtherDns, PathInputs, WireGuardIntent};
    use mullvad_types::settings::local_network_access::{LocalNetworkAccess, SsidIdentity};

    fn plan(policy: &LocalNetworkAccess) -> Plan {
        let mut intent = WireGuardIntent::default();
        let _ = intent.commit(policy);
        Plan::new(1, &PathInputs::new(policy), &intent, OtherDns::System)
    }

    fn path_to(plan: &SystemPlan, address: &str) -> Option<Path> {
        path_of(plan, address.parse().unwrap())
    }

    #[test]
    fn ranges_enter_the_tunnel_only_while_there_is_one() {
        let plan = plan(&home_policy(&["192.168.50.0/24"]));
        let mullvad = Mullvad::default();
        let without = system_plan(7, &plan, None, None, &mullvad, None);
        assert_eq!(without.revision, 7);
        assert_eq!(path_to(&without, "192.168.50.20"), Some(Path::Blocked));
        assert_eq!(without.tunnel, None);
        assert_eq!(without.mullvad, MullvadState::Off);

        for through_mullvad in [false, true] {
            let link = link(through_mullvad);
            let with = system_plan(8, &plan, Some(&link), None, &mullvad, None);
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
    fn a_local_range_is_open_only_on_its_network_and_for_that_connection() {
        let mut policy = home_policy(&["192.168.7.0/24"]);
        policy.enabled = true;
        policy.rules = vec![local_rule("Home", "192.168.0.0/16")];
        policy.rules[0].ssid_ids = vec![SsidIdentity::from_bytes(b"home".to_vec()).unwrap()];
        let on = |name: &[u8]| networks(&[wifi(name)]);
        let paths = |seen: &Networks, now: Option<&Networks>| {
            let policy = Policy::new(&policy);
            let _ = policy.observe_networks(observed(Some(seen)), |_| ());
            let (link, mullvad) = (link(false), Mullvad::default());
            let system = system_plan(1, &policy.plan(), Some(&link), now, &mullvad, None);
            assert_eq!(system.check(), Ok(()));
            ["192.168.7.20", "192.168.8.20"].map(|address| path_to(&system, address).unwrap())
        };
        let home = on(b"home");
        let local = |gateway: Option<&str>| {
            Path::Local(LocalPath {
                connection: home.list[0].confirmed().unwrap(),
                gateway: gateway.map(|gateway| gateway.parse().unwrap()),
            })
        };
        // Local comes before WireGuard. What is behind the router goes there.
        let open = [local(None), local(Some("192.168.7.1"))];
        assert_eq!(paths(&home, Some(&home)), open);
        // WireGuard takes its own range again, and never the plain network.
        let away = [Path::WireGuard, Path::Blocked];
        assert_eq!(paths(&on(b"cafe"), Some(&on(b"cafe"))), away);
        // Everything is being stopped.
        assert_eq!(paths(&home, None), away);
        // The kernel can't guard it yet.
        let mut unguarded = home.clone();
        unguarded.list[0].awaits_count = true;
        assert_eq!(paths(&home, Some(&unguarded)), [Path::Blocked; 2]);
    }

    /// The user's own network: one range at home, a part of it on the cable, and the rest behind the
    /// router. "Local network sharing" is off, and there is no rule.
    #[test]
    fn at_home_the_ranges_go_into_that_network_and_away_only_into_the_tunnel() {
        let mut saved = home_policy(&["10.4.0.0/16"]);
        saved.home_tunnels[0].conditions = condition("10.4.0.0/16");
        let lan = |address: &str, own: &str, router: &str| {
            let mut cable = network(3, Transport::Cable, address, None);
            cable.routes[0].gateway = Some(router.parse().unwrap());
            cable.routes.push(Route {
                destination: own.parse().unwrap(),
                gateway: None,
                kind: RouteKind::Unicast,
            });
            networks(&[cable])
        };
        let home = lan("10.4.10.104/24", "10.4.10.0/24", "10.4.10.1");
        let cafe = lan("192.168.77.20/24", "192.168.77.0/24", "192.168.77.1");
        let direct = |gateway: Option<&str>| {
            Path::Local(LocalPath {
                connection: home.list[0].confirmed().unwrap(),
                gateway: gateway.map(|gateway| gateway.parse().unwrap()),
            })
        };
        let router = "10.4.10.1";
        let at_home = [direct(None), direct(None), direct(Some(router))];
        for enabled in [true, false] {
            saved.home_tunnels[0].enabled = enabled;
            let policy = Policy::new(&saved);
            assert!(
                policy.plan().may_go_directly,
                "the guard has to be there before"
            );
            let paths = |link: Option<&HomeLink>, now: Option<&Networks>| {
                let mullvad = Mullvad::default();
                let system = system_plan(1, &policy.plan(), link, now, &mullvad, None);
                assert_eq!(system.check(), Ok(()));
                ["10.4.10.53", router, "10.4.20.5"]
                    .map(|address| path_to(&system, address).unwrap())
            };
            let blocked = [Path::Blocked; 3];
            assert_eq!(paths(None, Some(&home)), blocked, "nothing was seen yet");
            let _ = policy.observe_networks(observed(Some(&home)), |_| ());
            assert_eq!(paths(None, Some(&home)), at_home, "on: {enabled}");
            assert!(policy.plan().wireguard.spec().is_none());
            assert_eq!(paths(None, None), blocked, "everything is being stopped");

            let _ = policy.observe_networks(observed(Some(&cafe)), |_| ());
            assert_eq!(paths(None, Some(&cafe)), blocked);
            if enabled {
                let link = link(false);
                assert_eq!(paths(Some(&link), Some(&cafe)), [Path::WireGuard; 3]);
            }
            let _ = policy.observe_networks(observed(None), |_| ());
            assert_eq!(paths(None, Some(&home)), blocked, "nobody can look");
        }
    }

    /// With a range of its own and a default route.
    fn wifi(name: &[u8]) -> Network {
        let mut wifi = network(3, Transport::Wifi, "192.168.7.5/24", Some(name));
        wifi.routes.push(Route {
            destination: "192.168.7.0/24".parse().unwrap(),
            gateway: None,
            kind: RouteKind::Unicast,
        });
        wifi
    }

    /// The system's own table would refuse it, but the private paths' comes before that.
    #[test]
    fn a_part_that_the_system_refuses_is_not_opened_with_the_rest() {
        let mut saved = LocalNetworkAccess {
            enabled: true,
            ..Default::default()
        };
        saved.rules = vec![local_rule("Printer", "192.168.7.0/24")];
        for kind in [RouteKind::Unreachable, RouteKind::Throw] {
            let mut network = wifi(b"home");
            network.routes.push(Route {
                destination: "192.168.7.64/26".parse().unwrap(),
                gateway: None,
                kind,
            });
            let seen = networks(&[network]);
            let policy = Policy::new(&saved);
            let _ = policy.observe_networks(observed(Some(&seen)), |_| ());
            let mullvad = Mullvad::default();
            let system = system_plan(1, &policy.plan(), None, Some(&seen), &mullvad, None);
            for (address, is_open) in [
                ("192.168.7.63", true),
                ("192.168.7.64", false),
                ("192.168.7.127", false),
                ("192.168.7.128", true),
            ] {
                let path = path_to(&system, address).unwrap();
                assert_eq!(matches!(path, Path::Local(_)), is_open, "{address}");
                assert!(is_open || path == Path::Blocked);
            }
        }
    }

    #[test]
    fn a_tunnel_that_is_off_and_local_rules_block_their_ranges() {
        let mut policy = home_policy(&["192.168.50.0/24"]);
        policy.home_tunnels[0].enabled = false;
        policy.enabled = true;
        policy.rules = vec![local_rule("Printer", "192.168.1.0/24")];
        let system = system_plan(
            1,
            &plan(&policy),
            Some(&link(false)),
            None,
            &Mullvad::default(),
            None,
        );
        for address in ["192.168.50.20", "192.168.1.20"] {
            assert_eq!(path_to(&system, address), Some(Path::Blocked), "{address}");
        }
    }

    #[test]
    fn excluded_apps_use_private_paths_only_while_mullvad_is_off_and_if_the_user_wants() {
        let apps = Some(AppGroup::NetClass(7));
        let mut mullvad = Mullvad::default();
        for (phase, skips_anyway) in [
            (TunnelPhase::Disconnected, false),
            (TunnelPhase::Connecting, true),
            (TunnelPhase::Error, true),
        ] {
            mullvad.observe(phase);
            for skip in [false, true] {
                let mut policy = home_policy(&["192.168.50.0/24"]);
                policy.skip_local_rules_for_excluded_apps = skip;
                let system = system_plan(1, &plan(&policy), None, None, &mullvad, apps);
                let expected = (skip || skips_anyway).then_some(ExcludedApps {
                    to_mark: apps.filter(|_| !skips_anyway),
                });
                assert_eq!(system.excluded_apps, expected, "{phase:?}, {skip}");
            }
        }
    }

    #[test]
    fn without_private_paths_mullvad_changes_nothing() {
        let plan = plan(&LocalNetworkAccess::default());
        let mut mullvad = Mullvad::default();
        for phase in [TunnelPhase::Connecting, TunnelPhase::Connected] {
            mullvad.prepare(&parameters());
            mullvad.observe(phase);
            let system = system_plan(5, &plan, None, None, &mullvad, None);
            assert_eq!(or_off(system), SystemPlan::off(5));
        }
    }

    #[test]
    fn mullvads_own_addresses_stay_free_from_before_it_connects_until_it_is_off() {
        let plan = plan(&home_policy(&["10.0.0.0/8", "128.0.0.0/1"]));
        // Gateway, a proxy, and the relay.
        const MULLVADS: [&str; 3] = ["10.64.0.1", "10.124.1.9", "198.51.100.10"];
        let mut mullvad = Mullvad::default();
        let is_free = |mullvad: &Mullvad| {
            let system = system_plan(1, &plan, None, None, mullvad, None);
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

    /// It is told its phase and its connection one after the other.
    #[test]
    fn mullvad_is_changing_until_its_phase_and_its_connection_agree() {
        let changing = |phase, is_connected: bool| {
            let mut mullvad = Mullvad::default();
            mullvad.observe(phase);
            mullvad.connection = is_connected.then(|| fixtures::connection(1));
            mullvad.is_changing()
        };
        for is_connected in [false, true] {
            assert!(changing(TunnelPhase::Connecting, is_connected));
            assert!(changing(TunnelPhase::Disconnecting, is_connected));
            assert!(!changing(TunnelPhase::Error, is_connected));
            assert_eq!(
                changing(TunnelPhase::Connected, is_connected),
                !is_connected
            );
            assert_eq!(
                changing(TunnelPhase::Disconnected, is_connected),
                is_connected
            );
        }
        let mut mullvad = Mullvad::default();
        assert!(!mullvad.is_changing());
        mullvad.prepare(&parameters());
        assert!(mullvad.is_changing());
    }
}
