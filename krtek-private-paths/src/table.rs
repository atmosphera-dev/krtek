use crate::{Destination, PathInputs, private_capture_routes};
use ipnetwork::IpNetwork;
use mullvad_types::settings::local_network_access::{
    LocalBypassRule,
    eligibility::{DeliveryRefusal, NetworkLease, RouteDelivery, evaluate},
    local_scopes,
    status::{InactiveReason, LocalRuleStatus, RuleState, rule_statuses},
};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// Addresses that decisions treat differently on every system: unspecified, loopback, link-local,
/// multicast and broadcast.
const SPECIAL: [&str; 9] = [
    "0.0.0.0/32",
    "127.0.0.0/8",
    "169.254.0.0/16",
    "224.0.0.0/4",
    "255.255.255.255/32",
    "::/128",
    "::1/128",
    "fe80::/10",
    "ff00::/8",
];

/// Facts that only the implementation knows, at the moment of use.
#[derive(Clone, Copy, Debug, Default)]
pub struct Live<'a> {
    /// Mullvad's own addresses, which no rule may take.
    pub reserved: &'a [IpNetwork],
    /// Packets to a confirmed local network can be delivered.
    pub local_ready: bool,
    /// The WireGuard tunnel can take packets.
    pub wireguard_ready: bool,
}

/// Where a private range goes, with what a system has to know to send it there.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Delivery {
    Blocked,
    WireGuard,
    Local(LocalWay),
}

/// The way into a local network.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LocalWay {
    pub interface_index: i32,
    /// The device that passes packets on. `None`: the range is directly on the network.
    pub gateway: Option<IpAddr>,
}

/// Where private addresses go, as of one policy and one observation. It never changes.
pub struct Ranges(PathInputs);

impl Ranges {
    pub fn new(inputs: &PathInputs) -> Self {
        Self(inputs.clone())
    }

    /// Every private range, as configured. They may overlap.
    pub fn coverage(&self) -> Vec<IpNetwork> {
        private_capture_routes(&self.0.policy)
    }

    /// Like [`PathInputs::decide`], but `Local` only with a permission for this address. Without
    /// one it is `Blocked`, for systems that open whole ranges and can't ask again per packet.
    pub fn decide(&self, destination: IpAddr, live: Live<'_>) -> Destination {
        let decision = self.0.decide(
            destination,
            live.reserved,
            || live.local_ready,
            || live.wireguard_ready,
        );
        if decision == Destination::Local && !self.permits_local(destination, live) {
            return Destination::Blocked;
        }
        decision
    }

    fn permits_local(&self, destination: IpAddr, live: Live<'_>) -> bool {
        live.local_ready
            && self.0.observation_confirmed
            && self.0.local_lease(destination).is_some()
    }

    /// The decision for every private address, as disjoint ranges. What is not listed is not
    /// private.
    pub fn table(&self, live: Live<'_>) -> Vec<(IpNetwork, Destination)> {
        let answers = self.split(live, &|address| self.decide(address, live));
        let is_private = |(_, decision): &(_, Destination)| *decision != Destination::Mullvad;
        answers.into_iter().filter(is_private).collect()
    }

    /// The same, and each range has one way.
    pub fn deliveries(&self, live: Live<'_>) -> Vec<(IpNetwork, Delivery)> {
        let answers = self
            .split(live, &|address| self.deliver(address, live))
            .into_iter();
        let private = answers.filter_map(|(range, delivery)| Some((range, delivery?)));
        private.collect()
    }

    fn deliver(&self, destination: IpAddr, live: Live<'_>) -> Option<Delivery> {
        Some(match self.decide(destination, live) {
            Destination::Mullvad => return None,
            Destination::Blocked => Delivery::Blocked,
            Destination::WireGuard => Delivery::WireGuard,
            Destination::Local => {
                let way = self.local_way(destination);
                way.map_or(Delivery::Blocked, Delivery::Local)
            }
        })
    }

    /// Whether the ranges of the tunnel go directly because this is home, as far as the network
    /// delivers them.
    pub fn is_at_home(&self) -> bool {
        self.0.is_at_home()
    }

