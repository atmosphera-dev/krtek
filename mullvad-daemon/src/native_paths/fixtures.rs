use mullvad_types::settings::local_network_access::{LocalNetworkAccess, home_tunnel::HomeTunnel};
use talpid_types::net::{
    GenericTunnelOptions,
    wireguard::{
        ConnectionConfig, PeerConfig, PrivateKey, TunnelConfig, TunnelOptions, TunnelParameters,
    },
};
use uuid::Uuid;

/// A tunnel that is on, with these ranges.
pub fn home_policy(ranges: &[&str]) -> LocalNetworkAccess {
    LocalNetworkAccess {
        home_tunnels: vec![HomeTunnel {
            id: Uuid::from_u128(1),
            enabled: true,
            route_through_mullvad: false,
            conditions: Default::default(),
            routed_prefixes: ranges.iter().map(|range| range.parse().unwrap()).collect(),
            peer_allowed_ips: vec!["0.0.0.0/0".parse().unwrap()],
            addresses: vec!["10.50.0.2/32".parse().unwrap()],
            endpoint_host: "198.51.100.22".into(),
            endpoint_port: 51820,
            peer_public_key: [1; 32],
            persistent_keepalive: None,
            mtu: None,
            dns_servers: vec![],
            secret_ref: Uuid::from_u128(2),
        }],
        ..Default::default()
    }
}

/// Mullvad's tunnel to a relay at 198.51.100.10, with the usual gateways.
pub fn parameters() -> TunnelParameters {
    let key = PrivateKey::new_from_random();
    TunnelParameters {
        connection: ConnectionConfig {
            peer: PeerConfig {
                public_key: key.public_key(),
                allowed_ips: vec!["0.0.0.0/0".parse().unwrap()],
                endpoint: "198.51.100.10:51820".parse().unwrap(),
                psk: None,
                constant_packet_size: false,
            },
            tunnel: TunnelConfig {
                private_key: key,
                addresses: vec!["10.64.0.2".parse().unwrap()],
            },
            exit_peer: None,
            ipv4_gateway: "10.64.0.1".parse().unwrap(),
            ipv6_gateway: Some("fc00:bbbb:bbbb:bb01::1".parse().unwrap()),
            routes: None,
            fwmark: Some(mullvad_types::TUNNEL_FWMARK),
        },
        options: TunnelOptions {
            mtu: None,
            quantum_resistant: false,
            daita: false,
            userspace: false,
        },
        generic_options: GenericTunnelOptions { enable_ipv6: true },
        obfuscation: None,
    }
}
