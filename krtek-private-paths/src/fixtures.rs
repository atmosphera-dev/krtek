use mullvad_types::settings::local_network_access::home_tunnel::{
    GroupNetwork, HomeConditionGroup, HomeConditions, HomeTunnel,
};
use uuid::Uuid;

pub(crate) fn home_profile(enabled: bool) -> HomeTunnel {
    HomeTunnel {
        id: Uuid::from_u128(1),
        route_through_mullvad: false,
        conditions: Default::default(),
        enabled,
        routed_prefixes: vec!["fd00:1200::/48".parse().unwrap()],
        peer_allowed_ips: vec!["fd00::/8".parse().unwrap()],
        addresses: vec!["fd00:1200::2/128".parse().unwrap()],
        endpoint_host: "192.0.2.10".into(),
        endpoint_port: 51820,
        peer_public_key: [1; 32],
        persistent_keepalive: None,
        mtu: None,
        dns_servers: vec![],
        secret_ref: Uuid::from_u128(2),
        amnezia: None,
    }
}

/// The tunnel pauses where this machine has an address in `range`.
pub(crate) fn condition(range: &str) -> HomeConditions {
    HomeConditions {
        enabled: true,
        groups: vec![HomeConditionGroup {
            network: GroupNetwork::Any,
            cidr: Some(range.parse().unwrap()),
        }],
        ..Default::default()
    }
}
