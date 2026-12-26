use super::*;
use futures::FutureExt;
use mullvad_types::settings::local_network_access::{
    eligibility::SelectedNetwork,
    home_tunnel::{
        HomeConditionDecision, HomeConditionTransport, HomeTunnel, evaluate_home_conditions,
    },
    split_dns::{SplitDnsPolicy, TunnelDnsAssociation},
};
use talpid_tunnel::packet_attachment::TransportPair;
use talpid_types::relay_flow::RelaySources;

fn home_policy() -> LocalNetworkAccess {
    let mut policy = policy();
    policy.home_tunnels.push(HomeTunnel {
        id: uuid::Uuid::from_u128(2),
        enabled: true,
        route_through_mullvad: false,
        conditions: Default::default(),
        routed_prefixes: vec![
            "10.0.2.0/24".parse().unwrap(),
            "fd00:1200::/48".parse().unwrap(),
        ],
        peer_allowed_ips: vec!["10.0.0.0/8".parse().unwrap(), "fd00::/8".parse().unwrap()],
        addresses: vec![
            "10.0.3.2/32".parse().unwrap(),
            "fd00:1200::2/128".parse().unwrap(),
        ],
        endpoint_host: "192.0.2.10".into(),
        endpoint_port: 51820,
        peer_public_key: [1; 32],
        persistent_keepalive: None,
        mtu: None,
        dns_servers: vec![],
        secret_ref: uuid::Uuid::from_u128(3),
    });
    assert!(policy.validate().is_ok());
    policy
}

fn attach_home(h: &Handover) -> TransportPair {
    let broker = h.runtime.broker();
    let pair = broker
        .acquire_home(
            broker.home_admission().unwrap(),
            RelaySources {
                ipv4: Some("10.0.3.2".parse().unwrap()),
                ipv6: Some("fd00:1200::2".parse().unwrap()),
            },
            1280,
        )
        .unwrap();
    pair.control.activate().unwrap();
    pair
}

fn peer(h: &Handover) -> std::os::unix::net::UnixDatagram {
    h.platform
        .peer
        .lock()
        .unwrap()
        .as_ref()
        .unwrap()
        .try_clone()
        .unwrap()
}

fn packet_to(destination: SocketAddr, port: u16, nonce: &[u8]) -> Vec<u8> {
    use talpid_tunnel::tun_provider::transport::{ROUTER_IPV4, ROUTER_IPV6};
    let source = if destination.is_ipv4() {
        ROUTER_IPV4.into()
    } else {
        ROUTER_IPV6.into()
    };
    udp_packet(
        Flow {
            source: SocketAddr::new(source, port),
            destination,
            transport: Transport::Udp,
        },
        nonce,
    )
}

async fn delivered(pair: &mut TransportPair, expected: &[u8]) {
    bounded(pair.receive.recv())
        .await
        .unwrap()
        .handoff(|actual| assert_eq!(actual, expected))
        .unwrap();
}

async fn ordinary_control(h: &mut Handover, peer: &std::os::unix::net::UnixDatagram) {
    let control = packet_to("192.0.2.3:443".parse().unwrap(), 48443, b"ordinary-control");
    peer.send(&control).unwrap();
    delivered(h.transport.as_mut().unwrap(), &control).await;
}

