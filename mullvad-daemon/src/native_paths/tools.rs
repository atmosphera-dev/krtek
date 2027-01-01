//! Ping and DNS check: which way a packet or a question takes now. The words for it are Android's.

use super::{
    LocalNetworkRuntime,
    split_dns::path_to,
    system::{Shared, Ways},
};
use crate::{
    local_network_common::TunnelPhase,
    tools::{
        PROBE_TIMEOUT, answer, blocked, bounded_dns_exchange, classify_ping_route, dns_question,
        relay_label, unanswered,
    },
};
use hickory_proto::rr::Name;
use krtek_dns::{attempts::retryable, transport::ExchangeError};
use krtek_native_paths::{
    Asker, DnsPlan, InterfaceIndex, Listed, Networks, Path, Transport, Upstream, Way, ask,
    interface_for, names::TUNNEL_INTERFACE,
};
use krtek_private_paths::{
    Applied,
    tools::{
        BlockReason, PingLane, QuestionLane, only_rule_name, ordinary_lane, ping_verdict,
        question_lane, through_mullvad, wireguard_block_reason, wireguard_range,
    },
};
use mullvad_management_interface::types::{
    DnsCheckAnswer, DnsCheckResponse, ToolRouteInfo,
    dns_check_answer::Outcome,
    tool_route_info::{BlockReason as RouteBlockReason, Kind},
};
use mullvad_types::{
    settings::{
        Settings,
        local_network_access::{LocalNetworkAccess, home_tunnel::HomeTunnelState},
    },
    states::{TargetState, TunnelState},
};
use std::{net::IpAddr, sync::Arc, time::Duration};
use talpid_core::firewall::is_local_address;
use talpid_dns::dns_server_of_apps;

impl LocalNetworkRuntime {
    pub fn inspect_ping_route(
        &self,
        destination: IpAddr,
        home: &HomeTunnelState,
        settings: &Settings,
        target: TargetState,
        state: &TunnelState,
    ) -> ToolRouteInfo {
        let ways = self.paths.shared().ways();
        let policy = &settings.local_network_access;
        let interface = interface_for(destination).ok().flatten();
        let ordinary = || {
            lane_without_a_range(destination, || {
                lane_of_other_traffic(settings, target, state)
            })
        };
        let around_mullvad = AroundMullvad {
            is_allowed: settings.allow_lan && is_local_address(destination),
            is_needed: ordinary() != QuestionLane::Direct,
        };
        let captured = captured_lane(&ways, destination, interface, around_mullvad, || {
            wireguard_block_reason(policy, home)
        });
        let verdict = ping_verdict(
            captured,
            policy,
            destination,
            // The firewall is there all the time.
            true,
            || wireguard_block_reason(policy, home),
            ordinary,
            || interface.is_some() && !destination.is_loopback(),
        );
        let mut route = describe_lane(verdict.lane, policy, destination);
        route.capture_epoch = ways.connection_number();
        let carrier = match verdict.lane {
            PingLane::Direct | PingLane::Local => interface,
            _ => ways.networks.selected,
        };
        add_network(&mut route, &ways, carrier);
        if verdict.shows_range {
            route.range = wireguard_range(policy, destination).map(|range| range.to_string());
        }
        if verdict.shows_rule {
            route.rule = only_rule_name(policy, destination);
        }
        if verdict.shows_relay {
            route.relay = relay_label(state);
        }
        route
    }

    pub fn dns_check(
        &self,
        domain: Name,
        settings: &Settings,
        target: TargetState,
        state: &TunnelState,
    ) -> DnsCheck {
        let shared = self.paths.shared();
        let ways = shared.ways();
        let suffix = listed_suffix(&ways.asks, &domain);
        let ordinary = lane_of_other_traffic(settings, target, state);
        DnsCheck {
            lane: question_lane(true, suffix.is_some(), ordinary),
            nested_home: through_mullvad(&settings.local_network_access),
            relay: relay_label(state),
            domain,
            suffix,
            ways,
            shared,
        }
    }
}

/// As on Android, but a ping gets into a local network here. And when nothing but a Local rule has the
/// address, WireGuard is not to blame that it is blocked.
fn describe_lane(
    lane: PingLane,
    policy: &LocalNetworkAccess,
    destination: IpAddr,
) -> ToolRouteInfo {
    let mut route = classify_ping_route(lane);
    let is_private = wireguard_range(policy, destination).is_none()
        && policy.matching_rules(destination).next().is_some();
    match lane {
        PingLane::Local => {
            route.kind = Kind::LocalWifiDirect as i32;
            route.block_reason = RouteBlockReason::Unspecified as i32;
        }
        PingLane::Blocked(_) if is_private => {
            route.block_reason = RouteBlockReason::Unspecified as i32;
            route.rule = only_rule_name(policy, destination);
        }
        _ => (),
    }
    route
}

