//! Home policy metadata; WireGuard private material has no settings representation.

use super::{
    LocalBypassRule, SsidIdentity,
    eligibility::{NetworkObservation, PhysicalTransport},
};
use ipnetwork::{IpNetwork, Ipv4Network};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fmt,
    net::{IpAddr, Ipv4Addr},
};
use talpid_types::net::amnezia::AmneziaConfig;
use uuid::Uuid;

#[derive(Clone, Deserialize, Eq, PartialEq, Serialize)]
pub struct HomeTunnel {
    pub id: Uuid,
    pub enabled: bool,
    #[serde(default)]
    pub route_through_mullvad: bool,
    #[serde(default)]
    pub conditions: HomeConditions,
    pub routed_prefixes: Vec<IpNetwork>,
    pub peer_allowed_ips: Vec<IpNetwork>,
    pub addresses: Vec<IpNetwork>,
    pub endpoint_host: String,
    pub endpoint_port: u16,
    pub peer_public_key: [u8; 32],
    pub persistent_keepalive: Option<u16>,
    pub mtu: Option<u16>,
    pub dns_servers: Vec<IpAddr>,
    pub secret_ref: Uuid,
    /// `None` is a plain WireGuard tunnel.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amnezia: Option<HomeAmnezia>,
}

/// The AmneziaWG settings of a tunnel. Its header protection key is stored with the other keys.
///
/// The parameters are text, because one unreadable typed value would reset all settings when
/// they are loaded. Text always loads, and text that cannot be read refuses only the tunnel.
#[derive(Clone, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct HomeAmnezia {
    pub parameters: String,
    /// Whether the stored keys include a header protection key.
    pub header_protection: bool,
}

impl fmt::Debug for HomeAmnezia {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("HomeAmnezia(redacted)")
    }
}

impl HomeAmnezia {
    /// `None` if the settings are those of plain WireGuard.
    pub fn new(config: &AmneziaConfig, header_protection: bool) -> Option<Self> {
        (header_protection || *config != AmneziaConfig::default()).then(|| Self {
            parameters: config.to_text(),
            header_protection,
        })
    }

    /// Read and check the parameters. Defaults are refused too: they would make this a plain
    /// WireGuard tunnel, which is never stored this way.
    pub fn config(&self) -> Result<AmneziaConfig, PolicyError> {
        AmneziaConfig::from_text(&self.parameters)
            .ok()
            .filter(|config| config.validate(self.header_protection).is_ok())
            .filter(|config| *config != AmneziaConfig::default())
            .ok_or(PolicyError::InvalidAmnezia)
    }
}

impl HomeTunnel {
    /// Whether the tunnel has AmneziaWG settings that cannot be used. Only another import helps.
    pub fn amnezia_unusable(&self) -> bool {
        self.amnezia
            .as_ref()
            .is_some_and(|amnezia| amnezia.config().is_err())
    }
}

impl fmt::Debug for HomeTunnel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HomeTunnel")
            .field("enabled", &self.enabled)
            .finish_non_exhaustive()
    }
}

/// Observational only; not a source of route admission.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HomeTunnelStatus {
    pub revision: u64,
    pub state: HomeTunnelState,
    /// Only while the tunnel is not up although it should be.
    pub problem: Option<HomeTunnelProblem>,
    pub network: Option<HomeConditionNetwork>,
}

/// Why the tunnel doesn't connect. Krtek keeps trying meanwhile. Never with a name, an address or
/// a key.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HomeTunnelProblem {
    /// The keys may be there, and can't be read now.
    KeysUnreadable,
    /// The server's name was not found.
    ServerNotFound,
    /// This device has no network.
    NoNetwork,
    /// The server is asked and doesn't answer.
    NoAnswer,
    /// The system refused the interface, the socket, the routes or the firewall rules.
    SystemRefused,
    /// The configuration can't be used, at least not on this network.
    ConfigurationUnusable,
    /// The tunnel goes through Mullvad, which is not connected.
    MullvadNotConnected,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub enum HomeTunnelState {
    #[default]
    Inactive,
    Connecting,
    Connected {
        last_handshake_unix_seconds: i64,
    },
    CredentialsUnavailable,
    CarrierFailed,
    WaitingForMullvad,
    WaitingForNetwork,
    PausedByCondition {
        reason: HomePauseReason,
    },
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HomeConditionMode {
    #[default]
    PauseOnMatch,
    ConnectOnlyOnMatch,
}

pub const MAX_CONDITION_GROUPS: usize = 32;

/// The networks that the tunnel looks at. One group is enough.
#[derive(Clone, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(from = "StoredConditions", into = "StoredConditions")]
pub struct HomeConditions {
    pub enabled: bool,
    pub mode: HomeConditionMode,
    pub groups: Vec<HomeConditionGroup>,
}

/// All parts have to match.
#[derive(Clone, Deserialize, Eq, Hash, PartialEq, Serialize)]
pub struct HomeConditionGroup {
    pub network: GroupNetwork,
    /// The range that the address of this machine is in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cidr: Option<Ipv4Network>,
}

#[derive(Clone, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GroupNetwork {
    /// Says nothing without a range.
    Any,
    AnyWifi,
    Wifi(SsidIdentity),
    Ethernet,
}

/// The conditions as they were before there were groups. One name or one range is enough.
#[derive(Clone, Default, Eq, PartialEq)]
pub struct OldConditions {
    pub ssids: Vec<SsidIdentity>,
    pub cidrs: Vec<Ipv4Network>,
}

/// In the settings file. Older versions read the old form, and drop the groups when they save.
/// `None`: the old form says it all.
#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
struct StoredConditions {
    enabled: bool,
    mode: HomeConditionMode,
    ssids: Vec<SsidIdentity>,
    cidrs: Vec<Ipv4Network>,
    #[serde(skip_serializing_if = "Option::is_none")]
    groups: Option<Vec<HomeConditionGroup>>,
}

impl From<StoredConditions> for HomeConditions {
    fn from(stored: StoredConditions) -> Self {
        let StoredConditions {
            enabled,
            mode,
            ssids,
            cidrs,
            groups,
        } = stored;
        Self {
            enabled,
            mode,
            groups: groups.unwrap_or_else(|| OldConditions { ssids, cidrs }.groups()),
        }
    }
}

