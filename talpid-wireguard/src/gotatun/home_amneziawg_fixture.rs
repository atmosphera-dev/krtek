//! AmneziaWG through the real Home engine, against an independent peer with a mirrored codec.
use super::*;
use crate::home_tunnel::Amnezia;
use futures::FutureExt;
use talpid_types::net::amnezia::{
    AmneziaConfig, HeaderProtectionKey, Headers, Junk, Padding, SignaturePacket,
};
use tunnel_obfuscation::{amnezia::Codec, gotatun_transport::AmneziaUdpTransportFactory};

#[path = "home_amneziawg_reference.rs"]
mod home_amneziawg_reference;

/// An address literal needs no resolver and the test host no socket protection.
struct LiteralEndpoint;

impl Platform for LiteralEndpoint {
    fn resolve(&self, _: i64, _: &str) -> io::Result<IpAddr> {
        panic!("an address literal asked the resolver");
    }

    fn protect_and_bind(&self, _: i64, _: &socket2::Socket) -> io::Result<()> {
        Ok(())
    }
}

fn parameters(padding: Padding) -> AmneziaConfig {
    AmneziaConfig {
        junk: Junk {
            count: 3,
            min: 40,
            max: 70,
        },
        padding,
        headers: Headers {
            init: 1_000_001..=1_000_001,
            response: 1_000_002..=1_000_002,
            cookie: 1_000_003..=1_000_003,
            transport: 1_000_004..=1_000_004,
        },
        ..Default::default()
    }
}

fn amnezia(config: &AmneziaConfig, key: Option<&HeaderProtectionKey>) -> Option<Amnezia> {
    Some(Amnezia::new(config.clone(), key.cloned()).ok().unwrap())
}

/// The peer's side of the same settings: its own key and the client's change places.
fn mirrored<Udp>(
    inner: Udp,
    config: &AmneziaConfig,
    header_key: Option<&HeaderProtectionKey>,
    key: &PrivateKey,
    settings: &HomeRoamingConfig,
) -> AmneziaUdpTransportFactory<Udp> {
    let client = settings.private_key.public_key();
    let codec = Codec::new(
        config.clone(),
        header_key.cloned(),
        &key.public_key(),
        &client,
    )
    .unwrap();
    AmneziaUdpTransportFactory {
        inner,
        codec: Arc::new(codec),
    }
}

/// Carry single datagrams between a socket and a peer. GotaTun's own socket would merge them.
fn socket_carrier(
    socket: tokio::net::UdpSocket,
    to_peer: mpsc::Sender<Datagram>,
    mut from_peer: mpsc::Receiver<Datagram>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut frame = [0; 2048];
        loop {
            tokio::select! {
                received = socket.recv_from(&mut frame) => {
                    let (size, source) = received.unwrap();
                    let packet = Packet::<[u8]>::copy_from(&frame[..size]);
                    if to_peer.send((packet, source)).await.is_err() { break; }
                }
                outgoing = from_peer.recv() => {
                    let Some((packet, destination)) = outgoing else { break; };
                    socket.send_to(packet.as_ref(), destination).await.unwrap();
                }
            }
        }
    })
}

fn literal(config: &Config, endpoint: SocketAddr) -> HomeRoamingConfig {
    HomeRoamingConfig {
        endpoint_host: endpoint.ip().to_string(),
        endpoint_port: endpoint.port(),
        ..home(config, None)
    }
}

/// Echo a full-size packet per family, and check it on both sides of the tunnel.
async fn echo_full_size(
    config: &Config,
    capture: &CaptureLease,
    seen: &mut mpsc::Receiver<Vec<u8>>,
    mtu: u16,
    families: &[bool],
) {
    for v6 in families.iter().copied() {
        let payload = vec![0x5a; usize::from(mtu) - if v6 { 60 } else { 40 }];
        let request = packet(config, v6, 17, &payload, false, false);
        assert_eq!(request.len(), usize::from(mtu));
        capture.try_send_to(RelayTargetId::HOME, &request).unwrap();
        assert_eq!(
            observed(seen).await,
            packet(config, v6, 17, &payload, true, false)
        );
        assert_eq!(capture_bytes(capture).await, application_reply(&request));
    }
}

#[tokio::test]
async fn home_amneziawg_direct_round_trip() {
    let padding = Padding {
        init: 15,
        response: 33,
        cookie: 47,
        transport: 60,
    };
    let parameters = parameters(padding);
    for (address, mtu) in [("127.0.0.1:0", 1380), ("[::1]:0", 1360)] {
        let fixture = attachment().await;
        let config = config();
        let socket = tokio::net::UdpSocket::bind(address).await.unwrap();
        let mut settings = literal(&config, socket.local_addr().unwrap());
        let key = PrivateKey::new_from_random();
        settings.public_key = key.public_key();
        settings.configured_mtu = Some(1420);
        settings.amnezia = amnezia(&parameters, None);
        let (udp, to_peer, from_peer) = peer_udp();
        let udp = mirrored(udp, &parameters, None, &key, &settings);
        let (stop_peer, mut seen) = crypto_peer(&key, &settings, udp).await;
        let wire = socket_carrier(socket, to_peer, from_peer);
        let feed = HomeNetworkFeed::default();
        let owner = HomeRoaming::spawn(
            fixture.broker.clone(),
            settings,
            feed.subscribe(),
            LiteralEndpoint,
        );
        feed.publish(1, selected_network());
        started(&owner).await;
        assert_eq!(owner.attempt().unwrap().mtu(), mtu);
        echo_full_size(&config, &fixture.capture, &mut seen, mtu, &[false, true]).await;
        wait_for_status(&owner, |status| {
            matches!(status, HomeCarrierStatus::Connected(_))
        })
        .await;
        owner.stop().await.unwrap();
        wire.abort();
        assert!(wire.await.unwrap_err().is_cancelled());
        stop_peer.await;
    }
}

