use super::*;
use crate::home_tunnel::{HomeCarrierStatus, HomeRoaming, HomeRoamingConfig, Platform};
use gotatun::udp::{UdpRecv, UdpSend, UdpTransportFactory, UdpTransportFactoryParams};
use std::{
    io,
    net::{IpAddr, SocketAddr},
    sync::Mutex,
};
use talpid_tunnel::packet_attachment::{ConfigurationRequest, TransportPair};
use talpid_types::{
    home_network::{HomeNetworkFeed, HomeNetworkObservation},
    relay_flow::RelayTargetId,
};

#[path = "home_amneziawg_fixture.rs"]
mod home_amneziawg_fixture;

const TIMEOUT: Duration = Duration::from_secs(4);

fn selected_network() -> Option<HomeNetworkObservation> {
    Some(HomeNetworkObservation {
        handle: 1,
        transport: 1,
        addresses: vec![],
    })
}

struct Fixture {
    broker: AttachmentBroker,
    capture: CaptureLease,
    ordinary: TransportPair,
    // Only the sibling Ordinary transport needs to retain this request.
    _request: ConfigurationRequest,
}

async fn attachment() -> Fixture {
    attachment_with_mtu(1420).await
}

async fn attachment_with_mtu(mtu: u16) -> Fixture {
    let (broker, _, _) = broker();
    let mut config = config();
    config.mtu = mtu;
    let mut request = broker
        .request_target_capture(tun_config(&config), fixed_config(&config))
        .unwrap();
    let capture = bind(&broker);
    let receipt = request.configured().await.unwrap();
    let ordinary = broker.acquire(&receipt).unwrap();
    ordinary.control.activate().unwrap();
    Fixture {
        broker,
        capture,
        ordinary,
        _request: request,
    }
}