/// What this machine sends to itself is let through whatever Mullvad does.
fn lane_without_a_range(
    destination: IpAddr,
    of_others: impl FnOnce() -> QuestionLane,
) -> QuestionLane {
    match destination.is_loopback() {
        true => QuestionLane::Direct,
        false => of_others(),
    }
}

fn lane_of_other_traffic(
    settings: &Settings,
    target: TargetState,
    state: &TunnelState,
) -> QuestionLane {
    let lockdown = || Some(settings.lockdown_mode);
    ordinary_lane(target, TunnelPhase::from(state), lockdown)
}

/// For packets that do not go into Mullvad's tunnel.
#[derive(Clone, Copy)]
struct AroundMullvad {
    /// "Local network sharing" lets it pass.
    is_allowed: bool,
    /// Mullvad is on, or lockdown mode is.
    is_needed: bool,
}

/// Where a packet goes that needs an answer from more than Mullvad's state. `interface` is the one
/// that the kernel would send it to.
fn captured_lane(
    ways: &Ways,
    destination: IpAddr,
    interface: Option<InterfaceIndex>,
    around_mullvad: AroundMullvad,
    blocked: impl FnOnce() -> BlockReason,
) -> PingLane {
    match path_to(&ways.system, destination) {
        // While the system is being changed it is this way or none.
        Some(Path::WireGuard) if !matches!(ways.ranges, Applied::Failed(_)) => {
            return PingLane::WireGuard;
        }
        Some(Path::Local(_)) if !matches!(ways.ranges, Applied::Failed(_)) => {
            return PingLane::Local;
        }
        Some(Path::WireGuard | Path::Local(_) | Path::Blocked) => {
            return PingLane::Blocked(blocked());
        }
        None => (),
    }
    let Some(interface) = interface.filter(|_| !destination.is_loopback()) else {
        return PingLane::Unknown;
    };
    if ways.mullvad_interface == Some(interface) {
        return PingLane::Mullvad;
    }
    match around_mullvad {
        AroundMullvad {
            is_needed: false, ..
        } => PingLane::Unknown,
        AroundMullvad {
            is_allowed: true, ..
        } => PingLane::Direct,
        // The reason while Mullvad is connected. Otherwise its state says more.
        AroundMullvad { .. } if ways.connection.is_some() => {
            PingLane::Blocked(BlockReason::KillSwitch)
        }
        AroundMullvad { .. } => PingLane::Unknown,
    }
}

/// The network that carries the packets, also those of a tunnel.
fn add_network(route: &mut ToolRouteInfo, ways: &Ways, interface: Option<InterfaceIndex>) {
    let Some(interface) = interface else {
        return;
    };
    route.network_handle = interface.0.into();
    route.interface_name = nix::net::if_::if_indextoname(interface.0)
        .ok()
        .and_then(|name| name.into_string().ok());
    let Some(network) = ways.networks.get(interface) else {
        return;
    };
    route.transport = match network.transport {
        Transport::Wifi => Some("wifi".to_owned()),
        Transport::Cable => Some("ethernet".to_owned()),
        Transport::Other => None,
    };
    let ssid = network.wifi.as_ref().map(|wifi| wifi.ssid.clone());
    route.wifi_name = ssid.and_then(|ssid| String::from_utf8(ssid).ok());
}

/// The entry of the list that makes this name a special one right now.
fn listed_suffix(asks: &DnsPlan, name: &Name) -> Option<String> {
    let is_special = asks.listed_by != Listed::LikeOthers;
    let suffix = asks.listed.matching_suffix(name);
    suffix.filter(|_| is_special)
}

pub struct DnsCheck {
    domain: Name,
    suffix: Option<String>,
    lane: QuestionLane,
    ways: Ways,
    shared: Arc<Shared>,
    nested_home: bool,
    relay: Option<String>,
}

impl DnsCheck {
    pub async fn run(self) -> DnsCheckResponse {
        let (a, aaaa) = tokio::join!(self.query(false), self.query(true));
        // One of them may have been answered before the change.
        let answers = match are_same_ways(&self.ways, &self.shared.ways()) {
            true => vec![a, aaaa],
            false => [false, true]
                .map(|ipv6| unanswered(ipv6, Outcome::Unavailable))
                .into(),
        };
        DnsCheckResponse { answers }
    }

