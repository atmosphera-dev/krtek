use super::*;
use futures::FutureExt;
use mullvad_types::settings::local_network_access::home_tunnel::HomeTunnel;
use talpid_tunnel::packet_attachment::TransportPair;
use talpid_types::relay_flow::RelaySources;

fn home_policy() -> LocalNetworkAccess {
    let mut policy = policy();
    policy.home_tunnels.push(HomeTunnel {
        id: uuid::Uuid::from_u128(2),
        enabled: true,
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
