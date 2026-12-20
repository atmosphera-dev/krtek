//! Home policy metadata; WireGuard private material has no settings representation.

use super::{
    LocalBypassRule, SsidIdentity,
    eligibility::{NetworkObservation, PhysicalTransport},
};
use ipnetwork::{IpNetwork, Ipv4Network};
use serde::{Deserialize, Serialize};
use std::{
    cmp::Reverse,
    collections::HashSet,
    fmt,
    net::{IpAddr, Ipv4Addr},
};
use talpid_types::home_network::HomeNetworkObservation;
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
    pub network: Option<HomeConditionNetwork>,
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

#[derive(Clone, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct HomeConditions {
    pub enabled: bool,
    pub mode: HomeConditionMode,
    pub ssids: Vec<SsidIdentity>,
    pub cidrs: Vec<Ipv4Network>,
}

impl fmt::Debug for HomeConditions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HomeConditions")
            .field("enabled", &self.enabled)
            .field("mode", &self.mode)
            .finish_non_exhaustive()
    }
}

impl HomeConditions {
    fn valid(&self) -> bool {
        (!self.enabled || !self.ssids.is_empty() || !self.cidrs.is_empty())
            && self.ssids.iter().collect::<HashSet<_>>().len() == self.ssids.len()
            && self.cidrs.iter().collect::<HashSet<_>>().len() == self.cidrs.len()
            && self.cidrs.iter().all(|cidr| cidr.ip() == cidr.network())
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
        let transport = match selected.transport {
            HomeNetworkObservation::WIFI => HomeConditionTransport::Wifi,
            2 => HomeConditionTransport::Ethernet,
            3 => HomeConditionTransport::Cellular,
            _ => HomeConditionTransport::Other,
        };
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
                    let IpAddr::V4(ip) = address.address else {
                        return None;
                    };
                    if ip.is_loopback()
                        || ip.is_link_local()
                        || ip.is_unspecified()
                        || ip.is_multicast()
                        || ip == Ipv4Addr::BROADCAST
                    {
                        return None;
                    }
                    Ipv4Network::new(ip, address.prefix_length.try_into().ok()?).ok()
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
    MatchingSsid(SsidIdentity),
    MatchingCidr(Ipv4Network),
    NoMatch,
    Unknown,
}

impl fmt::Debug for HomePauseReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::MatchingSsid(_) => "MatchingSsid(redacted)",
            Self::MatchingCidr(_) => "MatchingCidr(redacted)",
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

pub fn evaluate_home_conditions(
    conditions: &HomeConditions,
    observation: Option<&NetworkObservation>,
) -> HomeConditionDecision {
    use HomeConditionDecision::*;
    if !conditions.enabled {
        return Allow;
    }
    let Some(network) = observation.and_then(HomeConditionNetwork::from_observation) else {
        return WaitForNetwork;
    };
    let matching_ssid = network
        .ssid
        .as_ref()
        .filter(|ssid| conditions.ssids.contains(ssid));
    let matched = matching_ssid
        .cloned()
        .map(HomePauseReason::MatchingSsid)
        .or_else(|| {
            conditions
                .cidrs
                .iter()
                .copied()
                .filter(|cidr| {
                    network
                        .addresses
                        .iter()
                        .any(|address| cidr.contains(address.ip()))
                })
                .max_by_key(|cidr| (cidr.prefix(), Reverse(cidr.network())))
                .map(HomePauseReason::MatchingCidr)
        });
    match (conditions.mode, matched) {
        (HomeConditionMode::PauseOnMatch, Some(reason)) => Pause(reason),
        (HomeConditionMode::ConnectOnlyOnMatch, None) => {
            let unknown = network.transport == HomeConditionTransport::Wifi
                && network.ssid.is_none()
                && !conditions.ssids.is_empty();
            Pause(if unknown {
                HomePauseReason::Unknown
            } else {
                HomePauseReason::NoMatch
            })
        }
        _ => Allow,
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
        for route in &tunnel.routed_prefixes {
            if route.ip() != route.network() || route.prefix() == 0 {
                return Err(PolicyError::InvalidRoute);
            }
            if rules
                .iter()
                .flat_map(|rule| &rule.cidrs)
                .any(|local| local.network() == *route)
            {
                return Err(PolicyError::LocalCollision);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::local_network_access::LocalNetworkAccess;
    use crate::settings::local_network_access::eligibility::{PermissionState, PhysicalNetwork};
    use talpid_types::{home_network::HomeNetworkObservation, local_network::LocalPhysicalPrefix};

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
        }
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

    fn configured_conditions() -> HomeConditions {
        HomeConditions {
            enabled: true,
            mode: HomeConditionMode::PauseOnMatch,
            ssids: vec![SsidIdentity::from_bytes(b" Home Wi-Fi ".to_vec()).unwrap()],
            cidrs: vec![
                "10.0.0.0/8".parse().unwrap(),
                "10.4.200.0/24".parse().unwrap(),
            ],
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
            selected_home: Some(HomeNetworkObservation {
                handle: 7,
                transport: 1,
                addresses: vec![LocalPhysicalPrefix {
                    address: "10.4.200.42".parse().unwrap(),
                    prefix_length: 24,
                }],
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
        cellular.selected_home.as_mut().unwrap().transport = 3;
        let mut offline = matched.clone();
        offline.selected_home = None;
        let mut conditions = configured_conditions();
        assert_eq!(
            evaluate_home_conditions(&conditions, Some(&matched)),
            Pause(MatchingSsid(conditions.ssids[0].clone()))
        );
        matched.permissions = None;
        assert_eq!(
            evaluate_home_conditions(&conditions, Some(&matched)),
            Pause(MatchingCidr(conditions.cidrs[1]))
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
    fn selected_ethernet_matches_ipv4_and_ignores_unusable_address_types() {
        let mut observation = wifi_observation();
        let selected = observation.selected_home.as_mut().unwrap();
        selected.transport = 2;
        selected
            .addresses
            .extend(
                ["169.254.1.1", "127.0.0.1", "fd00::1"].map(|address| LocalPhysicalPrefix {
                    address: address.parse().unwrap(),
                    prefix_length: 24,
                }),
            );
        let network = HomeConditionNetwork::from_observation(&observation).unwrap();
        assert_eq!(network.transport, HomeConditionTransport::Ethernet);
        assert_eq!(network.ssid, None);
        assert_eq!(network.addresses, vec!["10.4.200.42/24".parse().unwrap()]);
        let conditions = configured_conditions();
        assert_eq!(
            evaluate_home_conditions(&conditions, Some(&observation)),
            HomeConditionDecision::Pause(HomePauseReason::MatchingCidr(conditions.cidrs[1])),
        );
    }

    #[test]
    fn condition_policy_validation_preserves_disabled_drafts() {
        let mut conditions = configured_conditions();
        assert!(conditions.valid());
        conditions.cidrs.push(conditions.cidrs[0]);
        assert!(!conditions.valid());
        conditions.cidrs = vec!["10.4.200.42/24".parse().unwrap()];
        assert!(!conditions.valid());
        conditions.cidrs.clear();
        conditions.ssids.clear();
        assert!(!conditions.valid());
        conditions.enabled = false;
        assert!(conditions.valid());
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