    async fn query(&self, ipv6: bool) -> DnsCheckAnswer {
        let refusal = |reason| blocked(ipv6, reason, self.suffix.clone());
        let upstreams = self.upstreams(&self.ways);
        match self.lane {
            QuestionLane::Blocked(reason) => return refusal(reason),
            QuestionLane::Split if upstreams.is_empty() => {
                return refusal(BlockReason::SplitDnsUnavailable);
            }
            QuestionLane::Split | QuestionLane::Mullvad | QuestionLane::Direct => (),
        }
        let asker = match self.ways.is_redirecting {
            true => Asker::Forwarder,
            false => Asker::App,
        };
        // It ends when other servers are responsible, or none.
        let is_current = || {
            let ways = self.shared.ways();
            listed_suffix(&ways.asks, &self.domain) == self.suffix
                && self.upstreams(&ways) == upstreams
                && are_same_ways(&self.ways, &ways)
        };
        let exchange = |upstream| {
            let question = dns_question(self.domain.clone(), ipv6);
            bounded_dns_exchange(PROBE_TIMEOUT, is_current, ask(asker, upstream, question))
        };
        let last = ask_in_order(&upstreams, exchange).await;
        let Some((upstream, elapsed, result)) = last.filter(|_| is_current()) else {
            return unanswered(ipv6, Outcome::Unavailable);
        };
        let server = (upstream.server, 53).into();
        answer(ipv6, self.route(upstream), server, elapsed, result)
    }

    /// The servers for the name, as `ways` are.
    fn upstreams(&self, ways: &Ways) -> Vec<Upstream> {
        match self.lane {
            // Without the forwarder, apps get no answer either.
            QuestionLane::Split if ways.is_redirecting => ways.asks.listed_by.servers().to_vec(),
            QuestionLane::Split | QuestionLane::Blocked(_) => vec![],
            // systemd-resolved does not say whom it has asked. So this is what an app sees.
            QuestionLane::Direct if ways.asks.system_chooses => {
                let server = dns_server_of_apps();
                server
                    .map(|server| ways.asks.way_to(server))
                    .into_iter()
                    .collect()
            }
            QuestionLane::Mullvad | QuestionLane::Direct => ways.asks.other_servers.clone(),
        }
    }

    fn route(&self, upstream: &Upstream) -> ToolRouteInfo {
        let selected = self.ways.networks.selected;
        let via_mullvad = || self.relay.clone().filter(|_| self.nested_home);
        let (kind, relay, carrier) = match &upstream.way {
            Way::WireGuard(_) => (Kind::WireguardTunnel, via_mullvad(), selected),
            Way::Tunnel(name) if name == TUNNEL_INTERFACE => {
                (Kind::WireguardTunnel, via_mullvad(), selected)
            }
            Way::Tunnel(_) if upstream.server.is_loopback() => {
                (Kind::SystemDnsDirect, None, selected)
            }
            Way::Tunnel(_) => (Kind::MullvadVpnDns, self.relay.clone(), selected),
            Way::Network(interface) => (Kind::SystemDnsDirect, None, Some(*interface)),
            Way::Local(interface) => (Kind::LocalWifiDirect, None, Some(*interface)),
            Way::Home(local) => (
                Kind::LocalWifiDirect,
                None,
                Some(local.connection.interface),
            ),
        };
        let mut route = ToolRouteInfo {
            kind: kind as i32,
            relay,
            suffix: self.suffix.clone(),
            ..Default::default()
        };
        add_network(&mut route, &self.ways, carrier);
        route
    }
}

/// Also another connection of Mullvad can have the same DNS servers and the same interface. The
/// answer would be shown with the relay of the first.
fn are_same_ways(before: &Ways, now: &Ways) -> bool {
    before.connection_number() == now.connection_number()
        && are_same_connections(&before.networks, &now.networks)
}

/// Another network can have the same DNS server on the same interface.
fn are_same_connections(before: &Networks, now: &Networks) -> bool {
    let connections = |networks: &Networks| -> Vec<_> {
        let list = networks.list.iter();
        // Without the kernel's count, which also grows with changes that make no difference here.
        list.map(|network| {
            (
                network.interface,
                network.confirmed().map(|one| one.connection),
            )
        })
        .collect()
    };
    before.selected == now.selected && connections(before) == connections(now)
}

