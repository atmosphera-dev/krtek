//! Pure decisions over the daemon's latest observation. Condition readiness is
//! separate from destination admission; neither is proof of socket delivery.
use super::{
    LocalBypassRule, LocalNetworkAccess, SsidIdentity, home_tunnel::HomeConditionTransport,
    is_directed_broadcast, status::InactiveReason,
};
use ipnetwork::IpNetwork;
use std::{
    collections::{BTreeSet, HashSet},
    fmt,
    net::IpAddr,
};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PhysicalTransport {
    Wifi,
    Ethernet,
    Other,
}

#[derive(Clone, Eq, PartialEq)]
pub struct PhysicalAddress {
    pub prefix: IpNetwork,
    pub usable: bool,
}

impl fmt::Debug for PhysicalAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PhysicalAddress(redacted)")
    }
}

#[derive(Clone, Eq, PartialEq)]
pub struct PhysicalNetwork {
    pub handle: i64,
    pub transport: PhysicalTransport,
    pub capabilities_fresh: bool,
    pub links_fresh: bool,
    pub blocked: bool,
    pub interface_index: i32,
    pub addresses: Vec<PhysicalAddress>,
    /// Retained observations, not consulted for condition readiness.
    pub routes: Vec<PhysicalRoute>,
    pub ssid: Option<SsidIdentity>,
}

impl fmt::Debug for PhysicalNetwork {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PhysicalNetwork")
            .field("transport", &self.transport)
            .field("address_count", &self.addresses.len())
            .field("route_count", &self.routes.len())
            .finish()
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PermissionState {
    pub local_network: bool,
    pub precise_location: bool,
    pub background_location: bool,
    pub location_enabled: bool,
    pub location_allowed: bool,
}

impl PermissionState {
    pub fn ssid_readiness(self) -> Result<(), InactiveReason> {
        if !self.precise_location {
            Err(InactiveReason::LocationPermissionMissing)
        } else if !self.background_location {
            Err(InactiveReason::BackgroundLocationMissing)
        } else if !self.location_enabled {
            Err(InactiveReason::LocationOff)
        } else if !self.location_allowed {
            Err(InactiveReason::LocationPermissionMissing)
        } else {
            Ok(())
        }
    }
}

/// The daemon's semantic view of its latest in-memory feed record. An open feed
/// without its first snapshot has no permission facts yet.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct NetworkObservation {
    pub sequence: i64,
    pub permissions: Option<PermissionState>,
    pub networks: Vec<PhysicalNetwork>,
    /// Home's selected non-VPN underlay, independent of Local's candidate inventory.
    pub selected_home: Option<SelectedNetwork>,
}

/// The network the platform uses for its own internet traffic.
#[derive(Clone, Eq, PartialEq)]
pub struct SelectedNetwork {
    pub handle: i64,
    pub transport: HomeConditionTransport,
    pub addresses: Vec<IpNetwork>,
}

impl fmt::Debug for SelectedNetwork {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SelectedNetwork")
            .field("transport", &self.transport)
            .field("address_count", &self.addresses.len())
            .finish_non_exhaustive()
    }
}

/// One route of a physical network, as its platform reported it.
#[derive(Clone, Eq, PartialEq)]
pub struct PhysicalRoute {
    /// `None` if the platform reported an invalid prefix. Nothing can be
    /// decided for the whole network then.
    pub destination: Option<IpNetwork>,
    pub gateway: Option<IpAddr>,
    pub interface_index: i32,
    pub kind: RouteKind,
}