fn home(config: &Config, keepalive: Option<u16>) -> HomeRoamingConfig {
    HomeRoamingConfig {
        endpoint_host: "home.example".into(),
        endpoint_port: config.entry_peer.endpoint.port(),
        private_key: config.tunnel.private_key.clone(),
        public_key: config.entry_peer.public_key.clone(),
        psk: None,
        allowed_ips: config.entry_peer.allowed_ips.clone(),
        keepalive,
        assigned: RelaySources {
            ipv4: config.tunnel_ipv4(),
            ipv6: config.tunnel_ipv6(),
        },
        configured_mtu: Some(1280),
        route_through_mullvad: false,
        amnezia: None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Resolve(i64),
    Prepare(i64),
}

struct Underlay {
    steps: mpsc::UnboundedSender<Step>,
    unblock: Option<Mutex<std::sync::mpsc::Receiver<()>>>,
}

impl Platform for Underlay {
    fn resolve(&self, token: i64, host: &str) -> io::Result<IpAddr> {
        assert_eq!(host, "home.example");
        self.steps.send(Step::Resolve(token)).unwrap();
        if token == 2
            && let Some(unblock) = &self.unblock
        {
            unblock.lock().unwrap().recv_timeout(TIMEOUT).unwrap();
        }
        if token == 4 {
            return Err(io::ErrorKind::NotFound.into());
        }
        Ok(if token == 3 {
            Ipv6Addr::LOCALHOST.into()
        } else {
            Ipv4Addr::LOCALHOST.into()
        })
    }

    fn protect_and_bind(&self, token: i64, socket: &socket2::Socket) -> io::Result<()> {
        assert_eq!(socket.local_addr()?.as_socket().unwrap().port(), 0);
        self.steps.send(Step::Prepare(token)).unwrap();
        if token == 5 {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Ok(())
    }
}

async fn step(steps: &mut mpsc::UnboundedReceiver<Step>, expected: Step) {
    assert_eq!(
        tokio::time::timeout(TIMEOUT, steps.recv()).await.unwrap(),
        Some(expected)
    );
}

async fn wait_for_status(owner: &HomeRoaming, expected: impl Fn(HomeCarrierStatus) -> bool) {
    tokio::time::timeout(TIMEOUT, async {
        while !expected(owner.status()) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
}

async fn started(owner: &HomeRoaming) {
    tokio::time::timeout(
        TIMEOUT,
        owner
            .changes()
            .wait_for(|a| a.as_ref().is_some_and(|a| a.attempt.current())),
    )
    .await
    .unwrap()
    .unwrap();
}

struct NoPhysicalNetwork;

impl Platform for NoPhysicalNetwork {
    fn resolve(&self, _: i64, _: &str) -> io::Result<IpAddr> {
        panic!("nested WireGuard asked the physical resolver");
    }

    fn protect_and_bind(&self, _: i64, _: &socket2::Socket) -> io::Result<()> {
        panic!("nested WireGuard asked for a physical transport");
    }
}

type Datagram = (Packet, SocketAddr);

struct PeerUdp(Option<(PeerSend, PeerRecv)>);

#[derive(Clone)]
struct PeerSend(mpsc::Sender<Datagram>);

struct PeerRecv(mpsc::Receiver<Datagram>);

impl UdpTransportFactory for PeerUdp {
    type Send = PeerSend;
    type Recv = PeerRecv;

    async fn bind(
        &mut self,
        _: &UdpTransportFactoryParams,
    ) -> io::Result<(Self::Send, Self::Recv)> {
        self.0.take().ok_or_else(|| io::ErrorKind::AddrInUse.into())
    }
}

impl UdpSend for PeerSend {
    type SendManyBuf = ();

    async fn send_to(&self, packet: Packet, destination: SocketAddr) -> io::Result<()> {
        self.0
            .send((packet, destination))
            .await
            .map_err(|_| io::ErrorKind::BrokenPipe.into())
    }
}

impl UdpRecv for PeerRecv {
    type RecvManyBuf = ();

    async fn recv_from(&mut self, _: &mut PacketBufPool) -> io::Result<Datagram> {
        self.0
            .recv()
            .await
            .ok_or_else(|| io::ErrorKind::BrokenPipe.into())
    }
}

/// A transport over channels, with the ends that feed and drain it.
fn peer_udp() -> (PeerUdp, mpsc::Sender<Datagram>, mpsc::Receiver<Datagram>) {
    let (to_peer, peer_input) = mpsc::channel(32);
    let (peer_output, from_peer) = mpsc::channel(32);
    let udp = PeerUdp(Some((PeerSend(peer_output), PeerRecv(peer_input))));
    (udp, to_peer, from_peer)
}

/// Start a real WireGuard peer for `settings` that echoes application packets.
async fn crypto_peer<Udp: UdpTransportFactory>(
    key: &PrivateKey,
    settings: &HomeRoamingConfig,
    udp: Udp,
) -> (impl Future<Output = ()> + use<Udp>, mpsc::Receiver<Vec<u8>>) {
    let (output, input) = mpsc::channel(32);
    let (observed, observations) = mpsc::channel(32);
    let peer = DeviceBuilder::new()
        .with_udp(udp)
        .with_listen_port(settings.endpoint_port)
        .with_private_key(StaticSecret::from(key.to_bytes()))
        .with_peer(to_gotatun_peer(
            &PeerConfig {
                public_key: settings.private_key.public_key(),
                allowed_ips: settings.allowed_ips.clone(),
                endpoint: "[::1]:9".parse().unwrap(),
                psk: None,
                constant_packet_size: false,
            },
            None,
        ))
        .with_ip_pair(
            RemoteSend {
                output,
                observed,
                gateway: Ipv4Addr::UNSPECIFIED,
                reply_errors: true,
            },
            RemoteReceive(input),
        )
        .build()
        .await
        .unwrap();
    (async move { peer.stop().await }, observations)
}

/// Bridge one simulated Mullvad plaintext leg to a peer's datagrams and a DNS fixture.
fn nested_carrier(
    broker: &AttachmentBroker,
    mut ordinary: TransportPair,
    endpoint: SocketAddr,
    resolver: IpAddr,
    to_peer: mpsc::Sender<Datagram>,
    mut from_peer: mpsc::Receiver<Datagram>,
) -> tokio::task::JoinHandle<()> {
    use hickory_proto::{
        op::Message,
        rr::{RData, Record, RecordType, rdata::AAAA},
    };
    use talpid_lan_forwarder::{Flow, Transport, packet};
    use talpid_types::relay_flow::RelayBuffer;

    let SocketAddr::V6(endpoint) = endpoint else {
        panic!("fixture requires IPv6 outer transport");
    };
    let buffers = broker.application_buffers();
    tokio::spawn(async move {
        loop {
            tokio::select! {
                outbound = ordinary.receive.recv() => {
                    let Ok(outbound) = outbound else { break; };
                    let Ok(bytes) = outbound.handoff(<[u8]>::to_vec) else { continue; };
                    let datagram = packet::parse(&bytes).unwrap();
                    if datagram.flow.destination.port() == 53 {
                        assert_eq!(datagram.flow.destination.ip(), resolver);
                        let request = Message::from_vec(datagram.payload).unwrap();
                        let question = &request.queries[0];
                        assert_eq!(question.name.to_ascii(), "home.example.");
                        let mut response = Message::response(request.metadata.id, request.metadata.op_code);
                        response.add_query(question.clone());
                        if question.query_type == RecordType::AAAA {
                            response.add_answer(Record::from_rdata(
                                question.name.clone(), 60, RData::AAAA(AAAA(*endpoint.ip())),
                            ));
                        }
                        let bytes = packet::udp_reply(datagram.flow, &response.to_vec().unwrap()).unwrap();
                        let reply = ordinary.control.capability()
                            .packet(RelayBuffer::copy_from(&bytes, &*buffers).unwrap()).unwrap();
                        ordinary.send.send_packet(reply).await.unwrap();
                    } else {
                        assert_eq!(datagram.flow.destination, endpoint.into());
                        to_peer.send((
                            Packet::<[u8]>::copy_from(datagram.payload),
                            datagram.flow.source,
                        )).await.unwrap();
                    }
                }
                incoming = from_peer.recv() => {
                    let Some((payload, destination)) = incoming else { break; };
                    let bytes = packet::udp_reply(Flow {
                        source: destination,
                        destination: endpoint.into(),
                        transport: Transport::Udp,
                    }, payload.as_ref()).unwrap();
                    let reply = ordinary.control.capability()
                        .packet(RelayBuffer::copy_from(&bytes, &*buffers).unwrap()).unwrap();
                    ordinary.send.send_packet(reply).await.unwrap();
                }
            }
        }
    })
}

/// Connect a real peer to the home tunnel through one simulated Mullvad plaintext leg.
async fn nested_peer(
    broker: &AttachmentBroker,
    ordinary: TransportPair,
    settings: &mut HomeRoamingConfig,
    endpoint: std::net::SocketAddr,
    resolver: IpAddr,
) -> (
    tokio::task::JoinHandle<()>,
    impl Future<Output = ()> + use<>,
    mpsc::Receiver<Vec<u8>>,
) {
    let key = PrivateKey::new_from_random();
    settings.public_key = key.public_key();
    let (udp, to_peer, from_peer) = peer_udp();
    let (stop_peer, observations) = crypto_peer(&key, settings, udp).await;
    let wire = nested_carrier(broker, ordinary, endpoint, resolver, to_peer, from_peer);
    (wire, stop_peer, observations)
}

#[tokio::test]
async fn home_nested_stop_cancels_an_unanswered_endpoint_query() {
    let Fixture {
        broker,
        capture: _capture,
        mut ordinary,
        _request,
    } = attachment().await;
    let feed = HomeNetworkFeed::default();
    let mut settings = home(&config(), None);
    settings.route_through_mullvad = true;
    let connected = ordinary
        .control
        .mullvad_candidate()
        .connected(vec!["192.0.2.53".parse().unwrap()])
        .unwrap();
    let home = HomeRoaming::spawn(broker, settings, feed.subscribe(), NoPhysicalNetwork);
    let query = tokio::time::timeout(TIMEOUT, ordinary.receive.recv())
        .await
        .unwrap()
        .unwrap();
    query
        .handoff(|bytes| {
            assert_eq!(
                talpid_lan_forwarder::packet::parse(bytes)
                    .unwrap()
                    .flow
                    .destination
                    .port(),
                53
            );
        })
        .unwrap();
    drop(connected);
    assert_eq!(home.status(), HomeCarrierStatus::WaitingForMullvad);
    tokio::time::timeout(TIMEOUT, home.stop())
        .await
        .unwrap()
        .unwrap();
}

#[tokio::test]
async fn home_nested_retries_dns_servfail_on_the_same_carrier() {
    use hickory_proto::{
        op::{Message, ResponseCode},
        rr::{RData, Record, RecordType, rdata::A},
    };
    use talpid_lan_forwarder::packet;
    use talpid_types::relay_flow::RelayBuffer;

    let Fixture {
        broker,
        capture: _capture,
        mut ordinary,
        _request,
    } = attachment().await;
    let feed = HomeNetworkFeed::default();
    let mut settings = home(&config(), None);
    settings.route_through_mullvad = true;
    let resolver = "192.0.2.53".parse().unwrap();
    let _connected = ordinary
        .control
        .mullvad_candidate()
        .connected(vec![resolver])
        .unwrap();
    let owner = HomeRoaming::spawn(
        broker.clone(),
        settings,
        feed.subscribe(),
        NoPhysicalNetwork,
    );
    for (kind, code) in [
        (RecordType::A, ResponseCode::ServFail),
        (RecordType::AAAA, ResponseCode::ServFail),
        (RecordType::A, ResponseCode::NoError),
    ] {
        let query = tokio::time::timeout(TIMEOUT, ordinary.receive.recv())
            .await
            .expect("expected a DNS query on the original Mullvad carrier")
            .unwrap();
        let bytes = query.handoff(<[u8]>::to_vec).unwrap();
        let datagram = packet::parse(&bytes).unwrap();
        assert_eq!(datagram.flow.destination, SocketAddr::new(resolver, 53));
        let request = Message::from_vec(datagram.payload).unwrap();
        let question = &request.queries[0];
        assert_eq!(question.query_type, kind);
        let mut reply = Message::response(request.metadata.id, request.metadata.op_code);
        reply.metadata.response_code = code;
        reply.add_query(question.clone());
        if code == ResponseCode::NoError {
            reply.add_answer(Record::from_rdata(
                question.name.clone(),
                60,
                RData::A(A(Ipv4Addr::new(192, 0, 2, 20))),
            ));
        }
        let bytes = packet::udp_reply(datagram.flow, &reply.to_vec().unwrap()).unwrap();
        let reply = ordinary
            .control
            .capability()
            .packet(RelayBuffer::copy_from(&bytes, &*broker.application_buffers()).unwrap())
            .unwrap();
        ordinary.send.send_packet(reply).await.unwrap();
    }
    started(&owner).await;
    owner.stop().await.unwrap();
}

#[tokio::test]
async fn home_nested_hostname_handshake_payload_and_small_mtu() {
    use futures::FutureExt;

    for mullvad_mtu in [1380, 1350] {
        let Fixture {
            broker,
            capture,
            ordinary,
            _request,
        } = attachment_with_mtu(mullvad_mtu).await;
        let config = config();
        let mut settings = home(&config, None);
        settings.route_through_mullvad = true;
        settings.configured_mtu = None;
        settings.endpoint_port = 51820;
        let resolver = "192.0.2.53".parse().unwrap();
        let candidate = ordinary.control.mullvad_candidate();
        let waiting_packet = packet(&config, false, 17, b"no Mullvad", false, false);
        let (wire, stop_peer, mut seen) = nested_peer(
            &broker,
            ordinary,
            &mut settings,
            "[2001:db8::20]:51820".parse().unwrap(),
            resolver,
        )
        .await;
        let feed = HomeNetworkFeed::default();
        let owner = HomeRoaming::spawn(
            broker.clone(),
            settings,
            feed.subscribe(),
            NoPhysicalNetwork,
        );
        feed.publish(1, selected_network());
        assert_eq!(owner.status(), HomeCarrierStatus::WaitingForMullvad);
        assert!(
            capture
                .try_send_to(RelayTargetId::HOME, &waiting_packet)
                .is_err()
        );
        assert!(owner.dns().is_none());

        let connected = candidate.connected(vec![resolver]).unwrap();
        started(&owner).await;
        let attempt = owner.attempt().unwrap();
        assert_eq!(attempt.mtu(), mullvad_mtu - 80);
        let dropped = attempt.mtu() < 1280;
        assert_eq!(attempt.sources().ipv6.is_none(), dropped);
        if dropped {
            let ipv6 = packet(&config, true, 17, b"blocked IPv6", false, false);
            // This harness bypasses the classifier, so also exercise the
            // final Home packet path with the disallowed family.
            capture.try_send_to(RelayTargetId::HOME, &ipv6).unwrap();
        }

        for v6 in [false, true].into_iter().filter(|v6| !*v6 || !dropped) {
            let payload = b"WireGuard payload through Mullvad";
            let request = packet(&config, v6, 17, payload, false, false);
            capture.try_send_to(RelayTargetId::HOME, &request).unwrap();
            assert_eq!(
                observed(&mut seen).await,
                packet(&config, v6, 17, payload, true, false)
            );
            assert_eq!(capture_bytes(&capture).await, application_reply(&request));
        }
        assert!(seen.try_recv().is_err());
        wait_for_status(&owner, |status| {
            matches!(status, HomeCarrierStatus::Connected(_))
        })
        .await;

        drop(connected);
        assert!(!attempt.current());
        assert_eq!(owner.status(), HomeCarrierStatus::WaitingForMullvad);
        assert!(owner.dns().is_none());
        assert!(
            capture
                .try_send_to(RelayTargetId::HOME, &waiting_packet)
                .is_err()
        );
        assert!(capture.reply().now_or_never().is_none());
        owner.stop().await.unwrap();
        wire.abort();
        assert!(wire.await.unwrap_err().is_cancelled());
        stop_peer.await;
    }
}

#[tokio::test]
async fn home_nested_retirement_spares_mullvad_traffic_and_the_next_attempt() {
    use hickory_proto::{
        op::{Message, Query},
        rr::{Name, RecordType},
    };
    use talpid_lan_forwarder::{Flow, Transport, packet as wire_packet};

    let Fixture {
        broker,
        capture,
        ordinary,
        _request,
    } = attachment().await;
    let config = config();
    let resolver = SocketAddr::new("192.0.2.53".parse().unwrap(), 53);
    let app = SocketAddr::new(config.tunnel_ipv4().unwrap().into(), 40000);
    let mut settings = home(&config, None);
    settings.route_through_mullvad = true;
    settings.endpoint_port = 51820;
    let _connected = ordinary
        .control
        .mullvad_candidate()
        .connected(vec![resolver.ip()])
        .unwrap();
    let (wire, stop_peer, mut seen) = nested_peer(
        &broker,
        ordinary,
        &mut settings,
        "[2001:db8::20]:51820".parse().unwrap(),
        resolver.ip(),
    )
    .await;
    let peer_key = settings.public_key.clone();

    // An app's own traffic through Mullvad: a DNS query which that side answers.
    let ask = |id: u16| {
        let mut query = Message::query();
        query.metadata.id = id;
        query.add_query(Query::query(
            Name::from_ascii("home.example.").unwrap(),
            RecordType::AAAA,
        ));
        let flow = Flow {
            source: resolver,
            destination: app,
            transport: Transport::Udp,
        };
        let bytes = wire_packet::udp_reply(flow, &query.to_vec().unwrap()).unwrap();
        capture.try_send(&bytes).unwrap();
    };
    let answered = async |id: u16| {
        let bytes = capture_bytes(&capture).await;
        let reply = wire_packet::parse(&bytes).unwrap();
        assert_eq!((reply.flow.source, reply.flow.destination), (resolver, app));
        assert_eq!(Message::from_vec(reply.payload).unwrap().metadata.id, id);
    };

    let feed = HomeNetworkFeed::default();
    for round in 0..3 {
        let mut settings = home(&config, None);
        settings.route_through_mullvad = true;
        settings.endpoint_port = 51820;
        settings.public_key = peer_key.clone();
        let owner = HomeRoaming::spawn(
            broker.clone(),
            settings,
            feed.subscribe(),
            NoPhysicalNetwork,
        );
        started(&owner).await;
        let request = packet(&config, false, 17, b"through Home", false, false);
        capture.try_send_to(RelayTargetId::HOME, &request).unwrap();
        assert_eq!(
            observed(&mut seen).await,
            packet(&config, false, 17, b"through Home", true, false)
        );
        assert_eq!(capture_bytes(&capture).await, application_reply(&request));

        ask(3 * round);
        owner.revoke();
        ask(3 * round + 1);
        owner.stop().await.unwrap();
        ask(3 * round + 2);
        for id in 3 * round..3 * round + 3 {
            answered(id).await;
        }
    }
    wire.abort();
    assert!(wire.await.unwrap_err().is_cancelled());
    stop_peer.await;
}

#[tokio::test]
async fn home_tunnel_roaming_joins_setup_re_resolves_and_retires_old_output() {
    let Fixture {
        broker,
        capture,
        mut ordinary,
        _request,
    } = attachment().await;
    let mut config = config();
    let (remote, mut seen) = remote(&mut config, false).await;
    let feed = HomeNetworkFeed::default();
    let (tx, mut steps) = mpsc::unbounded_channel();
    let (release, blocked) = std::sync::mpsc::channel();
    let owner = HomeRoaming::spawn(
        broker.clone(),
        home(&config, None),
        feed.subscribe(),
        Underlay {
            steps: tx,
            unblock: Some(Mutex::new(blocked)),
        },
    );
    feed.publish(1, selected_network());
    step(&mut steps, Step::Resolve(1)).await;
    step(&mut steps, Step::Prepare(1)).await;
    started(&owner).await;
    let old = owner.attempt().unwrap();
    assert_eq!(owner.status(), HomeCarrierStatus::Connecting);
    let request = packet(&config, false, 17, b"first", false, false);
    capture.try_send_to(RelayTargetId::HOME, &request).unwrap();
    assert_eq!(
        observed(&mut seen).await,
        packet(&config, false, 17, b"first", true, false)
    );
    let mut held = tokio::time::timeout(TIMEOUT, capture.reply())
        .await
        .unwrap()
        .unwrap();
    wait_for_status(
        &owner,
        |status| matches!(status, HomeCarrierStatus::Connected(seconds) if seconds > 0),
    )
    .await;

    feed.publish(2, selected_network());
    assert!(!old.current());
    assert_eq!(owner.status(), HomeCarrierStatus::Connecting);
    assert!(matches!(
        held.write(|_| panic!("retired Home wrote")),
        RelayWriteOutcome::Stale
    ));
    step(&mut steps, Step::Resolve(2)).await;
    // Loss and replacement are not delayed by joining a running resolver.
    feed.publish(3, selected_network());
    assert!(owner.attempt().is_none());
    assert!(steps.try_recv().is_err());
    let sibling = packet(&config, false, 17, b"sibling", false, false);
    capture.try_send(&sibling).unwrap();
    tokio::time::timeout(TIMEOUT, ordinary.receive.recv())
        .await
        .unwrap()
        .unwrap()
        .handoff(|bytes| assert_eq!(bytes, sibling))
        .unwrap();
    release.send(()).unwrap();

    step(&mut steps, Step::Resolve(3)).await;
    step(&mut steps, Step::Prepare(3)).await;
    started(&owner).await;
    assert!(!owner.attempt().unwrap().same_attempt(&old));
    assert_eq!(owner.status(), HomeCarrierStatus::Connecting);
    let request = packet(&config, true, 17, b"replacement", false, false);
    capture.try_send_to(RelayTargetId::HOME, &request).unwrap();
    assert_eq!(
        observed(&mut seen).await,
        packet(&config, true, 17, b"replacement", true, false)
    );
    assert_eq!(capture_bytes(&capture).await, application_reply(&request));
    wait_for_status(&owner, |status| {
        matches!(status, HomeCarrierStatus::Connected(_))
    })
    .await;

    let replacement = owner.attempt().unwrap();
    assert!(ordinary.control.current());
    broker.pause_transport();
    assert!(!ordinary.control.current());
    assert!(replacement.current());

    feed.publish(4, selected_network());
    step(&mut steps, Step::Resolve(4)).await;
    assert!(owner.attempt().is_none());
    wait_for_status(&owner, |status| status == HomeCarrierStatus::Failed).await;
    feed.publish(5, selected_network());
    step(&mut steps, Step::Resolve(5)).await;
    step(&mut steps, Step::Prepare(5)).await;
    assert!(owner.attempt().is_none());
    wait_for_status(&owner, |status| status == HomeCarrierStatus::Failed).await;
    feed.publish(6, None);
    assert_eq!(owner.status(), HomeCarrierStatus::Connecting);
    owner.revoke();
    assert_eq!(owner.status(), HomeCarrierStatus::Connecting);
    assert!(capture.try_send_to(RelayTargetId::HOME, &request).is_err());
    tokio::time::timeout(TIMEOUT, owner.stop())
        .await
        .unwrap()
        .unwrap();
    remote.stop().await;
}

#[tokio::test]
async fn home_tunnel_delete_revokes_running_attempt_and_joins_carrier() {
    let Fixture {
        broker,
        capture,
        ordinary,
        _request,
    } = attachment().await;
    let mut config = config();
    let (remote, mut seen) = remote(&mut config, false).await;
    let feed = HomeNetworkFeed::default();
    let (tx, mut steps) = mpsc::unbounded_channel();
    let owner = HomeRoaming::spawn(
        broker.clone(),
        home(&config, None),
        feed.subscribe(),
        Underlay {
            steps: tx,
            unblock: None,
        },
    );
    feed.publish(1, selected_network());
    step(&mut steps, Step::Resolve(1)).await;
    step(&mut steps, Step::Prepare(1)).await;
    started(&owner).await;
    let attempt = owner.attempt().unwrap();
    let request = packet(&config, false, 17, b"before deletion", false, false);
    capture.try_send_to(RelayTargetId::HOME, &request).unwrap();
    assert_eq!(
        observed(&mut seen).await,
        packet(&config, false, 17, b"before deletion", true, false)
    );
    let mut held_reply = tokio::time::timeout(TIMEOUT, capture.reply())
        .await
        .unwrap()
        .unwrap();

    // Mirrors the daemon observer/worker handoff on committed profile removal:
    // revoke before publishing routes, then join the retired carrier.
    owner.revoke();
    assert!(!attempt.current());
    assert!(capture.try_send_to(RelayTargetId::HOME, &request).is_err());
    assert!(matches!(
        held_reply.write(|_| panic!("deleted Home wrote")),
        RelayWriteOutcome::Stale
    ));
    tokio::time::timeout(TIMEOUT, owner.stop())
        .await
        .unwrap()
        .unwrap();
    assert!(ordinary.control.current());
    assert!(capture.try_send_to(RelayTargetId::HOME, &request).is_err());
    broker
        .acquire_home(broker.home_admission().unwrap(), fixed(), 1280)
        .unwrap();
    remote.stop().await;
}

#[tokio::test]
async fn a_restarted_server_is_asked_where_it_was_last_heard() {
    let config = config();
    let settings = home(&config, None);
    let server = PeerConfig {
        public_key: settings.private_key.public_key(),
        allowed_ips: settings.allowed_ips.clone(),
        endpoint: "[::1]:9".parse().unwrap(),
        psk: None,
        constant_packet_size: false,
    };
    let peer = |keepalive| home_carrier::home_peer(&server, keepalive, None);
    let (udp, _to_peer, mut asked) = peer_udp();
    let (output, input) = mpsc::channel(32);
    let (observed, _observations) = mpsc::channel(32);
    let mut device = DeviceBuilder::new()
        .with_udp(udp)
        .with_private_key(StaticSecret::from(settings.private_key.to_bytes()))
        .with_peer(peer(None))
        .with_ip_pair(
            RemoteSend {
                output,
                observed,
                gateway: Ipv4Addr::UNSPECIFIED,
                reply_errors: true,
            },
            RemoteReceive(input),
        )
        .build()
        .await
        .unwrap();
    // The engine moves on when the server answers from another address.
    let moved: SocketAddr = "[::1]:10".parse().unwrap();
    let key = peer(None).public_key;
    device
        .modify_peer(&key, |peer| peer.set_endpoint(Some(moved)))
        .await
        .unwrap();
    assert!(home_carrier::restart_peer(&device, peer(Some(25))).await);
    let (request, destination) = tokio::time::timeout(TIMEOUT, asked.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!((request.len(), destination), (148, moved));
    device.stop().await;
}

#[tokio::test]
async fn home_tunnel_roaming_asks_for_a_handshake_by_itself() {
    for keepalive in [None, Some(1)] {
        let first = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let port = first.local_addr().unwrap().port();
        let second = tokio::net::UdpSocket::bind((Ipv6Addr::LOCALHOST, port))
            .await
            .unwrap();
        let Fixture {
            broker,
            capture: _capture,
            _request,
            ..
        } = attachment().await;
        let config = config();
        let feed = HomeNetworkFeed::default();
        let (tx, mut steps) = mpsc::unbounded_channel();
        let mut settings = home(&config, keepalive);
        settings.endpoint_port = port;
        let owner = HomeRoaming::spawn(
            broker,
            settings,
            feed.subscribe(),
            Underlay {
                steps: tx,
                unblock: None,
            },
        );
        let mut frame = [0; 256];
        for (token, peer) in [(1, first), (3, second)] {
            feed.publish(token, selected_network());
            step(&mut steps, Step::Resolve(token)).await;
            step(&mut steps, Step::Prepare(token)).await;
            started(&owner).await;
            let (size, _) = tokio::time::timeout(TIMEOUT, peer.recv_from(&mut frame))
                .await
                .unwrap()
                .unwrap();
            assert_eq!(size, 148);
            assert_eq!(&frame[..4], &[1, 0, 0, 0]);
        }
        tokio::time::timeout(TIMEOUT, owner.stop())
            .await
            .unwrap()
            .unwrap();
    }
}

#[tokio::test]
async fn home_tunnel_roaming_partial_rollback_rebuilds_without_ordinary_change() {
    let (broker, _, _) = broker();
    let capture = broker.open_capture(None).unwrap();
    let mut config = config();
    let (remote, mut seen) = remote(&mut config, false).await;
    let feed = HomeNetworkFeed::default();
    feed.publish(1, selected_network());
    let (tx, mut steps) = mpsc::unbounded_channel();
    let owner = HomeRoaming::spawn(
        broker.clone(),
        home(&config, None),
        feed.subscribe(),
        Underlay {
            steps: tx,
            unblock: None,
        },
    );
    assert!(
        tokio::time::timeout(Duration::from_millis(50), steps.recv())
            .await
            .is_err()
    );
    capture
        .bind_partial_identity("tun17", fixed(), 1280)
        .unwrap();
    step(&mut steps, Step::Resolve(1)).await;
    step(&mut steps, Step::Prepare(1)).await;
    started(&owner).await;
    let old = owner.attempt().unwrap();
    let request = packet(&config, false, 17, b"retired", false, false);
    assert!(capture.try_send(&request).is_err());
    capture.try_send_to(RelayTargetId::HOME, &request).unwrap();
    assert_eq!(
        observed(&mut seen).await,
        packet(&config, false, 17, b"retired", true, false)
    );
    let mut held = tokio::time::timeout(TIMEOUT, capture.reply())
        .await
        .unwrap()
        .unwrap();

    let ordinary_snapshot = broker.snapshot();
    let mut change = capture.begin_handover(None, fixed(), 1280).unwrap();
    assert!(!old.current());
    change.rollback().unwrap();
    // No await between suspension and rollback: the Ordinary snapshot can
    // coalesce to its original value, but the Home incarnation is gone.
    assert_eq!(broker.snapshot(), ordinary_snapshot);
    assert!(matches!(
        held.write(|_| panic!("retired Home wrote")),
        RelayWriteOutcome::Stale
    ));
    step(&mut steps, Step::Resolve(1)).await;
    step(&mut steps, Step::Prepare(1)).await;
    started(&owner).await;
    let replacement = owner.attempt().unwrap();
    assert!(!replacement.same_attempt(&old));
    let request = packet(&config, true, 17, b"restored", false, false);
    capture.try_send_to(RelayTargetId::HOME, &request).unwrap();
    assert_eq!(
        observed(&mut seen).await,
        packet(&config, true, 17, b"restored", true, false)
    );
    assert_eq!(capture_bytes(&capture).await, application_reply(&request));

    owner.revoke();
    assert!(!replacement.current());
    assert!(capture.try_send_to(RelayTargetId::HOME, &request).is_err());
    tokio::time::timeout(TIMEOUT, owner.stop())
        .await
        .unwrap()
        .unwrap();
    remote.stop().await;
}

#[tokio::test]
async fn home_tunnel_roaming_revoked_policy_joins_late_resolver_without_admitting() {
    let (broker, _, _) = broker();
    let capture = broker.open_capture(None).unwrap();
    capture
        .bind_partial_identity("tun17", fixed(), 1280)
        .unwrap();
    let config = config();
    let feed = HomeNetworkFeed::default();
    let (tx, mut steps) = mpsc::unbounded_channel();
    let (release, blocked) = std::sync::mpsc::channel();
    let owner = HomeRoaming::spawn(
        broker.clone(),
        home(&config, None),
        feed.subscribe(),
        Underlay {
            steps: tx,
            unblock: Some(Mutex::new(blocked)),
        },
    );
    feed.publish(2, selected_network());
    step(&mut steps, Step::Resolve(2)).await;
    owner.revoke();
    let mut joining = std::pin::pin!(owner.stop());
    assert!(
        tokio::time::timeout(Duration::from_millis(50), &mut joining)
            .await
            .is_err()
    );
    let request = packet(&config, false, 17, b"disabled", false, false);
    assert!(capture.try_send_to(RelayTargetId::HOME, &request).is_err());
    release.send(()).unwrap();
    step(&mut steps, Step::Prepare(2)).await;
    tokio::time::timeout(TIMEOUT, joining)
        .await
        .unwrap()
        .unwrap();
    assert!(capture.try_send_to(RelayTargetId::HOME, &request).is_err());
    // The revoked owner neither occupies the target slot nor closes capture.
    broker
        .acquire_home(broker.home_admission().unwrap(), fixed(), 1280)
        .unwrap();
}
