//! Whom the DNS forwarder asks for each name, and which servers' questions it gets instead. It is
//! needed for split DNS, and on networks whose own DNS server is out of reach for apps.

use super::system_plan::local_path;
use krtek_native_paths::{
    DnsManager, DnsPlan, DnsRedirect, HomeServer, InterfaceIndex, Listed, Networks, Path,
    ResolvedGate, RouteKind, SystemPlan, Upstream, Way,
};
use krtek_private_paths::{Dns, ListedPath, OtherDns, Plan, listed_path};
use mullvad_types::settings::local_network_access::{
    is_in_local_scope,
    split_dns::SplitDnsPathMode,
    status::{SplitDnsAnswers, SplitDnsWay},
};
use std::net::IpAddr;
use talpid_core::private_paths::MullvadConnection;

const LOOPBACK: &str = "lo";

/// Whom to ask, with the paths of `system`. `open` are the networks that something may be open to, as
/// for that.
pub fn dns_plan(
    plan: &Plan,
    system: &SystemPlan,
    mullvad: Option<&MullvadConnection>,
    networks: &Networks,
    open: Option<&Networks>,
) -> DnsPlan {
    DnsPlan {
        listed: plan.dns.matcher.clone().unwrap_or_default(),
        listed_by: listed_by(plan, system, networks, open),
        other_servers: match plan.dns.other {
            OtherDns::Nowhere => vec![],
            OtherDns::System => within_ranges(systems_servers(networks), system, networks),
            OtherDns::Mullvad => mullvad
                .map(|connection| mullvads_servers(system, connection, networks))
                .unwrap_or_default(),
        },
        // While it is not known who does, it was not Krtek.
        system_chooses: plan.dns.other == OtherDns::System
            && !matches!(
                networks.dns_manager,
                DnsManager::ResolvedIsGone | DnsManager::Other
            ),
        known_servers: [
            within_ranges(known_servers(networks), system, networks),
            resolveds_servers_in_ranges(system, networks),
        ]
        .concat(),
        is_changing: false,
    }
}

/// The same about listed names for the status.
pub fn answers(listed: &Listed) -> SplitDnsAnswers {
    let servers = listed.servers();
    let way = match (listed, servers.first().map(|first| &first.way)) {
        (Listed::LikeOthers, _) => SplitDnsWay::LikeOtherNames,
        (_, Some(Way::Home(_))) => SplitDnsWay::ThisNetwork,
        (_, Some(Way::WireGuard(_))) => SplitDnsWay::WireGuard,
        (_, Some(Way::Local(_))) => SplitDnsWay::LocalRule,
        (_, None | Some(Way::Network(_) | Way::Tunnel(_))) => SplitDnsWay::Nobody,
    };
    SplitDnsAnswers {
        way,
        servers: servers.iter().map(|one| one.server).collect(),
    }
}

/// Whether systemd-resolved decides whom to ask for names that are not listed. Everything else asks
/// one server for all names, and Mullvad's are for all of them too.
pub fn system_chooses(dns: &Dns, networks: &Networks) -> bool {
    let is_resolved = matches!(networks.dns_manager, DnsManager::Resolved(_));
    dns.other == OtherDns::System && is_resolved
}

/// Why there is no way to the server over the local network.
#[derive(Clone, Copy, PartialEq, Eq)]
enum NoLocalWay {
    /// This is not the network of the rule.
    NotPermitted,
    /// It is, but nothing is open there yet, or no longer.
    Closed,
}

/// Who answers listed names, on the way that the user wants. Without that they fail. At home, those for
/// the tunnel are asked as without Krtek.
fn listed_by(
    plan: &Plan,
    system: &SystemPlan,
    networks: &Networks,
    open: Option<&Networks>,
) -> Listed {
    let dns = &plan.dns;
    let only = |server: Option<Upstream>| Listed::Only(Vec::from_iter(server));
    let for_the_tunnel = || match plan.ranges.home_network() {
        Some(home) => at_home(plan, home, networks, open),
        None => only(through_tunnel(dns, system)),
    };
    match dns.mode {
        None => Listed::default(),
        Some(SplitDnsPathMode::Local) => only(on_local_network(dns, system).ok()),
        Some(mode) => {
            let is_elsewhere = |error: &NoLocalWay| *error == NoLocalWay::NotPermitted;
            match listed_path(mode, || on_local_network(dns, system), is_elsewhere) {
                ListedPath::Local(upstream) => only(Some(upstream)),
                ListedPath::WireGuard => for_the_tunnel(),
                ListedPath::Failed(_) => Listed::default(),
            }
        }
    }
}

fn through_tunnel(dns: &Dns, system: &SystemPlan) -> Option<Upstream> {
    let way = Way::WireGuard(system.tunnel.as_ref()?.interface.clone());
    let server = dns.tunnel_server?;
    Some(Upstream { server, way })
}

/// By the servers that this network hands out, over this network, also while Mullvad is on and wherever
/// a Local rule sends other packets to their addresses. A network that only hands out public ones has
/// no names of its own, so there the listed ones are nothing special.
fn at_home(plan: &Plan, interface: i32, networks: &Networks, open: Option<&Networks>) -> Listed {
    let interface = InterfaceIndex(interface.try_into().unwrap_or_default());
    if networks.with_old_servers.contains(&interface) {
        // They belong to the network before.
        return Listed::default();
    }
    let servers = private_servers(networks, interface);
    if servers.is_empty() && !networks.just_changed.contains(&interface) {
        return Listed::LikeOthers;
    }
    let upstream = |server| {
        let way = local_path(plan.ranges.home_dns_way(server)?, open?)?;
        let way = Way::Home(way);
        Some(Upstream { server, way })
    };
    Listed::Only(servers.into_iter().filter_map(upstream).collect())
}

/// The private servers of a network that are other devices. Neither one that a VPN has brought along,
/// which can be listed with those of the network, nor this machine: that would ask itself.
fn private_servers(networks: &Networks, interface: InterfaceIndex) -> Vec<IpAddr> {
    let own = networks.list.iter().flat_map(|network| &network.addresses);
    let of_vpns = networks.vpns.iter().flat_map(|vpn| &vpn.dns_servers);
    let network = networks.get(interface).into_iter();
    let servers = network.flat_map(|network| &network.dns_servers).copied();
    let is_private = |server: &IpAddr| {
        is_in_local_scope((*server).into())
            && !own.clone().any(|own| own.ip() == *server)
            && !of_vpns.clone().any(|of_vpn| of_vpn == server)
    };
    servers.filter(is_private).collect()
}

