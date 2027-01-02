//! The complete table that is sent to the kernel in every state, as text.
//!
//! The snapshots were taken from upstream's code. They have another mark for the connections of
//! excluded apps, which is Krtek's own, and remove the old table with messages that have no flags. A difference means that Mullvad's own rules changed. Accept
//! it only when upstream changed them.

use super::*;
use std::{fmt::Write, net::Ipv6Addr};
use talpid_dns::DnsConfig;
use talpid_types::net::{AllowedClients, openings::Openings};

const FWMARK: u32 = 0x6d6f6c65;
const NET_CLS: u32 = 0x4d9f41;
/// The only interface that exists, with the same index, wherever this test runs.
const TUNNEL: &str = "lo";

/// The messages that apply `policy`.
fn generate(policy: &FirewallPolicy, firewall: &Firewall) -> FinalizedBatch {
    assert!(
        !*ADD_COUNTERS,
        "The snapshots need TALPID_FIREWALL_DEBUG unset"
    );
    let table = Table::new(TABLE_NAME, ProtoFamily::Inet);
    openings::generate(
        &table,
        Life::Open,
        firewall,
        policy,
        &Openings::default(),
        None,
    )
    .unwrap()
}

/// As while the daemon runs, with app exclusion through a v1 cgroup.
fn firewall() -> Firewall {
    Firewall::new(FWMARK, None, Some(NET_CLS)).unwrap()
}

fn endpoint(ip: impl Into<IpAddr>, port: u16, protocol: TransportProtocol) -> Endpoint {
    Endpoint::new(ip, port, protocol)
}

fn relay() -> AllowedEndpoint {
    AllowedEndpoint {
        endpoint: endpoint([198, 51, 100, 10], 51820, TransportProtocol::Udp),
        clients: AllowedClients::Root,
    }
}

fn local_proxy() -> AllowedEndpoint {
    AllowedEndpoint {
        endpoint: endpoint(
            Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 1),
            443,
            TransportProtocol::Tcp,
        ),
        clients: AllowedClients::All,
    }
}

fn api() -> AllowedEndpoint {
    AllowedEndpoint {
        endpoint: endpoint([192, 0, 2, 80], 443, TransportProtocol::Tcp),
        clients: AllowedClients::Root,
    }
}

fn tunnel() -> TunnelMetadata {
    TunnelMetadata {
        interface: TUNNEL.to_owned(),
        dummy_dns: None,
        ips: vec![
            [10, 64, 0, 2].into(),
            Ipv6Addr::new(0xfc00, 0, 0, 0, 0, 0, 0, 2).into(),
        ],
        ipv4_gateway: Ipv4Addr::new(10, 64, 0, 1),
        ipv6_gateway: Some(Ipv6Addr::new(0xfc00, 0, 0, 0, 0, 0, 0, 1)),
    }
}

fn connecting(
    tunnel: Option<TunnelMetadata>,
    allowed_tunnel_traffic: AllowedTunnelTraffic,
    allow_lan: bool,
) -> FirewallPolicy {
    FirewallPolicy::Connecting {
        peer_endpoints: vec![relay(), local_proxy()],
        tunnel,
        allow_lan,
        allowed_endpoint: api(),
        allowed_tunnel_traffic,
    }
}

fn connected(dns: DnsConfig, allow_lan: bool) -> FirewallPolicy {
    let tunnel = tunnel();
    FirewallPolicy::Connected {
        peer_endpoints: vec![relay()],
        allow_lan,
        dns_config: dns.resolve(&tunnel.gateways()),
        tunnel,
    }
}

macro_rules! assert_unchanged {
    ($name:literal, $policy:expr) => {
        assert_unchanged!($name, $policy, firewall());
    };
    ($name:literal, $policy:expr, $firewall:expr) => {
        insta::assert_snapshot!($name, describe(&generate(&$policy, &$firewall)));
    };
}

#[test]
fn connecting_is_unchanged() {
    let first = endpoint([10, 64, 0, 1], 1337, TransportProtocol::Tcp);
    let second = endpoint([10, 64, 0, 3], 1337, TransportProtocol::Udp);
    assert_unchanged!(
        "connecting_without_tunnel",
        connecting(None, AllowedTunnelTraffic::None, false)
    );
    assert_unchanged!(
        "connecting_blocked_tunnel_lan",
        connecting(Some(tunnel()), AllowedTunnelTraffic::None, true)
    );
    assert_unchanged!(
        "connecting_one_endpoint",
        connecting(Some(tunnel()), AllowedTunnelTraffic::One(first), false)
    );
    assert_unchanged!(
        "connecting_two_endpoints",
        connecting(
            Some(tunnel()),
            AllowedTunnelTraffic::Two(first, second),
            false
        )
    );
    assert_unchanged!(
        "connecting_open_tunnel_lan",
        connecting(Some(tunnel()), AllowedTunnelTraffic::All, true)
    );
}

#[test]
fn connected_is_unchanged() {
    assert_unchanged!("connected", connected(DnsConfig::default(), false));
    assert_unchanged!(
        "connected_custom_dns_lan",
        connected(
            DnsConfig::from_addresses(&[[10, 64, 0, 1].into()], &[[192, 168, 1, 1].into()]),
            true
        )
    );
}