    /// Whether a range has addresses of the tunnel's ranges. One of [`Self::deliveries`] can be
    /// wider than those, because a Local rule beside them has the same way.
    pub fn overlaps_tunnel(&self, range: IpNetwork) -> bool {
        let mut tunnel = self.0.policy.selected_home_routes();
        tunnel.any(|route| route == range || inside(route, range) || inside(range, route))
    }

    fn local_way(&self, destination: IpAddr) -> Option<LocalWay> {
        self.way_of(&self.0.local_lease(destination)?)
    }

    /// The network that is home, by the number of its interface.
    pub fn home_network(&self) -> Option<i32> {
        let handle = self.0.home_network()?;
        let mut networks = self.0.observation.iter().flat_map(|seen| &seen.networks);
        let network = networks.find(|network| network.handle == handle)?;
        Some(network.interface_index)
    }

    /// The way to a DNS server in the network that is home, only for questions for listed names. See
    /// [`PathInputs::home_dns_lease`].
    pub fn home_dns_way(&self, server: IpAddr) -> Option<LocalWay> {
        self.way_of(&self.0.home_dns_lease(server)?)
    }

    fn way_of(&self, lease: &NetworkLease) -> Option<LocalWay> {
        let mut networks = self.0.observation.iter().flat_map(|seen| &seen.networks);
        let network = networks.find(|network| network.handle == lease.network_handle)?;
        Some(LocalWay {
            interface_index: lease.interface_index,
            gateway: match network.delivery_to(lease.destination)? {
                RouteDelivery::OnLink => None,
                RouteDelivery::Gateway(gateway) => Some(gateway),
                RouteDelivery::Unreachable | RouteDelivery::Throw | RouteDelivery::Unknown => {
                    return None;
                }
            },
        })
    }

    /// The state of each Local rule by the decision for its own addresses, for computers, which are
    /// often on several networks at once. A rule is fine when some of its addresses are delivered
    /// because of it. Whether anything is open is not known here.
    pub fn local_rules(&self) -> Vec<LocalRuleStatus> {
        let mut rules = rule_statuses(&self.0.policy, self.0.observation.as_ref());
        let configured = self.0.policy.rules.iter();
        for (status, rule) in rules.iter_mut().zip(configured) {
            let depends_on_addresses = matches!(
                status.state,
                RuleState::ConditionsMet | RuleState::Inactive(InactiveReason::MultipleNetworks)
            );
            if depends_on_addresses {
                status.state = self.state_by_addresses(rule);
            }
        }
        rules
    }

    fn state_by_addresses(&self, rule: &LocalBypassRule) -> RuleState {
        let Some(observation) = &self.0.observation else {
            return RuleState::Inactive(InactiveReason::ObserverUnavailable);
        };
        let answer = |address| {
            let lease = evaluate(&self.0.policy, observation, address)?;
            let is_granted = lease.rule_ids.contains(&rule.id);
            is_granted
                .then_some(())
                .ok_or(DeliveryRefusal::NoEligibleNetwork)
        };
        let coverage: Vec<_> = rule.cidrs.iter().map(|cidr| cidr.network()).collect();
        // Another rule can cover a part of it, and be for another network.
        let boundaries = self.boundaries(&self.coverage(), &[]);
        let answers: Vec<_> = coverage
            .iter()
            .flat_map(|range| pieces(*range, &boundaries, &answer))
            .map(|(_, answer)| answer)
            .collect();
        if answers.contains(&Ok(())) {
            RuleState::ConditionsMet
        } else if answers.contains(&Err(DeliveryRefusal::MultipleNetworks)) {
            RuleState::Inactive(InactiveReason::MultipleNetworks)
        } else {
            RuleState::Inactive(InactiveReason::NoEligibleNetwork)
        }
    }