/// Only with the rule that split DNS names.
/// And only where the system has the same way.
fn on_local_network(dns: &Dns, system: &SystemPlan) -> Result<Upstream, NoLocalWay> {
    let local = dns.local_server.ok_or(NoLocalWay::NotPermitted)?;
    let server = local.address;
    match path_to(system, server) {
        Some(Path::Local(path))
            if i32::try_from(path.connection.interface.0) == Ok(local.interface_index) =>
        {
            let way = Way::Local(path.connection.interface);
            Ok(Upstream { server, way })
        }
        _ => Err(NoLocalWay::Closed),
    }
}

/// Whether apps can't reach a DNS server of the network that the system uses, because a private range
/// has its address and goes somewhere else, perhaps into another network. Then only the forwarder can
/// ask it.
///
/// systemd-resolved can ask any of them.
fn hides_dns_of_network(system: &SystemPlan, networks: &Networks) -> bool {
    let mut servers = match networks.dns_manager {
        DnsManager::Resolved(_) => known_servers(networks).into_iter(),
        DnsManager::Unknown | DnsManager::ResolvedIsGone | DnsManager::Other => {
            systems_servers(networks).into_iter()
        }
    };
    servers.any(|upstream| {
        let Way::Network(own) = upstream.way else {
            return false;
        };
        match path_to(system, upstream.server) {
            Some(Path::Blocked | Path::WireGuard) => true,
            Some(Path::Local(path)) => path.connection.interface != own,
            None => false,
        }
    })
}

/// Whether apps need the forwarder to get at the DNS server of their network.
///
/// It comes for what lasts: in `opened`, every range is open that is permitted. One that is about to
/// open is blocked for a moment, and apps would lose questions each time the forwarder comes and goes.
/// For the same reason it only goes once they get there without it in `now`, too.
pub fn apps_need_forwarder(
    has_forwarder: bool,
    opened: &SystemPlan,
    now: &SystemPlan,
    networks: &Networks,
) -> bool {
    hides_dns_of_network(opened, networks) || (has_forwarder && hides_dns_of_network(now, networks))
}

/// Which servers no app reaches any more, while the forwarder asks those of `asks`. That depends on
/// knowing them all, so there are none where they are not: with Krtek as the system's DNS server only
/// in a new VPN, and otherwise also in a new network.
pub fn dns_redirect(
    asks: &DnsPlan,
    mullvad: Option<&MullvadConnection>,
    networks: &Networks,
    is_system_dns: bool,
    is_answered: bool,
    resolved: Option<ResolvedGate>,
) -> DnsRedirect {
    let of_networks = networks
        .list
        .iter()
        .flat_map(|network| &network.dns_servers);
    let of_vpns = networks.vpns.iter().flat_map(|vpn| &vpn.dns_servers);
    let of_networks = of_networks.chain(of_vpns);
    // A server on this machine asks others itself. If those questions came back here, they would go
    // round in circles, unless they go on to the server that it has chosen.
    let mut others = asks.other_servers.iter();
    let asks_here = !asks.system_chooses && others.any(|one| one.server.is_loopback());
    let of_networks = of_networks.filter(|_| !asks_here);
    let of_mullvad = mullvad.into_iter().flat_map(|mullvad| &mullvad.dns_servers);
    let is_direct = |upstream: &&Upstream| matches!(upstream.way, Way::Network(_));
    let known = asks.known_servers.iter().filter(|_| asks.system_chooses);
    let direct = asks.other_servers.iter().chain(known).filter(is_direct);
    let listed = asks.listed_by.servers();
    DnsRedirect {
        advertised: each_once(
            of_mullvad
                .chain(&networks.own_dns_servers)
                .chain(of_networks)
                .copied(),
        ),
        direct: each_once(direct.map(|upstream| upstream.server)),
        asks_any: asks.system_chooses,
        is_left: false,
        is_answered,
        resolved,
        tunnel_server: listed
            .iter()
            .find(|listed| matches!(listed.way, Way::WireGuard(_)))
            .map(|listed| listed.server),
        home_servers: listed.iter().filter_map(home_server).collect(),
        networks: {
            let vpns = networks.vpns.iter().map(|vpn| vpn.interface);
            let list = networks.list.iter().map(|network| network.interface);
            list.chain(vpns).collect()
        },
        only_over: match (asks_here, is_system_dns) {
            (true, _) => None,
            (false, true) => Some(networks.outlets_except_new_vpns()),
            (false, false) => Some(networks.settled_outlets()),
        },
    }
}

fn home_server(upstream: &Upstream) -> Option<HomeServer> {
    let Way::Home(local) = upstream.way else {
        return None;
    };
    let address = upstream.server;
    Some(HomeServer { address, local })
}

/// The way to the servers that a network or a VPN hands out.
fn as_any_app(interface: InterfaceIndex, servers: &[IpAddr]) -> Vec<Upstream> {
    let upstream = |server: &IpAddr| Upstream {
        server: *server,
        way: Way::Network(interface),
    };
    servers.iter().map(upstream).collect()
}

/// The ways to servers of networks, some of which are in private ranges.
///
/// Where the range goes into that network, the question goes with everything else for it, so the
/// kernel closes that way when the network changes. Elsewhere the network's own server may be asked
/// past the range, but not as long as it can still be the one of the network before: then its address
/// belongs to somebody else here, or to home.
fn within_ranges(
    servers: Vec<Upstream>,
    system: &SystemPlan,
    networks: &Networks,
) -> Vec<Upstream> {
    let way = |upstream: Upstream| {
        let Way::Network(interface) = upstream.way else {
            return Some(upstream);
        };
        let way = match path_to(system, upstream.server) {
            Some(Path::Local(path)) if path.connection.interface == interface => {
                Way::Local(interface)
            }
            Some(_) if networks.just_changed.contains(&interface) => return None,
            _ => Way::Network(interface),
        };
        Some(Upstream { way, ..upstream })
    };
    servers.into_iter().filter_map(way).collect()
}

/// Every server that somebody hands out here, with its way.
fn known_servers(networks: &Networks) -> Vec<Upstream> {
    let list = networks.list.iter();
    let of_networks = list.flat_map(|one| as_any_app(one.interface, &one.dns_servers));
    let vpns = networks.vpns.iter();
    let of_vpns = vpns.flat_map(|vpn| as_any_app(vpn.interface, &vpn.dns_servers));
    let own = networks.own_dns_servers.iter().copied();
    let own = own.map(on_this_machine);
    of_networks.chain(of_vpns).chain(own).collect()
}