impl fmt::Debug for PhysicalRoute {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PhysicalRoute")
            .field("kind", &self.kind)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RouteKind {
    Unicast,
    Unreachable,
    Throw,
    /// The platform's own number. It only tells routes apart.
    Unknown(i32),
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub enum RouteDelivery {
    OnLink,
    Gateway(IpAddr),
    Unreachable,
    Throw,
    Unknown,
}

impl From<&PhysicalRoute> for RouteDelivery {
    fn from(route: &PhysicalRoute) -> Self {
        match route.kind {
            RouteKind::Unicast => route.gateway.map_or(Self::OnLink, Self::Gateway),
            RouteKind::Unreachable => Self::Unreachable,
            RouteKind::Throw => Self::Throw,
            RouteKind::Unknown(_) => Self::Unknown,
        }
    }
}

impl fmt::Debug for RouteDelivery {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::OnLink => "OnLink",
            Self::Gateway(_) => "Gateway(redacted)",
            Self::Unreachable => "Unreachable",
            Self::Throw => "Throw",
            Self::Unknown => "Unknown",
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DeliveryRefusal {
    PolicyOff,
    NotUnicast,
    LocalPermissionMissing,
    NoMatchingRule,
    WaitingForNetworkDetails,
    DirectedBroadcast,
    RouteAmbiguous,
    RouteUnknown,
    WifiNameUnavailable,
    DifferentWifi,
    MultipleNetworks,
    NoEligibleNetwork,
}

#[derive(Clone, Eq, PartialEq)]
pub struct NetworkLease {
    pub destination: IpAddr,
    pub network_handle: i64,
    pub interface_index: i32,
    pub scope_id: u32,
    /// None if the range is permitted because this is home.
    pub rule_ids: Vec<Uuid>,
    pub needs_wifi_name: bool,
    pub sequence: i64,
}

impl fmt::Debug for NetworkLease {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NetworkLease")
            .field("rule_count", &self.rule_ids.len())
            .field("needs_wifi_name", &self.needs_wifi_name)
            .field("sequence", &self.sequence)
            .finish_non_exhaustive()
    }
}

impl NetworkLease {
    /// Re-evaluate rather than migrating an existing flow to another grant.
    /// Bind-time admission separately requires the exact observation sequence.
    pub fn is_current(
        &self,
        policy: &LocalNetworkAccess,
        observation: &NetworkObservation,
    ) -> bool {
        evaluate(policy, observation, self.destination).is_ok_and(|mut current| {
            current.sequence = self.sequence;
            current == *self
        })
    }

    /// Revalidate the same explicitly selected rule rather than borrowing the
    /// ordinary union. Like [`Self::is_current`], this compares current facts;
    /// the caller must also retain its irreversibly revocable receive/query scope.
    pub fn is_current_associated(
        &self,
        policy: &LocalNetworkAccess,
        observation: &NetworkObservation,
        rule_id: Uuid,
    ) -> bool {
        self.rule_ids.as_slice() == [rule_id]
            && evaluate_associated(policy, observation, self.destination, rule_id).is_ok_and(
                |mut current| {
                    current.sequence = self.sequence;
                    current == *self
                },
            )
    }
}

fn unicast(address: IpAddr) -> bool {
    !address.is_unspecified()
        && !address.is_loopback()
        && !address.is_multicast()
        && !matches!(address, IpAddr::V4(ip) if ip.is_broadcast())
}

fn link_local(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(ip) => ip.is_link_local(),
        IpAddr::V6(ip) => ip.is_unicast_link_local(),
    }
}

impl PhysicalNetwork {
    fn destination_route(
        &self,
        destination: IpAddr,
    ) -> Result<Option<(IpNetwork, &PhysicalRoute)>, DeliveryRefusal> {
        let mut longest = None;
        let mut conflict = false;
        for route in &self.routes {
            let prefix = route.destination.ok_or(DeliveryRefusal::RouteUnknown)?;
            if !prefix.contains(destination) {
                continue;
            }
            match longest {
                None => {
                    longest = Some((prefix, route));
                    conflict = false;
                }
                Some((current, _)) if prefix.prefix() > current.prefix() => {
                    longest = Some((prefix, route));
                    conflict = false;
                }
                Some((current, first)) if prefix.prefix() == current.prefix() && route != first => {
                    conflict = true
                }
                _ => (),
            }
        }
        let Some((prefix, route)) = longest else {
            return Ok(None);
        };
        if conflict || route.interface_index != self.interface_index {
            return Err(DeliveryRefusal::RouteAmbiguous);
        }
        Ok(Some((prefix, route)))
    }

    /// How this network's most specific route delivers to `destination`. `None` if there is none, or
    /// if it is not clear which one that is.
    pub fn delivery_to(&self, destination: IpAddr) -> Option<RouteDelivery> {
        let (_, route) = self.destination_route(destination).ok()??;
        Some(RouteDelivery::from(route))
    }

    fn lease(
        &self,
        destination: IpAddr,
        rule_ids: Vec<Uuid>,
        needs_wifi_name: bool,
        sequence: i64,
    ) -> NetworkLease {
        let needs_scope = destination.is_ipv6() && link_local(destination);
        NetworkLease {
            destination,
            network_handle: self.handle,
            interface_index: self.interface_index,
            scope_id: if needs_scope {
                self.interface_index as u32
            } else {
                0
            },
            rule_ids,
            needs_wifi_name,
            sequence,
        }
    }