pub(super) fn home_only_policy() -> LocalNetworkAccess {
    let mut policy = home_policy();
    policy.rules.clear();
    assert!(policy.announced_routes().is_empty());
    policy
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn home_dns_target_after_error_partial_publication_gets_its_receipt() {
    let mut h = Handover::unstarted(home_only_policy());
    h.platform.managed_home_dns.store(true, SeqCst);
    h.platform.feed.publish_lockdown(43, true);
    h.observe(TunnelPhase::Disconnected);
    h.continuation.connect();
    assert_eq!(h.admit().await, Some("Connect"));
    h.observe(TunnelPhase::Connecting);
    h.enter_blocking_error().await;
    h.settle_capture().await;
    let broker = h.runtime.broker();
    let error = broker.snapshot();
    assert!(error.capture_ready && !error.ordinary_ready);

    h.user_disconnect();
    h.acknowledge_transport_close();
    h.advance().await.unwrap();
    // Observe the native Partial publication without draining daemon-side
    // readiness. The final target may arrive in this window.
    bounded(async {
        let mut updates = broker.changes();
        loop {
            let now = broker.snapshot();
            if now.capture_ready && now.capture_generation != error.capture_generation {
                break;
            }
            updates.changed().await.unwrap();
        }
    })
    .await;
    assert!(!broker.snapshot().ordinary_ready);

    h.target = TargetState::Secured;
    h.continuation.connect();
    assert_eq!(h.advance().await.unwrap(), Some("Connect"));
    h.observe(TunnelPhase::Connecting);
    h.connect_endpoint().await;
    assert!(broker.snapshot().ordinary_ready);
    assert_eq!(
        broker.snapshot().session_generation,
        error.session_generation
    );
    h.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn home_dns_connected_policy_edit_reuses_capture_without_replaying_target_request() {
    let udp = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let mut h = Handover::unstarted_with_physical(
        home_only_policy(),
        ("127.0.0.1:9".parse().unwrap(), udp.local_addr().unwrap()),
    );
    h.platform.managed_home_dns.store(true, SeqCst);
    h.platform.feed.publish_lockdown(43, true);
    h.observe(TunnelPhase::Disconnected);
    h.continuation.connect();
    assert_eq!(h.admit().await, Some("Connect"));
    let current = h.connect_endpoint_with(assigned_config()).await;
    let broker = h.runtime.broker();
    assert!(broker.pending_request().is_none());
    let before = broker.snapshot();
    assert!(before.capture_ready && before.ordinary_ready);
    let mut home = attach_home(&h);
    let opens = h.platform.starts.load(SeqCst);
    assert!(current.was_acknowledged());

    // This eligible Local rule is covered by the existing full capture, but
    // it changes the managed Home alias reservation input.
    h.policy.rules = policy().rules;
    h.runtime.update(&h.policy, h.target, h.phase).await;
    bounded(async {
        loop {
            h.runtime.owner_changed(&h.policy, h.target, h.phase);
            h.runtime
                .internal_update(&h.policy, h.target, h.phase)
                .await;
            assert!(
                !h.runtime.failed(),
                "policy edit failed on retained capture"
            );
            if h.runtime.capture_configuration_ready() {
                break;
            }
            let (_, owner, changed) = h.runtime.notifications();
            tokio::select! { _ = owner => {}, _ = changed => {} }
        }
    })
    .await;
    assert_eq!(
        h.runtime.status().forwarding,
        ForwardingAvailability::Active
    );
    assert!(broker.pending_request().is_none());
    assert_eq!(
        broker.snapshot().capture_generation,
        before.capture_generation
    );
    assert_eq!(h.platform.starts.load(SeqCst), opens);
    assert!(home.control.current());

    let peer = peer(&h);
    let nonce = b"eligible-local-wins-on-retained-connected-capture";
    peer.send(&udp_packet(flow(Transport::Udp, 48442), nonce))
        .unwrap();
    let mut received = [0; 128];
    let (count, source) = bounded(udp.recv_from(&mut received)).await.unwrap();
    assert_eq!(&received[..count], nonce);
    udp.send_to(nonce, source).await.unwrap();
    let peer = UnixDatagram::from_std(peer).unwrap();
    assert_eq!(
        packet::parse(&capture_reply(&peer).await).unwrap().payload,
        nonce
    );
    assert!(home.receive.recv().now_or_never().is_none());
    let peer = peer.into_std().unwrap();
    ordinary_control(&mut h, &peer).await;
    h.close().await;
}

#[tokio::test]
async fn home_dns_retained_handover_only_strips_the_acknowledged_applied_operation() {
    let mut h = Handover::unstarted(home_only_policy());
    h.platform.managed_home_dns.store(true, SeqCst);
    h.observe(TunnelPhase::Disconnected);
    h.continuation.connect();
    assert_eq!(h.admit().await, Some("Connect"));
    let applied = h.connect_endpoint_with(assigned_config()).await;
    let broker = h.runtime.broker();
    let reserved = vec!["10.0.2.0/24".parse().unwrap()];
    let wrap = |request| DeliveryConfig::ManagedHome {
        base: Box::new(DeliveryConfig::Secured {
            broker: broker.clone(),
            request,
        }),
        reserved: reserved.clone(),
    };
    let retained = wrap(applied.clone());
    assert_eq!(
        retained
            .clone()
            .for_retained_handover(None)
            .request()
            .unwrap()
            .id(),
        applied.id()
    );
    let DeliveryConfig::ManagedHome {
        base,
        reserved: actual,
    } = retained.for_retained_handover(Some(&applied))
    else {
        panic!("managed projection disappeared")
    };
    assert_eq!(actual, reserved);
    assert!(
        matches!(*base, DeliveryConfig::Router(ref config) if config.same_android_config(applied.config()))
    );

    let partial = DeliveryConfig::Partial(vec!["10.0.2.2/32".into()].into());
    assert!(
        partial
            .clone()
            .for_retained_handover(Some(&applied))
            .same_capture(&partial)
    );
    let _next = broker.request_capture(applied.config().clone()).unwrap();
    let fresh = broker.pending_request().unwrap();
    assert!(!fresh.was_acknowledged());
    for known in [&applied, &fresh] {
        assert_eq!(
            wrap(fresh.clone())
                .for_retained_handover(Some(known))
                .request()
                .unwrap()
                .id(),
            fresh.id()
        );
    }
    drop(_next);
    h.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn home_dns_local_policy_edit_preserves_partial_and_error_capture() {
    for error in [false, true] {
        let mut h = Handover::new(home_only_policy());
        h.platform.managed_home_dns.store(true, SeqCst);
        h.target = TargetState::Unsecured;
        h.platform.feed.publish_lockdown(43, true);
        h.advance().await.unwrap();
        h.settle_capture().await;
        if error {
            h.target = TargetState::Secured;
            h.continuation.connect();
            assert_eq!(h.advance().await.unwrap(), Some("Connect"));
            h.observe(TunnelPhase::Connecting);
            h.enter_blocking_error().await;
            h.advance().await.unwrap();
            h.settle_capture().await;
        }
        let broker = h.runtime.broker();
        assert!(broker.pending_request().is_none());
        let before = broker.snapshot();
        let home = attach_home(&h);
        h.policy.rules = policy().rules;
        h.advance().await.unwrap();
        h.settle_capture().await;
        assert_eq!(
            h.runtime.status().forwarding,
            ForwardingAvailability::Active
        );
        assert_eq!(
            broker.snapshot().capture_generation,
            before.capture_generation
        );
        assert!(home.control.current());
        assert!(!broker.snapshot().ordinary_ready && broker.pending_request().is_none());
        h.close().await;
    }
}

#[tokio::test]
async fn home_dns_api28_mullvad_off_pauses_direct_local_and_routes_home() {
    let mut policy = home_policy();
    policy.split_dns = SplitDnsPolicy {
        enabled: true,
        suffixes: vec!["home.".into()],
        home_resolver: Some("10.0.2.2".parse().unwrap()),
        local_rule_id: Some(policy.rules[0].id),
        home_tunnel: None,
        path_mode: None,
    };
    assert_api28_dns_paused_with_home_routing(policy).await;
}

#[tokio::test]
async fn home_dns_api28_mullvad_off_pauses_home_tunnel_dns_and_routes_home() {
    let mut policy = home_policy();
    policy.split_dns = SplitDnsPolicy {
        enabled: true,
        suffixes: vec!["home.".into()],
        home_resolver: Some("10.0.3.53".parse().unwrap()),
        local_rule_id: None,
        home_tunnel: Some(TunnelDnsAssociation {
            profile_id: Some(policy.home_tunnels[0].id),
        }),
        path_mode: None,
    };
    assert_api28_dns_paused_with_home_routing(policy).await;
}

async fn assert_api28_dns_paused_with_home_routing(policy: LocalNetworkAccess) {
    assert!(policy.validate().is_ok());
    let mut h = Handover::new(policy);
    h.target = TargetState::Unsecured;
    h.advance().await.unwrap();
    h.settle_capture().await;

    // The DNS interceptor keys off the advertised list. The actual Partial
    // profile must neither advertise DNS nor add routes for DNS capture.
    let capture = h.platform.partial.lock().unwrap().clone().unwrap();
    assert!(capture.dns_servers.is_empty());
    assert_eq!(
        capture.routes,
        ["10.0.2.0/24", "10.0.2.2/32", "fd00:1200::/48", "fe80::/64"]
    );
    assert!(!h.runtime.broker().snapshot().ordinary_ready);

    let mut home = attach_home(&h);
    let peer = peer(&h);
    for destination in ["10.0.2.9:443", "[fd00:1200::9]:443"] {
        let selected = packet_to(destination.parse().unwrap(), 48009, b"home-api28");
        peer.send(&selected).unwrap();
        delivered(&mut home, &selected).await;
    }
    h.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn home_admission_home_only_partial_honors_excluded_app_switch() {
    let mut h = Handover::new(home_only_policy());
    h.target = TargetState::Unsecured;
    let packages = vec!["com.android.deskclock".to_owned()];
    h.runtime.set_excluded_packages(packages.clone());
    let broker = h.runtime.broker();
    let mut previous: Option<TransportPair> = None;

    // The descriptor is downstream of Android's UID filter; the applied package
    // list proves the filter input. Packets below represent admitted UIDs only.
    for (row, skip) in [true, false, true].into_iter().enumerate() {
        h.policy.skip_local_rules_for_excluded_apps = skip;
        h.advance().await.unwrap();
        h.settle_capture().await;
        let expected = if skip { packages.as_slice() } else { &[] };
        assert_eq!(
            h.platform
                .application_coverage
                .lock()
                .unwrap()
                .last()
                .map(Vec::as_slice),
            Some(expected),
            "Home-only Partial with skip={skip}"
        );
        assert!(h.platform.opened.lock().unwrap().is_empty());
        assert_eq!(h.platform.starts.load(SeqCst), row + 1);
        assert!(!broker.snapshot().ordinary_ready);
        if let Some(prior) = previous.take() {
            assert!(
                !prior.control.live(),
                "old UID coverage retired with its sink"
            );
        }

        let mut home = attach_home(&h);
        let selected = packet_to(
            "10.0.2.9:443".parse().unwrap(),
            48010 + row as u16,
            b"home-only",
        );
        peer(&h).send(&selected).unwrap();
        delivered(&mut home, &selected).await;
        previous = Some(home);
    }
    h.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn home_admission_mullvad_phase_and_lockdown_matrix() {
    for lockdown in [false, true] {
        let mut h = Handover::new(home_only_policy());
        h.target = TargetState::Unsecured;
        h.platform.feed.publish_lockdown(43, lockdown);
        assert_eq!(
            PacketFactory(h.platform.clone()).partial_lockdown(),
            lockdown
        );
        h.advance().await.unwrap();
        h.settle_capture().await;
        let mut home = attach_home(&h);
        blocked_ordinary_control(&h, &mut home, lockdown, 48020).await;

        // A connect command and public Connecting are not a target receipt.
        h.target = TargetState::Secured;
        h.continuation.connect();
        assert_eq!(h.advance().await.unwrap(), Some("Connect"));
        h.observe(TunnelPhase::Connecting);
        h.advance().await.unwrap();
        h.settle_capture().await;
        assert!(
            home.control.current(),
            "pre-parameter Connecting keeps Home"
        );
        blocked_ordinary_control(&h, &mut home, lockdown, 48021).await;

        // Process a Blocking capture request, not just a synthetic Error phase.
        h.enter_blocking_error().await;
        h.advance().await.unwrap();
        h.settle_capture().await;
        assert!(
            !home.control.live(),
            "safe reprojection retires the Partial sink"
        );
        let mut home = attach_home(&h);
        blocked_ordinary_control(&h, &mut home, lockdown, 48022).await;

        h.connect_endpoint().await;
        let old = home;
        let mut home = attach_home(&h);
        assert!(
            !old.control.live(),
            "target reprojection retires the safe sink"
        );
        let peer = peer(&h);
        let selected = packet_to("10.0.2.9:443".parse().unwrap(), 48023, b"home-connected");
        peer.send(&selected).unwrap();
        delivered(&mut home, &selected).await;
        ordinary_control(&mut h, &peer).await;
        assert!(home.receive.recv().now_or_never().is_none());
        h.close().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn home_admission_alias_authority_follows_the_capture_and_retires_the_old_scope() {
    use talpid_tunnel::tun_provider::managed_home_dns::MANAGED_HOME_DNS;

    let mut h = Handover::new(home_only_policy());
    h.platform.managed_home_dns.store(true, SeqCst);
    h.target = TargetState::Unsecured;
    h.advance().await.unwrap();
    h.settle_capture().await;
    let authority = h.platform.authority.lock().unwrap().clone().unwrap();
    let buffers = talpid_netstack::buffer_budget::BufferBudget::new(65536);
    let source = ROUTER_IPV4.into();
    let preferred = authority
        .managed_home_dns_input(source, MANAGED_HOME_DNS, &buffers)
        .unwrap();

    h.policy.home_tunnels[0].dns_servers = vec![MANAGED_HOME_DNS];
    h.advance().await.unwrap();
    h.settle_capture().await;
    assert!(!preferred.scope().current());
    let alias = "198.18.0.54".parse().unwrap();
    assert!(
        authority
            .managed_home_dns_input(source, alias, &buffers)
            .is_ok()
    );
    assert!(authority.dns_input(source, alias, &buffers).is_err());
    assert!(
        authority
            .managed_home_dns_input(source, MANAGED_HOME_DNS, &buffers)
            .is_err()
    );

    // An enabled but unclassifiable policy cannot turn into Ordinary DNS.
    h.policy.split_dns.enabled = true;
    authority.update_policy(&h.policy);
    assert!(
        authority
            .managed_home_dns_input(source, alias, &buffers)
            .is_err()
    );
    h.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn home_admission_lockdown_connecting_retains_live_home() {
    let mut policy = home_only_policy();
    policy.split_dns = SplitDnsPolicy {
        enabled: true,
        suffixes: vec!["home.".into()],
        home_resolver: Some("10.0.3.53".parse().unwrap()),
        local_rule_id: None,
        home_tunnel: Some(TunnelDnsAssociation {
            profile_id: Some(policy.home_tunnels[0].id),
        }),
        path_mode: None,
    };
    let mut h = Handover::new(policy);
    h.platform.managed_home_dns.store(true, SeqCst);
    h.target = TargetState::Unsecured;
    h.platform.feed.publish_lockdown(43, true);
    h.advance().await.unwrap();
    h.settle_capture().await;
    let mut home = attach_home(&h);
    blocked_ordinary_control(&h, &mut home, true, 48025).await;

    use talpid_tunnel::tun_provider::managed_home_dns::MANAGED_HOME_DNS;
    let authority = h.platform.authority.lock().unwrap().clone().unwrap();
    let buffers = talpid_netstack::buffer_budget::BufferBudget::new(65536);
    let input = authority
        .managed_home_dns_input(ROUTER_IPV4.into(), MANAGED_HOME_DNS, &buffers)
        .unwrap();
    assert!(input.system_allowed()); // The socket still needs the live lockdown gate.
    assert!(!input.mullvad_allowed());
    assert!(
        authority
            .managed_home_dns_input(ROUTER_IPV4.into(), ROUTER_IPV4.into(), &buffers)
            .is_err()
    );

    h.target = TargetState::Secured;
    h.continuation.connect();
    assert_eq!(h.advance().await.unwrap(), Some("Connect"));
    h.observe(TunnelPhase::Connecting);
    let broker = h.runtime.broker();
    let mut target = assigned_config();
    target.mtu = 1280;
    target.dns_servers = Some(vec!["10.64.0.1".parse().unwrap()]);
    let projection =
        talpid_tunnel::tun_provider::transport::router_config(&target, broker.local_routes());
    let mut request = broker.request_target_capture(target, projection).unwrap();
    h.runtime.update(&h.policy, h.target, h.phase).await;
    let receipt = h.wait_for_capture_configuration(&mut request).await;
    assert!(receipt.current());
    h.request = Some(request);
    assert!(!input.scope().current());
    let successor = authority
        .managed_home_dns_input(ROUTER_IPV4.into(), MANAGED_HOME_DNS, &buffers)
        .unwrap();
    assert!(!successor.system_allowed());
    assert!(!successor.mullvad_allowed());

    // Unlike pre-parameter Connecting, this boundary has completed a real
    // Mullvad configuration request, but the Mullvad carrier is not ready.
    assert!(home.control.current(), "Mullvad Connecting retired Home");
    blocked_ordinary_control(&h, &mut home, true, 48026).await;
    h.close().await;
}

async fn blocked_ordinary_control(
    h: &Handover,
    home: &mut TransportPair,
    lockdown: bool,
    port: u16,
) {
    assert!(home.control.current(), "{:?}, lockdown={lockdown}", h.phase);
    assert!(!h.runtime.broker().snapshot().ordinary_ready);
    let outside = packet_to("192.0.2.3:443".parse().unwrap(), port, b"not-home");
    let selected = packet_to("10.0.2.9:443".parse().unwrap(), port, b"home-selected");
    let peer = peer(h);
    // The selected packet is also a FIFO barrier: the earlier outside packet
    // must not appear in Home, and there is no Ordinary carrier to receive it.
    peer.send(&outside).unwrap();
    peer.send(&selected).unwrap();
    delivered(home, &selected).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn home_admission_local_overlap_uses_current_eligibility() {
    let local = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let mut h = Handover::unstarted_with_physical(
        home_policy(),
        ("127.0.0.1:9".parse().unwrap(), local.local_addr().unwrap()),
    );
    h.observe(TunnelPhase::Disconnected);
    h.advance().await.unwrap();
    h.connect_endpoint().await;
    let mut home = attach_home(&h);
    let peer = peer(&h);
    peer.send(&udp_packet(flow(Transport::Udp, 48001), b"eligible-local"))
        .unwrap();
    let mut buf = [0; 64];
    let (n, _) = bounded(local.recv_from(&mut buf)).await.unwrap();
    assert_eq!(&buf[..n], b"eligible-local");
    ordinary_control(&mut h, &peer).await;
    assert!(home.receive.recv().now_or_never().is_none());

    // Keep the rule; withdraw the network that made it eligible.
    let authority = h.platform.authority.lock().unwrap().clone().unwrap();
    authority.update(&h.policy, None);
    let overlap = udp_packet(flow(Transport::Udp, 48002), b"ineligible-local-to-home");
    peer.send(&overlap).unwrap();
    delivered(&mut home, &overlap).await;
    ordinary_control(&mut h, &peer).await;
    assert_eq!(
        local.try_recv_from(&mut buf).unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    home.control.detach();
    h.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn home_admission_disabled_and_down_do_not_fall_back() {
    let mut policy = home_policy();
    policy.enabled = false;
    let mut h = Handover::new(policy);
    h.advance().await.unwrap();
    h.connect_endpoint().await;
    let peer = peer(&h);
    let selected = packet_to("10.0.2.9:443".parse().unwrap(), 48003, b"only-home");
    peer.send(&selected).unwrap();
    ordinary_control(&mut h, &peer).await;

    let mut home = attach_home(&h);
    peer.send(&selected).unwrap();
    delivered(&mut home, &selected).await;
    ordinary_control(&mut h, &peer).await;

    // Policy itself refuses the selected range even if a test carrier remains attached.
    h.policy.home_tunnels[0].enabled = false;
    h.advance().await.unwrap();
    peer.send(&selected).unwrap();
    ordinary_control(&mut h, &peer).await;
    assert!(home.receive.recv().now_or_never().is_none());
    home.control.detach();
    h.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn conditional_pause_retires_home_and_never_sends_routed_packets_to_ordinary() {
    let mut policy = home_only_policy();
    let conditions = &mut policy.home_tunnels[0].conditions;
    conditions.enabled = true;
    conditions.cidrs = vec!["10.4.200.0/24".parse().unwrap()];
    let mut network = NetworkObservation {
        selected_home: Some(SelectedNetwork {
            handle: 1,
            transport: HomeConditionTransport::Wifi,
            addresses: vec!["10.4.200.42/24".parse().unwrap()],
        }),
        ..Default::default()
    };
    assert!(matches!(
        evaluate_home_conditions(conditions, Some(&network)),
        HomeConditionDecision::Pause(_)
    ));

    let mut handover = Handover::new(policy);
    handover.advance().await.unwrap();
    handover.connect_endpoint().await;
    let original = attach_home(&handover);
    let sender = peer(&handover);
    let broker = handover.runtime.broker();
    let coverage = broker.local_routes();

    // A conditional pause retires Home without changing the capture policy.
    original.control.detach();
    assert!(!original.control.current() && !broker.home_ready());
    assert!(handover.policy.home_tunnels[0].enabled);
    let blocked = packet_to("10.0.2.9:443".parse().unwrap(), 48003, b"while-paused");
    sender.send(&blocked).unwrap();
    ordinary_control(&mut handover, &sender).await;
    assert_eq!(broker.local_routes(), coverage);

    network.selected_home.as_mut().unwrap().addresses[0] = "10.4.201.42/24".parse().unwrap();
    assert_eq!(
        evaluate_home_conditions(&handover.policy.home_tunnels[0].conditions, Some(&network)),
        HomeConditionDecision::Allow
    );
    let mut successor = attach_home(&handover);
    let restored = packet_to("10.0.2.9:443".parse().unwrap(), 48003, b"after-resume");
    sender.send(&restored).unwrap();
    delivered(&mut successor, &restored).await;
    assert!(!original.control.current());
    successor.control.detach();
    handover.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn home_admission_ipv4_mullvad_does_not_accept_projected_ipv6() {
    let mut policy = home_policy();
    policy.enabled = false;
    let mut h = Handover::new(policy);
    h.advance().await.unwrap();
    let mut target = assigned_config();
    target.addresses.retain(IpAddr::is_ipv4);
    target.ipv6_gateway = None;
    target.routes.retain(ipnetwork::IpNetwork::is_ipv4);
    h.connect_endpoint_with(target).await;
    let mut home = attach_home(&h);
    let peer = peer(&h);
    let unrelated = packet_to(
        "[2001:db8::9]:443".parse().unwrap(),
        48004,
        b"no-carrier-v6",
    );
    let selected = packet_to("[fd00:1200::9]:443".parse().unwrap(), 48005, b"home-v6");
    peer.send(&unrelated).unwrap();
    peer.send(&selected).unwrap();
    delivered(&mut home, &selected).await;
    ordinary_control(&mut h, &peer).await;

    h.policy.home_tunnels[0].enabled = false;
    h.advance().await.unwrap();
    peer.send(&selected).unwrap();
    ordinary_control(&mut h, &peer).await;
    assert!(home.receive.recv().now_or_never().is_none());
    home.control.detach();
    h.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn multi_tunnel_concurrent_default_and_specific_custom_tunnels_route_independently() {
    use talpid_types::relay_flow::RelayTargetId;

    let mut policy = home_only_policy();
    // Tunnel 0: /0 default exit (e.g. AmneziaWG).
    policy.home_tunnels[0].id = uuid::Uuid::from_u128(100);
    policy.home_tunnels[0].secret_ref = uuid::Uuid::from_u128(101);
    policy.home_tunnels[0].routed_prefixes = vec!["0.0.0.0/0".parse().unwrap()];
    // Tunnel 1: specific LAN tunnel (e.g. Custom WireGuard).
    let mut lan = policy.home_tunnels[0].clone();
    lan.id = uuid::Uuid::from_u128(200);
    lan.secret_ref = uuid::Uuid::from_u128(201);
    lan.routed_prefixes = vec!["10.20.0.0/16".parse().unwrap()];
    lan.addresses = vec!["10.0.4.2/32".parse().unwrap()];
    policy.home_tunnels.push(lan);
    assert!(policy.validate().is_ok());

    let mut h = Handover::new(policy);
    h.target = TargetState::Unsecured;
    h.advance().await.unwrap();
    h.settle_capture().await;

    // Partial capture advertises both 0.0.0.0/0 (enabled default) and 10.20.0.0/16.
    let partial = h.platform.partial.lock().unwrap().clone().unwrap();
    assert!(partial.routes.iter().any(|r| r == "0.0.0.0/0"));
    assert!(partial.routes.iter().any(|r| r == "10.20.0.0/16"));

    let broker = h.runtime.broker();
    let target_default = RelayTargetId::HOME;
    let target_lan = RelayTargetId::auxiliary_slot(1).unwrap();
    let mut default_pair = broker
        .acquire_independent(
            broker.home_admission().unwrap(),
            target_default,
            RelaySources {
                ipv4: Some("10.0.3.2".parse().unwrap()),
                ipv6: None,
            },
            1280,
        )
        .unwrap();
    default_pair.control.activate().unwrap();
    let mut lan_pair = broker
        .acquire_independent(
            broker.home_admission().unwrap(),
            target_lan,
            RelaySources {
                ipv4: Some("10.0.4.2".parse().unwrap()),
                ipv6: None,
            },
            1280,
        )
        .unwrap();
    lan_pair.control.activate().unwrap();

    let sender = peer(&h);
    let internet = packet_to("198.51.100.7:443".parse().unwrap(), 49001, b"to-amnezia");
    let office = packet_to("10.20.1.5:8080".parse().unwrap(), 49002, b"to-custom-wg");
    sender.send(&internet).unwrap();
    sender.send(&office).unwrap();
    delivered(&mut default_pair, &internet).await;
    delivered(&mut lan_pair, &office).await;

    // Connect Mullvad (with Tunnel 0 disabled during Mullvad's 1.1.1.1 probe, then re-enabled):
    // verify enabled /0 custom tunnel takes default traffic even with Mullvad connected,
    // fails closed when detached while enabled, and falls back to Mullvad when disabled.
    default_pair.control.detach();
    lan_pair.control.detach();
    h.policy.home_tunnels[0].enabled = false;
    h.advance().await.unwrap();

    h.target = TargetState::Secured;
    h.continuation.connect();
    assert_eq!(h.advance().await.unwrap(), Some("Connect"));
    h.observe(TunnelPhase::Connecting);
    h.connect_endpoint().await;

    h.policy.home_tunnels[0].enabled = true;
    h.advance().await.unwrap();

    let mut default_pair = broker
        .acquire_independent(
            broker.home_admission().unwrap(),
            target_default,
            RelaySources {
                ipv4: Some("10.0.3.2".parse().unwrap()),
                ipv6: None,
            },
            1280,
        )
        .unwrap();
    default_pair.control.activate().unwrap();
    let mut lan_pair = broker
        .acquire_independent(
            broker.home_admission().unwrap(),
            target_lan,
            RelaySources {
                ipv4: Some("10.0.4.2".parse().unwrap()),
                ipv6: None,
            },
            1280,
        )
        .unwrap();
    lan_pair.control.activate().unwrap();

    let sender = peer(&h);
    sender.send(&internet).unwrap();
    sender.send(&office).unwrap();
    delivered(&mut default_pair, &internet).await;
    delivered(&mut lan_pair, &office).await;

    // Detaching Tunnel 0 while enabled fails closed (never leaks to Mullvad),
    // while Tunnel 1 continues delivering LAN packets.
    default_pair.control.detach();
    let while_down = packet_to("198.51.100.7:443".parse().unwrap(), 49004, b"fail-closed");
    sender.send(&while_down).unwrap();
    sender.send(&office).unwrap();
    delivered(&mut lan_pair, &office).await;
    assert!(
        h.transport
            .as_mut()
            .unwrap()
            .receive
            .recv()
            .now_or_never()
            .is_none(),
        "detached enabled /0 tunnel must fail closed, never leak to Mullvad"
    );

    // Disable Tunnel 0 -> internet traffic falls back to Mullvad, Tunnel 1 stays on LAN.
    h.policy.home_tunnels[0].enabled = false;
    h.advance().await.unwrap();
    let after_disable = packet_to("198.51.100.8:443".parse().unwrap(), 49003, b"to-mullvad");
    sender.send(&after_disable).unwrap();
    sender.send(&office).unwrap();
    delivered(h.transport.as_mut().unwrap(), &after_disable).await;
    delivered(&mut lan_pair, &office).await;

    lan_pair.control.detach();
    h.close().await;
}