    /// Every private range in pieces that each have one answer.
    fn split<T: Copy + PartialEq>(
        &self,
        live: Live<'_>,
        answer: &impl Fn(IpAddr) -> T,
    ) -> Vec<(IpNetwork, T)> {
        let coverage = self.coverage();
        let boundaries = self.boundaries(&coverage, live.reserved);
        let is_widest = |range: &&IpNetwork| !coverage.iter().any(|other| inside(**range, *other));
        coverage
            .iter()
            .filter(is_widest)
            .flat_map(|range| pieces(*range, &boundaries, answer))
            .collect()
    }

    /// Every range that a decision looks at. Addresses that are in the same ones of them get the
    /// same decision.
    fn boundaries(&self, coverage: &[IpNetwork], reserved: &[IpNetwork]) -> Vec<IpNetwork> {
        let special = SPECIAL.map(|range| range.parse().expect("a valid range"));
        let mut boundaries = [coverage, reserved, &special, &local_scopes()].concat();
        let networks = self.0.observation.iter().flat_map(|seen| &seen.networks);
        for network in networks {
            for address in &network.addresses {
                boundaries.push(address.prefix);
                boundaries.push(address.prefix.broadcast().into());
            }
            boundaries.extend(network.routes.iter().filter_map(|route| route.destination));
        }
        boundaries
    }
}

/// `range` in pieces that are each completely inside or outside of every boundary, with the answer
/// for each. Two halves with the same answer stay one piece.
fn pieces<T: Copy + PartialEq>(
    range: IpNetwork,
    boundaries: &[IpNetwork],
    answer: &impl Fn(IpAddr) -> T,
) -> Vec<(IpNetwork, T)> {
    let boundaries: Vec<_> = boundaries
        .iter()
        .copied()
        .filter(|boundary| inside(*boundary, range))
        .collect();
    let Some(halves) = halves(range).filter(|_| !boundaries.is_empty()) else {
        return vec![(range, answer(range.network()))];
    };
    let [low, high] = halves.map(|half| pieces(half, &boundaries, answer));
    match (&low[..], &high[..]) {
        ([(_, one)], [(_, other)]) if one == other => vec![(range, *one)],
        _ => [low, high].concat(),
    }
}

/// Is `range` a smaller part of `other`?
fn inside(range: IpNetwork, other: IpNetwork) -> bool {
    range.prefix() > other.prefix() && other.contains(range.network())
}