    fn can_deliver(&self, destination: IpAddr) -> Result<bool, DeliveryRefusal> {
        if self.blocked || self.transport == PhysicalTransport::Other {
            return Ok(false);
        }
        if !self.capabilities_fresh
            || !self.links_fresh
            || self.handle <= 0
            || self.interface_index <= 0
        {
            return Err(DeliveryRefusal::WaitingForNetworkDetails);
        }
        let addresses: Vec<_> = self
            .addresses
            .iter()
            .filter(|address| {
                address.usable
                    && address.prefix.is_ipv4() == destination.is_ipv4()
                    && unicast(address.prefix.ip())
            })
            .map(|address| address.prefix)
            .collect();
        if addresses.is_empty() {
            return Ok(false);
        }
        let physical_links: Vec<_> = self
            .addresses
            .iter()
            .map(|address| address.prefix)
            .collect();
        if is_directed_broadcast(destination, &physical_links) {
            return Err(DeliveryRefusal::DirectedBroadcast);
        }
        let Some((prefix, route)) = self.destination_route(destination)? else {
            return Ok(false);
        };
        let delivery = RouteDelivery::from(route);
        if delivery == RouteDelivery::Unknown {
            return Err(DeliveryRefusal::RouteUnknown);
        }
        if link_local(destination) {
            return Ok(addresses.iter().any(|address| link_local(address.ip()))
                && link_local(prefix.ip())
                && delivery == RouteDelivery::OnLink);
        }
        Ok(match delivery {
            RouteDelivery::OnLink => true,
            RouteDelivery::Gateway(gateway) => {
                gateway.is_ipv4() == destination.is_ipv4() && unicast(gateway)
            }
            RouteDelivery::Unreachable | RouteDelivery::Throw | RouteDelivery::Unknown => false,
        })
    }
}

/// Union enabled rule grants per physical network. Unresolved candidates still
/// contribute ambiguity; a known network cannot silently win over an unknown one.
pub fn evaluate(
    policy: &LocalNetworkAccess,
    observation: &NetworkObservation,
    destination: IpAddr,
) -> Result<NetworkLease, DeliveryRefusal> {
    evaluate_for_rule(policy, observation, destination, None)
}

/// Select only the explicitly associated rule, without a second eligibility
/// evaluator. An unrelated matching rule cannot authorize Home DNS on another
/// network or hide missing permissions for the selected rule. Ordinary Local
/// delivery continues to use the enabled-rule union through [`evaluate`].
pub fn evaluate_associated(
    policy: &LocalNetworkAccess,
    observation: &NetworkObservation,
    destination: IpAddr,
    rule_id: Uuid,
) -> Result<NetworkLease, DeliveryRefusal> {
    evaluate_for_rule(policy, observation, destination, Some(rule_id))
}

fn evaluate_for_rule(
    policy: &LocalNetworkAccess,
    observation: &NetworkObservation,
    destination: IpAddr,
    association: Option<Uuid>,
) -> Result<NetworkLease, DeliveryRefusal> {
    use DeliveryRefusal::*;
    if !policy.enabled {
        return Err(PolicyOff);
    }
    if !unicast(destination) {
        return Err(NotUnicast);
    }
    let permissions = observation
        .permissions
        .filter(|facts| facts.local_network)
        .ok_or(LocalPermissionMissing)?;
    let rules: Vec<_> = policy
        .permitting_rules(destination)
        .filter(|rule| association.is_none_or(|id| rule.id == id))
        .collect();
    if rules.is_empty() {
        return Err(NoMatchingRule);
    }
    let mut seen = HashSet::new();
    let mut candidates = Vec::new();
    let mut wifi_unavailable = false;
    let mut different_wifi = false;
    for network in &observation.networks {
        if !seen.insert(network.handle) {
            return Err(MultipleNetworks);
        }
        let pending = match network.can_deliver(destination) {
            Ok(false) => continue,
            Ok(true) => None,
            Err(reason @ (RouteUnknown | RouteAmbiguous)) => Some(reason),
            Err(reason) => return Err(reason),
        };
        let mut rule_ids = BTreeSet::new();
        let mut unknown = false;
        let mut needs_wifi_name = true;
        for rule in &rules {
            if !rule.ssid_ids.is_empty() {
                if network.transport != PhysicalTransport::Wifi {
                    continue;
                }
                if permissions.ssid_readiness().is_err() {
                    wifi_unavailable = true;
                    continue;
                }
                match &network.ssid {
                    None => {
                        unknown = true;
                        wifi_unavailable = true;
                        continue;
                    }
                    Some(ssid) if !rule.ssid_ids.contains(ssid) => {
                        different_wifi = true;
                        continue;
                    }
                    Some(_) => (),
                }
            }
            needs_wifi_name &= !rule.ssid_ids.is_empty();
            rule_ids.insert(rule.id);
        }
        if !rule_ids.is_empty() || unknown {
            candidates.push((network, rule_ids, needs_wifi_name, pending));
        }
    }
    if candidates.len() > 1 {
        return Err(MultipleNetworks);
    }
    let Some((network, rule_ids, needs_wifi_name, pending)) = candidates.pop() else {
        return Err(if wifi_unavailable {
            WifiNameUnavailable
        } else if different_wifi {
            DifferentWifi
        } else {
            NoEligibleNetwork
        });
    };
    if let Some(reason) = pending {
        return Err(reason);
    }
    if rule_ids.is_empty() {
        return Err(WifiNameUnavailable);
    }
    let rule_ids = rule_ids.into_iter().collect();
    Ok(network.lease(destination, rule_ids, needs_wifi_name, observation.sequence))
}

/// Whether this one network delivers to `destination`. For addresses that something else than a rule
/// permits there, and only there.
pub fn evaluate_on_network(
    observation: &NetworkObservation,
    destination: IpAddr,
    network_handle: i64,
) -> Result<NetworkLease, DeliveryRefusal> {
    use DeliveryRefusal::*;
    if !unicast(destination) {
        return Err(NotUnicast);
    }
    observation
        .permissions
        .filter(|facts| facts.local_network)
        .ok_or(LocalPermissionMissing)?;
    let mut networks = observation.networks.iter();
    let mut same = networks
        .by_ref()
        .filter(|network| network.handle == network_handle);
    let network = same.next().ok_or(NoEligibleNetwork)?;
    if same.next().is_some() {
        return Err(MultipleNetworks);
    }
    if !network.can_deliver(destination)? {
        return Err(NoEligibleNetwork);
    }
    Ok(network.lease(destination, vec![], false, observation.sequence))
}

pub fn condition_readiness(
    rule: &LocalBypassRule,
    networks: &[PhysicalNetwork],
    permissions: PermissionState,
) -> Result<(), InactiveReason> {
    use InactiveReason::*;
    if !rule.enabled {
        return Err(RuleOff);
    }
    if !permissions.local_network {
        return Err(LocalPermissionMissing);
    }
    if !rule.ssid_ids.is_empty() {
        permissions.ssid_readiness()?;
    }
    let mut seen = HashSet::new();
    let mut possible = 0;
    let mut ready = false;
    let mut unknown = false;
    let mut different = false;
    for network in networks {
        if !seen.insert(network.handle) {
            return Err(MultipleNetworks);
        }
        if network.blocked
            || network.transport == PhysicalTransport::Other
            || (!rule.ssid_ids.is_empty() && network.transport != PhysicalTransport::Wifi)
        {
            continue;
        }
        if !network.capabilities_fresh
            || !network.links_fresh
            || network.handle <= 0
            || network.interface_index <= 0
        {
            return Err(WaitingForNetworkDetails);
        }
        if !network.addresses.iter().any(|address| {
            let ip = address.prefix.ip();
            address.usable
                && !ip.is_unspecified()
                && !ip.is_loopback()
                && !ip.is_multicast()
                && rule
                    .cidrs
                    .iter()
                    .any(|cidr| cidr.network().is_ipv4() == ip.is_ipv4())
        }) {
            continue;
        }
        if !rule.ssid_ids.is_empty() {
            match &network.ssid {
                None => {
                    unknown = true;
                    possible += 1;
                    continue;
                }
                Some(ssid) if !rule.ssid_ids.contains(ssid) => {
                    different = true;
                    continue;
                }
                Some(_) => (),
            }
        }
        possible += 1;
        ready = true;
    }
    if possible > 1 {
        Err(MultipleNetworks)
    } else if ready {
        Ok(())
    } else if unknown {
        Err(WifiNameUnknown)
    } else if different {
        Err(DifferentWifi)
    } else {
        Err(NoEligibleNetwork)
    }
}

#[cfg(test)]
#[path = "split_dns_eligibility_tests.rs"]
mod split_dns_tests;

#[cfg(test)]
mod tests {
    use super::*;

