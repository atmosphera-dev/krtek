use ipnetwork::IpNetwork;
use mullvad_types::settings::local_network_access::{
    LocalNetworkAccess,
    eligibility::{
        NetworkLease, NetworkObservation, evaluate, evaluate_associated, evaluate_on_network,
    },
    home_tunnel::{HomeConditionMode, HomePresence, home_presence},
    is_in_local_scope,
    split_dns::SuffixMatcher,
};
use std::{net::IpAddr, sync::Arc};

/// Where a packet goes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Destination {
    Local,
    WireGuard,
    /// Not private: wherever traffic goes without Krtek's paths.
    Mullvad,
    /// In a WireGuard range that has no usable path now.
    Blocked,
}

/// Where the ranges of the WireGuard tunnel go on the networks that pause it.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum RangesAtHome {
    /// Into the network that this machine is on. For systems that close it by themselves before
    /// another network gets a packet.
    Direct,
    /// Nowhere.
    #[default]
    Blocked,
}

/// Everything saved or observed that decides where private traffic goes.
///
/// The owner keeps this behind one lock with whatever it admitted based on it.
/// After each change it rechecks those admissions before letting go of the lock.
#[derive(Clone)]
pub struct PathInputs {
    pub policy: LocalNetworkAccess,
    /// `None`: nothing is known about the networks.
    pub observation: Option<NetworkObservation>,
    /// The observation is complete. An incomplete one can only take away.
    pub observation_confirmed: bool,
    /// Changes with every policy and every DNS phase.
    pub dns_revision: u64,
    pub dns_mullvad: bool,
    pub dns_system: bool,
    pub dns_matcher: Option<Arc<SuffixMatcher>>,
    ranges_at_home: RangesAtHome,
    /// As of `policy` and `observation`.
    presence: HomePresence,
}

impl PathInputs {
    pub fn new(policy: &LocalNetworkAccess) -> Self {
        Self {
            policy: policy.clone(),
            observation: None,
            observation_confirmed: false,
            dns_revision: 1,
            dns_mullvad: false,
            dns_system: false,
            dns_matcher: compile_dns(policy),
            ranges_at_home: RangesAtHome::default(),
            presence: HomePresence::default(),
        }
    }

    pub fn with_ranges_at_home(mut self, ranges_at_home: RangesAtHome) -> Self {
        self.ranges_at_home = ranges_at_home;
        self.presence = self.look_for_home();
        self
    }

    /// An incomplete observation can't say that this is home, and neither can the conditions of a
    /// tunnel that is damaged.
    fn look_for_home(&self) -> HomePresence {
        let tunnel = self.policy.home_tunnels.first();
        let tunnel = tunnel.filter(|_| {
            self.ranges_at_home == RangesAtHome::Direct
                && self.observation_confirmed
                && self.policy.tunnel_fault().is_none()
        });
        tunnel.map_or(HomePresence::Unknown, |tunnel| {
            home_presence(&tunnel.conditions, self.observation.as_ref())
        })
    }

    /// The conditions of the tunnel say that this is home, whether or not it is on. Then its ranges
    /// go directly wherever the network delivers them.
    pub fn is_at_home(&self) -> bool {
        self.home_network().is_some()
    }

    /// The handle of the network that is home.
    pub fn home_network(&self) -> Option<i64> {
        match self.presence {
            HomePresence::AtHome { network_handle, .. } => Some(network_handle),
            _ => None,
        }
    }

    /// Whether the ranges of the tunnel go directly on some network.
    pub fn may_be_at_home(&self) -> bool {
        let mut tunnels = self.policy.home_tunnels.iter();
        self.ranges_at_home == RangesAtHome::Direct
            && tunnels.any(|tunnel| {
                let conditions = &tunnel.conditions;
                conditions.enabled && conditions.mode == HomeConditionMode::PauseOnMatch
            })
    }

    /// Returns the previous policy if this one differs.
    pub fn set_policy(&mut self, policy: &LocalNetworkAccess) -> Option<LocalNetworkAccess> {
        if self.policy == *policy {
            return None;
        }
        self.dns_matcher = compile_dns(policy);
        self.dns_revision = self
            .dns_revision
            .checked_add(1)
            .expect("DNS policy revision exhausted");
        let previous = std::mem::replace(&mut self.policy, policy.clone());
        self.presence = self.look_for_home();
        Some(previous)
    }

