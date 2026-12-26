use ipnetwork::IpNetwork;
use mullvad_types::settings::local_network_access::{
    LocalNetworkAccess,
    eligibility::{NetworkLease, NetworkObservation, evaluate, evaluate_associated},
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

/// Everything saved or observed that decides where private traffic goes.
///
/// The owner keeps this behind one lock with whatever it admitted based on it.
/// After each change it rechecks those admissions before letting go of the lock.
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
        }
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
        Some(std::mem::replace(&mut self.policy, policy.clone()))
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
        std::mem::replace(&mut self.observation, observation)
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
        if !is_reserved(reserved, destination)
            && self
                .policy
                .selected_home_routes()
                .any(|route| route.contains(destination))
        {
            if self.observation_confirmed
                && local_ready()
                && self.local_lease(destination).is_some()
            {
                return Destination::Local;
            }
            // Selected ranges stay private even while disabled or between carriers.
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
            && self.policy.validate_local_rules().is_ok()
            && !is_reserved(reserved, destination)
            && !destination.is_unspecified()
            && !destination.is_loopback()
            && !destination.is_multicast()
            && !matches!(destination, IpAddr::V4(ip) if ip.is_broadcast())
            && self.policy.matching_rules(destination).next().is_some()
    }

    /// The network a rule permits for this destination now.
    pub fn local_lease(&self, destination: IpAddr) -> Option<NetworkLease> {
        evaluate(&self.policy, self.observation.as_ref()?, destination).ok()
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
    use crate::fixtures::home_profile;
    use mullvad_types::settings::local_network_access::{
        LocalBypassRule,
        eligibility::{
            PermissionState, PhysicalAddress, PhysicalNetwork, PhysicalRoute, PhysicalTransport,
            RouteKind,
        },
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