    fn identity() -> SsidIdentity {
        SsidIdentity::from_bytes(b"synthetic-wifi".to_vec()).unwrap()
    }

    pub(super) fn policy(conditioned: bool) -> LocalNetworkAccess {
        LocalNetworkAccess {
            enabled: true,
            skip_local_rules_for_excluded_apps: true,
            split_dns: Default::default(),
            home_tunnels: vec![],
            rules: vec![LocalBypassRule {
                id: Uuid::from_u128(1),
                name: "synthetic-rule".into(),
                enabled: true,
                cidrs: [
                    "10.0.0.0/8",
                    "192.168.0.0/16",
                    "169.254.0.0/16",
                    "fc00::/7",
                    "fe80::/10",
                ]
                .iter()
                .map(|text| text.parse().unwrap())
                .collect(),
                ssid_ids: if conditioned {
                    vec![identity()]
                } else {
                    vec![]
                },
            }],
        }
    }

    pub(super) fn route(prefix: &str, kind: RouteKind, gateway: Option<&str>) -> PhysicalRoute {
        PhysicalRoute {
            destination: Some(prefix.parse().unwrap()),
            kind,
            gateway: gateway.map(|ip| ip.parse().unwrap()),
            interface_index: 15,
        }
    }

    pub(super) fn observation() -> NetworkObservation {
        NetworkObservation {
            sequence: 71,
            selected_home: None,
            permissions: Some(PermissionState {
                local_network: true,
                precise_location: true,
                background_location: true,
                location_enabled: true,
                location_allowed: true,
            }),
            networks: vec![PhysicalNetwork {
                handle: 987654321,
                transport: PhysicalTransport::Wifi,
                capabilities_fresh: true,
                links_fresh: true,
                blocked: false,
                interface_index: 15,
                addresses: vec![PhysicalAddress {
                    prefix: "10.0.2.16/24".parse().unwrap(),
                    usable: true,
                }],
                routes: vec![
                    route("10.0.2.0/24", RouteKind::Unicast, None),
                    route("0.0.0.0/0", RouteKind::Unicast, Some("10.0.2.2")),
                ],
                ssid: Some(identity()),
            }],
        }
    }

    fn result(
        policy: &LocalNetworkAccess,
        observation: &NetworkObservation,
        destination: &str,
    ) -> Result<NetworkLease, DeliveryRefusal> {
        evaluate(policy, observation, destination.parse().unwrap())
    }