    /// Who may answer unlisted names. Returns whether that changed.
    pub fn set_dns_phase(&mut self, system: bool, mullvad: bool) -> bool {
        if (self.dns_system, self.dns_mullvad) == (system, mullvad) {
            return false;
        }
        self.dns_system = system;
        self.dns_mullvad = mullvad;
        self.dns_revision = self
            .dns_revision
            .checked_add(1)
            .expect("DNS phase revision");
        true
    }

    /// Returns the previous observation.
    pub fn observe(
        &mut self,
        observation: Option<NetworkObservation>,
        confirmed: bool,
    ) -> Option<NetworkObservation> {
        self.observation_confirmed = confirmed;
        let previous = std::mem::replace(&mut self.observation, observation);
        self.presence = self.look_for_home();
        previous
    }

    /// Where a packet to `destination` goes. `reserved` holds Mullvad's own
    /// addresses, which no rule may take.
    ///
    /// The live facts are asked for only if they matter: can Local packets be
    /// accepted right now, and is the WireGuard tunnel up?
    pub fn decide(
        &self,
        destination: IpAddr,
        reserved: &[IpNetwork],
        local_ready: impl FnOnce() -> bool,
        wireguard_ready: impl FnOnce() -> bool,
    ) -> Destination {
        if !is_reserved(reserved, destination) && self.is_in_tunnel_range(destination) {
            if self.observation_confirmed
                && local_ready()
                && self.local_lease(destination).is_some()
            {
                return Destination::Local;
            }
            // Away from home, the ranges stay private even while disabled or between carriers.
            return if self
                .policy
                .home_tunnels
                .first()
                .is_some_and(|home| home.enabled)
                && wireguard_ready()
            {
                Destination::WireGuard
            } else {
                Destination::Blocked
            };
        }
        if self.selects_local(destination, reserved) {
            Destination::Local
        } else {
            Destination::Mullvad
        }
    }

    /// Does an enabled rule cover this destination, permitted or not?
    pub fn selects_local(&self, destination: IpAddr, reserved: &[IpNetwork]) -> bool {
        self.policy.enabled
            && !is_reserved(reserved, destination)
            && !destination.is_unspecified()
            && !destination.is_loopback()
            && !destination.is_multicast()
            && !matches!(destination, IpAddr::V4(ip) if ip.is_broadcast())
            && self.policy.matching_rules(destination).next().is_some()
    }

    fn is_in_tunnel_range(&self, destination: IpAddr) -> bool {
        let mut ranges = self.policy.selected_home_routes();
        ranges.any(|range| range.contains(destination))
    }

    /// The network that this destination may enter directly now: the one that a rule permits, or
    /// for the ranges of the tunnel the one that is home.
    pub fn local_lease(&self, destination: IpAddr) -> Option<NetworkLease> {
        let by_rule = evaluate(&self.policy, self.observation.as_ref()?, destination).ok();
        by_rule.or_else(|| self.home_lease(destination))
    }

    /// The network that is home, for an address in the ranges of the tunnel. As for a Local rule, no
    /// public address: the router would pass it on to the internet, past Mullvad.
    pub fn home_lease(&self, destination: IpAddr) -> Option<NetworkLease> {
        self.is_in_tunnel_range(destination)
            .then(|| self.lease_at_home(destination))
            .flatten()
    }

    /// The network that is home, for a DNS server that it reaches, also outside of the ranges. Nothing
    /// but questions for listed names may go there because of this. Neither a public server, nor this
    /// machine itself: it would ask itself again.
    pub fn home_dns_lease(&self, server: IpAddr) -> Option<NetworkLease> {
        let networks = self.observation.iter().flat_map(|seen| &seen.networks);
        let mut own = networks.flat_map(|network| &network.addresses);
        let is_here = own.any(|own| own.prefix.ip() == server);
        self.lease_at_home(server).filter(|_| !is_here)
    }

    fn lease_at_home(&self, destination: IpAddr) -> Option<NetworkLease> {
        let network_handle = self.home_network()?;
        let observation = self.observation.as_ref()?;
        is_in_local_scope(destination.into())
            .then(|| evaluate_on_network(observation, destination, network_handle).ok())
            .flatten()
    }