impl From<HomeConditions> for StoredConditions {
    fn from(conditions: HomeConditions) -> Self {
        let old = conditions.old_form();
        let is_same = old.clone().groups() == conditions.groups;
        let OldConditions { ssids, cidrs } = old;
        Self {
            enabled: conditions.enabled,
            mode: conditions.mode,
            ssids,
            cidrs,
            groups: (!is_same).then_some(conditions.groups),
        }
    }
}

impl OldConditions {
    /// Exactly the same conditions.
    pub fn groups(self) -> Vec<HomeConditionGroup> {
        let names = self.ssids.into_iter().map(|ssid| HomeConditionGroup {
            network: GroupNetwork::Wifi(ssid),
            cidr: None,
        });
        let ranges = self.cidrs.into_iter().map(|cidr| HomeConditionGroup {
            network: GroupNetwork::Any,
            cidr: Some(cidr),
        });
        names.chain(ranges).collect()
    }

    fn add(&mut self, other: Self) {
        for ssid in other.ssids {
            if !self.ssids.contains(&ssid) {
                self.ssids.push(ssid);
            }
        }
        for cidr in other.cidrs {
            if !self.cidrs.contains(&cidr) {
                self.cidrs.push(cidr);
            }
        }
    }
}

impl fmt::Debug for HomeConditions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HomeConditions")
            .field("enabled", &self.enabled)
            .field("mode", &self.mode)
            .finish_non_exhaustive()
    }
}

impl fmt::Debug for HomeConditionGroup {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("HomeConditionGroup(redacted)")
    }
}

impl HomeConditionGroup {
    fn valid(&self) -> bool {
        let is_canonical = |cidr: Ipv4Network| cidr.ip() == cidr.network();
        match self.cidr {
            Some(cidr) => is_canonical(cidr),
            None => self.network != GroupNetwork::Any,
        }
    }

    fn matches(&self, network: &HomeConditionNetwork) -> bool {
        let is_network = match &self.network {
            GroupNetwork::Any => true,
            GroupNetwork::AnyWifi => network.transport == HomeConditionTransport::Wifi,
            GroupNetwork::Wifi(ssid) => network.ssid.as_ref() == Some(ssid),
            GroupNetwork::Ethernet => network.transport == HomeConditionTransport::Ethernet,
        };
        is_network && self.has_range_of(network)
    }

    fn has_range_of(&self, network: &HomeConditionNetwork) -> bool {
        self.cidr.is_none_or(|cidr| {
            let mut addresses = network.addresses.iter();
            addresses.any(|address| cidr.contains(address.ip()))
        })
    }

    /// Which of several matching groups is named. The higher one.
    fn closeness(&self) -> (u8, u8) {
        let network = match self.network {
            GroupNetwork::Any => 0,
            GroupNetwork::AnyWifi | GroupNetwork::Ethernet => 1,
            GroupNetwork::Wifi(_) => 2,
        };
        (network, self.cidr.map_or(0, |cidr| cidr.prefix()))
    }

    /// The narrowest old form that matches wherever this group does, on every network where this
    /// machine has an IPv4 address. The old form has no words for any others but a Wi-Fi name.
    fn wider_old_form(&self) -> OldConditions {
        let everywhere = Ipv4Network::new(Ipv4Addr::UNSPECIFIED, 0).ok();
        match &self.network {
            GroupNetwork::Wifi(ssid) => OldConditions {
                ssids: vec![ssid.clone()],
                cidrs: vec![],
            },
            _ => OldConditions {
                ssids: vec![],
                cidrs: self.cidr.or(everywhere).into_iter().collect(),
            },
        }
    }

    /// The old form of exactly this group.
    fn same_old_form(&self) -> Option<OldConditions> {
        match (&self.network, self.cidr) {
            (GroupNetwork::Wifi(_), None) | (GroupNetwork::Any, Some(_)) => {
                Some(self.wider_old_form())
            }
            _ => None,
        }
    }
}

impl HomeConditions {
    fn valid(&self) -> bool {
        (!self.enabled || !self.groups.is_empty())
            && self.groups.iter().all(HomeConditionGroup::valid)
            && self.groups.iter().collect::<HashSet<_>>().len() == self.groups.len()
    }

    /// The closest old form, for older versions and clients. With it, the tunnel is paused at least
    /// where the groups pause it. So a group that the old form can't express counts on more networks
    /// if it pauses the tunnel, and on none if it lets it connect.
    ///
    /// There is one exception: "Ethernet" or "any Wi-Fi" without a range, on a network that gives this
    /// machine no IPv4 address. An older version connects the tunnel there. It never sends the ranges
    /// directly, so nothing gets out.
    pub fn old_form(&self) -> OldConditions {
        let mut old = OldConditions::default();
        for group in &self.groups {
            match self.mode {
                HomeConditionMode::PauseOnMatch => old.add(group.wider_old_form()),
                HomeConditionMode::ConnectOnlyOnMatch => {
                    old.add(group.same_old_form().unwrap_or_default());
                }
            }
        }
        if old == OldConditions::default() && !self.groups.is_empty() {
            // No machine has this address. Without any entry, the old form would not be valid.
            old.cidrs
                .extend(Ipv4Network::new(Ipv4Addr::UNSPECIFIED, 32).ok());
        }
        old
    }

    /// The group that names the network best, of those that match it.
    fn matching_group(&self, network: &HomeConditionNetwork) -> Option<&HomeConditionGroup> {
        let matching = self.groups.iter().filter(|group| group.matches(network));
        // The first one of those that are equally close.
        matching.rev().max_by_key(|group| group.closeness())
    }

    /// Whether the name of a Wi-Fi network can make a difference.
    pub fn looks_at_names(&self) -> bool {
        let mut groups = self.groups.iter();
        groups.any(|group| matches!(group.network, GroupNetwork::Wifi(_)))
    }