/// As apps are answered: the next server is asked when one can't be reached. What the last one said
/// counts, with the time that it took.
async fn ask_in_order<'a, S, T, F: Future<Output = Result<T, ExchangeError>>>(
    servers: &'a [S],
    ask: impl Fn(&'a S) -> F,
) -> Option<(&'a S, Duration, Result<T, ExchangeError>)> {
    let mut last = None;
    for server in servers {
        let started = tokio::time::Instant::now();
        let result = ask(server).await;
        let is_final = !matches!(&result, Err(error) if retryable(error));
        last = Some((server, started.elapsed(), result));
        if is_final {
            break;
        }
    }
    last
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native_paths::fixtures::{connection, home_policy, local_rule, network, networks};
    use ipnetwork::IpNetwork;
    use krtek_native_paths::{MacAddress, SystemPlan};

    const LAN: InterfaceIndex = InterfaceIndex(3);
    const MULLVAD: InterfaceIndex = InterfaceIndex(9);

    #[test]
    fn the_kill_switch_does_not_stop_a_ping_to_this_machine() {
        let locked = || QuestionLane::Blocked(BlockReason::KillSwitch);
        for (address, lane) in [
            ("127.0.0.1", QuestionLane::Direct),
            ("::1", QuestionLane::Direct),
            ("192.0.2.1", locked()),
        ] {
            assert_eq!(lane_without_a_range(address.parse().unwrap(), locked), lane);
        }
    }

    /// On a network that is home and has no server of its own.
    #[test]
    fn a_listed_name_is_checked_like_all_others_where_it_is_nothing_special() {
        use mullvad_types::settings::local_network_access::split_dns::SuffixMatcher;
        let mut asks = DnsPlan {
            listed: Arc::new(SuffixMatcher::compile(["home"]).unwrap()),
            ..DnsPlan::default()
        };
        let [nas, other] = ["nas.home.", "example.com."].map(|name| name.parse().unwrap());
        assert_eq!(listed_suffix(&asks, &nas), Some("home.".into()));
        assert_eq!(listed_suffix(&asks, &other), None);
        asks.listed_by = Listed::LikeOthers;
        assert_eq!(listed_suffix(&asks, &nas), None);
    }

    #[test]
    fn a_dns_check_ends_with_the_connection_that_it_began_on() {
        let on = |name: &[u8], access_point| {
            let mut wifi = network(3, Transport::Wifi, "192.168.1.5/24", Some(name));
            let connection = wifi.wifi.as_mut().unwrap();
            connection.access_point = MacAddress([access_point; 6]);
            networks(&[wifi])
        };
        let home = on(b"home", 2);
        assert!(are_same_connections(&home, &home));
        assert!(!are_same_connections(&home, &on(b"cafe", 4)));
        assert!(!are_same_connections(&home, &Networks::default()));
        // The kernel counts more than what matters here.
        let mut counted = home.clone();
        counted.list[0].count = Some(7);
        counted.with_counts = !home.with_counts;
        assert!(are_same_connections(&home, &counted));
        let mut other = home.clone();
        other.selected = None;
        assert!(!are_same_connections(&home, &other));
    }

    fn ways(path: Path, is_connected: bool) -> Ways {
        let range: IpNetwork = "192.168.50.0/24".parse().unwrap();
        Ways {
            system: SystemPlan {
                paths: vec![(range, path)],
                ..SystemPlan::off(1)
            },
            ranges: Applied::Active,
            connection: is_connected.then(|| connection(1)),
            mullvad_interface: is_connected.then_some(MULLVAD),
            networks: networks(&[network(3, Transport::Cable, "192.168.7.5/24", None)]),
            asks: Default::default(),
            is_redirecting: false,
        }
    }

    #[test]
    fn a_dns_check_ends_when_mullvad_connects_again() {
        let before = ways(Path::WireGuard, true);
        let mut now = ways(Path::WireGuard, true);
        assert!(are_same_ways(&before, &now));
        now.connection.as_mut().unwrap().generation += 1;
        assert!(!are_same_ways(&before, &now));
        assert!(!are_same_ways(&before, &ways(Path::WireGuard, false)));
        let mut moved = ways(Path::WireGuard, true);
        moved.networks.selected = None;
        assert!(!are_same_ways(&before, &moved));
    }

    fn lane(
        ways: &Ways,
        to: &str,
        interface: Option<InterfaceIndex>,
        around: [bool; 2],
    ) -> PingLane {
        let [is_allowed, is_needed] = around;
        let around = AroundMullvad {
            is_allowed,
            is_needed,
        };
        let reason = || BlockReason::WireGuardUnavailable;
        captured_lane(ways, to.parse().unwrap(), interface, around, reason)
    }

    #[tokio::test]
    async fn the_next_dns_server_is_asked_only_when_one_can_not_be_reached() {
        let ask = async |server: &u8| match server {
            0 => Err(std::io::Error::from(std::io::ErrorKind::TimedOut).into()),
            1 => Err(ExchangeError::Malformed),
            other => Ok(*other),
        };
        for (servers, last, is_answered) in [
            (&[2, 3][..], 2, true),
            (&[0, 3], 3, true),
            (&[0, 0], 0, false),
            (&[1, 3], 1, false),
        ] {
            let (server, _, result) = ask_in_order(servers, ask).await.unwrap();
            assert_eq!((*server, result.is_ok()), (last, is_answered));
        }
        assert!(ask_in_order(&[], ask).await.is_none());
    }

    #[test]
    fn a_private_address_goes_into_the_tunnel_or_nowhere() {
        let blocked = PingLane::Blocked(BlockReason::WireGuardUnavailable);
        const HOME: &str = "192.168.50.20";
        let mut open = ways(Path::WireGuard, true);
        assert_eq!(lane(&open, HOME, None, [true, true]), PingLane::WireGuard);
        open.ranges = Applied::Working;
        assert_eq!(lane(&open, HOME, None, [true, true]), PingLane::WireGuard);
        open.ranges = Applied::Failed("on purpose".into());
        assert_eq!(lane(&open, HOME, None, [true, true]), blocked);
        let closed = ways(Path::Blocked, false);
        assert_eq!(lane(&closed, HOME, Some(LAN), [true, false]), blocked);
    }

    #[test]
    fn with_mullvad_connected_only_the_shared_local_network_is_direct() {
        let ways = ways(Path::Blocked, true);
        const WEB: &str = "192.0.2.80";
        const PRINTER: &str = "192.168.7.20";
        assert_eq!(
            lane(&ways, WEB, Some(MULLVAD), [false, true]),
            PingLane::Mullvad
        );
        assert_eq!(
            lane(&ways, PRINTER, Some(LAN), [true, true]),
            PingLane::Direct
        );
        let blocked = PingLane::Blocked(BlockReason::KillSwitch);
        assert_eq!(lane(&ways, PRINTER, Some(LAN), [false, true]), blocked);
        assert_eq!(lane(&ways, WEB, None, [false, true]), PingLane::Unknown);
    }

    #[test]
    fn a_ping_gets_into_a_local_network_and_only_its_rule_blocks_it_elsewhere() {
        let mut policy = home_policy(&["192.168.50.0/24"]);
        policy.enabled = true;
        policy.rules = vec![local_rule("Printer", "192.168.7.0/24")];
        let unavailable = PingLane::Blocked(BlockReason::WireGuardUnavailable);
        let of = |lane, to: &str| {
            let route = describe_lane(lane, &policy, to.parse().unwrap());
            (route.kind, route.block_reason, route.rule)
        };
        let nobody = RouteBlockReason::Unspecified as i32;
        let wireguard = RouteBlockReason::WireguardUnavailable as i32;
        assert_eq!(
            of(PingLane::Local, "192.168.7.20"),
            (Kind::LocalWifiDirect as i32, nobody, None)
        );
        assert_eq!(
            of(unavailable, "192.168.7.20"),
            (Kind::Blocked as i32, nobody, Some("Printer".to_owned()))
        );
        assert_eq!(
            of(unavailable, "192.168.50.20"),
            (Kind::Blocked as i32, wireguard, None)
        );
    }

    /// The core says what happens to it, from Mullvad's state.
    #[test]
    fn with_mullvad_off_other_traffic_has_no_answer_here() {
        let ways = ways(Path::Blocked, false);
        for around in [[false, false], [false, true]] {
            let lane = lane(&ways, "192.0.2.80", Some(LAN), around);
            assert_eq!(lane, PingLane::Unknown);
        }
        let lane = lane(&ways, "192.168.7.20", Some(LAN), [true, true]);
        assert_eq!(lane, PingLane::Direct, "shared in lockdown mode too");
    }

    #[test]
    fn the_network_that_carries_a_packet_is_shown_with_its_name() {
        let mut ways = ways(Path::Blocked, false);
        let wifi = network(1, Transport::Wifi, "192.168.7.5/24", Some(b"Home"));
        ways.networks = networks(&[wifi]);
        let mut route = ToolRouteInfo::default();
        add_network(&mut route, &ways, Some(InterfaceIndex(1)));
        assert_eq!(route.interface_name.as_deref(), Some("lo"));
        assert_eq!(route.transport.as_deref(), Some("wifi"));
        assert_eq!(route.wifi_name.as_deref(), Some("Home"));
        let mut route = ToolRouteInfo::default();
        add_network(&mut route, &ways, None);
        assert!(route == ToolRouteInfo::default());
    }
}