    #[test]
    fn emulator_onlink_peer_gets_a_sequence_bound_lease() {
        let observed = observation();
        let lease = result(&policy(false), &observed, "10.0.2.2").unwrap();
        assert_eq!(lease.destination, "10.0.2.2".parse::<IpAddr>().unwrap());
        assert_eq!(lease.network_handle, observed.networks[0].handle);
        assert_eq!(lease.interface_index, 15);
        assert_eq!(lease.scope_id, 0);
        assert_eq!(lease.rule_ids, vec![Uuid::from_u128(1)]);
        assert!(!lease.needs_wifi_name);
        assert_eq!(lease.sequence, 71);
    }

    #[test]
    fn split_dns_invalid_draft_does_not_disable_existing_local_network_eligibility() {
        let mut configured = policy(true);
        let observed = observation();
        let original = result(&configured, &observed, "10.0.2.2").unwrap();
        configured.split_dns.enabled = true;
        configured.split_dns.suffixes = vec!["*.home".into()];
        assert!(configured.validate().is_err());
        assert_eq!(configured.validate_local_rules(), Ok(()));
        assert_eq!(result(&configured, &observed, "10.0.2.2"), Ok(original));
        configured.rules[0].ssid_ids =
            vec![SsidIdentity::from_bytes(b"other-network".to_vec()).unwrap()];
        assert_eq!(
            result(&configured, &observed, "10.0.2.2"),
            Err(DeliveryRefusal::DifferentWifi)
        );
        configured.enabled = false;
        assert_eq!(
            result(&configured, &observed, "10.0.2.2"),
            Err(DeliveryRefusal::PolicyOff)
        );
    }

    #[test]
    fn invalid_off_nonunicast_missing_permission_and_unmatched_are_refused() {
        let mut configured = policy(false);
        let mut observed = observation();
        configured.enabled = false;
        assert_eq!(
            result(&configured, &observed, "10.0.2.2"),
            Err(DeliveryRefusal::PolicyOff)
        );
        configured.enabled = true;
        // A damaged rule permits nothing.
        let name = std::mem::replace(&mut configured.rules[0].name, "n".repeat(65));
        assert_eq!(
            result(&configured, &observed, "10.0.2.2"),
            Err(DeliveryRefusal::NoMatchingRule)
        );
        configured.rules[0].name = name;
        for ip in [
            "0.0.0.0",
            "127.0.0.1",
            "224.0.0.1",
            "255.255.255.255",
            "::",
            "::1",
            "ff02::1",
        ] {
            assert_eq!(
                result(&configured, &observed, ip),
                Err(DeliveryRefusal::NotUnicast)
            );
        }
        observed.permissions = None;
        assert_eq!(
            result(&configured, &observed, "10.0.2.2"),
            Err(DeliveryRefusal::LocalPermissionMissing)
        );
        observed.permissions = Some(PermissionState::default());
        assert_eq!(
            result(&configured, &observed, "10.0.2.2"),
            Err(DeliveryRefusal::LocalPermissionMissing)
        );
        assert_eq!(
            result(&configured, &observation(), "1.1.1.1"),
            Err(DeliveryRefusal::NoMatchingRule)
        );
        configured.rules[0].enabled = false;
        assert_eq!(
            result(&configured, &observation(), "10.0.2.2"),
            Err(DeliveryRefusal::NoMatchingRule)
        );
    }

    #[test]
    fn plain_routed_private_grant_needs_no_location_or_wifi_transport() {
        let mut observed = observation();
        observed.permissions = Some(PermissionState {
            local_network: true,
            ..Default::default()
        });
        observed.networks[0].transport = PhysicalTransport::Ethernet;
        observed.networks[0].ssid = None;
        let lease = result(&policy(false), &observed, "192.168.3.27").unwrap();
        assert!(!lease.needs_wifi_name);
    }

    #[test]
    fn blocked_and_other_networks_are_skipped_but_stale_details_refuse() {
        for case in 0..6 {
            let mut observed = observation();
            let network = &mut observed.networks[0];
            match case {
                0 => network.capabilities_fresh = false,
                1 => network.links_fresh = false,
                2 => network.handle = 0,
                3 => network.handle = -1,
                4 => network.interface_index = 0,
                _ => network.interface_index = -1,
            }
            assert_eq!(
                result(&policy(false), &observed, "10.0.2.2"),
                Err(DeliveryRefusal::WaitingForNetworkDetails)
            );
            observed.networks[0].blocked = true;
            assert_eq!(
                result(&policy(false), &observed, "10.0.2.2"),
                Err(DeliveryRefusal::NoEligibleNetwork)
            );
            observed.networks[0].blocked = false;
            observed.networks[0].transport = PhysicalTransport::Other;
            assert_eq!(
                result(&policy(false), &observed, "10.0.2.2"),
                Err(DeliveryRefusal::NoEligibleNetwork)
            );
        }
    }