    /// Whether a group would match if the name of this Wi-Fi network were known.
    fn needs_name_of(&self, network: &HomeConditionNetwork) -> bool {
        let is_unnamed =
            network.transport == HomeConditionTransport::Wifi && network.ssid.is_none();
        let asks_for_name = |group: &HomeConditionGroup| {
            matches!(group.network, GroupNetwork::Wifi(_)) && group.has_range_of(network)
        };
        is_unnamed && self.groups.iter().any(asks_for_name)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HomeConditionTransport {
    Wifi,
    Ethernet,
    Cellular,
    Other,
}

#[derive(Clone, Eq, PartialEq)]
pub struct HomeConditionNetwork {
    pub transport: HomeConditionTransport,
    pub ssid: Option<SsidIdentity>,
    /// Assigned IPv4 addresses, preserving their actual, potentially non-canonical prefix.
    pub addresses: Vec<Ipv4Network>,
}

impl fmt::Debug for HomeConditionNetwork {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HomeConditionNetwork")
            .field("transport", &self.transport)
            .finish_non_exhaustive()
    }
}

impl HomeConditionNetwork {
    pub fn from_observation(observation: &NetworkObservation) -> Option<Self> {
        let selected = observation.selected_home.as_ref()?;
        let transport = selected.transport;
        let ssid = if transport == HomeConditionTransport::Wifi
            && observation
                .permissions
                .is_some_and(|permissions| permissions.ssid_readiness().is_ok())
        {
            observation
                .networks
                .iter()
                .find(|network| {
                    network.handle == selected.handle
                        && network.transport == PhysicalTransport::Wifi
                        && network.capabilities_fresh
                        && network.links_fresh
                        && !network.blocked
                })
                .and_then(|network| network.ssid.clone())
        } else {
            None
        };
        let addresses = if matches!(
            transport,
            HomeConditionTransport::Wifi | HomeConditionTransport::Ethernet
        ) {
            selected
                .addresses
                .iter()
                .filter_map(|address| {
                    let IpNetwork::V4(network) = *address else {
                        return None;
                    };
                    let ip = network.ip();
                    if ip.is_loopback()
                        || ip.is_link_local()
                        || ip.is_unspecified()
                        || ip.is_multicast()
                        || ip == Ipv4Addr::BROADCAST
                    {
                        return None;
                    }
                    Some(network)
                })
                .collect()
        } else {
            Vec::new()
        };
        Some(Self {
            transport,
            ssid,
            addresses,
        })
    }
}

#[derive(Clone, Eq, PartialEq)]
pub enum HomePauseReason {
    MatchingGroup(HomeConditionGroup),
    NoMatch,
    Unknown,
}

impl fmt::Debug for HomePauseReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::MatchingGroup(_) => "MatchingGroup(redacted)",
            Self::NoMatch => "NoMatch",
            Self::Unknown => "Unknown",
        })
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub enum HomeConditionDecision {
    #[default]
    Allow,
    Pause(HomePauseReason),
    WaitForNetwork,
}

/// Where this machine is, as far as the conditions of the tunnel can tell.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub enum HomePresence {
    /// On the network of the tunnel's ranges, because one of the groups that pause it matches.
    AtHome {
        /// The network that matches.
        network_handle: i64,
        group: HomeConditionGroup,
    },
    /// There are groups that would say so, and none matches.
    Elsewhere,
    /// Nobody can tell. Also with "connect only on these networks": not being on one of them doesn't
    /// say that this is home.
    #[default]
    Unknown,
}

/// The one look at the conditions and the network. What the tunnel does and where its ranges go both
/// follow from it.
enum Look<'a> {
    TurnedOff,
    NoNetwork,
    Matches {
        network_handle: i64,
        group: &'a HomeConditionGroup,
    },
    NoMatch {
        is_name_missing: bool,
    },
}

impl HomeConditions {
    fn look(&self, observation: Option<&NetworkObservation>) -> Look<'_> {
        if !self.enabled {
            return Look::TurnedOff;
        }
        let selected = observation.and_then(|seen| seen.selected_home.as_ref());
        let network = observation.and_then(HomeConditionNetwork::from_observation);
        let Some((selected, network)) = selected.zip(network) else {
            return Look::NoNetwork;
        };
        match self.matching_group(&network) {
            Some(group) => Look::Matches {
                network_handle: selected.handle,
                group,
            },
            None => Look::NoMatch {
                is_name_missing: self.needs_name_of(&network),
            },
        }
    }
}

pub fn evaluate_home_conditions(
    conditions: &HomeConditions,
    observation: Option<&NetworkObservation>,
) -> HomeConditionDecision {
    use HomeConditionDecision::*;
    use HomeConditionMode::*;
    match (conditions.look(observation), conditions.mode) {
        (Look::NoNetwork, _) => WaitForNetwork,
        (Look::Matches { group, .. }, PauseOnMatch) => {
            Pause(HomePauseReason::MatchingGroup(group.clone()))
        }
        (Look::NoMatch { is_name_missing }, ConnectOnlyOnMatch) => Pause(match is_name_missing {
            true => HomePauseReason::Unknown,
            false => HomePauseReason::NoMatch,
        }),
        (Look::TurnedOff | Look::Matches { .. } | Look::NoMatch { .. }, _) => Allow,
    }
}