    /// The network split DNS may use for its resolver now. Only the rule that
    /// split DNS names counts, not every rule that covers the resolver.
    pub fn dns_lease(&self, resolver: IpAddr) -> Option<NetworkLease> {
        let dns = &self.policy.split_dns;
        if !dns.enabled
            || dns.home_resolver != Some(resolver)
            || dns
                .validate(&self.policy.rules, &self.policy.home_tunnels)
                .is_err()
        {
            return None;
        }
        evaluate_associated(
            &self.policy,
            self.observation.as_ref()?,
            resolver,
            dns.local_association()?,
        )
        .ok()
    }

    /// Is a lease from [`Self::local_lease`] still the same permission?
    pub fn permits_local(&self, lease: &NetworkLease) -> bool {
        if lease.rule_ids.is_empty() {
            let now = self.home_lease(lease.destination);
            return now.is_some_and(|now| {
                let sequence = lease.sequence;
                NetworkLease { sequence, ..now } == *lease
            });
        }
        self.observation
            .as_ref()
            .is_some_and(|observation| lease.is_current(&self.policy, observation))
    }

    /// Is a lease from [`Self::dns_lease`] still the same permission?
    pub fn permits_dns(&self, lease: &NetworkLease) -> bool {
        let dns = &self.policy.split_dns;
        dns.enabled
            && dns.home_resolver == Some(lease.destination)
            && dns
                .local_association()
                .zip(self.observation.as_ref())
                .is_some_and(|(rule, observation)| {
                    lease.is_current_associated(&self.policy, observation, rule)
                })
    }
}

pub fn is_reserved(reserved: &[IpNetwork], destination: IpAddr) -> bool {
    reserved.iter().any(|prefix| prefix.contains(destination))
}

