//! Where one packet goes, for every combination of the facts that decide it.
use super::*;
use mullvad_types::settings::local_network_access::home_tunnel::HomeTunnel;
use talpid_tunnel::{
    android_frontend::{CaptureDisposition, CaptureDropReason},
    packet_attachment::{CaptureLease, TransportPair},
};
use talpid_types::relay_flow::{RelaySources, RelayTargetId};

const LOCAL: CaptureDisposition = CaptureDisposition::Local;
const WIREGUARD: CaptureDisposition = CaptureDisposition::Tunnel(RelayTargetId::HOME);
const MULLVAD: CaptureDisposition = CaptureDisposition::Tunnel(RelayTargetId::MULLVAD);
const BLOCKED: CaptureDisposition = CaptureDisposition::Drop(CaptureDropReason::NoTarget);

/// What Local rules say about the destination right now.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Local {
    NoRule,
    /// A rule covers it, but there is no usable network.
    NoNetwork,
    /// A rule covers it, but the capture is not ready for Local.
    CaptureNotReady,
    Permitted,
}
use Local::*;

#[derive(Clone, Copy, Debug)]
struct Facts {
    reserved: bool,
    local: Local,
    wireguard_range: bool,
    wireguard_on: bool,
    wireguard_ready: bool,
    observation_confirmed: bool,
}

fn destination() -> IpAddr {
    "10.0.2.2".parse().unwrap()
}

/// `policy()` has a Local rule for the destination. Equal prefixes are not
/// valid, so the WireGuard range is wider.
fn decision_policy(local: bool, wireguard_range: bool, wireguard_on: bool) -> LocalNetworkAccess {
    let mut policy = policy();
    if !local {
        policy.rules.clear();
    }
    policy.home_tunnels = vec![HomeTunnel {
        id: uuid::Uuid::from_u128(2),
        enabled: wireguard_on,
        route_through_mullvad: false,
        conditions: Default::default(),
        routed_prefixes: vec![if wireguard_range {
            "10.0.2.0/24".parse().unwrap()
        } else {
            "10.9.0.0/24".parse().unwrap()
        }],
        peer_allowed_ips: vec!["10.0.0.0/8".parse().unwrap()],
        addresses: vec!["10.0.3.2/32".parse().unwrap()],
        endpoint_host: "192.0.2.10".into(),
        endpoint_port: 51820,
        peer_public_key: [1; 32],
        persistent_keepalive: None,
        mtu: None,
        dns_servers: vec![],
        secret_ref: uuid::Uuid::from_u128(3),
        amnezia: None,
    }];
    assert!(policy.validate().is_ok());
    policy
}

/// A broker with a bound capture and, if wanted, an active WireGuard carrier.
fn capture(wireguard_ready: bool) -> (AttachmentBroker, CaptureLease, Option<TransportPair>) {
    let broker = broker();
    let sources = RelaySources {
        ipv4: Some(ROUTER_IPV4),
        ipv6: Some(ROUTER_IPV6),
    };
    let lease = broker.open_capture(None).unwrap();
    lease.bind_partial_identity("tun7", sources, 1280).unwrap();
    let wireguard = wireguard_ready.then(|| {
        let pair = broker
            .acquire_home(broker.home_admission().unwrap(), sources, 1280)
            .unwrap();
        pair.control.activate().unwrap();
        pair
    });
    assert_eq!(broker.home_ready(), wireguard_ready);
    (broker, lease, wireguard)
}

fn decide(facts: Facts) -> CaptureDisposition {
    let policy = decision_policy(
        facts.local != NoRule,
        facts.wireguard_range,
        facts.wireguard_on,
    );
    let (broker, _lease, _wireguard) = capture(facts.wireguard_ready);
    let authority = DeliveryAuthority::new(
        &policy,
        Arc::new(|_, _| panic!("a decision never prepares a socket")),
    );
    let reserved = facts
        .reserved
        .then(|| destination().into())
        .into_iter()
        .collect();
    authority.install(CaptureAuthority::new(
        vec![ROUTER_IPV4.into(), ROUTER_IPV6.into()],
        Some(broker),
        reserved,
    ));
    authority.update(&policy, (facts.local != NoNetwork).then(observation));
    authority.endpoint(facts.local != CaptureNotReady);
    authority
        .inputs
        .write()
        .unwrap()
        .paths
        .observation_confirmed = facts.observation_confirmed;
    authority.capture_destination(ROUTER_IPV4.into(), destination())
}

/// One row of the table. `None` means the fact does not matter.
struct Row {
    reserved: bool,
    local: &'static [Local],
    wireguard_range: Option<bool>,
    wireguard_on: Option<bool>,
    wireguard_ready: Option<bool>,
    observation_confirmed: Option<bool>,
    goes_to: CaptureDisposition,
}

impl Row {
    fn covers(&self, facts: &Facts) -> bool {
        let fits = |wanted: Option<bool>, actual| wanted.is_none_or(|wanted| wanted == actual);
        self.reserved == facts.reserved
            && self.local.contains(&facts.local)
            && fits(self.wireguard_range, facts.wireguard_range)
            && fits(self.wireguard_on, facts.wireguard_on)
            && fits(self.wireguard_ready, facts.wireguard_ready)
            && fits(self.observation_confirmed, facts.observation_confirmed)
    }
}

const ANY_LOCAL: &[Local] = &[NoRule, NoNetwork, CaptureNotReady, Permitted];
const NOT_PERMITTED: &[Local] = &[NoRule, NoNetwork, CaptureNotReady];
const ANY_RULE: &[Local] = &[NoNetwork, CaptureNotReady, Permitted];