/// Doesn't depend on whether the tunnel is on.
pub fn home_presence(
    conditions: &HomeConditions,
    observation: Option<&NetworkObservation>,
) -> HomePresence {
    if conditions.mode != HomeConditionMode::PauseOnMatch {
        return HomePresence::Unknown;
    }
    match conditions.look(observation) {
        Look::Matches {
            network_handle,
            group,
        } => HomePresence::AtHome {
            network_handle,
            group: group.clone(),
        },
        Look::NoMatch {
            is_name_missing: false,
        } => HomePresence::Elsewhere,
        Look::NoMatch {
            is_name_missing: true,
        }
        | Look::NoNetwork
        | Look::TurnedOff => HomePresence::Unknown,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum PolicyError {
    #[error("only one Home tunnel is supported")]
    TooManyTunnels,
    #[error("Home route must be canonical and must not be a default route")]
    InvalidRoute,
    #[error("Local and Home have an equal routed prefix")]
    LocalCollision,
    #[error("Home credentials must be changed through the credential owner")]
    CredentialOwnerRequired,
    #[error("Home tunnel conditions must be valid, unique and nonempty when enabled")]
    InvalidConditions,
    #[error("Home AmneziaWG settings are invalid")]
    InvalidAmnezia,
}

pub(super) fn validate(
    tunnels: &[HomeTunnel],
    rules: &[LocalBypassRule],
) -> Result<(), PolicyError> {
    if tunnels.len() > 1 {
        return Err(PolicyError::TooManyTunnels);
    }
    for tunnel in tunnels {
        if !tunnel.conditions.valid() {
            return Err(PolicyError::InvalidConditions);
        }
        if let Some(amnezia) = &tunnel.amnezia {
            amnezia.config()?;
        }
        validate_routes(tunnel, rules)?;
    }
    Ok(())
}

fn validate_routes(tunnel: &HomeTunnel, rules: &[LocalBypassRule]) -> Result<(), PolicyError> {
    let fault = route_faults(tunnel, rules).next();
    fault.map_or(Ok(()), |(_, fault)| Err(fault))
}

/// Each range that the tunnel can't have. One can have both faults, so that each can be put right
/// alone.
fn route_faults(
    tunnel: &HomeTunnel,
    rules: &[LocalBypassRule],
) -> impl Iterator<Item = (IpNetwork, PolicyError)> {
    tunnel.routed_prefixes.iter().flat_map(|route| {
        let mut local = rules.iter().flat_map(|rule| &rule.cidrs);
        // The range is reserved, also if it isn't written properly.
        let range = super::canonical(*route);
        let is_invalid = range != *route || route.prefix() == 0;
        let is_local = local.any(|local| local.network() == range);
        let invalid = is_invalid.then_some((*route, PolicyError::InvalidRoute));
        let collision = is_local.then_some((*route, PolicyError::LocalCollision));
        invalid.into_iter().chain(collision)
    })
}

type Tunnels<'a> = (&'a [HomeTunnel], &'a [LocalBypassRule]);

/// Validate tunnels that would replace `saved`. A damaged part of one can stay as it is, so that
/// everything else can still be changed, but the tunnel can't be turned on with it.
pub(super) fn validate_replacement(
    next: Tunnels<'_>,
    saved: Tunnels<'_>,
) -> Result<(), PolicyError> {
    if next.0.len() > saved.0.len().max(1) {
        return Err(PolicyError::TooManyTunnels);
    }
    for tunnel in next.0 {
        let is_old = |old: &&HomeTunnel| old.id == tunnel.id && (old.enabled || !tunnel.enabled);
        let old = saved.0.iter().find(is_old);
        let keeps = |is_same: fn(&HomeTunnel, &HomeTunnel) -> bool| {
            old.is_some_and(|old| is_same(old, tunnel))
        };
        // Saved ones can be more, from before there was a limit. They still work.
        let conditions = &tunnel.conditions;
        let is_valid = conditions.valid() && conditions.groups.len() <= MAX_CONDITION_GROUPS;
        if !is_valid && !keeps(|old, new| old.conditions == new.conditions) {
            return Err(PolicyError::InvalidConditions);
        }
        if tunnel.amnezia_unusable() && !keeps(|old, new| old.amnezia == new.amnezia) {
            return Err(PolicyError::InvalidAmnezia);
        }
        let old: Vec<_> = old.map_or(vec![], |old| route_faults(old, saved.1).collect());
        if let Some((_, fault)) = route_faults(tunnel, next.1).find(|fault| !old.contains(fault)) {
            return Err(fault);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::local_network_access::LocalNetworkAccess;
    use crate::settings::local_network_access::eligibility::{
        PermissionState, PhysicalNetwork, SelectedNetwork,
    };

    fn profile() -> HomeTunnel {
        HomeTunnel {
            id: Uuid::new_v4(),
            enabled: false,
            route_through_mullvad: false,
            conditions: HomeConditions::default(),
            routed_prefixes: vec!["fd00:1234::/64".parse().unwrap()],
            peer_allowed_ips: vec!["0.0.0.0/0".parse().unwrap()],
            addresses: vec!["10.0.0.2/24".parse().unwrap()],
            endpoint_host: "home.example".into(),
            endpoint_port: 51820,
            peer_public_key: [0; 32],
            persistent_keepalive: Some(25),
            mtu: None,
            dns_servers: vec![],
            secret_ref: Uuid::new_v4(),
            amnezia: None,
        }
    }

    #[test]
    fn a_damaged_range_hides_no_new_collision() {
        let rule = |cidr: &str| LocalBypassRule {
            id: Uuid::new_v4(),
            name: "Local".into(),
            enabled: false,
            cidrs: vec![cidr.parse().unwrap()],
            ssid_ids: vec![],
        };
        for damaged in ["10.1.2.3/16", "10.7.0.0/16"] {
            let mut tunnel = profile();
            tunnel.routed_prefixes =
                vec![damaged.parse().unwrap(), "192.168.50.0/24".parse().unwrap()];
            let saved = LocalNetworkAccess {
                rules: vec![rule("10.7.0.0/16")],
                home_tunnels: vec![tunnel],
                ..Default::default()
            };
            assert!(saved.validate().is_err());
            let mut next = saved.clone();
            next.rules.push(rule("192.168.60.0/24"));
            assert_eq!(next.validate_replacement(&saved), Ok(()), "{damaged}");
            for new in ["192.168.50.0/24", "10.1.0.0/16"] {
                let mut next = next.clone();
                next.rules.push(rule(new));
                let is_collision = new != "10.1.0.0/16" || damaged == "10.1.2.3/16";
                let refused = Err(PolicyError::LocalCollision.into());
                assert_eq!(
                    next.validate_replacement(&saved),
                    if is_collision { refused } else { Ok(()) },
                    "{damaged} {new}"
                );
            }
        }
    }

    #[test]
    fn a_collision_can_be_removed_although_the_range_stays_damaged() {
        let mut tunnel = profile();
        tunnel.routed_prefixes = vec!["10.1.2.3/16".parse().unwrap()];
        let saved = LocalNetworkAccess {
            rules: vec![LocalBypassRule {
                id: Uuid::new_v4(),
                name: "Local".into(),
                enabled: true,
                cidrs: vec!["10.1.0.0/16".parse().unwrap()],
                ssid_ids: vec![],
            }],
            home_tunnels: vec![tunnel],
            ..Default::default()
        };
        let mut next = saved.clone();
        next.rules.clear();
        assert_eq!(next.validate_replacement(&saved), Ok(()));
        // Neither do other ranges have to wait for it.
        let mut wider = saved.clone();
        let other = "192.168.60.0/24".parse().unwrap();
        wider.home_tunnels[0].routed_prefixes.push(other);
        assert_eq!(wider.validate_replacement(&saved), Ok(()));
        assert_eq!(saved.validate_replacement(&wider), Ok(()));
        wider.home_tunnels[0].routed_prefixes[1] = "0.0.0.0/0".parse().unwrap();
        assert_eq!(
            wider.validate_replacement(&saved),
            Err(PolicyError::InvalidRoute.into())
        );
        // And the other way round it is new.
        assert_eq!(
            saved.validate_replacement(&next),
            Err(PolicyError::LocalCollision.into())
        );
    }

    #[test]
    fn legacy_empty_and_stable_disk_identity() {
        let mut policy: LocalNetworkAccess = serde_json::from_str("{}").unwrap();
        assert_eq!(policy, LocalNetworkAccess::default());
        policy.home_tunnels.push(profile());
        assert!(policy.validate().is_ok());
        let bytes = serde_json::to_vec(&policy).unwrap();
        assert_eq!(
            serde_json::from_slice::<LocalNetworkAccess>(&bytes).unwrap(),
            policy
        );
        assert!(!format!("{:?}", policy.home_tunnels[0]).contains("home.example"));
    }

    #[test]
    fn legacy_home_profiles_default_to_direct_and_nested_mode_round_trips() {
        let mut stored = serde_json::to_value(profile()).unwrap();
        stored
            .as_object_mut()
            .unwrap()
            .remove("route_through_mullvad");
        stored.as_object_mut().unwrap().remove("conditions");
        let mut profile = serde_json::from_value::<HomeTunnel>(stored).unwrap();
        assert!(!profile.route_through_mullvad);
        assert_eq!(profile.conditions, HomeConditions::default());
        profile.route_through_mullvad = true;
        profile.conditions = configured_conditions();
        let stored = serde_json::to_value(&profile).unwrap();
        assert_eq!(
            serde_json::from_value::<HomeTunnel>(stored).unwrap(),
            profile
        );
    }

    fn amnezia() -> HomeAmnezia {
        HomeAmnezia {
            parameters: "Jc = 4\nJmin = 10\nJmax = 50\nS1 = 15\n".into(),
            header_protection: false,
        }
    }

    #[test]
    fn plain_profiles_store_nothing_new_and_amnezia_settings_round_trip() {
        let mut profile = profile();
        let plain = serde_json::to_value(&profile).unwrap();
        assert!(plain.get("amnezia").is_none());
        assert_eq!(
            serde_json::from_value::<HomeTunnel>(plain).unwrap(),
            profile
        );
        profile.amnezia = Some(amnezia());
        assert!(!profile.amnezia_unusable());
        let stored = serde_json::to_value(&profile).unwrap();
        assert_eq!(
            serde_json::from_value::<HomeTunnel>(stored).unwrap(),
            profile
        );
    }

    #[test]
    fn amnezia_settings_keep_the_exact_config_and_plain_ones_are_none() {
        let config = amnezia().config().unwrap();
        assert_eq!(HomeAmnezia::new(&config, false), Some(amnezia()));
        assert_eq!(HomeAmnezia::new(&AmneziaConfig::default(), false), None);
        // A header key alone is never dropped, even though it needs padding to be valid.
        let key_only = HomeAmnezia::new(&AmneziaConfig::default(), true).unwrap();
        assert!(key_only.header_protection);
        assert_eq!(key_only.config().err(), Some(PolicyError::InvalidAmnezia));
    }

    #[test]
    fn unreadable_amnezia_settings_refuse_the_tunnel_without_showing_values() {
        let with_key = HomeAmnezia {
            header_protection: true,
            ..amnezia()
        };
        let text = |parameters: &str| HomeAmnezia {
            parameters: parameters.into(),
            header_protection: false,
        };
        for refused in [
            text(""),
            text("H1 = 1\n"),
            text("Jc = 4711x\n"),
            text("Later = 4711\n"),
            text("Jmin = 4711\n"),
            with_key,
        ] {
            let mut policy = LocalNetworkAccess {
                home_tunnels: vec![profile()],
                ..LocalNetworkAccess::default()
            };
            assert_eq!(policy.validate(), Ok(()));
            assert!(!policy.home_tunnels[0].amnezia_unusable());
            policy.home_tunnels[0].amnezia = Some(refused);
            assert!(policy.home_tunnels[0].amnezia_unusable());
            let error = policy.validate().unwrap_err();
            assert_eq!(error, PolicyError::InvalidAmnezia.into());
            assert_eq!(policy.validate_local_rules(), Ok(()));
            let shown = format!("{error} {error:?} {:?}", policy.home_tunnels[0].amnezia);
            assert!(!shown.contains("4711"));
        }
        assert_eq!(format!("{:?}", amnezia()), "HomeAmnezia(redacted)");
    }

    #[test]
    fn a_replacement_may_keep_unreadable_amnezia_settings_but_not_turn_them_on() {
        let policy = |enabled, parameters: &str| {
            let mut tunnel = profile();
            tunnel.id = Uuid::nil();
            tunnel.enabled = enabled;
            tunnel.amnezia = Some(HomeAmnezia {
                parameters: parameters.into(),
                header_protection: false,
            });
            LocalNetworkAccess {
                home_tunnels: vec![tunnel],
                ..LocalNetworkAccess::default()
            }
        };
        let on = policy(true, "Later = 1\n");
        let off = policy(false, "Later = 1\n");
        for saved in [&on, &off] {
            assert_eq!(off.validate_replacement(saved), Ok(()));
            assert_eq!(off.clone().normalize_replacement(saved), Ok(()));
        }
        assert_eq!(off.validate(), Err(PolicyError::InvalidAmnezia.into()));

        let mut other_tunnel = off.clone();
        other_tunnel.home_tunnels[0].id = Uuid::from_u128(1);
        let mut other_flag = off.clone();
        other_flag.home_tunnels[0]
            .amnezia
            .as_mut()
            .unwrap()
            .header_protection = true;
        for refused in [on, policy(false, "Later = 2\n"), other_tunnel, other_flag] {
            let expected = Err(PolicyError::InvalidAmnezia.into());
            assert_eq!(refused.validate_replacement(&off), expected);
            assert_eq!(refused.clone().normalize_replacement(&off), expected);
        }
        let none = LocalNetworkAccess::default();
        assert_eq!(
            off.validate_replacement(&none),
            Err(PolicyError::InvalidAmnezia.into())
        );

        // The routes are checked after the AmneziaWG settings.
        let mut second_fault = off.clone();
        second_fault.home_tunnels[0].routed_prefixes = vec!["::/0".parse().unwrap()];
        assert_eq!(
            second_fault.validate_replacement(&off),
            Err(PolicyError::InvalidRoute.into())
        );
        assert_eq!(second_fault.validate_replacement(&second_fault), Ok(()));
        // One after the other can be put right.
        let mut repaired = second_fault.clone();
        repaired.home_tunnels[0].amnezia = None;
        assert_eq!(repaired.validate_replacement(&second_fault), Ok(()));
        repaired.home_tunnels[0].enabled = true;
        assert_eq!(
            repaired.validate_replacement(&second_fault),
            Err(PolicyError::InvalidRoute.into())
        );
        // Readable settings need no exception and get none.
        let readable = policy(true, "S1 = 15\n");
        assert_eq!(readable.validate_replacement(&off), Ok(()));
    }

    fn configured_conditions() -> HomeConditions {
        HomeConditions {
            enabled: true,
            mode: HomeConditionMode::PauseOnMatch,
            groups: vec![
                group(wifi(" Home Wi-Fi "), None),
                group(GroupNetwork::Any, Some("10.0.0.0/8")),
                group(GroupNetwork::Any, Some("10.4.200.0/24")),
            ],
        }
    }

    fn wifi(name: &str) -> GroupNetwork {
        GroupNetwork::Wifi(SsidIdentity::from_bytes(name.as_bytes().to_vec()).unwrap())
    }

    fn group(network: GroupNetwork, cidr: Option<&str>) -> HomeConditionGroup {
        HomeConditionGroup {
            network,
            cidr: cidr.map(|cidr| cidr.parse().unwrap()),
        }
    }

    fn local_wifi(handle: i64, ssid: &str) -> PhysicalNetwork {
        PhysicalNetwork {
            handle,
            transport: PhysicalTransport::Wifi,
            capabilities_fresh: true,
            links_fresh: true,
            blocked: false,
            interface_index: 1,
            addresses: vec![],
            routes: vec![],
            ssid: SsidIdentity::from_bytes(ssid.as_bytes().to_vec()),
        }
    }

    fn wifi_observation() -> NetworkObservation {
        NetworkObservation {
            permissions: Some(PermissionState {
                precise_location: true,
                background_location: true,
                location_enabled: true,
                location_allowed: true,
                ..Default::default()
            }),
            networks: vec![local_wifi(7, " Home Wi-Fi "), local_wifi(9, " Home Wi-Fi ")],
            selected_home: Some(SelectedNetwork {
                handle: 7,
                transport: HomeConditionTransport::Wifi,
                addresses: vec!["10.4.200.42/24".parse().unwrap()],
            }),
            ..Default::default()
        }
    }

    #[test]
    fn condition_truth_table_only_uses_the_selected_underlay() {
        use HomeConditionDecision::*;
        use HomePauseReason::*;

        let mut matched = wifi_observation();
        let mut different = matched.clone();
        different.networks[0] = local_wifi(7, " home wi-fi ");
        different.selected_home.as_mut().unwrap().addresses.clear();
        let mut unknown = different.clone();
        unknown.permissions = None;
        let mut cellular = matched.clone();
        cellular.selected_home.as_mut().unwrap().transport = HomeConditionTransport::Cellular;
        let mut offline = matched.clone();
        offline.selected_home = None;
        let mut conditions = configured_conditions();
        assert_eq!(
            evaluate_home_conditions(&conditions, Some(&matched)),
            Pause(MatchingGroup(conditions.groups[0].clone()))
        );
        matched.permissions = None;
        assert_eq!(
            evaluate_home_conditions(&conditions, Some(&matched)),
            Pause(MatchingGroup(conditions.groups[2].clone()))
        );
        for observation in [&different, &unknown, &cellular] {
            assert_eq!(
                evaluate_home_conditions(&conditions, Some(observation)),
                Allow
            );
        }
        assert_eq!(
            evaluate_home_conditions(&conditions, Some(&offline)),
            WaitForNetwork
        );

        conditions.mode = HomeConditionMode::ConnectOnlyOnMatch;
        assert_eq!(evaluate_home_conditions(&conditions, Some(&matched)), Allow);
        assert_eq!(
            evaluate_home_conditions(&conditions, Some(&different)),
            Pause(NoMatch)
        );
        assert_eq!(
            evaluate_home_conditions(&conditions, Some(&unknown)),
            Pause(Unknown)
        );
        assert_eq!(
            evaluate_home_conditions(&conditions, Some(&cellular)),
            Pause(NoMatch)
        );
        assert_eq!(evaluate_home_conditions(&conditions, None), WaitForNetwork);

        conditions.enabled = false;
        assert_eq!(evaluate_home_conditions(&conditions, None), Allow);
    }

    #[test]
    fn home_is_where_a_group_pauses_the_tunnel_and_nowhere_else() {
        let at_home = wifi_observation();
        let mut elsewhere = at_home.clone();
        elsewhere.networks[0] = local_wifi(7, "cafe");
        elsewhere.selected_home.as_mut().unwrap().addresses.clear();
        let mut unnamed = elsewhere.clone();
        unnamed.networks[0].ssid = None;
        let mut offline = at_home.clone();
        offline.selected_home = None;

        let mut conditions = configured_conditions();
        let home = HomePresence::AtHome {
            network_handle: 7,
            group: conditions.groups[0].clone(),
        };
        for (seen, expected) in [
            (Some(&at_home), home),
            (Some(&elsewhere), HomePresence::Elsewhere),
            (Some(&unnamed), HomePresence::Unknown),
            (Some(&offline), HomePresence::Unknown),
            (None, HomePresence::Unknown),
        ] {
            let presence = home_presence(&conditions, seen);
            assert_eq!(presence, expected);
            let is_paused = matches!(
                evaluate_home_conditions(&conditions, seen),
                HomeConditionDecision::Pause(_)
            );
            assert_eq!(is_paused, matches!(presence, HomePresence::AtHome { .. }));
        }
        conditions.mode = HomeConditionMode::ConnectOnlyOnMatch;
        for seen in [&at_home, &elsewhere] {
            let presence = home_presence(&conditions, Some(seen));
            assert_eq!(presence, HomePresence::Unknown);
        }
        conditions.mode = HomeConditionMode::PauseOnMatch;
        conditions.enabled = false;
        let presence = home_presence(&conditions, Some(&at_home));
        assert_eq!(presence, HomePresence::Unknown);
    }

    #[test]
    fn selected_ethernet_matches_ipv4_and_ignores_unusable_address_types() {
        let mut observation = wifi_observation();
        let selected = observation.selected_home.as_mut().unwrap();
        selected.transport = HomeConditionTransport::Ethernet;
        selected.addresses.extend(
            ["169.254.1.1/24", "127.0.0.1/24", "fd00::1/24"]
                .map(|address| address.parse::<IpNetwork>().unwrap()),
        );
        let network = HomeConditionNetwork::from_observation(&observation).unwrap();
        assert_eq!(network.transport, HomeConditionTransport::Ethernet);
        assert_eq!(network.ssid, None);
        assert_eq!(network.addresses, vec!["10.4.200.42/24".parse().unwrap()]);
        let conditions = configured_conditions();
        assert_eq!(
            evaluate_home_conditions(&conditions, Some(&observation)),
            HomeConditionDecision::Pause(HomePauseReason::MatchingGroup(
                conditions.groups[2].clone()
            )),
        );
    }

    #[test]
    fn condition_policy_validation_preserves_disabled_drafts() {
        let mut conditions = configured_conditions();
        assert!(conditions.valid());
        conditions.groups.push(conditions.groups[1].clone());
        assert!(!conditions.valid(), "two equal groups");
        for wrong in [
            group(GroupNetwork::Any, None),
            group(GroupNetwork::Any, Some("10.4.200.42/24")),
            group(GroupNetwork::Ethernet, Some("10.4.200.42/24")),
        ] {
            conditions.groups = vec![wrong];
            assert!(!conditions.valid());
        }
        conditions.groups.clear();
        assert!(!conditions.valid());
        conditions.enabled = false;
        assert!(conditions.valid());
    }

    /// The user's own case: one name and one range were two reasons, and can now be one.
    #[test]
    fn all_parts_of_a_group_have_to_match_and_one_group_is_enough() {
        let on = |transport, ssid: Option<&str>, address: &str| HomeConditionNetwork {
            transport,
            ssid: ssid.and_then(|name| SsidIdentity::from_bytes(name.into())),
            addresses: vec![address.parse().unwrap()],
        };
        use HomeConditionTransport::{Cellular, Ethernet, Other, Wifi};
        let networks = [
            on(Wifi, Some("alpine"), "10.4.10.104/24"),
            on(Wifi, Some("alpine"), "192.168.1.5/24"),
            on(Wifi, None, "10.4.10.104/24"),
            on(Ethernet, None, "10.4.10.104/24"),
            on(Ethernet, None, "192.168.1.5/24"),
            on(Cellular, None, "10.4.10.104/24"),
            on(Other, None, "10.4.10.104/24"),
        ];
        const HOME: Option<&str> = Some("10.4.0.0/16");
        let (alpine, cable) = (
            group(wifi("alpine"), HOME),
            group(GroupNetwork::Ethernet, HOME),
        );
        for (groups, matching) in [
            (vec![alpine.clone()], vec![0]),
            (vec![cable.clone()], vec![3]),
            (vec![alpine, cable], vec![0, 3]),
            (vec![group(wifi("alpine"), None)], vec![0, 1]),
            (vec![group(GroupNetwork::AnyWifi, None)], vec![0, 1, 2]),
            (vec![group(GroupNetwork::AnyWifi, HOME)], vec![0, 2]),
            (vec![group(GroupNetwork::Ethernet, None)], vec![3, 4]),
            (vec![group(GroupNetwork::Any, HOME)], vec![0, 2, 3, 5, 6]),
        ] {
            let conditions = HomeConditions {
                groups,
                ..Default::default()
            };
            for (index, network) in networks.iter().enumerate() {
                let found = conditions.matching_group(network).is_some();
                assert_eq!(found, matching.contains(&index), "network {index}");
            }
        }
    }

    #[test]
    fn the_closest_group_is_named_and_a_name_that_changes_nothing_is_not_missed() {
        let network = HomeConditionNetwork {
            transport: HomeConditionTransport::Wifi,
            ssid: SsidIdentity::from_bytes(b"alpine".to_vec()),
            addresses: vec!["10.4.10.104/24".parse().unwrap()],
        };
        let mut conditions = HomeConditions {
            groups: vec![
                group(GroupNetwork::Any, Some("10.4.10.0/24")),
                group(GroupNetwork::AnyWifi, None),
                group(GroupNetwork::AnyWifi, Some("10.4.0.0/16")),
                group(wifi("alpine"), Some("10.9.0.0/16")),
                group(wifi("alpine"), None),
                group(wifi("alpine"), Some("10.4.0.0/16")),
            ],
            ..Default::default()
        };
        for closest in [5, 4, 2, 1, 0] {
            let expected = conditions.groups[closest].clone();
            assert_eq!(conditions.matching_group(&network), Some(&expected));
            conditions.groups.remove(closest);
        }
        assert_eq!(conditions.matching_group(&network), None);

        let unnamed = HomeConditionNetwork {
            ssid: None,
            ..network
        };
        assert!(!conditions.needs_name_of(&unnamed), "the range is another");
        conditions.groups[0].cidr = Some("10.4.0.0/16".parse().unwrap());
        assert!(conditions.needs_name_of(&unnamed));
    }

    /// What an older version saved means the same, and an older version can read what is saved now.
    #[test]
    fn old_settings_become_groups_and_groups_have_an_old_form() {
        let old = r#"{"enabled": true, "mode": "pause_on_match",
            "ssids": ["616c70696e65"], "cidrs": ["10.4.0.0/16"]}"#;
        let conditions: HomeConditions = serde_json::from_str(old).unwrap();
        let expected = [
            group(wifi("alpine"), None),
            group(GroupNetwork::Any, Some("10.4.0.0/16")),
        ];
        assert_eq!(conditions.groups, expected);
        let before: serde_json::Value = serde_json::from_str(old).unwrap();
        assert_eq!(serde_json::to_value(&conditions).unwrap(), before);

        // Several groups, and all that an older version would do with them.
        use HomeConditionMode::*;
        let groups = vec![
            group(wifi("alpine"), Some("10.4.0.0/16")),
            group(wifi("alpine"), Some("10.5.0.0/16")),
            group(GroupNetwork::Ethernet, Some("10.4.0.0/16")),
            group(GroupNetwork::Any, Some("10.6.0.0/16")),
        ];
        let any = |cidrs: &[&str]| cidrs.iter().map(|cidr| cidr.parse().unwrap()).collect();
        for (mode, groups, names, cidrs) in [
            (
                PauseOnMatch,
                groups.clone(),
                1,
                any(&["10.4.0.0/16", "10.6.0.0/16"]),
            ),
            (ConnectOnlyOnMatch, groups.clone(), 0, any(&["10.6.0.0/16"])),
            (
                ConnectOnlyOnMatch,
                groups[..3].to_vec(),
                0,
                any(&["0.0.0.0/32"]),
            ),
            (
                PauseOnMatch,
                vec![group(GroupNetwork::AnyWifi, None)],
                0,
                any(&["0.0.0.0/0"]),
            ),
            (PauseOnMatch, vec![], 0, vec![]),
        ] {
            let conditions = HomeConditions {
                enabled: !groups.is_empty(),
                mode,
                groups,
            };
            let old = conditions.old_form();
            assert_eq!((old.ssids.len(), &old.cidrs), (names, &cidrs));
            let mut read_back = conditions.clone();
            read_back.groups = old.groups();
            assert!(read_back.valid());
            let saved = serde_json::to_string(&conditions).unwrap();
            let loaded: HomeConditions = serde_json::from_str(&saved).unwrap();
            assert_eq!(loaded, conditions, "the groups themselves are saved");
        }
    }

    /// Whatever the network, the old form never lets a tunnel run that the groups pause. Only without an
    /// IPv4 address, it can't say "Ethernet" or "any Wi-Fi".
    #[test]
    fn the_old_form_pauses_at_least_where_the_groups_do() {
        let cidrs = [None, Some("10.4.0.0/16"), Some("10.4.200.0/24")];
        let kinds = || {
            use GroupNetwork::*;
            [Any, AnyWifi, wifi(" Home Wi-Fi "), wifi("other"), Ethernet]
        };
        let groups: Vec<_> = kinds()
            .into_iter()
            .flat_map(|kind| cidrs.map(|cidr| group(kind.clone(), cidr)))
            .filter(HomeConditionGroup::valid)
            .collect();
        let at_home = wifi_observation();
        let mut cable = at_home.clone();
        cable.selected_home.as_mut().unwrap().transport = HomeConditionTransport::Ethernet;
        let mut elsewhere = cable.clone();
        elsewhere.selected_home.as_mut().unwrap().addresses =
            vec!["172.16.1.2/24".parse().unwrap()];
        let only_ipv6 = |mut seen: NetworkObservation| {
            seen.selected_home.as_mut().unwrap().addresses = vec!["fd00::5/64".parse().unwrap()];
            seen
        };
        let [cable_ipv6, wifi_ipv6] = [cable.clone(), at_home.clone()].map(only_ipv6);
        let has_no_words = |conditions: &HomeConditions, seen: &NetworkObservation| {
            let network = HomeConditionNetwork::from_observation(seen).unwrap();
            let named = conditions
                .matching_group(&network)
                .map(|group| &group.network);
            let is_kind = matches!(named, Some(GroupNetwork::AnyWifi | GroupNetwork::Ethernet));
            network.addresses.is_empty() && is_kind
        };
        let mut missed = vec![];
        for mode in [
            HomeConditionMode::PauseOnMatch,
            HomeConditionMode::ConnectOnlyOnMatch,
        ] {
            for first in &groups {
                for second in groups.iter().filter(|second| *second != first) {
                    let new = HomeConditions {
                        enabled: true,
                        mode,
                        groups: vec![first.clone(), second.clone()],
                    };
                    let old = HomeConditions {
                        groups: new.old_form().groups(),
                        ..new.clone()
                    };
                    for seen in [&at_home, &cable, &elsewhere, &cable_ipv6, &wifi_ipv6] {
                        let runs = |conditions| {
                            evaluate_home_conditions(conditions, Some(seen))
                                == HomeConditionDecision::Allow
                        };
                        let is_paused = mode == HomeConditionMode::PauseOnMatch;
                        if !runs(&new) && runs(&old) {
                            assert!(is_paused && has_no_words(&new, seen), "{mode:?}");
                            missed.push(seen.selected_home.as_ref().unwrap().transport);
                        }
                    }
                }
            }
        }
        use HomeConditionTransport::{Ethernet, Wifi};
        assert!(missed.contains(&Ethernet) && missed.contains(&Wifi));
    }

    #[test]
    fn more_groups_than_allowed_are_kept_and_not_accepted_anew() {
        let groups = |count: usize| {
            let range = |index| Some(format!("10.{index}.0.0/16"));
            let groups = (0..count).map(|index| group(GroupNetwork::Any, range(index).as_deref()));
            let mut tunnel = profile();
            tunnel.id = Uuid::nil();
            tunnel.conditions.groups = groups.collect();
            LocalNetworkAccess {
                home_tunnels: vec![tunnel],
                ..Default::default()
            }
        };
        let (allowed, more) = (
            groups(MAX_CONDITION_GROUPS),
            groups(MAX_CONDITION_GROUPS + 1),
        );
        assert_eq!(allowed.validate_replacement(&groups(0)), Ok(()));
        assert_eq!(
            more.validate_replacement(&allowed),
            Err(PolicyError::InvalidConditions.into())
        );
        assert_eq!(more.validate_replacement(&more), Ok(()));
        assert_eq!(more.tunnel_fault(), None, "it was saved, and still runs");
    }

    #[test]
    fn only_app_routes_collide_and_route_defaults_are_rejected() {
        let mut policy = LocalNetworkAccess {
            home_tunnels: vec![profile()],
            rules: vec![LocalBypassRule {
                id: Uuid::new_v4(),
                name: "Local".into(),
                enabled: false,
                cidrs: vec!["fd00:1234:0:0::/64".parse().unwrap()],
                ssid_ids: vec![],
            }],
            ..LocalNetworkAccess::default()
        };
        assert_eq!(policy.normalize(), Err(PolicyError::LocalCollision.into()));
        policy.home_tunnels[0].routed_prefixes = vec!["fd00:1234::/80".parse().unwrap()];
        assert!(policy.normalize().is_ok());
        policy.home_tunnels[0].routed_prefixes = vec!["::/0".parse().unwrap()];
        assert_eq!(policy.normalize(), Err(PolicyError::InvalidRoute.into()));
        let other = profile();
        policy.home_tunnels.push(other);
        assert_eq!(policy.normalize(), Err(PolicyError::TooManyTunnels.into()));
    }
}