/// `None` if no name is listed.
fn compile_dns(policy: &LocalNetworkAccess) -> Option<Arc<SuffixMatcher>> {
    if !policy.split_dns.enabled || policy.split_dns.suffixes.is_empty() {
        return None;
    }
    SuffixMatcher::compile(policy.split_dns.suffixes.iter().map(String::as_str))
        .ok()
        .map(Arc::new)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{condition, home_profile};
    use mullvad_types::settings::local_network_access::{
        LocalBypassRule,
        eligibility::{
            PermissionState, PhysicalAddress, PhysicalNetwork, PhysicalRoute, PhysicalTransport,
            RouteKind, SelectedNetwork,
        },
        home_tunnel::{GroupNetwork, HomeConditionTransport, HomeConditions},
        split_dns::SplitDnsPolicy,
    };
    use uuid::Uuid;

    fn unasked() -> bool {
        panic!("this fact does not matter here")
    }

    fn ip(address: &str) -> IpAddr {
        address.parse().unwrap()
    }

    fn rule(id: u128, cidr: &str) -> LocalBypassRule {
        LocalBypassRule {
            id: Uuid::from_u128(id),
            name: String::new(),
            enabled: true,
            cidrs: vec![cidr.parse().unwrap()],
            ssid_ids: vec![],
        }
    }

    /// Local in 10.0.2.0/25 and 10.0.5.0/24, WireGuard in 10.0.2.0/24.
    fn policy(wireguard: bool) -> LocalNetworkAccess {
        let mut profile = home_profile(wireguard);
        profile.routed_prefixes = vec!["10.0.2.0/24".parse().unwrap()];
        let policy = LocalNetworkAccess {
            enabled: true,
            rules: vec![rule(5, "10.0.2.0/25"), rule(6, "10.0.5.0/24")],
            home_tunnels: vec![profile],
            split_dns: SplitDnsPolicy {
                enabled: true,
                suffixes: vec!["home.".into()],
                home_resolver: Some(ip("10.0.2.53")),
                local_rule_id: Some(Uuid::from_u128(5)),
                ..Default::default()
            },
            ..Default::default()
        };
        assert!(policy.validate().is_ok());
        policy
    }

    /// One network, directly in 10.0.2.0/24.
    fn network(handle: i64) -> NetworkObservation {
        NetworkObservation {
            sequence: 1,
            permissions: Some(PermissionState {
                local_network: true,
                ..Default::default()
            }),
            networks: vec![PhysicalNetwork {
                handle,
                transport: PhysicalTransport::Ethernet,
                capabilities_fresh: true,
                links_fresh: true,
                blocked: false,
                interface_index: 7,
                addresses: vec![PhysicalAddress {
                    prefix: "10.0.2.15/24".parse().unwrap(),
                    usable: true,
                }],
                routes: vec![PhysicalRoute {
                    destination: Some("10.0.2.0/24".parse().unwrap()),
                    gateway: None,
                    interface_index: 7,
                    kind: RouteKind::Unicast,
                }],
                ssid: None,
            }],
            ..Default::default()
        }
    }

    #[test]
    fn reserved_then_permitted_local_then_wireguard_then_mullvad() {
        let mut inputs = PathInputs::new(&policy(true));
        assert_eq!(inputs.observe(Some(network(1)), true), None);
        let both = ip("10.0.2.2");
        let yes = || true;
        let no = || false;
        assert_eq!(
            inputs.decide(both, &[both.into()], unasked, unasked),
            Destination::Mullvad
        );
        assert_eq!(inputs.decide(both, &[], yes, unasked), Destination::Local);
        assert_eq!(inputs.decide(both, &[], no, yes), Destination::WireGuard);
        assert_eq!(inputs.decide(both, &[], no, no), Destination::Blocked);
        // Outside the WireGuard ranges a rule counts even without permission.
        for (address, expected) in [
            ("10.0.5.9", Destination::Local),
            ("192.0.2.1", Destination::Mullvad),
        ] {
            assert_eq!(inputs.decide(ip(address), &[], unasked, unasked), expected);
        }

        inputs.observe(Some(network(1)), false);
        assert_eq!(
            inputs.decide(both, &[], unasked, yes),
            Destination::WireGuard,
            "an incomplete sample permits nothing new"
        );
        // Off: still blocked, never Mullvad.
        assert!(inputs.set_policy(&policy(false)).is_some());
        assert_eq!(
            inputs.decide(both, &[], unasked, unasked),
            Destination::Blocked
        );
    }

    /// A tunnel to 10.4.0.0/16 that pauses there, and this machine at home on a part of that.
    fn at_home(enabled: bool) -> PathInputs {
        let mut profile = home_profile(enabled);
        profile.routed_prefixes = vec!["10.4.0.0/16".parse().unwrap()];
        profile.conditions = condition("10.4.0.0/16");
        let policy = LocalNetworkAccess {
            home_tunnels: vec![profile],
            ..Default::default()
        };
        assert!(policy.validate().is_ok());
        let mut inputs = PathInputs::new(&policy).with_ranges_at_home(RangesAtHome::Direct);
        inputs.observe(Some(selected("10.4.10.104/24", "10.4.10.1")), true);
        inputs
    }

    /// Network 1, which the system uses, with a default route.
    fn selected(address: &str, router: &str) -> NetworkObservation {
        let address: IpNetwork = address.parse().unwrap();
        let route = |destination: IpNetwork, gateway: Option<&str>| PhysicalRoute {
            destination: Some(destination),
            gateway: gateway.map(ip),
            interface_index: 7,
            kind: RouteKind::Unicast,
        };
        let mut seen = network(1);
        seen.networks[0].addresses[0].prefix = address;
        let own_range = IpNetwork::new(address.network(), address.prefix()).unwrap();
        seen.networks[0].routes = vec![
            route(own_range, None),
            route("0.0.0.0/0".parse().unwrap(), Some(router)),
        ];
        seen.selected_home = Some(SelectedNetwork {
            handle: 1,
            transport: HomeConditionTransport::Ethernet,
            addresses: vec![address],
        });
        seen
    }

    const HOME: [&str; 3] = ["10.4.10.53", "10.4.10.1", "10.4.20.5"];

    #[test]
    fn at_home_the_ranges_of_the_tunnel_go_directly_whether_it_is_on_or_off() {
        for enabled in [true, false] {
            let inputs = at_home(enabled);
            assert!(inputs.is_at_home() && inputs.may_be_at_home());
            for address in HOME {
                let decide = |reserved: &[IpNetwork], is_ready: bool| {
                    inputs.decide(ip(address), reserved, || is_ready, || false)
                };
                assert_eq!(decide(&[], true), Destination::Local, "{address}");
                assert_eq!(decide(&[], false), Destination::Blocked);
                assert_eq!(decide(&[ip(address).into()], true), Destination::Mullvad);
                let lease = inputs.local_lease(ip(address)).unwrap();
                assert!(lease.rule_ids.is_empty() && inputs.permits_local(&lease));
            }
            assert!(inputs.local_lease(ip("192.0.2.1")).is_none());
        }
    }

    #[test]
    fn away_from_home_or_without_knowing_the_ranges_never_go_directly() {
        let cafe = || selected("192.168.77.20/24", "192.168.77.1");
        let home = || selected("10.4.10.104/24", "10.4.10.1");
        type Change = Box<dyn Fn(&mut PathInputs)>;
        let set = |change: fn(&mut HomeConditions)| -> Change {
            Box::new(move |inputs| {
                let mut policy = inputs.policy.clone();
                change(&mut policy.home_tunnels[0].conditions);
                assert!(inputs.set_policy(&policy).is_some());
            })
        };
        let see = |seen: Option<NetworkObservation>, is_complete| -> Change {
            Box::new(move |inputs| {
                inputs.observe(seen.clone(), is_complete);
            })
        };
        let changes = [
            see(Some(cafe()), true),
            see(Some(home()), false),
            see(None, true),
            see(None, false),
            set(|conditions| conditions.enabled = false),
            set(|conditions| conditions.mode = HomeConditionMode::ConnectOnlyOnMatch),
            set(|conditions| conditions.groups[0].network = GroupNetwork::AnyWifi),
            // Damaged. The tunnel doesn't run either.
            set(|conditions| conditions.groups.push(conditions.groups[0].clone())),
            Box::new(|inputs| {
                *inputs = inputs.clone().with_ranges_at_home(RangesAtHome::default());
            }),
        ];
        for (index, change) in changes.iter().enumerate() {
            for enabled in [true, false] {
                let mut inputs = at_home(enabled);
                let lease = inputs.local_lease(ip(HOME[0])).unwrap();
                change(&mut inputs);
                assert!(!inputs.is_at_home(), "{index}");
                assert!(!inputs.permits_local(&lease), "{index}");
                for address in HOME {
                    let to = |is_up: bool| inputs.decide(ip(address), &[], || true, || is_up);
                    assert_eq!(to(false), Destination::Blocked, "{index}");
                    let expected = match enabled {
                        true => Destination::WireGuard,
                        false => Destination::Blocked,
                    };
                    assert_eq!(to(true), expected, "{index}");
                }
            }
        }
    }

    /// The router would send them to the internet, although Mullvad may be on.
    #[test]
    fn public_addresses_in_the_ranges_stay_blocked_at_home() {
        let mut inputs = at_home(true);
        let mut policy = inputs.policy.clone();
        policy.home_tunnels[0].routed_prefixes =
            vec!["0.0.0.0/1".parse().unwrap(), "128.0.0.0/1".parse().unwrap()];
        assert!(inputs.set_policy(&policy).is_some() && inputs.is_at_home());
        for (address, expected) in [
            ("10.4.20.5", Destination::Local),
            ("192.168.9.9", Destination::Local),
            ("9.9.9.9", Destination::Blocked),
            ("203.0.113.80", Destination::Blocked),
            ("100.64.0.7", Destination::Blocked),
        ] {
            let to = inputs.decide(ip(address), &[], || true, || false);
            assert_eq!(to, expected, "{address}");
        }
    }

    /// Wherever its address is, as long as the network can deliver to it.
    #[test]
    fn a_private_dns_server_can_be_asked_at_home_and_nowhere_else() {
        let cafe = selected("192.168.77.20/24", "192.168.77.1");
        for (server, is_reached) in [
            ("10.4.10.53", true),
            ("10.4.200.53", true),
            // Outside of the ranges of the tunnel.
            ("192.168.1.1", true),
            // This machine.
            ("10.4.10.104", false),
            ("9.9.9.9", false),
            ("127.0.0.1", false),
            ("fd00::53", false),
        ] {
            for enabled in [true, false] {
                let mut inputs = at_home(enabled);
                let lease = inputs.home_dns_lease(ip(server));
                assert_eq!(lease.is_some(), is_reached, "{server}");
                assert!(lease.is_none_or(|lease| lease.network_handle == 1));
                // It opens nothing.
                let is_in_range = server.starts_with("10.4.");
                assert_eq!(inputs.home_lease(ip(server)).is_some(), is_in_range);
                inputs.observe(Some(cafe.clone()), true);
                assert!(inputs.home_dns_lease(ip(server)).is_none(), "{server}");
            }
        }
    }

    /// Only the network that matches is home, not another one that has a way there too.
    #[test]
    fn the_way_home_is_on_the_network_that_matches() {
        let mut inputs = at_home(true);
        let mut both = selected("10.4.10.104/24", "10.4.10.1");
        let mut other = selected("10.4.30.7/24", "10.4.30.1").networks.remove(0);
        (other.handle, other.interface_index) = (2, 8);
        both.networks.insert(0, other);
        inputs.observe(Some(both.clone()), true);
        assert_eq!(inputs.local_lease(ip(HOME[2])).unwrap().network_handle, 1);
        both.networks.remove(1);
        inputs.observe(Some(both), true);
        assert!(inputs.is_at_home() && inputs.local_lease(ip(HOME[2])).is_none());
        // What the network itself refuses is not opened either.
        let mut refused = selected("10.4.10.104/24", "10.4.10.1");
        refused.networks[0].routes.push(PhysicalRoute {
            destination: Some("10.4.20.0/24".parse().unwrap()),
            gateway: None,
            interface_index: 7,
            kind: RouteKind::Unreachable,
        });
        inputs.observe(Some(refused), true);
        let paths = HOME.map(|address| inputs.decide(ip(address), &[], || true, || false));
        use Destination::{Blocked, Local};
        assert_eq!(paths, [Local, Local, Blocked]);
    }

    #[test]
    fn a_lease_ends_with_its_network_or_rule() {
        let mut inputs = PathInputs::new(&policy(true));
        let (local, resolver) = (ip("10.0.2.2"), ip("10.0.2.53"));
        assert!(inputs.local_lease(local).is_none(), "nothing observed yet");
        inputs.observe(Some(network(1)), true);
        let lease = inputs.local_lease(local).unwrap();
        let dns = inputs.dns_lease(resolver).unwrap();
        assert!(inputs.permits_local(&lease) && inputs.permits_dns(&dns));
        assert!(inputs.dns_lease(local).is_none(), "not the resolver");

        inputs.observe(Some(network(2)), true);
        assert!(!inputs.permits_local(&lease) && !inputs.permits_dns(&dns));
        inputs.observe(None, true);
        assert!(!inputs.permits_local(&lease) && !inputs.permits_dns(&dns));

        inputs.observe(Some(network(1)), true);
        assert!(inputs.permits_local(&lease) && inputs.permits_dns(&dns));
        let mut no_dns = policy(true);
        no_dns.split_dns.enabled = false;
        inputs.set_policy(&no_dns);
        assert!(inputs.permits_local(&lease));
        assert!(!inputs.permits_dns(&dns) && inputs.dns_lease(resolver).is_none());
        inputs.set_policy(&LocalNetworkAccess::default());
        assert!(!inputs.permits_local(&lease));
    }

    #[test]
    fn dns_revision_follows_the_policy_and_the_phase_only() {
        let mut inputs = PathInputs::new(&policy(true));
        assert!(inputs.dns_matcher.is_some());
        assert_eq!(inputs.set_policy(&policy(true)), None);
        assert!(!inputs.set_dns_phase(false, false));
        inputs.observe(Some(network(1)), true);
        assert_eq!(inputs.dns_revision, 1);

        assert_eq!(inputs.set_policy(&policy(false)), Some(policy(true)));
        assert!(inputs.set_dns_phase(true, false));
        assert!(!inputs.set_dns_phase(true, false));
        assert!(inputs.set_dns_phase(false, true));
        assert_eq!(inputs.dns_revision, 4);
        assert_eq!((inputs.dns_system, inputs.dns_mullvad), (false, true));

        let mut dns_off = policy(false);
        dns_off.split_dns.enabled = false;
        inputs.set_policy(&dns_off);
        assert!(inputs.dns_matcher.is_none(), "the names stay saved");
    }
}