    #[test]
    fn usable_unicast_address_of_the_destination_family_is_required() {
        for prefix in [
            "0.0.0.0/0",
            "127.0.0.1/8",
            "224.0.0.1/4",
            "255.255.255.255/32",
            "fe80::1/64",
        ] {
            let mut observed = observation();
            observed.networks[0].addresses[0].prefix = prefix.parse().unwrap();
            assert_eq!(
                result(&policy(false), &observed, "10.0.2.2"),
                Err(DeliveryRefusal::NoEligibleNetwork)
            );
        }
        let mut observed = observation();
        observed.networks[0].addresses[0].usable = false;
        assert_eq!(
            result(&policy(false), &observed, "10.0.2.2"),
            Err(DeliveryRefusal::NoEligibleNetwork)
        );
        observed.networks[0].addresses.clear();
        assert_eq!(
            result(&policy(false), &observed, "10.0.2.2"),
            Err(DeliveryRefusal::NoEligibleNetwork)
        );
    }

    #[test]
    fn directed_broadcast_refuses_but_point_to_point_and_host_addresses_do_not() {
        let mut observed = observation();
        assert_eq!(
            result(&policy(false), &observed, "10.0.2.255"),
            Err(DeliveryRefusal::DirectedBroadcast)
        );
        observed.networks[0].addresses.push(PhysicalAddress {
            prefix: "192.168.7.9/24".parse().unwrap(),
            usable: false,
        });
        assert_eq!(
            result(&policy(false), &observed, "192.168.7.255"),
            Err(DeliveryRefusal::DirectedBroadcast)
        );
        for prefix in ["10.0.2.254/31", "10.0.2.255/32"] {
            observed.networks[0].addresses[0].prefix = prefix.parse().unwrap();
            assert!(result(&policy(false), &observed, "10.0.2.255").is_ok());
        }
    }

    #[test]
    fn longest_unknown_unreachable_and_throw_routes_never_fall_back_to_default() {
        for (kind, expected) in [
            (RouteKind::Unknown(0), DeliveryRefusal::RouteUnknown),
            (RouteKind::Unreachable, DeliveryRefusal::NoEligibleNetwork),
            (RouteKind::Throw, DeliveryRefusal::NoEligibleNetwork),
        ] {
            let mut observed = observation();
            observed.networks[0]
                .routes
                .push(route("10.0.2.2/32", kind, None));
            assert_eq!(result(&policy(false), &observed, "10.0.2.2"), Err(expected));
        }
        let mut observed = observation();
        observed.networks[0].routes.clear();
        assert_eq!(
            result(&policy(false), &observed, "10.0.2.2"),
            Err(DeliveryRefusal::NoEligibleNetwork)
        );
    }

    #[test]
    fn equal_longest_conflicts_and_wrong_interface_are_not_guessed() {
        let mut observed = observation();
        let original = observed.networks[0].routes[0].clone();
        observed.networks[0].routes.push(original.clone());
        assert!(result(&policy(false), &observed, "10.0.2.2").is_ok());
        observed.networks[0].routes.push(route(
            "10.0.2.0/24",
            RouteKind::Unicast,
            Some("10.0.2.1"),
        ));
        assert_eq!(
            result(&policy(false), &observed, "10.0.2.2"),
            Err(DeliveryRefusal::RouteAmbiguous)
        );
        observed.networks[0].routes = vec![original];
        observed.networks[0].routes[0].interface_index = 16;
        assert_eq!(
            result(&policy(false), &observed, "10.0.2.2"),
            Err(DeliveryRefusal::RouteAmbiguous)
        );
        observed.networks[0]
            .routes
            .push(route("10.0.2.2/32", RouteKind::Unicast, None));
        assert!(result(&policy(false), &observed, "10.0.2.2").is_ok());
    }

    #[test]
    fn malformed_route_prefix_cannot_disappear_behind_a_default_route() {
        let mut observed = observation();
        observed.networks[0].routes[0].destination = None;
        assert_eq!(
            result(&policy(false), &observed, "10.0.2.2"),
            Err(DeliveryRefusal::RouteUnknown)
        );
    }

    #[test]
    fn gateway_must_be_same_family_unicast() {
        for gateway in [
            "::1",
            "fe80::2",
            "0.0.0.0",
            "127.0.0.1",
            "224.0.0.1",
            "255.255.255.255",
        ] {
            let mut observed = observation();
            observed.networks[0].routes =
                vec![route("0.0.0.0/0", RouteKind::Unicast, Some(gateway))];
            assert_eq!(
                result(&policy(false), &observed, "192.168.3.27"),
                Err(DeliveryRefusal::NoEligibleNetwork)
            );
        }
    }

    #[test]
    fn ipv6_link_local_requires_link_local_address_onlink_route_and_scope() {
        let mut observed = observation();
        assert_eq!(
            result(&policy(false), &observed, "fe80::10"),
            Err(DeliveryRefusal::NoEligibleNetwork)
        );
        observed.networks[0].addresses.push(PhysicalAddress {
            prefix: "fe80::100/64".parse().unwrap(),
            usable: true,
        });
        observed.networks[0]
            .routes
            .push(route("fe80::/64", RouteKind::Unicast, None));
        let lease = result(&policy(false), &observed, "fe80::10").unwrap();
        assert_eq!(lease.scope_id, 15);
        observed.networks[0].addresses[1].prefix = "fd42::100/64".parse().unwrap();
        assert_eq!(
            result(&policy(false), &observed, "fe80::10"),
            Err(DeliveryRefusal::NoEligibleNetwork)
        );
        observed.networks[0].addresses[1].prefix = "fe80::100/64".parse().unwrap();
        observed.networks[0].routes[2] = route("::/0", RouteKind::Unicast, None);
        assert_eq!(
            result(&policy(false), &observed, "fe80::10"),
            Err(DeliveryRefusal::NoEligibleNetwork)
        );
        observed.networks[0].routes[2] = route("fe80::/64", RouteKind::Unicast, Some("fe80::2"));
        assert_eq!(
            result(&policy(false), &observed, "fe80::10"),
            Err(DeliveryRefusal::NoEligibleNetwork)
        );
    }