#[tokio::test]
async fn home_amneziawg_prelude_order_on_the_wire() {
    let mut parameters = parameters(Padding {
        init: 15,
        ..Default::default()
    });
    parameters.signatures[0] = SignaturePacket::parse("<b 0x8580c0de>").unwrap();
    let fixture = attachment().await;
    let config = config();
    let peer = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let mut settings = literal(&config, peer.local_addr().unwrap());
    settings.amnezia = amnezia(&parameters, None);
    let feed = HomeNetworkFeed::default();
    let owner = HomeRoaming::spawn(
        fixture.broker.clone(),
        settings,
        feed.subscribe(),
        LiteralEndpoint,
    );
    feed.publish(1, selected_network());
    started(&owner).await;
    let request = packet(&config, false, 17, b"demand", false, false);
    fixture
        .capture
        .try_send_to(RelayTargetId::HOME, &request)
        .unwrap();
    let mut datagrams = Vec::new();
    for _ in 0..5 {
        let mut frame = [0; 2048];
        let (size, _) = tokio::time::timeout(TIMEOUT, peer.recv_from(&mut frame))
            .await
            .unwrap()
            .unwrap();
        datagrams.push(frame[..size].to_vec());
    }
    assert_eq!(datagrams[0], [0x85, 0x80, 0xc0, 0xde]);
    for junk in &datagrams[1..4] {
        assert!((40..=70).contains(&junk.len()));
    }
    assert_eq!(datagrams[4].len(), 15 + 148);
    assert_eq!(datagrams[4][15..19], 1_000_001_u32.to_le_bytes());
    owner.stop().await.unwrap();
}

#[tokio::test]
async fn home_amneziawg_nested_mtu_and_families() {
    let parameters = AmneziaConfig {
        random_trailers: true,
        ..parameters(Padding {
            init: 12,
            response: 12,
            cookie: 12,
            transport: 12,
        })
    };
    let header_key = HeaderProtectionKey::new([0x3c; 32]);
    let header_key = header_key.as_ref();
    let resolver = "192.0.2.53".parse().unwrap();
    let endpoint = "[2001:db8::20]:51820".parse().unwrap();
    for (mullvad_mtu, mtu, families) in [(1380, 1288, &[false, true][..]), (1350, 1258, &[false])] {
        let Fixture {
            broker,
            capture,
            ordinary,
            _request,
        } = attachment_with_mtu(mullvad_mtu).await;
        let config = config();
        let mut settings = literal(&config, endpoint);
        let key = PrivateKey::new_from_random();
        settings.public_key = key.public_key();
        settings.configured_mtu = None;
        settings.route_through_mullvad = true;
        settings.amnezia = amnezia(&parameters, header_key);
        let (udp, to_peer, from_peer) = peer_udp();
        let udp = mirrored(udp, &parameters, header_key, &key, &settings);
        let (stop_peer, mut seen) = crypto_peer(&key, &settings, udp).await;
        let candidate = ordinary.control.mullvad_candidate();
        let wire = nested_carrier(&broker, ordinary, endpoint, resolver, to_peer, from_peer);
        let feed = HomeNetworkFeed::default();
        let owner = HomeRoaming::spawn(
            broker.clone(),
            settings,
            feed.subscribe(),
            NoPhysicalNetwork,
        );
        assert_eq!(owner.status(), HomeCarrierStatus::WaitingForMullvad);
        let _connected = candidate.connected(vec![resolver]).unwrap();
        started(&owner).await;
        let attempt = owner.attempt().unwrap();
        assert_eq!(attempt.mtu(), mtu);
        assert!(attempt.sources().ipv4.is_some());
        assert_eq!(attempt.sources().ipv6.is_some(), families.contains(&true));
        if attempt.sources().ipv6.is_none() {
            let blocked = packet(&config, true, 17, b"blocked IPv6", false, false);
            capture.try_send_to(RelayTargetId::HOME, &blocked).unwrap();
        }
        echo_full_size(&config, &capture, &mut seen, mtu, families).await;
        assert!(seen.try_recv().is_err());
        owner.stop().await.unwrap();
        wire.abort();
        assert!(wire.await.unwrap_err().is_cancelled());
        stop_peer.await;
    }
}

#[tokio::test]
async fn home_amneziawg_nested_without_room_fails_closed() {
    let Fixture {
        broker,
        capture,
        mut ordinary,
        _request,
    } = attachment_with_mtu(1380).await;
    let config = config();
    let mut settings = literal(&config, "[2001:db8::20]:51820".parse().unwrap());
    settings.configured_mtu = None;
    settings.route_through_mullvad = true;
    settings.amnezia = amnezia(
        &parameters(Padding {
            transport: 844,
            ..Default::default()
        }),
        None,
    );
    let candidate = ordinary.control.mullvad_candidate();
    let feed = HomeNetworkFeed::default();
    let owner = HomeRoaming::spawn(broker, settings, feed.subscribe(), NoPhysicalNetwork);
    feed.publish(1, selected_network());
    assert_eq!(owner.status(), HomeCarrierStatus::WaitingForMullvad);
    let _connected = candidate
        .connected(vec!["192.0.2.53".parse().unwrap()])
        .unwrap();
    wait_for_status(&owner, |status| status == HomeCarrierStatus::Failed).await;
    assert!(owner.attempt().is_none());
    let request = packet(&config, false, 17, b"no room", false, false);
    assert!(capture.try_send_to(RelayTargetId::HOME, &request).is_err());
    owner.stop().await.unwrap();
    // Everything Home could have sent through Mullvad is queued by now.
    assert!(ordinary.receive.recv().now_or_never().is_none());
}
