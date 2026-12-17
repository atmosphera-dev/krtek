//! Home policy metadata; WireGuard private material has no settings representation.

use super::LocalBypassRule;
use ipnetwork::IpNetwork;
use serde::{Deserialize, Serialize};
use std::{fmt, net::IpAddr};
use uuid::Uuid;

#[derive(Clone, Deserialize, Eq, PartialEq, Serialize)]
pub struct HomeTunnel {
    pub id: Uuid,
    pub enabled: bool,
    #[serde(default)]
    pub route_through_mullvad: bool,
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
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HomeTunnelStatus {
    pub revision: u64,
    pub state: HomeTunnelState,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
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
}

pub(super) fn validate(
    tunnels: &[HomeTunnel],
    rules: &[LocalBypassRule],
) -> Result<(), PolicyError> {
    if tunnels.len() > 1 {
        return Err(PolicyError::TooManyTunnels);
    }
    for tunnel in tunnels {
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

    fn profile() -> HomeTunnel {
        HomeTunnel {
            id: Uuid::new_v4(),
            enabled: false,
            route_through_mullvad: false,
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
        let mut profile = serde_json::from_value::<HomeTunnel>(stored).unwrap();
        assert!(!profile.route_through_mullvad);
        profile.route_through_mullvad = true;
        let stored = serde_json::to_value(&profile).unwrap();
        assert_eq!(
            serde_json::from_value::<HomeTunnel>(stored).unwrap(),
            profile
        );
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