/// `None` for a single address.
fn halves(range: IpNetwork) -> Option<[IpNetwork; 2]> {
    let prefix = range.prefix() + 1;
    let low = range.network();
    let high = match low {
        IpAddr::V4(low) => {
            let bit = 1 << Ipv4Addr::BITS.checked_sub(prefix.into())?;
            Ipv4Addr::from_bits(low.to_bits() | bit).into()
        }
        IpAddr::V6(low) => {
            let bit = 1 << Ipv6Addr::BITS.checked_sub(prefix.into())?;
            Ipv6Addr::from_bits(low.to_bits() | bit).into()
        }
    };
    Some([
        IpNetwork::new(low, prefix).ok()?,
        IpNetwork::new(high, prefix).ok()?,
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        RangesAtHome,
        fixtures::{condition, home_profile},
    };
    use mullvad_types::settings::local_network_access::{
        LocalBypassRule, LocalNetworkAccess, SsidIdentity,
        eligibility::{
            NetworkObservation, PermissionState, PhysicalAddress, PhysicalNetwork, PhysicalRoute,
            PhysicalTransport, RouteKind, SelectedNetwork,
        },
        home_tunnel::HomeConditionTransport,
    };
    use uuid::Uuid;

    /// Mullvad's gateways, its SOCKS proxies and a relay.
    const RESERVED: [&str; 4] = [
        "10.64.0.1/32",
        "10.124.0.0/23",
        "185.65.134.66/32",
        "fc00:bbbb:bbbb:bb01::1/128",
    ];

    fn ranges(list: &[&str]) -> Vec<IpNetwork> {
        list.iter().map(|range| range.parse().unwrap()).collect()
    }

    fn policy(wireguard: &[&str], local: &[&str]) -> LocalNetworkAccess {
        let mut profile = home_profile(true);
        profile.routed_prefixes = ranges(wireguard);
        LocalNetworkAccess {
            enabled: true,
            home_tunnels: vec![profile],
            rules: vec![LocalBypassRule {
                id: Uuid::from_u128(5),
                name: String::new(),
                enabled: !local.is_empty(),
                cidrs: local.iter().map(|range| range.parse().unwrap()).collect(),
                ssid_ids: vec![],
            }],
            ..Default::default()
        }
    }

    /// Directly in `10.0.2.0/24`, with a gateway to `10.0.0.0/16` and none to `10.0.9.0/24`.
    fn network() -> NetworkObservation {
        let route = |destination: &str, gateway: Option<&str>, kind| PhysicalRoute {
            destination: Some(destination.parse().unwrap()),
            gateway: gateway.map(|gateway| gateway.parse().unwrap()),
            interface_index: 7,
            kind,
        };
        let address = |prefix: &str| PhysicalAddress {
            prefix: prefix.parse().unwrap(),
            usable: true,
        };
        NetworkObservation {
            sequence: 1,
            permissions: Some(PermissionState {
                local_network: true,
                ..Default::default()
            }),
            networks: vec![PhysicalNetwork {
                handle: 1,
                transport: PhysicalTransport::Ethernet,
                capabilities_fresh: true,
                links_fresh: true,
                blocked: false,
                interface_index: 7,
                addresses: vec![address("10.0.2.15/24"), address("fd00:1200::15/64")],
                routes: vec![
                    route("10.0.2.0/24", None, RouteKind::Unicast),
                    route("10.0.0.0/16", Some("10.0.2.1"), RouteKind::Unicast),
                    route("10.0.9.0/24", None, RouteKind::Unreachable),
                    route("fd00:1200::/64", None, RouteKind::Unicast),
                ],
                ssid: None,
            }],
            selected_home: Some(SelectedNetwork {
                handle: 1,
                transport: HomeConditionTransport::Ethernet,
                addresses: vec!["10.0.2.15/24".parse().unwrap()],
            }),
        }
    }

    fn inputs(policy: &LocalNetworkAccess, observed: Option<bool>) -> PathInputs {
        let mut inputs = PathInputs::new(policy);
        if let Some(confirmed) = observed {
            inputs.observe(Some(network()), confirmed);
        }
        inputs
    }

    /// The first and the last address of a range, and their neighbors outside of it.
    fn edges(range: IpNetwork) -> Vec<IpAddr> {
        match (range.network(), range.broadcast()) {
            (IpAddr::V4(first), IpAddr::V4(last)) => {
                let (first, last) = (first.to_bits(), last.to_bits());
                [first.saturating_sub(1), first, last, last.saturating_add(1)]
                    .map(|bits| Ipv4Addr::from_bits(bits).into())
                    .into()
            }
            (IpAddr::V6(first), IpAddr::V6(last)) => {
                let (first, last) = (first.to_bits(), last.to_bits());
                [first.saturating_sub(1), first, last, last.saturating_add(1)]
                    .map(|bits| Ipv6Addr::from_bits(bits).into())
                    .into()
            }
            _ => unreachable!("one range has one family"),
        }
    }

    fn look_up(table: &[(IpNetwork, Destination)], address: IpAddr) -> Destination {
        let mut found = table.iter().filter(|(range, _)| range.contains(address));
        let decision = found.next().map_or(Destination::Mullvad, |entry| entry.1);
        assert!(found.next().is_none(), "{address} is in two ranges");
        decision
    }

    #[test]
    fn the_table_agrees_with_the_decision_at_every_boundary() {
        let policies = [
            policy(&["10.0.0.0/8", "fd00:1200::/48"], &[]),
            policy(&["10.0.2.0/24", "10.0.0.0/8"], &["10.0.2.0/25"]),
            policy(&["10.0.2.0/25"], &["10.0.0.0/8", "fd00::/8"]),
            policy(&["0.0.0.0/1", "128.0.0.0/1", "8000::/1"], &["10.0.0.0/8"]),
            policy(
                &["192.0.2.7/32"],
                &["169.254.0.0/16", "192.168.0.0/16", "fe80::/10"],
            ),
        ];
        let reserved = ranges(&RESERVED);
        let is_home = |policy: &LocalNetworkAccess| {
            let mut policy = policy.clone();
            policy.home_tunnels[0].conditions = condition("10.0.0.0/8");
            policy
        };
        let homes = policies.each_ref().map(is_home);
        for (index, policy) in policies.iter().chain(&homes).enumerate() {
            assert!(policy.validate().is_ok());
            // Only a complete look can say that this is home.
            let all = [None, Some(false), Some(true)];
            let first = if index < policies.len() { 0 } else { 2 };
            for &observed in &all[first..] {
                let inputs = inputs(policy, observed).with_ranges_at_home(RangesAtHome::Direct);
                let is_home = index >= policies.len();
                assert_eq!(inputs.is_at_home(), is_home);
                let private = Ranges::new(&inputs);
                for bits in 0..8 {
                    let live = Live {
                        reserved: if bits & 1 == 0 { &[] } else { &reserved },
                        local_ready: bits & 2 != 0,
                        wireguard_ready: bits & 4 != 0,
                    };
                    let table = private.table(live);
                    let boundaries = private.boundaries(&private.coverage(), &reserved);
                    let listed = table.iter().map(|(range, _)| *range);
                    for address in boundaries.into_iter().chain(listed).flat_map(edges) {
                        let decided = inputs.decide(
                            address,
                            live.reserved,
                            || live.local_ready,
                            || live.wireguard_ready,
                        );
                        let permitted = live.local_ready
                            && observed == Some(true)
                            && inputs.local_lease(address).is_some();
                        let expected = match decided {
                            Destination::Local if !permitted => Destination::Blocked,
                            decided => decided,
                        };
                        let found = look_up(&table, address);
                        assert_eq!(found, expected, "policy {index}, {live:?}, {address}");
                        let mut with_ways = private.deliveries(live).into_iter();
                        let way = with_ways.find(|(range, _)| range.contains(address));
                        let same = match way.map(|(_, delivery)| delivery) {
                            None => Destination::Mullvad,
                            Some(Delivery::Blocked) => Destination::Blocked,
                            Some(Delivery::WireGuard) => Destination::WireGuard,
                            Some(Delivery::Local(_)) => Destination::Local,
                        };
                        assert_eq!(same, expected, "policy {index}, {live:?}, {address}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_range_overlaps_the_tunnel_if_it_is_wider_equal_or_a_part() {
        let ranges = Ranges::new(&PathInputs::new(&policy(
            &["10.0.2.0/26", "fd00:1200::/64"],
            &[],
        )));
        for (range, expected) in [
            ("10.0.2.0/26", true),
            ("10.0.2.0/25", true),
            ("10.0.2.32/27", true),
            ("10.0.2.64/26", false),
            ("10.0.3.0/24", false),
            ("fd00::/16", true),
            ("fd00:1201::/64", false),
            ("::/0", true),
        ] {
            let overlaps = ranges.overlaps_tunnel(range.parse().unwrap());
            assert_eq!(overlaps, expected, "{range}");
        }
    }

    /// `10.0.2.0/24` is on the network itself, and the rest of `10.0.0.0/16` behind its gateway.
    #[test]
    fn parts_of_a_local_range_with_different_ways_are_told_apart() {
        let inputs = inputs(&policy(&[], &["10.0.0.0/8"]), Some(true));
        let live = Live {
            local_ready: true,
            ..Default::default()
        };
        let ways = Ranges::new(&inputs).deliveries(live);
        let way = |address: &str| {
            let address: IpAddr = address.parse().unwrap();
            let mut found = ways.iter().filter(|(range, _)| range.contains(address));
            let way = found.next().unwrap().1;
            assert!(found.next().is_none(), "{address} is in two ranges");
            way
        };
        let through = |gateway: Option<&str>| {
            Delivery::Local(LocalWay {
                interface_index: 7,
                gateway: gateway.map(|gateway| gateway.parse().unwrap()),
            })
        };
        assert_eq!(way("10.0.2.20"), through(None));
        assert_eq!(way("10.0.3.20"), through(Some("10.0.2.1")));
        for nowhere in ["10.0.9.20", "10.0.2.255", "10.7.0.1"] {
            assert_eq!(way(nowhere), Delivery::Blocked, "{nowhere}");
        }
    }

    /// On a phone, the state of a rule only tells whether there is one possible network.
    #[test]
    fn a_rule_is_judged_by_the_networks_that_have_its_addresses() {
        let state = |range: &str, networks: Vec<PhysicalNetwork>| {
            let mut inputs = PathInputs::new(&policy(&[], &[range]));
            let observation = NetworkObservation {
                networks,
                ..network()
            };
            inputs.observe(Some(observation), true);
            Ranges::new(&inputs).local_rules()[0].state.clone()
        };
        let here = || network().networks.remove(0);
        let with_address = |prefix: &str| {
            let mut other = here();
            (other.handle, other.interface_index) = (2, 8);
            let prefix: IpNetwork = prefix.parse().unwrap();
            other.addresses[0].prefix = prefix;
            other.routes.truncate(1);
            other.routes[0].destination = Some(canonical(prefix));
            other.routes[0].interface_index = 8;
            other
        };
        let elsewhere = || with_address("172.16.4.5/24");
        let same = || with_address("10.0.2.16/24");
        let inactive = RuleState::Inactive;
        for (range, networks, expected) in [
            ("10.0.2.0/24", vec![here()], RuleState::ConditionsMet),
            (
                "10.0.2.0/24",
                vec![here(), elsewhere()],
                RuleState::ConditionsMet,
            ),
            (
                "10.0.2.0/24",
                vec![here(), same()],
                inactive(InactiveReason::MultipleNetworks),
            ),
            (
                "192.168.1.0/24",
                vec![here()],
                inactive(InactiveReason::NoEligibleNetwork),
            ),
            (
                "10.0.2.0/24",
                vec![],
                inactive(InactiveReason::NoEligibleNetwork),
            ),
        ] {
            let count = networks.len();
            assert_eq!(state(range, networks), expected, "{range}, {count}");
        }
        let mut off = policy(&[], &["10.0.2.0/24"]);
        off.enabled = false;
        let off = Ranges::new(&PathInputs::new(&off)).local_rules();
        assert_eq!(off[0].state, inactive(InactiveReason::PolicyOff));
    }

    /// The wide one is for the network where the narrow one is not.
    #[test]
    fn a_rule_is_in_use_beside_the_part_that_another_rule_makes_ambiguous() {
        let mut policy = policy(&[], &["10.0.0.0/8"]);
        let name = |name: &str| SsidIdentity::from_bytes(name.into()).unwrap();
        policy.rules[0].ssid_ids = vec![name("one")];
        policy.rules.push(LocalBypassRule {
            id: Uuid::from_u128(6),
            name: "narrow".into(),
            enabled: true,
            cidrs: vec!["10.0.0.0/16".parse().unwrap()],
            ssid_ids: vec![name("two")],
        });
        // Both only have a default route, so no route tells the parts apart.
        let wifi = |number: i32, ssid: &str| {
            let mut wifi = network().networks.remove(0);
            (wifi.handle, wifi.interface_index) = (number.into(), number);
            wifi.transport = PhysicalTransport::Wifi;
            wifi.ssid = Some(name(ssid));
            let address = format!("172.16.{number}.5/24");
            wifi.addresses.truncate(1);
            wifi.addresses[0].prefix = address.parse().unwrap();
            wifi.routes.truncate(1);
            wifi.routes[0].destination = Some("0.0.0.0/0".parse().unwrap());
            wifi.routes[0].gateway = Some(format!("172.16.{number}.1").parse().unwrap());
            wifi.routes[0].interface_index = number;
            wifi
        };
        let permissions = PermissionState {
            local_network: true,
            precise_location: true,
            background_location: true,
            location_enabled: true,
            location_allowed: true,
        };
        let mut inputs = PathInputs::new(&policy);
        let observation = NetworkObservation {
            networks: vec![wifi(3, "one"), wifi(4, "two")],
            permissions: Some(permissions),
            ..network()
        };
        inputs.observe(Some(observation), true);
        let ranges = Ranges::new(&inputs);
        let live = Live {
            local_ready: true,
            ..Default::default()
        };
        let deliveries = ranges.deliveries(live);
        let way = |address: &str| {
            let address: IpAddr = address.parse().unwrap();
            let mut found = deliveries.iter();
            found.find(|(range, _)| range.contains(address)).unwrap().1
        };
        assert_eq!(way("10.0.0.9"), Delivery::Blocked);
        assert!(matches!(way("10.1.0.9"), Delivery::Local(_)));
        let states: Vec<_> = ranges
            .local_rules()
            .into_iter()
            .map(|rule| rule.state)
            .collect();
        let ambiguous = RuleState::Inactive(InactiveReason::MultipleNetworks);
        assert_eq!(states, [RuleState::ConditionsMet, ambiguous]);
    }

    fn canonical(range: IpNetwork) -> IpNetwork {
        IpNetwork::new(range.network(), range.prefix()).unwrap()
    }

    #[test]
    fn mullvads_addresses_are_cut_out_of_wide_ranges() {
        let reserved = ranges(&RESERVED);
        let live = Live {
            reserved: &reserved,
            wireguard_ready: true,
            ..Default::default()
        };
        for wide in [
            &["10.0.0.0/8"][..],
            &["0.0.0.0/1", "128.0.0.0/1"],
            &["fc00::/7"],
        ] {
            let table = Ranges::new(&PathInputs::new(&policy(wide, &[]))).table(live);
            for address in reserved.iter().copied().flat_map(edges) {
                let covered = ranges(wide).iter().any(|range| range.contains(address))
                    && !reserved.iter().any(|range| range.contains(address));
                let expected = match covered {
                    true => Destination::WireGuard,
                    false => Destination::Mullvad,
                };
                assert_eq!(look_up(&table, address), expected, "{wide:?}, {address}");
            }
        }
    }

    /// A policy can't have a default route, so this asks the function below it.
    #[test]
    fn a_default_route_is_split_around_single_addresses() {
        let reserved = ranges(&RESERVED[..3]);
        let is_reserved = |address| reserved.iter().any(|range| range.contains(address));
        let split = pieces("0.0.0.0/0".parse().unwrap(), &reserved, &is_reserved);
        let kept: Vec<_> = split
            .iter()
            .filter(|piece| piece.1)
            .map(|piece| piece.0)
            .collect();
        assert_eq!(kept, reserved);
        let addresses = |range: &IpNetwork| 1_u64 << (32 - range.prefix());
        assert_eq!(
            split.iter().map(|piece| addresses(&piece.0)).sum::<u64>(),
            1 << 32
        );
        assert!(split.len() < 100, "{} pieces", split.len());
    }

    #[test]
    fn ranges_without_a_reason_to_split_stay_whole() {
        let live = Live {
            wireguard_ready: true,
            ..Default::default()
        };
        let nested = policy(&["10.0.0.0/8", "10.0.2.0/24", "fd00:1200::/48"], &[]);
        let table = Ranges::new(&PathInputs::new(&nested)).table(live);
        let expected = ranges(&["10.0.0.0/8", "fd00:1200::/48"])
            .into_iter()
            .map(|range| (range, Destination::WireGuard));
        assert_eq!(table, expected.collect::<Vec<_>>());

        let nothing = LocalNetworkAccess::default();
        assert_eq!(Ranges::new(&PathInputs::new(&nothing)).table(live), []);
    }

    /// With nothing observed, as on a system that can't deliver Local packets yet.
    #[test]
    fn a_local_rule_without_a_permission_is_blocked() {
        let private = Ranges::new(&PathInputs::new(&policy(&[], &["192.168.1.0/24"])));
        let live = Live {
            local_ready: true,
            ..Default::default()
        };
        let expected = ("192.168.1.0/24".parse().unwrap(), Destination::Blocked);
        assert_eq!(private.table(live), [expected]);
    }
}
