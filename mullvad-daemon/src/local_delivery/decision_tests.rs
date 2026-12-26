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
    authority.inputs.write().unwrap().observation_confirmed = facts.observation_confirmed;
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

#[test]
fn multi_tunnel_lpm_and_default_route_ownership() {
    let target_default = RelayTargetId::HOME;
    let target_lan = RelayTargetId::auxiliary_slot(1).unwrap();
    let mut policy = decision_policy(true, true, true);
    // Tunnel 0: /0 default exit (e.g. AmneziaWG).
    policy.home_tunnels[0].id = uuid::Uuid::from_u128(10);
    policy.home_tunnels[0].secret_ref = uuid::Uuid::from_u128(11);
    policy.home_tunnels[0].routed_prefixes = vec!["0.0.0.0/0".parse().unwrap()];
    // Tunnel 1: specific LAN range (e.g. Custom WireGuard).
    let mut lan = policy.home_tunnels[0].clone();
    lan.id = uuid::Uuid::from_u128(20);
    lan.secret_ref = uuid::Uuid::from_u128(21);
    lan.routed_prefixes = vec!["10.20.0.0/16".parse().unwrap()];
    policy.home_tunnels.push(lan);
    assert!(policy.validate().is_ok());

    let broker = broker();
    let sources = RelaySources {
        ipv4: Some(ROUTER_IPV4),
        ipv6: Some(ROUTER_IPV6),
    };
    let _lease = broker.open_capture(None).unwrap();
    _lease.bind_partial_identity("tun7", sources, 1280).unwrap();
    let default_pair = broker
        .acquire_independent(
            broker.home_admission().unwrap(),
            target_default,
            sources,
            1280,
        )
        .unwrap();
    default_pair.control.activate().unwrap();
    let lan_pair = broker
        .acquire_independent(broker.home_admission().unwrap(), target_lan, sources, 1280)
        .unwrap();
    lan_pair.control.activate().unwrap();

    let authority = DeliveryAuthority::new(&policy, Arc::new(|_, _| Ok(())));
    authority.install(CaptureAuthority::new(
        vec![ROUTER_IPV4.into(), ROUTER_IPV6.into()],
        Some(broker.clone()),
        vec!["10.64.0.1/32".parse().unwrap()],
    ));
    authority.update(&policy, Some(observation()));
    let decide = |ip: &str| authority.capture_destination(ROUTER_IPV4.into(), ip.parse().unwrap());

    // Reserved Mullvad address still goes to Mullvad.
    assert_eq!(decide("10.64.0.1"), MULLVAD);
    // Eligible Local rule still wins over /0 default custom tunnel.
    assert_eq!(decide("10.0.2.2"), LOCAL);
    // Specific LAN prefix goes to tunnel 1 (LPM beats /0).
    assert_eq!(decide("10.20.5.9"), CaptureDisposition::Tunnel(target_lan));
    // General internet goes to tunnel 0 (/0 default owner).
    assert_eq!(decide("1.1.1.1"), CaptureDisposition::Tunnel(target_default));

    // Detaching tunnel 0 while enabled fails closed (never leaks to Mullvad),
    // while tunnel 1 keeps routing its specific prefix.
    default_pair.control.detach();
    assert_eq!(decide("1.1.1.1"), BLOCKED);
    assert_eq!(decide("10.20.5.9"), CaptureDisposition::Tunnel(target_lan));

    // Disabling tunnel 0 lets default traffic fall back to Mullvad,
    // while tunnel 1 stays unaffected.
    policy.home_tunnels[0].enabled = false;
    authority.update(&policy, Some(observation()));
    assert_eq!(decide("1.1.1.1"), MULLVAD);
    assert_eq!(decide("10.20.5.9"), CaptureDisposition::Tunnel(target_lan));

    // Detaching tunnel 1 fails closed for its specific prefix.
    lan_pair.control.detach();
    assert_eq!(decide("10.20.5.9"), BLOCKED);

    // Explicit target-map updates from HomePolicyOwner override index fallback
    // (preserving a running sibling's RelayTargetId slot when another tunnel is removed).
    let target_slot5 = RelayTargetId::auxiliary_slot(5).unwrap();
    let slot5_pair = broker
        .acquire_independent(broker.home_admission().unwrap(), target_slot5, sources, 1280)
        .unwrap();
    slot5_pair.control.activate().unwrap();
    let lan_id = policy.home_tunnels[1].id;
    let mut only_lan = policy.clone();
    only_lan.home_tunnels.remove(0);
    let mut targets = HashMap::new();
    targets.insert(lan_id, target_slot5);
    authority.update_policy_with_targets(&only_lan, targets);
    assert_eq!(decide("10.20.5.9"), CaptureDisposition::Tunnel(target_slot5));
    slot5_pair.control.detach();
}
