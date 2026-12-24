use crate::config::Config;
use talpid_types::net::wireguard::{PeerConfig, PrivateKey, TunnelConfig};

pub(super) fn config() -> Config {
    let private_key = PrivateKey::new_from_random();
    Config {
        entry_peer: PeerConfig {
            public_key: private_key.public_key(),
            allowed_ips: vec!["0.0.0.0/0".parse().unwrap(), "::/0".parse().unwrap()],
            endpoint: "127.0.0.1:9".parse().unwrap(),
            psk: None,
            constant_packet_size: false,
        },
        tunnel: TunnelConfig {
            private_key,
            addresses: vec![
                "10.12.34.56".parse().unwrap(),
                "fd00:1234::56".parse().unwrap(),
            ],
        },
        exit_peer: None,
        ipv4_gateway: "10.12.34.1".parse().unwrap(),
        ipv6_gateway: Some("fd00:1234::1".parse().unwrap()),
        mtu: 1420,
        #[cfg(target_os = "linux")]
        fwmark: None,
        #[cfg(target_os = "linux")]
        enable_ipv6: true,
        obfuscator_config: None,
        obfuscation_mtu: 1500,
        quantum_resistant: false,
        daita: false,
        routes: vec!["0.0.0.0/0".parse().unwrap(), "::/0".parse().unwrap()],
    }
}