    #[test]
    fn ipv4_link_local_requires_link_local_onlink_delivery_without_scope() {
        let mut observed = observation();
        assert_eq!(
            result(&policy(false), &observed, "169.254.2.10"),
            Err(DeliveryRefusal::NoEligibleNetwork)
        );
        observed.networks[0].addresses.push(PhysicalAddress {
            prefix: "169.254.2.16/16".parse().unwrap(),
            usable: true,
        });
        observed.networks[0]
            .routes
            .push(route("169.254.0.0/16", RouteKind::Unicast, None));
        assert_eq!(
            result(&policy(false), &observed, "169.254.2.10")
                .unwrap()
                .scope_id,
            0
        );
    }

    #[test]
    fn ipv6_global_onlink_and_routed_private_delivery_have_no_scope() {
        let mut observed = observation();
        observed.networks[0].addresses.push(PhysicalAddress {
            prefix: "fd42::100/64".parse().unwrap(),
            usable: true,
        });
        observed.networks[0]
            .routes
            .push(route("fd42::/64", RouteKind::Unicast, None));
        assert_eq!(
            result(&policy(false), &observed, "fd42::10")
                .unwrap()
                .scope_id,
            0
        );
        observed.networks[0]
            .routes
            .push(route("::/0", RouteKind::Unicast, Some("fe80::2")));
        assert_eq!(
            result(&policy(false), &observed, "fd43::10")
                .unwrap()
                .scope_id,
            0
        );
    }

    #[test]
    fn multiple_eligible_duplicate_or_unknown_wifi_networks_remain_ambiguous() {
        let mut observed = observation();
        let mut other = observed.networks[0].clone();
        other.handle += 1;
        observed.networks.push(other);
        assert_eq!(
            result(&policy(false), &observed, "10.0.2.2"),
            Err(DeliveryRefusal::MultipleNetworks)
        );
        observed.networks[1].ssid = None;
        assert_eq!(
            result(&policy(true), &observed, "10.0.2.2"),
            Err(DeliveryRefusal::MultipleNetworks)
        );
        observed.networks[1].handle = observed.networks[0].handle;
        assert_eq!(
            result(&policy(false), &observed, "10.0.2.2"),
            Err(DeliveryRefusal::MultipleNetworks)
        );
    }

    #[test]
    fn unknown_competitor_routes_contribute_ambiguity_in_either_network_order() {
        for kind in [RouteKind::Unknown(0), RouteKind::Unicast] {
            let mut observed = observation();
            let mut other = observed.networks[0].clone();
            other.handle += 1;
            other.routes.push(route("10.0.2.2/32", kind, None));
            if kind == RouteKind::Unicast {
                other.routes.last_mut().unwrap().interface_index = 0;
            }
            observed.networks.push(other);
            assert_eq!(
                result(&policy(false), &observed, "10.0.2.2"),
                Err(DeliveryRefusal::MultipleNetworks)
            );
            observed.networks.reverse();
            assert_eq!(
                result(&policy(false), &observed, "10.0.2.2"),
                Err(DeliveryRefusal::MultipleNetworks)
            );
        }
    }

    #[test]
    fn each_wifi_permission_failure_keeps_announcement_but_refuses_delivery() {
        let configured = policy(true);
        let routes = configured.announced_routes();
        for missing in 0..5 {
            let mut observed = observation();
            let facts = observed.permissions.as_mut().unwrap();
            match missing {
                0 => facts.local_network = false,
                1 => facts.precise_location = false,
                2 => facts.background_location = false,
                3 => facts.location_enabled = false,
                _ => facts.location_allowed = false,
            }
            assert_eq!(
                result(&configured, &observed, "10.0.2.2"),
                Err(if missing == 0 {
                    DeliveryRefusal::LocalPermissionMissing
                } else {
                    DeliveryRefusal::WifiNameUnavailable
                })
            );
            assert_eq!(configured.announced_routes(), routes);
        }
        assert_eq!(
            result(&configured, &NetworkObservation::default(), "10.0.2.2"),
            Err(DeliveryRefusal::LocalPermissionMissing)
        );
        assert_eq!(configured.announced_routes(), routes);
    }