/// Servers in private ranges that somebody has typed into the settings of systemd-resolved. Its
/// questions to them take the private path, as without the forwarder in between.
fn resolveds_servers_in_ranges(system: &SystemPlan, networks: &Networks) -> Vec<Upstream> {
    let DnsManager::Resolved(resolved) = &networks.dns_manager else {
        return vec![];
    };
    let known = known_servers(networks);
    let endpoints = resolved.scopes.iter().flat_map(|scope| &scope.endpoints);
    let servers = endpoints
        .filter(|one| !one.is_encrypted)
        .map(|one| one.address.ip());
    let unknown = servers.filter(|server| known.iter().all(|known| known.server != *server));
    unknown
        .filter_map(|server| match path_to(system, server)? {
            Path::WireGuard => into_wireguard(system, server),
            Path::Local(local) => {
                let way = Way::Local(local.connection.interface);
                Some(Upstream { server, way })
            }
            Path::Blocked => None,
        })
        .collect()
}

/// As the system itself would ask: the user's own ones on this machine, those of the VPN that
/// everything goes into, or else those of the network it uses. If that one has none, or is not known,
/// those of the others.
///
/// With systemd-resolved only for questions that were sent to Krtek itself. That one chooses for all
/// others.
fn systems_servers(networks: &Networks) -> Vec<Upstream> {
    if !networks.own_dns_servers.is_empty() {
        let servers = networks.own_dns_servers.iter().copied();
        return servers.map(on_this_machine).collect();
    }
    let mut vpns = networks.vpns.iter();
    if let Some(vpn) = vpns.find(|vpn| vpn.has_default_route && !vpn.dns_servers.is_empty()) {
        return as_any_app(vpn.interface, &vpn.dns_servers);
    }
    if let Some(network) = networks.selected()
        && !network.dns_servers.is_empty()
    {
        return as_any_app(network.interface, &network.dns_servers);
    }
    let all = networks.list.iter();
    all.flat_map(|network| as_any_app(network.interface, &network.dns_servers))
        .collect()
}

/// Those of Mullvad's settings, each the way that Mullvad and the private paths have for it.
fn mullvads_servers(
    system: &SystemPlan,
    connection: &MullvadConnection,
    networks: &Networks,
) -> Vec<Upstream> {
    let upstream = |server: IpAddr| {
        if server.is_loopback() {
            return Some(on_this_machine(server));
        }
        match path_to(system, server) {
            Some(Path::WireGuard) => return into_wireguard(system, server),
            Some(Path::Local(local)) => {
                let way = Way::Local(local.connection.interface);
                return Some(Upstream { server, way });
            }
            Some(Path::Blocked) => return None,
            None => (),
        }
        let way = match connection.network_dns_servers.contains(&server) {
            true => Way::Network(network_with(networks, server)?),
            false => Way::Tunnel(connection.tunnel.interface.clone()),
        };
        Some(Upstream { server, way })
    };
    let servers = connection.dns_servers.iter().copied();
    servers.filter_map(upstream).collect()
}

fn on_this_machine(server: IpAddr) -> Upstream {
    let way = Way::Tunnel(LOOPBACK.to_owned());
    Upstream { server, way }
}

fn into_wireguard(system: &SystemPlan, server: IpAddr) -> Option<Upstream> {
    let way = Way::Tunnel(system.tunnel.as_ref()?.interface.clone());
    Some(Upstream { server, way })
}

/// The private path of an address, if it has one.
pub fn path_to(system: &SystemPlan, address: IpAddr) -> Option<Path> {
    let mut paths = system.paths.iter();
    let path = paths.find(|(range, _)| range.contains(address));
    path.map(|(_, path)| *path)
}

/// The network with the closest route to `server`. Without any, the one that the system uses.
fn network_with(networks: &Networks, server: IpAddr) -> Option<InterfaceIndex> {
    let routes = networks.list.iter().flat_map(|network| {
        let routes = network.routes.iter();
        let routes = routes.filter(|route| route.kind == RouteKind::Unicast);
        routes.map(|route| (network.interface, route.destination))
    });
    let closest = routes
        .filter(|(_, range)| range.contains(server) && range.prefix() > 0)
        .max_by_key(|(_, range)| range.prefix());
    closest
        .map(|(interface, _)| interface)
        .or(networks.selected)
}