#[test]
fn disconnecting_is_unchanged() {
    assert_unchanged!(
        "disconnecting",
        FirewallPolicy::Disconnecting { allow_lan: false }
    );
    assert_unchanged!(
        "disconnecting_lan",
        FirewallPolicy::Disconnecting { allow_lan: true }
    );
}

/// The error state, and being disconnected in lockdown mode.
#[test]
fn blocked_is_unchanged() {
    let blocked = |allow_lan| FirewallPolicy::Blocked {
        allow_lan,
        allowed_endpoint: Some(api()),
    };
    assert_unchanged!("blocked", blocked(false));
    assert_unchanged!("blocked_lan", blocked(true));
}

/// Before the daemon starts there is no app exclusion and nothing to reach.
#[test]
fn early_boot_is_unchanged() {
    assert_unchanged!(
        "early_boot",
        FirewallPolicy::Blocked {
            allow_lan: false,
            allowed_endpoint: None,
        },
        Firewall::new(FWMARK, None, None).unwrap()
    );
}

// Attribute numbers from linux/netfilter/nf_tables.h
const EXPRESSIONS: u16 = 4;
const EXPRESSION_NAME: u16 = 1;
const EXPRESSION_DATA: u16 = 2;
const RULE_CHAIN: u16 = 2;

const NLA_F_NESTED: u16 = 1 << 15;
const NLA_TYPE_MASK: u16 = !(NLA_F_NESTED | 1 << 14);

/// One line per netlink message. Sequence numbers are left out.
pub(super) fn describe(batch: &FinalizedBatch) -> String {
    let mut text = String::new();
    for page in batch {
        let mut rest = page;
        while !rest.is_empty() {
            let length = u32::from_ne_bytes(rest[..4].try_into().unwrap()) as usize;
            let (message, next) = rest.split_at(length.next_multiple_of(4));
            describe_message(&mut text, message);
            rest = next;
        }
    }
    text
}

fn describe_message(text: &mut String, message: &[u8]) {
    const HEADERS: usize = 16 + 4;
    let kind = libc::c_int::from(message[4]);
    let subsystem = libc::c_int::from(message[5]);
    let attributes = &message[HEADERS..];
    if subsystem != libc::NFNL_SUBSYS_NFTABLES {
        // The begin and end of the transaction, whose flags depend on the kernel.
        writeln!(text, "transaction {kind}").unwrap();
        return;
    }
    let flags = u16::from_ne_bytes([message[6], message[7]]);
    if kind != libc::NFT_MSG_NEWRULE {
        let name = match kind {
            libc::NFT_MSG_NEWTABLE => "add table",
            libc::NFT_MSG_DELTABLE => "delete table",
            libc::NFT_MSG_NEWCHAIN => "add chain",
            _ => panic!("unexpected message {kind}"),
        };
        writeln!(text, "{name} {flags:#x}{}", describe_attributes(attributes)).unwrap();
        return;
    }
    write!(text, "add rule {flags:#x}").unwrap();
    for (attribute, value) in split_attributes(attributes) {
        match attribute & NLA_TYPE_MASK {
            RULE_CHAIN => write!(text, " {}:", as_text(value)).unwrap(),
            EXPRESSIONS => {
                for (_, expression) in split_attributes(value) {
                    text.push_str(&describe_expression(expression));
                }
            }
            other => write!(text, " {other}={}", as_hex(value)).unwrap(),
        }
    }
    text.push('\n');
}

fn describe_expression(expression: &[u8]) -> String {
    let mut text = String::new();
    for (attribute, value) in split_attributes(expression) {
        match attribute & NLA_TYPE_MASK {
            EXPRESSION_NAME => write!(text, " {}", as_text(value)).unwrap(),
            EXPRESSION_DATA => {
                write!(text, "({})", describe_attributes(value).trim_start()).unwrap()
            }
            other => panic!("unexpected expression attribute {other}"),
        }
    }
    text
}

fn describe_attributes(attributes: &[u8]) -> String {
    split_attributes(attributes)
        .into_iter()
        .map(|(attribute, value)| {
            let number = attribute & NLA_TYPE_MASK;
            if attribute & NLA_F_NESTED == 0 {
                format!(" {number}={}", as_hex(value))
            } else {
                format!(" {number}=[{}]", describe_attributes(value).trim_start())
            }
        })
        .collect()
}

fn split_attributes(mut rest: &[u8]) -> Vec<(u16, &[u8])> {
    let mut attributes = vec![];
    while !rest.is_empty() {
        let length = usize::from(u16::from_ne_bytes([rest[0], rest[1]]));
        attributes.push((u16::from_ne_bytes([rest[2], rest[3]]), &rest[4..length]));
        rest = &rest[length.next_multiple_of(4).min(rest.len())..];
    }
    attributes
}

fn as_text(value: &[u8]) -> &str {
    CStr::from_bytes_until_nul(value).unwrap().to_str().unwrap()
}

fn as_hex(value: &[u8]) -> String {
    value.iter().map(|byte| format!("{byte:02x}")).collect()
}