    #[test]
    fn wifi_name_is_exact_unknown_or_different_never_becomes_plain() {
        let configured = policy(true);
        let original = configured.clone();
        let routes = configured.announced_routes();
        let mut observed = observation();
        assert!(
            result(&configured, &observed, "10.0.2.2")
                .unwrap()
                .needs_wifi_name
        );
        observed.networks[0].ssid = None;
        assert_eq!(
            result(&configured, &observed, "10.0.2.2"),
            Err(DeliveryRefusal::WifiNameUnavailable)
        );
        observed.networks[0].ssid =
            Some(SsidIdentity::from_bytes(b"Synthetic-wifi".to_vec()).unwrap());
        assert_eq!(
            result(&configured, &observed, "10.0.2.2"),
            Err(DeliveryRefusal::DifferentWifi)
        );
        observed.networks[0].transport = PhysicalTransport::Ethernet;
        assert_eq!(
            result(&configured, &observed, "10.0.2.2"),
            Err(DeliveryRefusal::NoEligibleNetwork)
        );
        assert_eq!(configured, original);
        assert_eq!(configured.announced_routes(), routes);
    }

    #[test]
    fn union_grants_are_sorted_and_plain_grants_do_not_depend_on_wifi() {
        let mut configured = policy(true);
        let mut plain = configured.rules[0].clone();
        plain.id = Uuid::nil();
        plain.ssid_ids.clear();
        configured.rules.push(plain);
        let lease = result(&configured, &observation(), "10.0.2.2").unwrap();
        assert_eq!(lease.rule_ids, vec![Uuid::nil(), Uuid::from_u128(1)]);
        assert!(!lease.needs_wifi_name);
        configured.rules.reverse();
        assert_eq!(
            result(&configured, &observation(), "10.0.2.2").unwrap(),
            lease
        );
        let mut observed = observation();
        observed.networks[0].ssid = None;
        let plain_only = result(&configured, &observed, "10.0.2.2").unwrap();
        assert_eq!(plain_only.rule_ids, vec![Uuid::nil()]);
        assert!(!plain_only.needs_wifi_name);
    }

    #[test]
    fn revalidation_ignores_only_sequence_and_refuses_changed_grant_fields() {
        let configured = policy(true);
        let observed = observation();
        let lease = result(&configured, &observed, "10.0.2.2").unwrap();
        let mut newer = observed.clone();
        newer.sequence += 1;
        assert!(lease.is_current(&configured, &newer));
        for change in 0..6 {
            let mut newer = observed.clone();
            match change {
                0 => newer.networks[0].handle += 1,
                1 => {
                    newer.networks[0].interface_index += 1;
                    for route in &mut newer.networks[0].routes {
                        route.interface_index += 1;
                    }
                }
                2 => newer.permissions.as_mut().unwrap().local_network = false,
                3 => newer.permissions.as_mut().unwrap().background_location = false,
                4 => newer.networks[0].ssid = None,
                _ => newer.networks[0].blocked = true,
            }
            assert!(!lease.is_current(&configured, &newer));
        }
        let mut changed = configured.clone();
        changed.rules[0].id = Uuid::nil();
        assert!(!lease.is_current(&changed, &observed));
        changed = configured.clone();
        changed.rules[0].ssid_ids.clear();
        assert!(!lease.is_current(&changed, &observed));
        changed = configured.clone();
        changed.rules[0].enabled = false;
        assert!(!lease.is_current(&changed, &observed));
        changed = configured.clone();
        changed.enabled = false;
        assert!(!lease.is_current(&changed, &observed));
        changed = configured.clone();
        changed.rules[0].cidrs = vec!["10.0.3.0/24".parse().unwrap()];
        assert!(!lease.is_current(&changed, &observed));
    }

    #[test]
    fn revalidation_checks_destination_scope_and_rule_set_equality() {
        let configured = policy(false);
        let observed = observation();
        let original = result(&configured, &observed, "10.0.2.2").unwrap();
        for change in 0..3 {
            let mut forged = original.clone();
            match change {
                0 => forged.scope_id = 15,
                1 => forged.rule_ids.clear(),
                _ => forged.needs_wifi_name = true,
            }
            assert!(!forged.is_current(&configured, &observed));
        }
        let mut changed = original;
        changed.destination = "1.1.1.1".parse().unwrap();
        assert!(!changed.is_current(&configured, &observed));
    }

    #[test]
    fn condition_readiness_does_not_authorize_an_unreachable_destination() {
        let configured = policy(false);
        let mut observed = observation();
        observed.networks[0]
            .routes
            .push(route("10.0.2.2/32", RouteKind::Unreachable, None));
        assert_eq!(
            condition_readiness(
                &configured.rules[0],
                &observed.networks,
                observed.permissions.unwrap()
            ),
            Ok(())
        );
        assert_eq!(
            result(&configured, &observed, "10.0.2.2"),
            Err(DeliveryRefusal::NoEligibleNetwork)
        );
    }

    #[test]
    fn lease_refusal_and_route_debug_do_not_expose_addresses_handles_or_names() {
        let lease = result(&policy(true), &observation(), "10.0.2.2").unwrap();
        let debug = format!(
            "{lease:?} {:?} {:?}",
            DeliveryRefusal::RouteUnknown,
            RouteDelivery::Gateway("10.0.2.2".parse().unwrap())
        );
        for secret in ["10.0.2.2", "987654321", "synthetic-wifi", "synthetic-rule"] {
            assert!(!debug.contains(secret));
        }
    }
}