fn each_once(servers: impl Iterator<Item = IpAddr>) -> Vec<IpAddr> {
    let mut servers: Vec<_> = servers.collect();
    servers.sort_unstable();
    servers.dedup();
    servers
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native_paths::{
        fixtures::{
            self, home_link, home_policy, local_rule, network, networks,
            split_dns_through_wireguard,
        },
        observation::observed,
        policy::Policy,
        system_plan::{Mullvad, system_plan},
    };
    use krtek_native_paths::{LocalPath, Network, Route, Transport, Vpn};
    use krtek_private_paths::{PathInputs, TunnelPhase, WireGuardIntent};
    use mullvad_types::{
        settings::local_network_access::{
            LocalBypassRule, LocalNetworkAccess, SsidIdentity, split_dns::DnsLane,
        },
        states::TargetState,
    };
    use talpid_dns::{Endpoint, Resolved, Scope};

    const MULLVAD: &str = "krtek-mullvad";
    const HOME_DNS: &str = "192.168.50.53";
    const GATEWAY: &str = "10.64.0.1";

    fn ip(address: &str) -> IpAddr {
        address.parse().unwrap()
    }

    fn plan(policy: &LocalNetworkAccess, other: OtherDns) -> Plan {
        let mut intent = WireGuardIntent::default();
        let _ = intent.commit(policy);
        Plan::new(1, &PathInputs::new(policy), &intent, other)
    }

    fn connection(servers: &[&str], on_the_network: &[&str]) -> MullvadConnection {
        let addresses = |list: &[&str]| list.iter().map(|address| ip(address)).collect::<Vec<_>>();
        MullvadConnection {
            dns_servers: addresses(servers),
            network_dns_servers: addresses(on_the_network),
            ..fixtures::connection(1)
        }
    }

    /// Interface 3 is the selected one.
    fn two_networks() -> Networks {
        let with_dns = |number, address, server| Network {
            dns_servers: vec![ip(server)],
            ..network(number, Transport::Cable, address, None)
        };
        let mut other = with_dns(4, "172.16.9.5/24", "172.16.9.1");
        other.routes = vec![Route {
            destination: "172.16.9.0/24".parse().unwrap(),
            gateway: None,
            kind: RouteKind::Unicast,
        }];
        Networks {
            dns_manager: DnsManager::Other,
            ..networks(&[with_dns(3, "192.168.7.5/24", "192.168.7.1"), other])
        }
    }

    fn via(server: &str, way: Way) -> Upstream {
        let server = ip(server);
        Upstream { server, way }
    }

    /// Into network `number`, if that is home.
    fn home_way(networks: &Networks, number: u32) -> Way {
        let network = networks.get(InterfaceIndex(number)).unwrap();
        Way::Home(LocalPath {
            connection: network.confirmed().unwrap(),
            gateway: network.routes[0].gateway,
        })
    }

    fn in_tunnel(server: &str) -> Listed {
        Listed::Only(vec![via(server, Way::WireGuard("krtek-wg".into()))])
    }

    fn tunnel(name: &str) -> Way {
        Way::Tunnel(name.into())
    }

    fn on(number: u32) -> Way {
        Way::Network(InterfaceIndex(number))
    }

    struct Case {
        policy: LocalNetworkAccess,
        has_link: bool,
        mullvad: Option<MullvadConnection>,
        networks: Networks,
    }

    impl Case {
        fn new() -> Self {
            Case {
                policy: split_dns_through_wireguard(&["192.168.50.0/24"], HOME_DNS),
                has_link: true,
                mullvad: None,
                networks: two_networks(),
            }
        }

        fn asks(&self, other: OtherDns) -> DnsPlan {
            let plan = plan(&self.policy, other);
            let link = home_link(false);
            let link = self.has_link.then_some(&link);
            let system = system_plan(1, &plan, link, None, &Mullvad::default(), None);
            let (mullvad, networks) = (self.mullvad.as_ref(), &self.networks);
            dns_plan(&plan, &system, mullvad, networks, Some(networks))
        }
    }

    /// The system says a moment later which servers another network has. Until then it is still
    /// that of home, and a question to it would leave here.
    #[test]
    fn a_server_in_a_range_is_not_asked_before_it_is_known_to_be_of_this_network() {
        const SERVER: &str = "192.168.50.53";
        let plan = plan(&home_policy(&["192.168.50.0/24"]), OtherDns::System);
        let system = system_plan(1, &plan, None, None, &Mullvad::default(), None);
        for (server, is_in_range) in [(SERVER, true), ("192.168.7.1", false)] {
            let mut networks = two_networks();
            networks.list[0].dns_servers = vec![ip(server)];
            let [own, other] = [3, 4].map(InterfaceIndex);
            for (just_changed, is_settled) in [
                (vec![own, other], false),
                (vec![other], true),
                // Somebody has set servers, such as Krtek itself. This is still the same network.
                (vec![], true),
            ] {
                networks.unsettled = vec![own, other];
                networks.just_changed = just_changed;
                let asks = dns_plan(&plan, &system, None, &networks, Some(&networks));
                let redirect = dns_redirect(&asks, None, &networks, true, true, None);
                let is_asked = !is_in_range || is_settled;
                assert_eq!(asks.other_servers.contains(&via(server, on(3))), is_asked);
                // The firewall lets nobody past the range to any other one.
                assert_eq!(redirect.direct.contains(&ip(server)), is_asked);
                assert!(redirect.advertised.contains(&ip(server)));
            }
        }
    }

    /// The tunnel is paused at home. Whatever its own DNS server is, and wherever that one stands, names
    /// are looked up there as without Krtek.
    #[test]
    fn at_home_the_networks_own_server_is_asked_for_listed_names() {
        const OF_THE_TUNNEL: &str = "10.4.200.53";
        const OWN: &str = "10.4.10.104";
        let mut saved = split_dns_through_wireguard(&["10.4.0.0/16"], OF_THE_TUNNEL);
        saved.home_tunnels[0].conditions = fixtures::condition("10.4.0.0/16");
        let mut automatic = saved.clone();
        automatic.rules = vec![local_rule("Other", "10.4.200.0/24")];
        automatic.rules[0].ssid_ids = vec![SsidIdentity::from_bytes(b"other".to_vec()).unwrap()];
        automatic.enabled = true;
        automatic.split_dns.path_mode = Some(SplitDnsPathMode::Automatic);
        automatic.split_dns.local_rule_id = Some(automatic.rules[0].id);
        let mut off = saved.clone();
        off.home_tunnels[0].enabled = false;
        let on_network = |address: &str, servers: &[&str]| {
            let mut one = networks(&[network(3, Transport::Cable, address, None)]);
            one.list[0].dns_servers = servers.iter().copied().map(ip).collect();
            one
        };
        /// This machine's address, what the network hands out, and who is asked. `None`: listed names are
        /// nothing special there.
        type Case<'a> = (&'a str, &'a [&'a str], Option<&'a [&'a str]>);
        let cases: [Case<'_>; 9] = [
            (OWN, &["10.4.10.53"], Some(&["10.4.10.53"])),
            ("10.4.30.77", &["10.4.30.1"], Some(&["10.4.30.1"])),
            // Behind the router, and in none of the ranges.
            (OWN, &["10.4.200.54"], Some(&["10.4.200.54"])),
            (OWN, &["192.168.1.1"], Some(&["192.168.1.1"])),
            // As the system would, but no public one.
            (
                OWN,
                &["10.4.10.54", "9.9.9.9", "10.4.10.53"],
                Some(&["10.4.10.54", "10.4.10.53"]),
            ),
            (OWN, &["9.9.9.9"], None),
            (OWN, &[], None),
            (OWN, &[OWN], None),
            // Of the VPN below.
            (OWN, &["10.8.0.1"], None),
        ];
        let link = home_link(false);
        for saved in [&saved, &automatic, &off] {
            assert!(saved.validate().is_ok());
            for (address, servers, expected) in cases {
                let policy = Policy::new(saved);
                let asks = |seen: &Networks, open, link| {
                    let _ = policy.observe_networks(observed(Some(seen)), |_| ());
                    let plan = policy.plan();
                    let system = system_plan(1, &plan, link, open, &Mullvad::default(), None);
                    let asks = dns_plan(&plan, &system, None, seen, open);
                    (dns_redirect(&asks, None, seen, true, true, None), asks)
                };
                let mut home = on_network(&format!("{address}/24"), servers);
                home.vpns = with_vpn(false).vpns;
                let here = |servers: &[&str]| {
                    let way = |server: &&str| via(server, home_way(&home, 3));
                    Listed::Only(servers.iter().map(way).collect())
                };
                let (redirect, plan) = asks(&home, Some(&home), None);
                assert_eq!(plan.listed_by, expected.map_or(Listed::LikeOthers, here));
                let said = answers(&plan.listed_by);
                let way = match expected {
                    Some(_) => SplitDnsWay::ThisNetwork,
                    None => SplitDnsWay::LikeOtherNames,
                };
                let asked = expected.unwrap_or_default().iter().copied().map(ip);
                assert_eq!((said.way, said.servers), (way, asked.collect()));
                // The firewall opens exactly these, and only for listed names.
                let opened: Vec<_> = redirect
                    .home_servers
                    .iter()
                    .map(|one| one.address)
                    .collect();
                let asked = expected.unwrap_or_default().iter().copied().map(ip);
                assert_eq!(opened, Vec::from_iter(asked));
                assert_eq!(redirect.tunnel_server, None);
                // Until it is certain which servers this network has, none is not the answer.
                let mut servers_set = home.clone();
                servers_set.unsettled = vec![InterfaceIndex(3)];
                let (_, known) = asks(&servers_set, Some(&servers_set), None);
                assert_eq!(known.listed_by, plan.listed_by);
                let mut changed = servers_set.clone();
                changed.just_changed = vec![InterfaceIndex(3)];
                let (_, plan) = asks(&changed, Some(&changed), None);
                let mut old = changed.clone();
                old.with_old_servers = vec![InterfaceIndex(3)];
                let (redirect, before) = asks(&old, Some(&old), None);
                assert_eq!(before.listed_by, here(&[]), "those are of another network");
                assert!(redirect.home_servers.is_empty());
                assert_eq!(plan.listed_by, here(expected.unwrap_or_default()));
                // Not opened yet, or being closed.
                let (redirect, plan) = asks(&home, None, None);
                assert_eq!(
                    plan.listed_by,
                    expected.map_or(Listed::LikeOthers, |_| here(&[]))
                );
                assert!(redirect.home_servers.is_empty());

                // Another network with the same server.
                let cafe = on_network("192.168.77.20/24", servers);
                let has_tunnel = saved.home_tunnels[0].enabled;
                let (redirect, plan) = asks(&cafe, Some(&cafe), has_tunnel.then_some(&link));
                let expected = match has_tunnel {
                    true => in_tunnel(OF_THE_TUNNEL),
                    false => Listed::default(),
                };
                assert_eq!(plan.listed_by, expected);
                assert!(redirect.home_servers.is_empty());
            }
        }
    }

    /// The kernel guards their way too, as the server is in one of the ranges.
    #[test]
    fn at_home_all_other_names_are_asked_as_without_krtek() {
        const SERVER: &str = "10.4.10.53";
        let mut saved = split_dns_through_wireguard(&["10.4.0.0/16"], "10.4.200.53");
        saved.home_tunnels[0].conditions = fixtures::condition("10.4.0.0/16");
        let mut home = networks(&[network(3, Transport::Cable, "10.4.10.104/24", None)]);
        home.list[0].dns_servers = vec![ip(SERVER)];
        let policy = Policy::new(&saved);
        policy.observe_mullvad(TargetState::Unsecured, TunnelPhase::Disconnected);
        let _ = policy.observe_networks(observed(Some(&home)), |_| ());
        let plan = policy.plan();
        let system = system_plan(1, &plan, None, Some(&home), &Mullvad::default(), None);
        let asks = dns_plan(&plan, &system, None, &home, Some(&home));
        let way = via(SERVER, Way::Local(InterfaceIndex(3)));
        assert!(asks.way_to(ip(SERVER)) == way);
        assert_eq!(asks.other_servers, [way]);
        assert!(!hides_dns_of_network(&system, &home));
    }

    /// A rule of the user sends the server's address into another network, which is connected too. That
    /// one is not home, so a listed name must not get there. It is asked on the way through this one.
    #[test]
    fn at_home_the_server_is_asked_on_this_network_wherever_a_rule_sends_its_address() {
        const SERVER: &str = "10.4.20.53";
        let mut saved = split_dns_through_wireguard(&["10.4.0.0/16"], "10.4.200.53");
        saved.home_tunnels[0].conditions = fixtures::condition("10.4.10.0/24");
        saved.enabled = true;
        saved.rules = vec![local_rule("Other", "10.4.20.0/24")];
        saved.rules[0].ssid_ids = vec![SsidIdentity::from_bytes(b"other".to_vec()).unwrap()];
        assert!(saved.validate().is_ok());
        let mut home = network(3, Transport::Cable, "10.4.10.104/24", None);
        home.dns_servers = vec![ip(SERVER)];
        let other = network(4, Transport::Wifi, "10.4.20.7/24", Some(b"other"));
        for (seen, interface) in [
            (networks(std::slice::from_ref(&home)), 3),
            (networks(&[home, other]), 4),
        ] {
            let policy = Policy::new(&saved);
            let _ = policy.observe_networks(observed(Some(&seen)), |_| ());
            let plan = policy.plan();
            assert!(plan.ranges.is_at_home());
            let system = system_plan(1, &plan, None, Some(&seen), &Mullvad::default(), None);
            let Some(Path::Local(way)) = path_to(&system, ip(SERVER)) else {
                panic!("the address goes into a network");
            };
            assert_eq!(way.connection.interface, InterfaceIndex(interface));
            let asks = dns_plan(&plan, &system, None, &seen, Some(&seen));
            let here = via(SERVER, home_way(&seen, 3));
            assert_eq!(asks.listed_by, Listed::Only(vec![here]));
        }
    }

    /// The app fills in the server from the preview. The user types the domain that it shows.
    #[tokio::test]
    async fn an_import_with_split_dns_sets_up_what_its_preview_shows() {
        use crate::settings::{SettingsPersister, file_vault::FileVault, home_import};
        use mullvad_types::settings::local_network_access::split_dns::SplitDnsPolicy;
        let directory = std::env::temp_dir().join(format!("import-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&directory).unwrap();
        let vault = FileVault::new(&directory);
        let mut settings = SettingsPersister::load(&directory).await;
        let configuration = "[Interface]\n\
            PrivateKey = AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE=\n\
            Address = 10.50.0.2/32\nDNS = 192.168.50.53, home.example\n[Peer]\n\
            PublicKey = AgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgI=\n\
            AllowedIPs = 192.168.50.0/24\nEndpoint = 198.51.100.22:51820\n";
        let draft = home_import::text(configuration.as_bytes()).unwrap();
        let mut imports = home_import::Imports::default();
        let preview = imports.preview(draft, &settings.local_network_access);
        let preview = preview.unwrap();
        assert_eq!(preview.profile.dns_servers, [ip(HOME_DNS)]);
        assert_eq!(preview.dns_search, ["home.example"]);
        let split_dns = SplitDnsPolicy {
            suffixes: preview.dns_search,
            home_resolver: preview.profile.dns_servers.first().copied(),
            ..Default::default()
        };
        imports
            .confirm(preview.id, None, Some(split_dns), &mut settings, &vault)
            .await
            .unwrap();

        let saved = SettingsPersister::read_only(&directory).await;
        std::fs::remove_dir_all(&directory).unwrap();
        let mut case = Case {
            policy: saved.local_network_access.clone(),
            ..Case::new()
        };
        assert!(case.policy.split_dns.enabled && !case.policy.home_tunnels[0].enabled);
        let nas = "nas.home.example.".parse().unwrap();
        // The tunnel is off after an import, so listed names fail instead of leaving.
        case.has_link = false;
        let asks = case.asks(OtherDns::System);
        assert_eq!(asks.listed_by, Listed::default());
        assert_eq!(asks.listed.lane_for_name(&nas), DnsLane::Home);
        case.policy.home_tunnels[0].enabled = true;
        case.has_link = true;
        let asks = case.asks(OtherDns::System);
        assert_eq!(asks.listed_by, in_tunnel(HOME_DNS));
        let elsewhere = "example.com.".parse().unwrap();
        assert_eq!(asks.listed.lane_for_name(&elsewhere), DnsLane::Ordinary);
    }

    #[test]
    fn listed_names_are_asked_in_the_tunnel_or_nowhere() {
        let mut case = Case::new();
        for other in [OtherDns::System, OtherDns::Mullvad, OtherDns::Nowhere] {
            case.has_link = true;
            let asks = case.asks(other);
            assert_eq!(asks.listed_by, in_tunnel(HOME_DNS));
            let name = "nas.home.".parse().unwrap();
            assert_eq!(asks.listed.lane_for_name(&name), DnsLane::Home);
            case.has_link = false;
            assert_eq!(case.asks(other).listed_by, Listed::default());
        }
        // Split DNS is off.
        case.policy = home_policy(&["192.168.50.0/24"]);
        case.has_link = true;
        assert_eq!(case.asks(OtherDns::System).listed_by, Listed::default());
    }

    #[test]
    fn the_servers_address_is_private_only_in_a_range() {
        // In a range, a public one, and the one of Mullvad's gateway.
        for (server, path) in [
            (HOME_DNS, Some(Path::WireGuard)),
            ("192.0.2.53", None),
            (GATEWAY, None),
        ] {
            let policy = split_dns_through_wireguard(&["192.168.50.0/24"], server);
            let plan = plan(&policy, OtherDns::System);
            let mullvad = Mullvad::default();
            let system = system_plan(1, &plan, Some(&home_link(false)), None, &mullvad, None);
            assert_eq!(path_to(&system, ip(server)), path);
            let asks = dns_plan(&plan, &system, None, &two_networks(), None);
            let redirect = dns_redirect(&asks, None, &two_networks(), true, true, None);
            assert_eq!(redirect.tunnel_server, Some(ip(server)));
            assert!(!redirect.advertised.contains(&ip(server)));

            let system = system_plan(1, &plan, None, None, &mullvad, None);
            assert_eq!(path_to(&system, ip(server)), path.map(|_| Path::Blocked));
            let asks = dns_plan(&plan, &system, None, &two_networks(), None);
            assert_eq!(
                dns_redirect(&asks, None, &two_networks(), true, true, None).tunnel_server,
                None
            );
        }
    }

    #[test]
    fn with_mullvad_off_other_names_go_to_the_network_that_the_system_uses() {
        let mut case = Case::new();
        let first = via("192.168.7.1", on(3));
        let other = via("172.16.9.1", on(4));
        assert!(case.asks(OtherDns::System).other_servers == [first.clone()]);
        assert!(case.asks(OtherDns::Nowhere).other_servers.is_empty());
        assert!(case.asks(OtherDns::Mullvad).other_servers.is_empty());
        // Not known, or it says nothing.
        case.networks.selected = None;
        assert!(case.asks(OtherDns::System).other_servers == [first, other.clone()]);
        case.networks = two_networks();
        case.networks.list[0].dns_servers.clear();
        assert!(case.asks(OtherDns::System).other_servers == [other]);
    }

    /// The rule is for the Wi-Fi network "home".
    #[test]
    fn listed_names_are_asked_on_the_network_of_their_rule_or_through_wireguard() {
        const SERVER: &str = "192.168.7.53";
        let seen = |name: &[u8]| {
            let mut wifi = network(3, Transport::Wifi, "192.168.7.5/24", Some(name));
            wifi.dns_servers = vec![ip("192.168.7.1")];
            networks(&[wifi])
        };
        let asked = |mode: SplitDnsPathMode, name: &[u8], change: fn(&mut LocalNetworkAccess)| {
            let mut policy = split_dns_through_wireguard(&["192.168.50.0/24"], SERVER);
            policy.enabled = true;
            policy.rules = vec![local_rule("Home", "192.168.7.0/24")];
            policy.rules[0].ssid_ids = vec![SsidIdentity::from_bytes(b"home".to_vec()).unwrap()];
            policy.split_dns.path_mode = Some(mode);
            policy.split_dns.local_rule_id = Some(policy.rules[0].id);
            policy
                .split_dns
                .home_tunnel
                .take_if(|_| mode == SplitDnsPathMode::Local);
            change(&mut policy);
            assert!(policy.validate().is_ok());
            let (networks, owner) = (seen(name), Policy::new(&policy));
            let _ = owner.observe_networks(observed(Some(&networks)), |_| ());
            let (plan, link) = (owner.plan(), home_link(false));
            let mullvad = Mullvad::default();
            let system = system_plan(1, &plan, Some(&link), Some(&networks), &mullvad, None);
            let asks = dns_plan(&plan, &system, None, &networks, Some(&networks));
            let redirect = dns_redirect(&asks, None, &networks, true, true, None);
            let said = answers(&asks.listed_by);
            let way = asks.listed_by.servers().first();
            let way = way.map(|upstream| upstream.way.clone());
            // Only for the tunnel, which would not be asked otherwise.
            let in_tunnel = matches!(way, Some(Way::WireGuard(_)));
            assert_eq!(redirect.tunnel_server.is_some(), in_tunnel);
            let expected = match &way {
                None => SplitDnsWay::Nobody,
                Some(_) if in_tunnel => SplitDnsWay::WireGuard,
                Some(_) => SplitDnsWay::LocalRule,
            };
            assert_eq!(said.way, expected);
            way
        };
        use SplitDnsPathMode::{Automatic, Local};
        let unchanged = |_: &mut LocalNetworkAccess| ();
        let local = Some(Way::Local(InterfaceIndex(3)));
        let tunnel = Some(Way::WireGuard("krtek-wg".into()));
        assert_eq!(asked(Local, b"home", unchanged), local);
        assert_eq!(asked(Local, b"cafe", unchanged), None);
        assert_eq!(asked(Automatic, b"home", unchanged), local);
        assert_eq!(asked(Automatic, b"cafe", unchanged), tunnel);
        // Another rule that would permit it there does not count.
        let with_another = |policy: &mut LocalNetworkAccess| {
            policy.rules.push(LocalBypassRule {
                id: uuid::Uuid::from_u128(4),
                ..local_rule("Everywhere", "192.168.7.0/24")
            });
        };
        assert_eq!(asked(Local, b"cafe", with_another), None);
        assert_eq!(asked(Automatic, b"cafe", with_another), tunnel);
        let turned_off = |policy: &mut LocalNetworkAccess| policy.enabled = false;
        assert_eq!(asked(Local, b"home", turned_off), None);
        assert_eq!(asked(Automatic, b"home", turned_off), tunnel);
    }

    /// With a server in a private range, as usual.
    fn with_vpn(has_default_route: bool) -> Networks {
        let vpn = Vpn {
            interface: InterfaceIndex(9),
            has_default_route,
            dns_servers: vec![ip("10.8.0.1")],
        };
        Networks {
            vpns: vec![vpn],
            ..two_networks()
        }
    }

    #[test]
    fn other_names_go_to_the_vpn_that_the_system_would_ask() {
        let mut case = Case::new();
        let [vpn, network] = [via("10.8.0.1", on(9)), via("192.168.7.1", on(3))];
        let own = via("127.0.0.1", tunnel("lo"));
        for (has_default, expected) in [(true, &vpn), (false, &network)] {
            case.networks = with_vpn(has_default);
            let asked = case.asks(OtherDns::System).other_servers;
            assert!(asked == [expected.clone()], "{has_default}");
            case.networks.own_dns_servers = vec![ip("127.0.0.1")];
            let asked = case.asks(OtherDns::System).other_servers;
            assert!(asked == [own.clone()], "{has_default}");
        }
        // Without a server of its own, everything stays with the network's.
        case.networks = with_vpn(true);
        case.networks.vpns[0].dns_servers.clear();
        assert!(case.asks(OtherDns::System).other_servers == [network]);
    }

    fn resolved(scopes: Vec<Scope>) -> DnsManager {
        DnsManager::Resolved(Resolved {
            user: 990,
            run: None,
            scopes,
            asks_all_for_one_label: false,
        })
    }

    /// Such as the one at home, in `resolved.conf`.
    #[test]
    fn a_typed_server_in_a_private_range_is_asked_on_the_private_path() {
        let mut case = Case::new();
        let endpoint = |address: &str, is_encrypted| Endpoint {
            address: address.parse().unwrap(),
            is_encrypted,
        };
        case.networks.dns_manager = resolved(vec![Scope {
            interface: 0,
            domains: vec![],
            endpoints: vec![
                endpoint("192.168.50.9:53", false),
                endpoint("192.168.50.10:853", true),
                endpoint("192.0.2.1:53", false),
                endpoint("192.168.7.1:53", false),
            ],
            is_new: false,
        }]);
        let server = ip("192.168.50.9");
        let asks = case.asks(OtherDns::System);
        assert_eq!(
            asks.known_servers.len(),
            3,
            "two of the networks and this one"
        );
        assert!(asks.way_to(server) == via("192.168.50.9", tunnel("krtek-wg")));
        let redirect = dns_redirect(&asks, None, &case.networks, true, true, None);
        assert!(
            !redirect.direct.contains(&server),
            "it does not go past the tunnel"
        );
        case.has_link = false;
        let asks = case.asks(OtherDns::System);
        assert!(!asks.known_servers.iter().any(|one| one.server == server));
    }

    /// It may only have been asked too early.
    #[test]
    fn until_somebody_answers_questions_go_on_to_their_server() {
        let mut case = Case::new();
        case.networks.dns_manager = DnsManager::default();
        assert!(case.asks(OtherDns::System).system_chooses);
        assert!(!case.asks(OtherDns::Mullvad).system_chooses);
        let dns = plan(&case.policy, OtherDns::System).dns;
        assert!(!system_chooses(&dns, &case.networks), "it is not known yet");
    }

    /// Whoever it asks, the question only passes through here.
    #[test]
    fn systemd_resolved_chooses_while_mullvad_is_off() {
        let mut case = Case::new();
        case.networks = with_vpn(false);
        case.networks.own_dns_servers = vec![ip("127.0.0.1")];
        for (has_resolved, other, expected) in [
            (true, OtherDns::System, true),
            (true, OtherDns::Mullvad, false),
            (true, OtherDns::Nowhere, false),
            (false, OtherDns::System, false),
        ] {
            case.networks.dns_manager = match has_resolved {
                true => resolved(vec![]),
                false => DnsManager::Other,
            };
            let asks = case.asks(other);
            assert_eq!(asks.system_chooses, expected, "{has_resolved}");
            let redirect = dns_redirect(&asks, None, &case.networks, true, true, None);
            assert_eq!(redirect.asks_any, expected);
        }
        case.networks.dns_manager = resolved(vec![]);
        let asks = case.asks(OtherDns::System);
        let known = [
            via("192.168.7.1", on(3)),
            via("172.16.9.1", on(4)),
            via("10.8.0.1", on(9)),
            via("127.0.0.1", tunnel("lo")),
        ];
        assert!(asks.known_servers == known);
        // Its own server on this machine can't make questions go round in circles.
        let redirect = dns_redirect(&asks, None, &case.networks, true, true, None);
        for server in &known {
            assert!(redirect.advertised.contains(&server.server));
            let is_direct = server.server != ip("127.0.0.1");
            assert_eq!(redirect.direct.contains(&server.server), is_direct);
        }
        assert!(redirect.only_over.is_some());
        assert_eq!(redirect.networks, [3, 4, 9].map(InterfaceIndex));
    }

    /// Only the forwarder reaches it then.
    #[test]
    fn a_vpns_dns_server_in_a_private_range_is_hidden_from_apps_too() {
        let plan = plan(&home_policy(&["10.0.0.0/8"]), OtherDns::System);
        let system = system_plan(1, &plan, None, None, &Mullvad::default(), None);
        assert!(hides_dns_of_network(&system, &with_vpn(true)));
        let mut networks = with_vpn(false);
        assert!(!hides_dns_of_network(&system, &networks));
        // It may ask that one for some names.
        networks.dns_manager = resolved(vec![]);
        assert!(hides_dns_of_network(&system, &networks));
    }

    #[test]
    fn questions_do_not_go_where_servers_are_not_known_yet() {
        let mut case = Case::new();
        let only_over = |case: &Case, is_system_dns| {
            let asks = case.asks(OtherDns::System);
            dns_redirect(&asks, None, &case.networks, is_system_dns, true, None).only_over
        };
        let settled = case.networks.settled_outlets();
        assert_eq!(only_over(&case, false), Some(settled));
        let except_new = case.networks.outlets_except_new_vpns();
        assert_eq!(only_over(&case, true), Some(except_new));
        // Its own questions would come back to it.
        case.networks.own_dns_servers = vec![ip("127.0.0.1")];
        assert_eq!(only_over(&case, false), None);
        assert_eq!(only_over(&case, true), None);
    }

    /// The network that this machine is on has a range that is also at home.
    #[test]
    fn a_dns_server_in_a_range_that_leads_elsewhere_is_hidden() {
        const LAN: &str = "192.168.7.0/24";
        let system = |ranges: &[&str], has_link: bool| {
            let plan = plan(&home_policy(ranges), OtherDns::System);
            let link = home_link(false);
            let link = has_link.then_some(&link);
            system_plan(1, &plan, link, None, &Mullvad::default(), None)
        };
        let mut networks = two_networks();
        for has_link in [true, false] {
            assert!(hides_dns_of_network(&system(&[LAN], has_link), &networks));
            // Another range, and that of a network which the system does not use.
            for range in ["192.168.50.0/24", "172.16.9.0/24"] {
                assert!(!hides_dns_of_network(
                    &system(&[range], has_link),
                    &networks
                ));
            }
        }
        // Permitted on this network, so apps reach it.
        let blocked = system(&[LAN], false);
        let mut local = blocked.clone();
        local.paths[0].1 = Path::Local(LocalPath {
            connection: networks.list[0].confirmed().unwrap(),
            gateway: None,
        });
        assert!(!hides_dns_of_network(&local, &networks));
        // The range is about to open. Nobody gets a forwarder for that, and one that is there stays
        // until it is open.
        for (has_forwarder, now, is_needed) in [
            (false, &blocked, false),
            (true, &blocked, true),
            (true, &local, false),
        ] {
            let needs_it = apps_need_forwarder(has_forwarder, &local, now, &networks);
            assert_eq!(needs_it, is_needed);
        }
        assert!(apps_need_forwarder(false, &blocked, &blocked, &networks));
        // Permitted on another network, which has the same range.
        if let Path::Local(path) = &mut local.paths[0].1 {
            path.connection.interface = InterfaceIndex(77);
        }
        assert!(hides_dns_of_network(&local, &networks));
        // The user's own server is asked, not the network's.
        networks.own_dns_servers = vec![ip("127.0.0.1")];
        assert!(!hides_dns_of_network(&system(&[LAN], false), &networks));
    }

    /// Its own questions go to the network's server, and must not come back.
    #[test]
    fn a_server_on_this_machine_is_asked_as_before_and_no_app_gets_past_the_forwarder() {
        let mut case = Case::new();
        case.networks.own_dns_servers = vec![ip("127.0.0.1")];
        let asks = case.asks(OtherDns::System);
        assert!(asks.other_servers == [via("127.0.0.1", tunnel("lo"))]);
        let redirect = dns_redirect(&asks, None, &case.networks, true, true, None);
        assert_eq!(redirect.advertised, [ip("127.0.0.1")]);
        assert!(redirect.direct.is_empty());

        let asks = case.asks(OtherDns::Nowhere);
        let redirect = dns_redirect(&asks, None, &case.networks, true, true, None);
        assert_eq!(redirect.advertised.len(), 3, "nobody is asked");
    }

    #[test]
    fn with_mullvad_each_of_its_servers_is_asked_on_its_own_way() {
        let mut case = Case::new();
        let local = ["172.16.9.7", "192.168.60.1", "192.168.50.9", "127.0.0.1"];
        let servers = [&[GATEWAY, "192.0.2.9"][..], &local].concat();
        case.mullvad = Some(connection(&servers, &local));
        let expected = [
            via(GATEWAY, tunnel(MULLVAD)),
            via("192.0.2.9", tunnel(MULLVAD)),
            via("172.16.9.7", on(4)),
            via("192.168.60.1", on(3)),
            via("192.168.50.9", tunnel("krtek-wg")),
            via("127.0.0.1", tunnel("lo")),
        ];
        assert!(case.asks(OtherDns::Mullvad).other_servers == expected);
        // Its range is blocked now.
        case.has_link = false;
        let servers = case.asks(OtherDns::Mullvad).other_servers;
        assert!(!servers.iter().any(|one| one.server == ip("192.168.50.9")));
        assert_eq!(servers.len(), expected.len() - 1);
    }

    #[test]
    fn questions_to_every_server_that_was_handed_out_are_redirected() {
        let mut case = Case::new();
        case.mullvad = Some(connection(&[GATEWAY], &[]));
        let redirect = |other| {
            let asks = case.asks(other);
            dns_redirect(
                &asks,
                case.mullvad.as_ref(),
                &case.networks,
                true,
                true,
                None,
            )
        };
        let expected = [GATEWAY, "172.16.9.1", "192.168.7.1"].map(ip);
        let connected = redirect(OtherDns::Mullvad);
        assert_eq!(connected.advertised, expected);
        assert!(connected.direct.is_empty(), "nothing leaves the tunnel");
        assert_eq!(connected.networks, [3, 4].map(InterfaceIndex));
        assert_eq!(redirect(OtherDns::System).direct, [ip("192.168.7.1")]);
    }
}