/// Reserved addresses first, then Local, then WireGuard, then Mullvad.
#[rustfmt::skip]
const TABLE: &[Row] = &[
    // Mullvad's own addresses win over every rule.
    Row { reserved: true, local: ANY_LOCAL, wireguard_range: None, wireguard_on: None, wireguard_ready: None, observation_confirmed: None, goes_to: MULLVAD },
    // Outside the WireGuard ranges only the rule counts, permitted or not.
    Row { reserved: false, local: &[NoRule], wireguard_range: Some(false), wireguard_on: None, wireguard_ready: None, observation_confirmed: None, goes_to: MULLVAD },
    Row { reserved: false, local: ANY_RULE, wireguard_range: Some(false), wireguard_on: None, wireguard_ready: None, observation_confirmed: None, goes_to: LOCAL },
    // Inside them Local needs a confirmed permission.
    Row { reserved: false, local: &[Permitted], wireguard_range: Some(true), wireguard_on: None, wireguard_ready: None, observation_confirmed: Some(true), goes_to: LOCAL },
    Row { reserved: false, local: &[Permitted], wireguard_range: Some(true), wireguard_on: Some(true), wireguard_ready: Some(true), observation_confirmed: Some(false), goes_to: WIREGUARD },
    Row { reserved: false, local: &[Permitted], wireguard_range: Some(true), wireguard_on: Some(true), wireguard_ready: Some(false), observation_confirmed: Some(false), goes_to: BLOCKED },
    Row { reserved: false, local: &[Permitted], wireguard_range: Some(true), wireguard_on: Some(false), wireguard_ready: None, observation_confirmed: Some(false), goes_to: BLOCKED },
    Row { reserved: false, local: NOT_PERMITTED, wireguard_range: Some(true), wireguard_on: Some(true), wireguard_ready: Some(true), observation_confirmed: None, goes_to: WIREGUARD },
    // Off or down: blocked, never Mullvad.
    Row { reserved: false, local: NOT_PERMITTED, wireguard_range: Some(true), wireguard_on: Some(true), wireguard_ready: Some(false), observation_confirmed: None, goes_to: BLOCKED },
    Row { reserved: false, local: NOT_PERMITTED, wireguard_range: Some(true), wireguard_on: Some(false), wireguard_ready: None, observation_confirmed: None, goes_to: BLOCKED },
];

#[test]
fn capture_destination_decision_table() {
    let both = [false, true];
    let mut used = vec![false; TABLE.len()];
    for reserved in both {
        for local in ANY_LOCAL.iter().copied() {
            for wireguard_range in both {
                for wireguard_on in both {
                    for wireguard_ready in both {
                        for observation_confirmed in both {
                            let facts = Facts {
                                reserved,
                                local,
                                wireguard_range,
                                wireguard_on,
                                wireguard_ready,
                                observation_confirmed,
                            };
                            let rows = TABLE
                                .iter()
                                .enumerate()
                                .filter(|(_, row)| row.covers(&facts))
                                .collect::<Vec<_>>();
                            let [(index, row)] = rows.as_slice() else {
                                panic!("{facts:?} fits {} rows", rows.len());
                            };
                            used[*index] = true;
                            assert_eq!(decide(facts), row.goes_to, "{facts:?}");
                        }
                    }
                }
            }
        }
    }
    assert!(used.iter().all(|used| *used), "unused row");
}

/// With the profile the daemon really installs, not a hand-made reserved list.
#[test]
fn wireguard_range_over_reserved_mullvad_addresses_goes_to_mullvad() {
    let mut policy = decision_policy(false, true, true);
    policy.home_tunnels[0].routed_prefixes = vec!["10.0.0.0/8".parse().unwrap()];
    assert!(policy.validate().is_ok());
    let (broker, _lease, _wireguard) = capture(true);
    let authority = DeliveryAuthority::new(&policy, Arc::new(|_, _| Ok(())));
    let decide =
        |address: &str| authority.capture_destination(ROUTER_IPV4.into(), address.parse().unwrap());

    let config = assigned_config();
    assert_eq!(config.ipv4_gateway.to_string(), "10.64.0.1");
    authority.install(DeliveryConfig::Router(config).authority(&broker));
    for reserved in ["10.64.0.1", "10.124.0.0", "10.124.1.255"] {
        assert_eq!(decide(reserved), MULLVAD, "{reserved}");
    }
    for selected in ["10.64.0.2", "10.123.255.255", "10.124.2.0"] {
        assert_eq!(decide(selected), WIREGUARD, "{selected}");
    }

    // Nothing is reserved while Mullvad is off.
    let partial = DeliveryConfig::Partial(vec!["10.0.0.0/8".into()].into());
    authority.install(partial.authority(&broker));
    assert_eq!(decide("10.64.0.1"), WIREGUARD);
}

/// After `revoke` a Local range is still classified as Local, where the
/// receiver refuses it. WireGuard ranges are blocked.
#[test]
fn capture_destination_without_a_capture() {
    for (local, wireguard_range, goes_to) in [
        (false, false, MULLVAD),
        (true, false, LOCAL),
        (false, true, BLOCKED),
        (true, true, BLOCKED),
    ] {
        let policy = decision_policy(local, wireguard_range, true);
        let authority = DeliveryAuthority::new(&policy, Arc::new(|_, _| Ok(())));
        authority.update(&policy, Some(observation()));
        authority.revoke();
        assert_eq!(
            authority.capture_destination(ROUTER_IPV4.into(), destination()),
            goes_to
        );
        assert!(
            authority
                .receive(ROUTER_IPV4.into(), destination(), &BufferBudget::new(65536))
                .is_err()
        );
    }
}
