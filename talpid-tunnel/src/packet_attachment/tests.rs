use super::*;
use std::{
    future::{Future, poll_fn},
    os::unix::net::UnixDatagram,
    pin::pin,
    sync::atomic::{AtomicUsize, Ordering},
    task::Poll,
    time::Duration,
};
use talpid_netstack::buffer_budget::BufferBudget;

fn config() -> TunConfig {
    let mut config = crate::tun_provider::blocking_config();
    config.addresses = vec![
        "172.27.1.1".parse().unwrap(),
        "fdf0:ce4a:801d::172:27:1:1".parse().unwrap(),
    ];
    config.mtu = 1420;
    config
}

fn sources() -> RelaySources {
    RelaySources {
        ipv4: Some("172.27.1.1".parse().unwrap()),
        ipv6: Some("fdf0:ce4a:801d::172:27:1:1".parse().unwrap()),
    }
}

#[tokio::test]
async fn home_admission_partial_never_grants_ordinary_and_retires_exactly() {
    use futures::FutureExt;

    let f = Fixture::new();
    let lease = f.broker.open_capture(None).unwrap();
    assert!(f.broker.home_admission().is_none());
    let partial = lease
        .bind_partial_identity("tun7", sources(), 1280)
        .unwrap();
    assert!(matches!(
        f.broker.acquire(&partial),
        Err(AttachmentError::CaptureUnready)
    ));
    let acquire = || {
        f.broker
            .acquire_home(f.broker.home_admission().unwrap(), sources(), 1280)
            .unwrap()
    };
    let mut home = acquire();
    assert!(!home.control.current());
    assert!(
        lease
            .try_send_to(RelayTargetId::HOME, b"premature")
            .is_err()
    );
    home.control.activate().unwrap();
    f.broker.pause_transport();
    assert!(home.control.current());
    assert!(!f.broker.snapshot().ordinary_ready);
    assert!(lease.try_send(b"ordinary").is_err());
    lease.try_send_to(RelayTargetId::HOME, b"home").unwrap();
    let packet = home.receive.recv().now_or_never().unwrap().unwrap();
    assert_eq!(packet.view().bytes(), b"home");

    let mut selected = lease
        .ingress(RelayTargetId::HOME, b"old selection")
        .unwrap();
    home.control.detach();
    let successor = acquire();
    successor.control.activate().unwrap();
    assert_eq!(selected.try_send(), Err(AttachmentError::Stale));
    home.control.detach();
    assert!(successor.control.current());
    let admission = f.broker.home_admission().unwrap();
    f.broker.close();
    assert!(!successor.control.live());
    assert!(f.broker.home_admission().is_none());
    assert!(matches!(
        f.broker.acquire_home(admission, sources(), 1280),
        Err(AttachmentError::CaptureUnready)
    ));
}

#[tokio::test]
async fn home_admission_on_equal_target_and_blocking_capture_is_independent() {
    use futures::FutureExt;

    let f = Fixture::new();
    let mut blocking = f
        .broker
        .request_configuration(config(), config(), ConfigurationPurpose::Blocking)
        .unwrap();
    let pending = f.broker.pending_request().unwrap();
    let (lease, receipt) = f.bind(&pending);
    f.broker
        .complete_capture_request(&pending, &receipt, None)
        .unwrap();
    let receipt = blocking.configured().await.unwrap();
    assert!(matches!(
        f.broker.acquire(&receipt),
        Err(AttachmentError::CaptureUnready)
    ));
    let mut home = f
        .broker
        .acquire_home(f.broker.home_admission().unwrap(), sources(), 1280)
        .unwrap();
    home.control.activate().unwrap();
    assert!(!f.broker.snapshot().ordinary_ready);
    assert!(
        pending.0.release_ready(),
        "Home does not hold the TSM cleanup receipt"
    );

    let (mut request, pending) = f.request();
    assert!(
        home.control.current(),
        "pending Connect need not suspend Home"
    );
    receipt.acknowledge(&pending).unwrap();
    let target_receipt = request.configured().await.unwrap();
    assert_eq!(receipt.generation(), target_receipt.generation());
    let mut ordinary = f.broker.acquire(&target_receipt).unwrap();
    ordinary.control.activate().unwrap();
    assert!(f.broker.snapshot().ordinary_ready);
    lease.try_send(b"ordinary").unwrap();
    let packet = ordinary.receive.recv().now_or_never().unwrap().unwrap();
    assert_eq!(packet.view().bytes(), b"ordinary");
    f.broker.pause_transport();
    assert!(!ordinary.control.live());
    assert!(!f.broker.snapshot().ordinary_ready);
    assert!(home.control.current());
    lease
        .try_send_to(RelayTargetId::HOME, b"after disconnect")
        .unwrap();
    let packet = home.receive.recv().now_or_never().unwrap().unwrap();
    assert_eq!(packet.view().bytes(), b"after disconnect");
}

#[tokio::test]
async fn home_admission_does_not_revive_old_work_after_sink_suspension() {
    use futures::FutureExt;

    let f = Fixture::new();
    let lease = f.broker.open_capture(None).unwrap();
    lease
        .bind_partial_identity("tun7", sources(), 1280)
        .unwrap();
    let stale = f.broker.home_admission().unwrap();
    let home = f
        .broker
        .acquire_home(f.broker.home_admission().unwrap(), sources(), 1280)
        .unwrap();
    home.control.activate().unwrap();
    home.send.try_send(b"old return").unwrap();
    let mut reply = lease.reply().now_or_never().unwrap().unwrap();
    let mut change = lease.begin_handover(None, sources(), 1280).unwrap();
    assert!(!home.control.live());
    assert!(f.broker.home_admission().is_none());
    change.rollback().unwrap();
    assert!(matches!(
        f.broker.acquire_home(stale, sources(), 1280),
        Err(AttachmentError::CaptureUnready)
    ));
    let successor = f
        .broker
        .acquire_home(f.broker.home_admission().unwrap(), sources(), 1280)
        .unwrap();
    successor.control.activate().unwrap();
    assert!(
        !successor
            .control
            .capability()
            .same_attempt(&home.control.capability())
    );
    assert!(matches!(
        reply.write(|_| panic!("retired output")),
        RelayWriteOutcome::Stale
    ));
    (lease.revoker())();
    assert!(!successor.control.live());
}

struct Fixture {
    broker: AttachmentBroker,
    application: BufferBudget,
    capture: BufferBudget,
    control: BufferBudget,
}
impl Fixture {
    fn new() -> Self {
        let root = BufferBudget::new(64 * 1024 * 1024);
        let application = root.reserve(22 * 1024 * 1024).unwrap().region().unwrap();
        let capture = root.reserve(2 * 1024 * 1024).unwrap().region().unwrap();
        let control = root.reserve(8 * 1024 * 1024).unwrap().region().unwrap();
        let broker = AttachmentBroker::new(
            Arc::new(application.clone()),
            Arc::new(capture.clone()),
            Arc::new(control.clone()),
        )
        .unwrap();
        broker.set_mode(AttachmentMode::ManagedRequired).unwrap();
        Self {
            broker,
            application,
            capture,
            control,
        }
    }
    fn request(&self) -> (ConfigurationRequest, PendingCaptureRequest) {
        let request = self.broker.request_capture(config()).unwrap();
        (request, self.broker.pending_request().unwrap())
    }
    fn bind(&self, request: &PendingCaptureRequest) -> (CaptureLease, CaptureReceipt) {
        let lease = self.broker.open_capture(Some(request)).unwrap();
        let receipt = lease
            .bind_observed_identity("tun7", 0xf123_4567_0000_0063, sources(), 1420)
            .unwrap();
        (lease, receipt)
    }
    async fn active(&self) -> (ConfigurationRequest, CaptureLease, TransportPair) {
        let (mut request, pending) = self.request();
        let (lease, receipt) = self.bind(&pending);
        self.broker.acknowledge(&pending, &receipt).unwrap();
        let receipt = request.configured().await.unwrap();
        let pair = self.broker.acquire(&receipt).unwrap();
        pair.control.activate().unwrap();
        (request, lease, pair)
    }
}

#[tokio::test]
async fn home_nested_admission_requires_exact_mullvad_connected_owner() {
    let f = Fixture::new();
    let (request, capture, first) = f.active().await;
    let changes = f.broker.mullvad_carrier_changes();
    let candidate = first.control.mullvad_candidate();
    let resolver = "192.0.2.53".parse().unwrap();
    assert!(first.control.current());
    assert!(
        changes.borrow().is_none(),
        "Ordinary is ready during Connecting"
    );

    let old_guard = candidate.connected(vec![resolver]).unwrap();
    let admission = changes.borrow().clone().unwrap();
    assert_eq!(admission.dns_servers.as_ref(), &[resolver]);
    assert!(
        admission
            .context
            .matches_attempt(&first.control.capability())
    );
    let home = f
        .broker
        .acquire_home(f.broker.home_admission().unwrap(), sources(), 1280)
        .unwrap();
    assert!(admission.bind_home(&home.control));
    home.control.activate().unwrap();
    let scope = admission.scope(resolver).unwrap();

    first.control.detach();
    assert!(changes.borrow().is_none());
    assert!(!home.control.live());
    assert!(!scope.current());
    drop((home, capture, request));

    let (_request, _capture, next) = f.active().await;
    assert!(next.control.current());
    assert!(changes.borrow().is_none());
    assert!(candidate.connected(vec![resolver]).is_none());
    let next_guard = next
        .control
        .mullvad_candidate()
        .connected(vec![resolver])
        .unwrap();
    let next_admission = changes.borrow().clone().unwrap();
    drop(old_guard);
    assert!(next_admission.current());
    drop(next_guard);
    assert!(changes.borrow().is_none());
    assert!(!next_admission.current());
    assert!(
        next.control.current(),
        "revoking nested leaves Ordinary alone"
    );
}

#[tokio::test]
async fn home_nested_accepts_connected_during_sink_handover() {
    let f = Fixture::new();
    let (_request, lease, ordinary) = f.active().await;
    let carrier = f.broker.mullvad_carrier_changes();
    let candidate = ordinary.control.mullvad_candidate();
    let mut handover = lease.begin_handover(None, sources(), 1280).unwrap();
    assert!(ordinary.control.live());
    assert!(!ordinary.control.current());

    let connected = candidate
        .connected(vec!["192.0.2.53".parse().unwrap()])
        .expect("Connected accepted for the live attempt during handover");
    assert!(carrier.borrow().is_none());
    handover.rollback().unwrap();

    let admission = carrier.borrow().clone().unwrap();
    assert!(
        admission
            .context
            .matches_attempt(&ordinary.control.capability())
    );
    drop(connected);
    assert!(!admission.current());
    assert!(ordinary.control.current());
}

#[tokio::test]
async fn home_nested_udp_keeps_both_ports_and_revokes_queued_ingress() {
    use talpid_lan_forwarder::{Flow, Transport, packet};

    let f = Fixture::new();
    let (_request, capture, mut pair) = f.active().await;
    let candidate = pair.control.mullvad_candidate();
    let guard = candidate.connected(vec![]).unwrap();
    let context = pair.control.capability().socket_context().unwrap();
    let peer = "192.0.2.90:51820".parse().unwrap();
    let home = f
        .broker
        .acquire_home(f.broker.home_admission().unwrap(), sources(), 1280)
        .unwrap();
    let mut socket = f
        .broker
        .open_managed_udp(&context, &home.control, peer)
        .unwrap();
    let send = socket.sender();
    let local = send.local_addr();

    send.send_to(b"query").await.unwrap();
    pair.receive
        .recv()
        .await
        .unwrap()
        .handoff(|bytes| {
            let query = packet::parse(bytes).unwrap();
            assert_eq!((query.flow.source, query.flow.destination), (local, peer));
            assert_eq!(query.payload, b"query");
        })
        .unwrap();

    for (port, data) in [(53, b"ordinary".as_slice()), (51820, b"private".as_slice())] {
        let mut source = peer;
        source.set_port(port);
        let bytes = packet::udp_reply(
            Flow {
                source: local,
                destination: source,
                transport: Transport::Udp,
            },
            data,
        )
        .unwrap();
        let reply = pair
            .control
            .capability()
            .packet(RelayBuffer::copy_from(&bytes, &f.application).unwrap())
            .unwrap();
        pair.send.send_packet(reply).await.unwrap();
    }
    let mut buffer = [0; 64];
    let (len, from) = tokio::time::timeout(Duration::from_secs(5), socket.recv_from(&mut buffer))
        .await
        .unwrap()
        .unwrap();
    assert_eq!((&buffer[..len], from), (b"private".as_slice(), peer));
    let mut ordinary = capture.reply().await.unwrap();
    assert!(matches!(
        ordinary.write(|bytes| {
            assert_eq!(packet::parse(bytes).unwrap().payload, b"ordinary");
            Ok(bytes.len())
        }),
        RelayWriteOutcome::Written
    ));

    send.send_to(b"queued before revocation").await.unwrap();
    let inbound = packet::udp_reply(
        Flow {
            source: local,
            destination: peer,
            transport: Transport::Udp,
        },
        b"queued reply before revocation",
    )
    .unwrap();
    let inbound = pair
        .control
        .capability()
        .packet(RelayBuffer::copy_from(&inbound, &f.application).unwrap())
        .unwrap();
    pair.send.send_packet(inbound).await.unwrap();
    drop(guard);
    assert_eq!(
        pair.receive
            .recv()
            .await
            .unwrap()
            .handoff(|_| panic!("nested bytes after revocation")),
        Err(RelayFlowError::Stale),
    );
    assert!(pair.control.current());
    assert!(send.send_to(b"after revocation").await.is_err());
    assert_eq!(
        socket.recv_from(&mut buffer).await.unwrap_err().kind(),
        io::ErrorKind::BrokenPipe
    );
}

/// One Home attempt whose outer UDP goes through a connected Mullvad attempt.
struct NestedHome {
    home: TransportPair,
    socket: ManagedUdpSocket,
}

const NESTED_PEER: &str = "192.0.2.90:51820";

impl NestedHome {
    fn open(f: &Fixture) -> Self {
        let admission = f.broker.mullvad_carrier_changes().borrow().clone().unwrap();
        let home = f
            .broker
            .acquire_home(f.broker.home_admission().unwrap(), sources(), 1280)
            .unwrap();
        let socket = f
            .broker
            .open_managed_udp(
                &admission.context,
                &home.control,
                NESTED_PEER.parse().unwrap(),
            )
            .unwrap();
        assert!(admission.bind_home(&home.control));
        home.control.activate().unwrap();
        Self { home, socket }
    }
}

/// Hand every queued packet to the simulated Mullvad device and return the ones that left.
fn departures(receive: &mut TransportReceive) -> Vec<Vec<u8>> {
    use futures::FutureExt;

    std::iter::from_fn(|| receive.recv().now_or_never())
        .filter_map(|packet| packet.unwrap().handoff(<[u8]>::to_vec).ok())
        .collect()
}

#[tokio::test]
async fn home_nested_retirement_stops_queued_datagrams_and_spares_mullvad() {
    let f = Fixture::new();
    let (_request, capture, mut pair) = f.active().await;
    let _connected = pair.control.mullvad_candidate().connected(vec![]).unwrap();
    let NestedHome { home, socket } = NestedHome::open(&f);
    let send = socket.sender();

    capture.try_send(b"app before").unwrap();
    send.send_to(&[0x5a; 4096]).await.unwrap();
    send.send_to(b"queued").await.unwrap();
    capture.try_send(b"app behind").unwrap();
    let app = pair.receive.recv().await.unwrap();
    assert_eq!(app.handoff(<[u8]>::to_vec).unwrap(), b"app before");
    let first_fragment = pair.receive.recv().await.unwrap();
    first_fragment.handoff(|_| ()).unwrap();
    let dequeued_fragment = pair.receive.recv().await.unwrap();

    home.control.detach();
    assert_eq!(
        dequeued_fragment.handoff(|_| ()),
        Err(RelayFlowError::Stale),
        "a dequeued fragment left after Home retired"
    );
    assert_eq!(departures(&mut pair.receive), [b"app behind"]);
    assert!(send.send_to(b"late").await.is_err());
    assert!(departures(&mut pair.receive).is_empty());

    // The same Mullvad connection carries the app and the next attempt.
    capture.try_send(b"app after").unwrap();
    assert_eq!(departures(&mut pair.receive), [b"app after"]);
    let next = NestedHome::open(&f);
    next.socket.sender().send_to(b"next").await.unwrap();
    drop((home, socket));
    let sent = departures(&mut pair.receive);
    assert_eq!(sent.len(), 1, "the old attempt retired its successor");
    let sent = talpid_lan_forwarder::packet::parse(&sent[0]).unwrap();
    assert_eq!(sent.payload, b"next");
}

#[tokio::test]
async fn home_nested_retirement_stops_a_send_waiting_for_capacity() {
    let f = Fixture::new();
    let (_request, capture, mut pair) = f.active().await;
    let _connected = pair.control.mullvad_candidate().connected(vec![]).unwrap();
    let NestedHome { home, socket } = NestedHome::open(&f);
    let send = socket.sender();
    for _ in 0..PACKET_CAPACITY {
        capture.try_send(b"app").unwrap();
    }

    // Home retires and room appears after this very poll found the queue full.
    let bridge = pair.control.attempt.bridge.clone();
    *bridge.wait_hook.lock().unwrap() = Some(Box::new({
        let bridge = bridge.clone();
        move || {
            std::thread::scope(|scope| scope.spawn(|| home.control.detach()).join()).unwrap();
            bridge.queues.lock().unwrap().outbound.pop_front().unwrap();
            bridge.wake();
        }
    }));
    let _ = send.send_to(b"in progress").await;
    let left = departures(&mut pair.receive);
    let nested = left.iter().filter(|bytes| *bytes != b"app").count();
    assert_eq!((left.len(), nested), (PACKET_CAPACITY - 1, 0));
}

#[tokio::test]
async fn home_nested_retirement_ends_a_blocked_send() {
    for retire_home in [true, false] {
        let f = Fixture::new();
        let (_request, capture, pair) = f.active().await;
        let connected = pair.control.mullvad_candidate().connected(vec![]).unwrap();
        let NestedHome { home, socket } = NestedHome::open(&f);
        let send = socket.sender();
        for _ in 0..PACKET_CAPACITY {
            capture.try_send(b"app").unwrap();
        }
        let (full, waiting) = tokio::sync::oneshot::channel();
        *pair.control.attempt.bridge.wait_hook.lock().unwrap() =
            Some(Box::new(move || full.send(()).unwrap()));
        let blocked = tokio::spawn(async move { send.send_to(b"blocked").await });
        waiting.await.unwrap();
        if retire_home {
            home.control.detach();
        } else {
            drop(connected);
        }
        tokio::time::timeout(Duration::from_secs(5), blocked)
            .await
            .expect("a retired send kept waiting for capacity")
            .unwrap()
            .unwrap_err();
    }
}

#[tokio::test]
async fn home_nested_socket_belongs_to_one_live_home_attempt() {
    let f = Fixture::new();
    let (_request, _capture, mut pair) = f.active().await;
    let _connected = pair.control.mullvad_candidate().connected(vec![]).unwrap();
    let context = pair.control.capability().socket_context().unwrap();
    let peer = NESTED_PEER.parse().unwrap();
    let refused = |control: &AttemptControl| {
        let socket = f.broker.open_managed_udp(&context, control, peer);
        assert_eq!(socket.err().unwrap().kind(), io::ErrorKind::BrokenPipe);
    };
    refused(&pair.control);

    let NestedHome { home, socket } = NestedHome::open(&f);
    refused(&home.control);
    socket.sender().send_to(b"first socket").await.unwrap();
    assert_eq!(departures(&mut pair.receive).len(), 1);

    let foreign = Fixture::new();
    let (_foreign_request, _foreign_capture, _foreign_pair) = foreign.active().await;
    let foreign = foreign
        .broker
        .acquire_home(foreign.broker.home_admission().unwrap(), sources(), 1280)
        .unwrap();
    refused(&foreign.control);

    home.control.detach();
    refused(&home.control);
    let retired = f
        .broker
        .acquire_home(f.broker.home_admission().unwrap(), sources(), 1280)
        .unwrap();
    retired.control.detach();
    refused(&retired.control);
}

#[tokio::test]
async fn home_tunnel_feedback_and_return_backpressure_keep_exact_authority() {
    use futures::FutureExt;

    let f = Fixture::new();
    let (mut request, pending) = f.request();
    let (lease, receipt) = f.bind(&pending);
    f.broker.acknowledge(&pending, &receipt).unwrap();
    let receipt = request.configured().await.unwrap();
    let mut ordinary = f.broker.acquire(&receipt).unwrap();
    ordinary.control.activate().unwrap();
    let acquire_home = || {
        f.broker
            .acquire_target(&receipt, RelayTargetId::HOME, sources(), 1280)
            .unwrap()
    };
    let home = acquire_home();
    home.control.activate().unwrap();
    let mut oversized = vec![0; 1281];
    oversized[0] = 0x45;
    oversized[2..4].copy_from_slice(&1281u16.to_be_bytes());
    oversized[6] = 0x40;
    oversized[9] = 253;
    oversized[12..16].copy_from_slice(&sources().ipv4.unwrap().octets());
    oversized[16..20].copy_from_slice(&[192, 0, 2, 4]);
    let enqueue = || lease.try_send_to(RelayTargetId::HOME, &oversized);
    let attempt = home.control.capability();
    enqueue().unwrap();
    let mut feedback = lease.reply().now_or_never().unwrap().unwrap();
    assert!(matches!(
        feedback.write(|_| Err(io::ErrorKind::WouldBlock.into())),
        RelayWriteOutcome::Retry
    ));
    let mut change = lease.begin_handover(None, sources(), 1420).unwrap();
    assert!(home.send.ready().now_or_never().is_none());
    change.rollback().unwrap();
    assert!(home.control.current());
    assert!(matches!(
        feedback.write(|_| panic!("pre-suspension ICMP revived")),
        RelayWriteOutcome::Stale
    ));
    enqueue().unwrap();
    let mut feedback = lease.reply().now_or_never().unwrap().unwrap();
    assert!(matches!(
        feedback.write(|bytes| Ok(bytes.len())),
        RelayWriteOutcome::Written
    ));

    for _ in 0..PACKET_CAPACITY {
        home.send.try_send(b"queued home reply").unwrap();
    }
    let mut held = pin!(
        home.send.send_packet(
            attempt
                .packet(RelayBuffer::copy_from(b"held home reply", &f.application,).unwrap())
                .unwrap()
        )
    );
    assert!(held.as_mut().now_or_never().is_none());
    assert_eq!(enqueue(), Err(AttachmentError::Full));
    lease.try_send(b"still receives Ordinary").unwrap();
    assert_eq!(
        ordinary
            .receive
            .recv()
            .now_or_never()
            .unwrap()
            .unwrap()
            .view()
            .bytes(),
        b"still receives Ordinary"
    );
    ordinary.send.try_send(b"still writes Ordinary").unwrap();
    // The round-robin writer last consumed Home, so Ordinary goes first.
    let mut next = lease.reply().now_or_never().unwrap().unwrap();
    assert!(matches!(
        next.write(|bytes| {
            assert_eq!(bytes, b"still writes Ordinary");
            Ok(bytes.len())
        }),
        RelayWriteOutcome::Written
    ));
    let mut retired = lease.reply().now_or_never().unwrap().unwrap();
    home.control.detach();
    assert_eq!(
        held.as_mut().now_or_never(),
        Some(Err(AttachmentError::Stale))
    );
    let successor = acquire_home();
    successor.control.activate().unwrap();
    assert!(matches!(
        retired.write(|_| panic!("retired Home wrote on successor")),
        RelayWriteOutcome::Stale
    ));
    assert!(lease.reply().now_or_never().is_none());
    assert!(ordinary.control.current());
}

#[tokio::test]
async fn owned_packets_wait_for_capacity_in_both_directions() {
    use futures::FutureExt;
    let f = Fixture::new();
    let (request, lease, mut pair) = f.active().await;
    let capability = pair.control.capability();
    for index in 0..PACKET_CAPACITY {
        lease.try_send(&index.to_be_bytes()).unwrap();
        pair.send.try_send(&index.to_be_bytes()).unwrap();
    }
    let mut pending = lease
        .ingress(RelayTargetId::MULLVAD, b"outbound-capacity-plus-one")
        .unwrap();
    let inbound = capability
        .packet(RelayBuffer::copy_from(b"inbound-capacity-plus-one", &f.application).unwrap())
        .unwrap();
    let mut send = Box::pin(pair.send.send_packet(inbound));
    assert!(send.as_mut().now_or_never().is_none());
    assert!(pending.send().now_or_never().is_none());
    pair.receive.recv().await.unwrap();
    let mut reply = lease.reply().await.unwrap();
    assert!(matches!(
        reply.write(|bytes| Ok(bytes.len())),
        RelayWriteOutcome::Written
    ));
    drop(reply);
    send.await.unwrap();
    pending.send().await.unwrap();
    let (writer, consumer) = UnixDatagram::pair().unwrap();
    for index in 1..=PACKET_CAPACITY {
        let packet = pair.receive.recv().await.unwrap();
        packet.handoff(|bytes| writer.send(bytes).unwrap()).unwrap();
        let mut bytes = [0; 64];
        let count = consumer.recv(&mut bytes).unwrap();
        if index == PACKET_CAPACITY {
            assert_eq!(&bytes[..count], b"outbound-capacity-plus-one");
        } else {
            assert_eq!(&bytes[..count], index.to_be_bytes());
        }
        let mut reply = lease.reply().await.unwrap();
        assert!(matches!(
            reply.write(|bytes| writer.send(bytes)),
            RelayWriteOutcome::Written
        ));
        let count = consumer.recv(&mut bytes).unwrap();
        if index == PACKET_CAPACITY {
            assert_eq!(&bytes[..count], b"inbound-capacity-plus-one");
        } else {
            assert_eq!(&bytes[..count], index.to_be_bytes());
        }
    }
    drop((pending, capability, pair, lease, request));
    assert_eq!(f.application.used(), 0);
}

#[tokio::test]
async fn ordinary_ingress_retains_the_dns_admission_scope_through_handoff() {
    use talpid_lan_forwarder::{
        Flow, ReceiveScope, Transport, packet, packet_receiver::PacketReceiver,
    };

    let f = Fixture::new();
    let (_request, lease, mut pair) = f.active().await;
    let buffers = Arc::new(BufferBudget::new(32 * 1024 * 1024));
    let mut receiver = PacketReceiver::new(buffers, 1420).unwrap();
    let app: std::net::SocketAddr = "172.27.1.1:49152".parse().unwrap();
    let resolver: std::net::SocketAddr = "192.0.2.53:53".parse().unwrap();
    let wire = packet::udp_reply(
        Flow {
            source: resolver,
            destination: app,
            transport: Transport::Udp,
        },
        b"ordinary DNS passthrough",
    )
    .unwrap();
    let mut original = || {
        let scope = ReceiveScope::new(app.ip(), resolver.ip(), &f.capture).unwrap();
        let mut completed = receiver.ingest(&scope, &wire).unwrap().unwrap();
        assert_eq!(completed.packet().unwrap().flow.destination, resolver);
        let original = completed.pop_original().unwrap().unwrap();
        (scope, original)
    };

    let baseline = f.application.used();
    let (_scope, dns) = original();
    lease
        .ingress_original(app.ip(), dns)
        .unwrap()
        .try_send()
        .unwrap();
    pair.receive
        .recv()
        .await
        .unwrap()
        .handoff(|bytes| assert_eq!(bytes, wire))
        .unwrap();
    assert_eq!(f.application.used(), baseline);

    for revoke_after_dequeue in [false, true] {
        let (scope, dns) = original();
        lease
            .ingress_original(app.ip(), dns)
            .unwrap()
            .try_send()
            .unwrap();
        assert!(f.application.used() > baseline);
        if !revoke_after_dequeue {
            scope.revoke();
        }
        let transport = pair.receive.recv().await.unwrap();
        if revoke_after_dequeue {
            scope.revoke();
        }
        let weak = scope.downgrade();
        drop(scope);
        assert!(weak.upgrade().is_some());
        let outcome = talpid_netstack::raw_packet::handoff(transport, &f.application, |_| {
            panic!("retired DNS original reached Ordinary handoff");
        });
        assert_eq!(outcome, Err(RelayFlowError::Stale));
        assert_eq!(f.application.used(), baseline);
        assert!(weak.upgrade().is_none());
    }
}

#[tokio::test]
async fn home_admission_pinned_ingress_cannot_cross_scope_or_sink_revision() {
    use talpid_lan_forwarder::{
        Flow, ReceiveScope, Transport, packet, packet_receiver::PacketReceiver,
    };

    let f = Fixture::new();
    let (_request, lease, mut pair) = f.active().await;
    let mut receiver =
        PacketReceiver::new(Arc::new(BufferBudget::new(32 * 1024 * 1024)), 1420).unwrap();
    let app: std::net::SocketAddr = "172.27.1.1:49152".parse().unwrap();
    let resolver: std::net::SocketAddr = "192.0.2.53:53".parse().unwrap();
    let wire = packet::udp_reply(
        Flow {
            source: resolver,
            destination: app,
            transport: Transport::Udp,
        },
        b"one exact resolver datagram",
    )
    .unwrap();
    for cut in ["none", "scope", "sink"] {
        let context = pair.control.capability().socket_context().unwrap();
        let scope = ReceiveScope::new(app.ip(), resolver.ip(), &f.capture).unwrap();
        let original = receiver
            .ingest(&scope, &wire)
            .unwrap()
            .unwrap()
            .pop_original()
            .unwrap()
            .unwrap();
        lease
            .ingress_pinned(&context, original)
            .unwrap()
            .try_send()
            .unwrap();
        if cut == "scope" {
            scope.revoke();
        }
        let queued = pair.receive.recv().await.unwrap();
        if cut == "sink" {
            let mut replacement = lease.begin_handover(None, sources(), 1420).unwrap();
            replacement.rollback().unwrap();
            assert!(!context.current());
            assert!(pair.control.current());
        }
        let result = queued.handoff_owned(&f.application, |bytes| bytes);
        if cut == "none" {
            assert_eq!(result.unwrap(), wire);
        } else {
            assert_eq!(result, Err(RelayFlowError::Stale));
        }
    }
    lease.try_send(b"carrier still open").unwrap();
    pair.receive
        .recv()
        .await
        .unwrap()
        .handoff(|bytes| assert_eq!(bytes, b"carrier still open"))
        .unwrap();
}

#[tokio::test]
async fn home_admission_pinned_dns_fragments_use_real_wire_tuple_and_one_scope() {
    use talpid_lan_forwarder::{Flow, ReceiveScope, Transport, packet_receiver::PacketReceiver};

    let f = Fixture::new();
    let (_request, lease, mut pair) = f.active().await;
    let budget = Arc::new(BufferBudget::new(32 * 1024 * 1024));
    let mut wire_receiver = PacketReceiver::new(budget.clone(), 1420).unwrap();
    let context = pair.control.capability().socket_context().unwrap();
    let source = "172.27.1.1:49152".parse().unwrap();
    let destination = "192.0.2.53:53".parse().unwrap();
    let flow = Flow {
        source,
        destination,
        transport: Transport::Udp,
    };
    let app_scope =
        ReceiveScope::new(source.ip(), "198.18.0.53".parse().unwrap(), &f.capture).unwrap();
    let wire_scope = ReceiveScope::new(source.ip(), destination.ip(), &f.capture).unwrap();
    let payload = vec![0x5a; 4096];
    let mut outgoing = wire_receiver
        .udp_ingress(app_scope.clone(), flow, 1280, &payload)
        .unwrap();
    let mut fragments = 0;
    let mut completed = false;
    while let Some(packet) = outgoing.take_packet(&f.capture).unwrap() {
        fragments += 1;
        lease
            .ingress_pinned(&context, packet)
            .unwrap()
            .try_send()
            .unwrap();
        pair.receive
            .recv()
            .await
            .unwrap()
            .handoff(|bytes| {
                assert!(bytes.len() <= 1280);
                if let Some(datagram) = wire_receiver.ingest(&wire_scope, bytes).unwrap() {
                    let received = datagram.packet().unwrap();
                    assert_eq!(received.flow, flow);
                    assert_eq!(received.payload, payload);
                    assert!(!completed);
                    completed = true;
                }
            })
            .unwrap();
    }
    assert!(fragments > 1 && completed);

    let mut outgoing = wire_receiver
        .udp_ingress(app_scope.clone(), flow, 1280, &payload)
        .unwrap();
    let stale = outgoing.take_packet(&f.capture).unwrap().unwrap();
    let mut queued = lease.ingress_pinned(&context, stale).unwrap();
    queued.try_send().unwrap();
    app_scope.revoke();
    assert!(matches!(
        outgoing.take_packet(&f.capture),
        Err(talpid_lan_forwarder::packet_receiver::IpError::Stale)
    ));
    let packet = pair.receive.recv().await.unwrap();
    assert_eq!(
        packet.handoff(|_| panic!("retired fragment reached carrier")),
        Err(RelayFlowError::Stale)
    );
}

#[tokio::test]
async fn home_admission_managed_udp_returns_credit_on_pre_send_setup_failure() {
    use talpid_lan_forwarder::ReceiveScope;

    let f = Fixture::new();
    let (_request, _lease, pair) = f.active().await;
    let context = pair.control.capability().socket_context().unwrap();
    let source = "172.27.1.1".parse().unwrap();
    let peer = "192.0.2.53:53".parse().unwrap();
    let scope = ReceiveScope::new(source, "198.18.0.53".parse().unwrap(), &f.capture).unwrap();
    let _pressure = f
        .application
        .reserve(f.application.limit() - f.application.used() - 65536)
        .unwrap();
    let before = f.application.used();
    let error = f
        .broker
        .exchange_managed_dns_udp(&context, scope, peer, b"query".to_vec())
        .await
        .unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::OutOfMemory);
    assert_eq!(
        f.application.used(),
        before,
        "an unused tuple must refund its credit"
    );
}

#[tokio::test]
async fn home_admission_managed_udp_reaps_expired_credit_before_a_new_admission() {
    use talpid_lan_forwarder::ReceiveScope;

    let f = Fixture::new();
    let (_request, _lease, mut pair) = f.active().await;
    let context = pair.control.capability().socket_context().unwrap();
    let source = "172.27.1.1".parse().unwrap();
    let peer = "192.0.2.53:53".parse().unwrap();
    let scope = ReceiveScope::new(source, "198.18.0.53".parse().unwrap(), &f.capture).unwrap();
    let baseline = f.application.used();
    {
        let mut exchange = pin!(f.broker.exchange_managed_dns_udp(
            &context,
            scope.clone(),
            peer,
            b"first".to_vec()
        ));
        poll_fn(|cx| {
            assert!(exchange.as_mut().poll(cx).is_pending());
            Poll::Ready(())
        })
        .await;
        drop(pair.receive.recv().await.unwrap());
    }
    assert_eq!(
        f.application.used(),
        baseline + 65536,
        "submitted tuple must be quarantined"
    );
    f.broker
        .inner
        .managed_udp
        .lock()
        .unwrap()
        .expire_test_quarantine();
    let _pressure = f
        .application
        .reserve(f.application.limit() - f.application.used())
        .unwrap();
    let before = f.application.used();
    let mut next =
        Box::pin(
            f.broker
                .exchange_managed_dns_udp(&context, scope, peer, b"second".to_vec()),
        );
    poll_fn(|cx| {
        let _ = next.as_mut().poll(cx);
        Poll::Ready(())
    })
    .await;
    drop(next);
    assert_eq!(
        f.application.used(),
        before - 65536,
        "an idle expired tuple must be reaped on admission"
    );
}

#[tokio::test]
async fn home_admission_connected_udp_owns_fragmented_reply_on_exact_mullvad_attempt() {
    use talpid_lan_forwarder::{
        Flow, ReceiveScope, Transport, packet, packet_receiver::PacketReceiver,
    };

    let f = Fixture::new();
    let (_request, lease, mut pair) = f.active().await;
    let context = pair.control.capability().socket_context().unwrap();
    let peer: std::net::SocketAddr = "192.0.2.53:53".parse().unwrap();
    let source: std::net::IpAddr = "172.27.1.1".parse().unwrap();
    let scope = ReceiveScope::new(source, "198.18.0.53".parse().unwrap(), &f.capture).unwrap();
    let home = f
        .broker
        .acquire_home(f.broker.home_admission().unwrap(), sources(), 1280)
        .unwrap();
    home.control.activate().unwrap();
    let exchange =
        f.broker
            .exchange_managed_dns_udp(&context, scope.clone(), peer, b"udp query".to_vec());
    let carrier = async {
        let request = pair.receive.recv().await.unwrap();
        let local = request
            .handoff(|bytes| {
                let packet = packet::parse(bytes).unwrap();
                assert_eq!(packet.flow.destination, peer);
                assert_eq!(packet.payload, b"udp query");
                packet.flow.source
            })
            .unwrap();
        let flow = Flow {
            source: peer,
            destination: local,
            transport: Transport::Udp,
        };
        let forged = packet::udp_reply(
            Flow {
                source: local,
                destination: peer,
                transport: Transport::Udp,
            },
            b"different carrier",
        )
        .unwrap();
        let forged = home
            .control
            .capability()
            .packet(RelayBuffer::copy_from(&forged, &f.application).unwrap())
            .unwrap();
        home.send.send_packet(forged).await.unwrap();
        let encoder =
            PacketReceiver::new(Arc::new(BufferBudget::new(32 * 1024 * 1024)), 1280).unwrap();
        let answer = vec![0xf1; 4096];
        let wire_scope = ReceiveScope::new(peer.ip(), local.ip(), &f.capture).unwrap();
        let mut batch = encoder
            .udp_ingress(wire_scope, flow, 1280, &answer)
            .unwrap();
        let mut replies = Vec::new();
        while let Some(reply) = batch.take_packet(&f.application).unwrap() {
            replies.push(pair.control.capability().original_packet(reply).unwrap());
        }
        assert!(replies.len() > 1);
        for reply in replies.into_iter().rev() {
            pair.send.send_packet(reply).await.unwrap();
        }
        answer
    };
    let (actual, expected) = tokio::time::timeout(Duration::from_secs(5), async {
        tokio::join!(exchange, carrier)
    })
    .await
    .unwrap();
    assert_eq!(actual.unwrap(), expected);
    let mut ordinary = lease.reply().await.unwrap();
    assert!(matches!(
        ordinary.write(|bytes| {
            assert_eq!(packet::parse(bytes).unwrap().payload, b"different carrier");
            Ok(bytes.len())
        }),
        RelayWriteOutcome::Written
    ));
}

#[tokio::test]
async fn capacity_waits_cancel_without_crossing_attempt_or_sink() {
    use futures::FutureExt;
    for close in [false, true] {
        let f = Fixture::new();
        let (request, lease, pair) = f.active().await;
        for _ in 0..PACKET_CAPACITY {
            lease.try_send(b"held").unwrap();
            pair.send.try_send(b"held").unwrap();
        }
        let mut pending = lease
            .ingress(RelayTargetId::MULLVAD, b"stale-egress")
            .unwrap();
        let packet = pair
            .control
            .capability()
            .packet(RelayBuffer::copy_from(b"stale-return", &f.application).unwrap())
            .unwrap();
        let mut send = Box::pin(pair.send.send_packet(packet));
        assert!(send.as_mut().now_or_never().is_none());
        assert!(pending.send().now_or_never().is_none());
        if close {
            f.broker.close();
        } else {
            pair.control.detach();
        }
        assert!(send.await.is_err());
        assert!(pending.send().await.is_err());
        drop((pending, pair, lease, request));
        assert_eq!(f.application.used(), 0);
    }
    // Subscribe before a capacity change, but first poll only afterward: no lost wake.
    let f = Fixture::new();
    let (request, lease, mut pair) = f.active().await;
    for _ in 0..PACKET_CAPACITY {
        lease.try_send(b"old").unwrap();
    }
    let mut pending = lease
        .ingress(
            RelayTargetId::MULLVAD,
            b"must-not-cross-identical-successor",
        )
        .unwrap();
    assert!(pending.send().now_or_never().is_none());
    pair.receive.recv().await.unwrap();
    pending.send().await.unwrap();
    let mut stale = lease
        .ingress(RelayTargetId::MULLVAD, b"stale-unpolled")
        .unwrap();
    pair.control.detach();
    let receipt = match &*request.status.borrow() {
        RequestStatus::Ready(outcome) => outcome.receipt.clone(),
        _ => unreachable!(),
    };
    let successor = f.broker.acquire(&receipt).unwrap();
    successor.control.activate().unwrap();
    assert!(stale.send().await.is_err());
    drop((pending, stale, successor, pair, lease, request));
    assert_eq!(f.application.used(), 0);

    // A capacity-blocked ingress selection is tied to its original descriptor.
    // An eligible already-attached return may follow a coordinated sink change,
    // but can never write through the predecessor selector.
    let f = Fixture::new();
    let (request, lease, pair) = f.active().await;
    for _ in 0..PACKET_CAPACITY {
        lease.try_send(b"held-egress").unwrap();
        pair.send.try_send(b"held-return").unwrap();
    }
    let old_sink = lease.capability().unwrap().sink().unwrap();
    let mut pending = lease
        .ingress(RelayTargetId::MULLVAD, b"old-sink-pending")
        .unwrap();
    let packet = pair
        .control
        .capability()
        .packet(RelayBuffer::copy_from(b"retained-same-attempt-return", &f.application).unwrap())
        .unwrap();
    let mut send = Box::pin(pair.send.send_packet(packet));
    assert!(send.as_mut().now_or_never().is_none());
    assert!(pending.send().now_or_never().is_none());
    let change = lease.begin_handover(None, sources(), 1420).unwrap();
    assert!(pending.send().await.is_err());
    assert!(send.as_mut().now_or_never().is_none());
    change.bind_identity("tun8", None, sources(), 1420).unwrap();
    let sink = lease.capability().unwrap().sink().unwrap();
    let mut reply = lease.reply().await.unwrap();
    assert!(matches!(
        reply.write_to(&old_sink, |_| panic!("old sink crossed")),
        RelayWriteOutcome::Retry
    ));
    assert!(matches!(
        reply.write_to(&sink, |bytes| Ok(bytes.len())),
        RelayWriteOutcome::Written
    ));
    drop(reply);
    send.await.unwrap();
    for _ in 1..PACKET_CAPACITY {
        drop(lease.reply().await.unwrap());
    }
    let (writer, consumer) = UnixDatagram::pair().unwrap();
    let mut reply = lease.reply().await.unwrap();
    assert!(matches!(
        reply.write_to(&sink, |bytes| writer.send(bytes)),
        RelayWriteOutcome::Written
    ));
    let mut bytes = [0; 64];
    let count = consumer.recv(&mut bytes).unwrap();
    assert_eq!(&bytes[..count], b"retained-same-attempt-return");
    drop((reply, pending, pair, change, lease, request));
    assert_eq!(f.application.used(), 0);

    // Force a real dequeue exactly between the locked Full result and sleep.
    // Moving subscription/seen-version after the recheck loses this wakeup.
    for outbound in [false, true] {
        let f = Fixture::new();
        let (request, lease, pair) = f.active().await;
        for _ in 0..PACKET_CAPACITY {
            lease.try_send(b"held").unwrap();
            pair.send.try_send(b"held").unwrap();
        }
        let bridge = pair.control.attempt.bridge.clone();
        let wake = bridge.clone();
        *bridge.wait_hook.lock().unwrap() = Some(Box::new(move || {
            let mut queues = wake.queues.lock().unwrap();
            if outbound {
                queues.outbound.pop_front();
            } else {
                queues.inbound.pop_front();
            }
            wake.wake();
        }));
        if outbound {
            let mut pending = lease
                .ingress(RelayTargetId::MULLVAD, b"wake-race-outbound")
                .unwrap();
            tokio::time::timeout(Duration::from_secs(1), pending.send())
                .await
                .expect("lost outbound wakeup")
                .unwrap();
        } else {
            let packet = pair
                .control
                .capability()
                .packet(RelayBuffer::copy_from(b"wake-race-return", &f.application).unwrap())
                .unwrap();
            tokio::time::timeout(Duration::from_secs(1), pair.send.send_packet(packet))
                .await
                .expect("lost inbound wakeup")
                .unwrap();
        }
        drop((bridge, pair, lease, request));
        assert_eq!(f.application.used(), 0);
    }

    // Replacing a requested configuration before any carrier attaches must
    // retire its full pre-carrier bridge, even if the actual fd is reused.
    for replace_sink in [false, true] {
        let f = Fixture::new();
        let (mut old, pending) = f.request();
        let (lease, receipt) = f.bind(&pending);
        f.broker.acknowledge(&pending, &receipt).unwrap();
        let old_receipt = old.configured().await.unwrap();
        for _ in 0..PACKET_CAPACITY {
            lease.try_send(b"unattached-old-request").unwrap();
        }
        let mut selected = lease
            .ingress(RelayTargetId::MULLVAD, b"old-full-waiter")
            .unwrap();
        assert!(selected.send().now_or_never().is_none());
        let (mut successor, next) = f.request();
        let mut change = None;
        if replace_sink {
            let replacing = lease.begin_handover(Some(&next), sources(), 1420).unwrap();
            let receipt = replacing
                .bind_identity("tun8", Some(100), sources(), 1420)
                .unwrap();
            f.broker.acknowledge(&next, &receipt).unwrap();
            change = Some(replacing);
        } else {
            lease.acknowledge_request(&next).unwrap();
        }
        assert!(
            tokio::time::timeout(Duration::from_secs(1), selected.send())
                .await
                .expect("superseded pre-carrier bridge stranded its waiter")
                .is_err()
        );
        drop(selected);
        assert_eq!(
            f.application.used(),
            0,
            "superseded pre-carrier bytes retained"
        );
        assert!(matches!(
            f.broker.acquire(&old_receipt),
            Err(AttachmentError::CaptureUnready)
        ));
        let receipt = successor.configured().await.unwrap();
        lease.try_send(b"only-successor-consumer").unwrap();
        let mut pair = f.broker.acquire(&receipt).unwrap();
        pair.control.activate_with_receipt(&receipt).unwrap();
        old.cancel();
        let (writer, consumer) = UnixDatagram::pair().unwrap();
        pair.receive
            .recv()
            .await
            .unwrap()
            .handoff(|bytes| writer.send(bytes).unwrap())
            .unwrap();
        let mut bytes = [0; 64];
        let count = consumer.recv(&mut bytes).unwrap();
        assert_eq!(&bytes[..count], b"only-successor-consumer");
        if let Some(change) = change.as_mut() {
            change.finish().unwrap();
        }
        drop((pair, change, lease, successor, old, pending, next));
        assert_eq!(f.application.used(), 0);
    }
    let f = Fixture::new();
    let (mut old, pending) = f.request();
    let (lease, receipt) = f.bind(&pending);
    f.broker.acknowledge(&pending, &receipt).unwrap();
    old.configured().await.unwrap();
    for _ in 0..PACKET_CAPACITY {
        lease.try_send(b"failed-handover-predecessor").unwrap();
    }
    let mut selected = lease
        .ingress(RelayTargetId::MULLVAD, b"failed-handover-waiter")
        .unwrap();
    assert!(selected.send().now_or_never().is_none());
    let (successor, next) = f.request();
    let change = lease.begin_handover(Some(&next), sources(), 1420).unwrap();
    drop(change);
    assert!(
        tokio::time::timeout(Duration::from_secs(1), selected.send())
            .await
            .unwrap()
            .is_err()
    );
    drop(selected);
    assert_eq!(
        f.application.used(),
        0,
        "failed handover retained stale predecessor data"
    );
    drop((successor, next, old, pending, lease));
}

#[tokio::test]
async fn capture_request_acknowledgement_distinguishes_pending_failure_and_success() {
    let f = Fixture::new();
    let (_failed, pending) = f.request();
    assert!(!pending.was_acknowledged());
    pending.fail(
        &f.broker,
        ConfigurationError::from(io::Error::other("refused")),
    );
    assert!(!pending.was_acknowledged());

    let (mut request, pending) = f.request();
    let lease = f.broker.open_capture(Some(&pending)).unwrap();
    let receipt = lease
        .bind_observed_identity("tun7", 99, sources(), 1420)
        .unwrap();
    assert!(!pending.was_acknowledged());
    f.broker.acknowledge(&pending, &receipt).unwrap();
    request.configured().await.unwrap();
    assert!(pending.was_acknowledged());
    assert!(f.broker.pending_request().is_none());
}

#[tokio::test]
async fn exact_request_acknowledgement_is_required_before_ordinary_activation() {
    let f = Fixture::new();
    let (mut request, pending) = f.request();
    let lease = f.broker.open_capture(Some(&pending)).unwrap();
    assert_eq!(
        lease.try_send(b"early"),
        Err(AttachmentError::OrdinaryUnready)
    );
    let mut wrong = sources();
    wrong.ipv4 = Some("10.64.0.9".parse().unwrap());
    assert!(matches!(
        lease.bind_observed_identity("tun7", 99, wrong, 1420),
        Err(AttachmentError::Invalid)
    ));
    assert!(matches!(
        lease.bind_observed_identity("tun7", 99, sources(), 1280),
        Err(AttachmentError::Invalid)
    ));
    let receipt = lease
        .bind_observed_identity("tun7", 0xf123_4567_0000_0063, sources(), 1420)
        .unwrap();
    assert!(matches!(
        f.broker.acquire(&receipt),
        Err(AttachmentError::CaptureUnready)
    ));
    assert!(
        tokio::time::timeout(Duration::from_millis(20), request.configured())
            .await
            .is_err()
    );
    f.broker.acknowledge(&pending, &receipt).unwrap();
    assert_eq!(
        request.configured().await.unwrap().generation(),
        lease.generation()
    );
    let mut pair = f.broker.acquire(&receipt).unwrap();
    lease.try_send(b"before carrier").unwrap();
    assert_eq!(
        pair.send.try_send(b"early return"),
        Err(AttachmentError::OrdinaryUnready)
    );
    pair.control.activate().unwrap();
    assert_eq!(
        pair.receive.recv().await.unwrap().view().bytes(),
        b"before carrier"
    );
    lease.try_send(b"exact raw bytes").unwrap();
    let packet = pair.receive.recv().await.unwrap();
    assert_eq!(
        packet
            .view()
            .attempt()
            .sink()
            .unwrap()
            .identity()
            .network_handle,
        Some(0xf123_4567_0000_0063)
    );
    let mut consumer = Vec::new();
    packet
        .handoff(|bytes| consumer.extend_from_slice(bytes))
        .unwrap();
    assert_eq!(consumer, b"exact raw bytes");
}

#[tokio::test]
async fn epoch_handover_retains_session_targets_and_exact_cleanup_without_reusing_receipts() {
    let f = Fixture::new();
    let (request, lease, pair) = f.active().await;
    let old_pending = PendingCaptureRequest(request.request.clone());
    old_pending.defer_release();
    let session = lease.capability().unwrap();
    let first = session.sink().unwrap();
    let old_revoke = lease.revoker();
    pair.send.try_send(b"retained-target-return").unwrap();
    let mut reply = lease.reply().await.unwrap();
    let (_, old_receipt) = match &*request.status.borrow() {
        RequestStatus::Ready(outcome) => ((), outcome.receipt.clone()),
        _ => panic!("initial receipt missing"),
    };
    let (mut successor, pending) = f.request();
    let mut change = lease
        .begin_handover(Some(&pending), sources(), 1420)
        .unwrap();
    let epoch = change.generation();
    assert_ne!(epoch, lease.generation());
    assert_eq!(
        f.broker.snapshot().session_generation,
        Some(lease.generation())
    );
    assert_eq!(f.broker.snapshot().capture_generation, Some(epoch));
    assert!(!f.broker.snapshot().capture_ready);
    assert!(session.current());
    assert!(!old_receipt.current());
    assert!(!pair.control.current());
    assert!(matches!(
        lease.begin_handover(Some(&pending), sources(), 1420),
        Err(AttachmentError::Busy)
    ));
    old_revoke();
    assert!(
        session.current(),
        "old observer destroyed successor session"
    );
    assert!(matches!(
        change.bind_identity("tun8", None, sources(), 1420),
        Err(AttachmentError::Invalid)
    ));
    let receipt = change
        .bind_identity("tun8", Some(0x7654_3210_0000_0088), sources(), 1420)
        .unwrap();
    assert!(
        pair.control.current(),
        "sink replacement retired an independent live target"
    );
    assert!(matches!(change.rollback(), Err(AttachmentError::Stale)));
    f.broker.acknowledge(&pending, &receipt).unwrap();
    assert_eq!(successor.configured().await.unwrap().generation(), epoch);
    let next = session.sink().unwrap();
    assert_eq!(next.identity().interface, "tun8");
    assert!(matches!(
        reply.write_to(&first, |_| panic!("old descriptor write")),
        RelayWriteOutcome::Retry
    ));
    let (sink, consumer) = UnixDatagram::pair().unwrap();
    assert!(matches!(
        reply.write_to(&next, |bytes| sink.send(bytes)),
        RelayWriteOutcome::Written
    ));
    let mut bytes = [0; 64];
    let count = consumer.recv(&mut bytes).unwrap();
    assert_eq!(&bytes[..count], b"retained-target-return");
    assert!(
        matches!(
            lease.begin_handover(None, sources(), 1420),
            Err(AttachmentError::Busy)
        ),
        "third epoch bypassed retained predecessor cleanup"
    );
    assert_eq!(
        change.finish(),
        Err(AttachmentError::Busy),
        "transport join bypassed"
    );
    request.transport_joined();
    assert_eq!(
        change.finish(),
        Err(AttachmentError::Busy),
        "device join bypassed the explicit TSM obligation"
    );
    old_pending.handover_joined();
    change.finish().unwrap();
    drop(change);
    assert!(session.current());
    // Late cancellation is still target-specific, not a sink/session revoker.
    request.cancel();
    assert!(!pair.control.current());
    assert!(session.current());
    let replacement = f.broker.acquire(&receipt).unwrap();
    replacement.control.activate().unwrap();
    successor.transport_joined();
    lease.retire();
    assert!(!session.current());
    assert!(!replacement.control.current());
}

#[tokio::test]
async fn epoch_rollback_and_abandonment_never_resurrect_retired_authority() {
    for retire in [false, true] {
        let f = Fixture::new();
        let (request, lease, pair) = f.active().await;
        let session = lease.capability().unwrap();
        let first = session.sink().unwrap();
        let mut change = lease.begin_handover(None, sources(), 1420).unwrap();
        if retire {
            lease.retire();
            assert_eq!(change.rollback(), Err(AttachmentError::Stale));
        } else {
            change.rollback().unwrap();
            assert!(pair.control.current());
            session.with_sink(&first, || ()).unwrap();
            assert_eq!(
                f.broker.snapshot().capture_generation,
                Some(lease.generation())
            );
        }
        drop(change);
        assert_eq!(session.current(), !retire);
        if !retire {
            let change = lease.begin_handover(None, sources(), 1420).unwrap();
            drop(change);
            assert!(
                !session.current(),
                "abandoned epoch silently restored old capture"
            );
            assert!(!pair.control.current());
        }
        request.transport_joined();
    }
}

#[tokio::test]
async fn partial_and_foreign_receipts_cannot_acknowledge_a_secured_request() {
    let f = Fixture::new();
    let (_request, pending) = f.request();
    let partial = f.broker.open_capture(None).unwrap();
    let receipt = partial
        .bind_observed_identity("tun7", 99, sources(), 1420)
        .unwrap();
    assert!(!receipt.current());
    assert_eq!(
        f.broker.acknowledge(&pending, &receipt),
        Err(AttachmentError::CaptureUnready)
    );
    partial.retire();
    let other = Fixture::new();
    let (_other_request, other_pending) = other.request();
    let (_other_lease, foreign) = other.bind(&other_pending);
    assert_eq!(
        f.broker.acknowledge(&pending, &foreign),
        Err(AttachmentError::CaptureUnready)
    );
    let (lease, receipt) = f.bind(&pending);
    f.broker.acknowledge(&pending, &receipt).unwrap();
    assert_eq!(
        f.broker.acknowledge(&pending, &receipt),
        Err(AttachmentError::Stale)
    );
    assert!(receipt.current());
    drop(partial);
    assert!(receipt.current());
    drop(lease);
    assert!(!receipt.current());
}

#[tokio::test]
async fn retiring_old_capture_preserves_successor_request_and_old_drops_cannot_retire_replacement()
{
    let f = Fixture::new();
    let (old_request, old_lease, old_pair) = f.active().await;
    old_pair.send.try_send(b"retired payload").unwrap();
    let mut old_reply = old_lease.reply().await.unwrap();
    let (mut successor, pending) = f.request();
    let next_id = pending.id();
    old_lease.retire();
    assert_eq!(f.broker.pending_request().unwrap().id(), next_id);
    old_pair.control.cancelled().await;
    let (next_lease, receipt) = f.bind(&pending);
    assert_ne!(old_lease.generation(), next_lease.generation());
    f.broker.acknowledge(&pending, &receipt).unwrap();
    let next_pair = f
        .broker
        .acquire(&successor.configured().await.unwrap())
        .unwrap();
    next_pair.control.activate().unwrap();
    drop(old_request);
    drop(old_lease);
    drop(old_pair);
    assert!(next_pair.control.current());
    assert!(matches!(
        old_reply.write(|_| panic!("retired bytes reached successor")),
        RelayWriteOutcome::Stale
    ));
    next_pair.send.try_send(b"successor nonce").unwrap();
    let mut reply = next_lease.reply().await.unwrap();
    let mut consumer = Vec::new();
    assert!(matches!(
        reply.write(|bytes| {
            consumer.extend_from_slice(bytes);
            Ok(bytes.len())
        }),
        RelayWriteOutcome::Written
    ));
    assert_eq!(consumer, b"successor nonce");
}

#[tokio::test]
async fn cancelled_wait_retains_owner_and_stale_ack_cannot_satisfy_identical_new_config() {
    let f = Fixture::new();
    let (mut request, old_pending) = f.request();
    let (lease, old_receipt) = f.bind(&old_pending);
    assert!(
        tokio::time::timeout(Duration::from_millis(20), request.configured())
            .await
            .is_err()
    );
    assert!(f.broker.snapshot().capture_ready);
    request.cancel();
    assert!(
        old_receipt.current(),
        "request cancellation retired capture"
    );
    assert!(matches!(
        request.configured().await,
        Err(ConfigurationError::Attachment(AttachmentError::Closed))
    ));
    lease.retire();
    assert!(
        !old_receipt.current(),
        "capture retirement retained old sink"
    );
    let (mut next, pending) = f.request();
    let (_next_lease, receipt) = f.bind(&pending);
    assert_eq!(
        f.broker.acknowledge(&old_pending, &receipt),
        Err(AttachmentError::Stale)
    );
    assert_eq!(
        f.broker.acknowledge(&pending, &old_receipt),
        Err(AttachmentError::CaptureUnready)
    );
    drop(request);
    drop(lease);
    f.broker.acknowledge(&pending, &receipt).unwrap();
    assert!(next.configured().await.unwrap().current());
}

#[tokio::test]
async fn saturation_refuses_without_spending_private_control_credit_and_stop_stays_responsive() {
    let f = Fixture::new();
    let (_request, lease, pair) = f.active().await;
    for n in 0..PACKET_CAPACITY {
        lease.try_send(&n.to_be_bytes()).unwrap();
        pair.send.try_send(&n.to_le_bytes()).unwrap();
    }
    assert_eq!(lease.try_send(b"full"), Err(AttachmentError::Full));
    assert_eq!(pair.send.try_send(b"full"), Err(AttachmentError::Full));
    let control = f.control.reserve(f.control.limit()).unwrap();
    let application = f
        .application
        .reserve(f.application.limit() - f.application.used())
        .unwrap();
    assert_eq!(pair.send.try_send(b"full"), Err(AttachmentError::Full));
    let mut changes = f.broker.changes();
    lease.retire();
    tokio::time::timeout(Duration::from_secs(1), pair.control.cancelled())
        .await
        .unwrap();
    tokio::time::timeout(Duration::from_secs(1), changes.changed())
        .await
        .unwrap()
        .unwrap();
    assert!(!changes.borrow().ordinary_ready);
    assert_eq!(f.application.used(), application.bytes());
    assert_eq!(f.control.used(), control.bytes());
}

#[tokio::test]
async fn blocked_real_packet_write_retains_bytes_and_credit_then_rechecks_retirement() {
    let f = Fixture::new();
    let (_request, lease, pair) = f.active().await;
    let (sink, consumer) = UnixDatagram::pair().unwrap();
    sink.set_nonblocking(true).unwrap();
    consumer.set_nonblocking(true).unwrap();
    let filler = [7u8; 1024];
    loop {
        match sink.send(&filler) {
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
            Err(e) => panic!("{e}"),
        }
    }
    pair.send.try_send(b"do not deliver after revoke").unwrap();
    let mut reply = lease.reply().await.unwrap();
    let charged = f.application.used();
    assert!(matches!(
        reply.write(|bytes| sink.send(bytes)),
        RelayWriteOutcome::Retry
    ));
    assert_eq!(f.application.used(), charged);
    lease.retire();
    let mut buffer = [0u8; 2048];
    while consumer.recv(&mut buffer).is_ok() {}
    assert!(matches!(
        reply.write(|bytes| sink.send(bytes)),
        RelayWriteOutcome::Stale
    ));
    assert_eq!(
        consumer.recv(&mut buffer).unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    assert_eq!(f.application.used(), charged);
    drop(reply);
    assert_eq!(f.application.used(), 0);
}

#[tokio::test]
async fn reply_and_outbound_waits_are_event_driven_for_one_real_second() {
    let f = Fixture::new();
    let (_request, lease, mut pair) = f.active().await;
    let polls = AtomicUsize::new(0);
    let mut reply = pin!(lease.reply());
    let mut outbound = pin!(pair.receive.recv());
    let mut waits = pin!(poll_fn(|cx| {
        polls.fetch_add(1, Ordering::Relaxed);
        assert!(reply.as_mut().poll(cx).is_pending());
        assert!(outbound.as_mut().poll(cx).is_pending());
        Poll::<()>::Pending
    }));
    assert!(
        tokio::time::timeout(Duration::from_secs(1), waits.as_mut())
            .await
            .is_err()
    );
    // Timeout polls the inner future again at its deadline, but there is no
    // broker timer/self-wakeup anywhere during the real idle second.
    assert!(polls.load(Ordering::Relaxed) <= 2);
    pair.send.try_send(b"wake capture").unwrap();
    let mut reply = reply.await.unwrap();
    assert!(matches!(
        reply.write(|bytes| {
            assert_eq!(bytes, b"wake capture");
            Ok(bytes.len())
        }),
        RelayWriteOutcome::Written
    ));
    lease.try_send(b"wake transport").unwrap();
    outbound
        .await
        .unwrap()
        .handoff(|bytes| assert_eq!(bytes, b"wake transport"))
        .unwrap();
}

#[tokio::test]
async fn reply_wait_remains_quiescent_without_a_target_then_accepts_only_its_successor() {
    let f = Fixture::new();
    let (request, lease, pair) = f.active().await;
    let polls = AtomicUsize::new(0);
    pair.control.detach();
    let mut reply = pin!(lease.reply());
    let wait = poll_fn(|cx| {
        polls.fetch_add(1, Ordering::Relaxed);
        assert!(reply.as_mut().poll(cx).is_pending());
        Poll::<()>::Pending
    });
    assert!(
        tokio::time::timeout(Duration::from_secs(1), wait)
            .await
            .is_err()
    );
    assert!(
        polls.load(Ordering::Relaxed) <= 3,
        "no-target reply wait spun"
    );
    assert!(lease.capability().unwrap().current());
    let receipt = match &*request.status.borrow() {
        RequestStatus::Ready(outcome) => outcome.receipt.clone(),
        _ => panic!("configured request"),
    };
    let next = f.broker.acquire(&receipt).unwrap();
    next.control.activate().unwrap();
    drop(pair);
    assert!(next.control.current());
    next.send.try_send(b"next-target").unwrap();
    assert!(matches!(
        reply.await.unwrap().write(|bytes| {
            assert_eq!(bytes, b"next-target");
            Ok(bytes.len())
        }),
        RelayWriteOutcome::Written
    ));
}

#[tokio::test]
async fn provider_pause_retires_only_mullvad_while_local_and_another_target_stay_live() {
    let f = Fixture::new();
    let (mut request, lease, first) = f.active().await;
    let receipt = request.configured().await.unwrap();
    let second = RelayTargetId::new(2).unwrap();
    let mut pair = f
        .broker
        .acquire_target(&receipt, second, sources(), 1300)
        .unwrap();
    pair.control.activate().unwrap();
    f.broker.pause_transport();
    assert!(lease.capability().unwrap().current());
    assert!(!first.control.current());
    lease.try_send_to(second, b"not-mullvad").unwrap();
    pair.receive
        .recv()
        .await
        .unwrap()
        .handoff(|bytes| assert_eq!(bytes, b"not-mullvad"))
        .unwrap();
    pair.send.try_send(b"independent-return").unwrap();
    assert!(matches!(
        lease.reply().await.unwrap().write(|bytes| {
            assert_eq!(bytes, b"independent-return");
            Ok(bytes.len())
        }),
        RelayWriteOutcome::Written
    ));
    assert!(matches!(
        f.broker.acquire(&receipt),
        Err(AttachmentError::OrdinaryUnready)
    ));
}

#[tokio::test]
async fn pause_retires_full_pre_carrier_ingress_without_retiring_local() {
    use futures::FutureExt;
    let f = Fixture::new();
    let (mut request, pending_request) = f.request();
    let (lease, receipt) = f.bind(&pending_request);
    f.broker.acknowledge(&pending_request, &receipt).unwrap();
    request.configured().await.unwrap();
    for _ in 0..PACKET_CAPACITY {
        lease.try_send(b"before-carrier").unwrap();
    }
    let mut pending = lease
        .ingress(RelayTargetId::MULLVAD, b"retained-full")
        .unwrap();
    assert!(pending.send().now_or_never().is_none());
    f.broker.pause_transport();
    assert!(matches!(
        pending.send().now_or_never(),
        Some(Err(AttachmentError::Stale))
    ));
    assert!(matches!(
        lease.ingress(RelayTargetId::MULLVAD, b"paused"),
        Err(AttachmentError::OrdinaryUnready)
    ));
    let local = lease.capability().unwrap();
    let sink = local.sink().unwrap();
    let (writer, consumer) = UnixDatagram::pair().unwrap();
    local
        .with_sink(&sink, || writer.send(b"local-after-pause"))
        .unwrap()
        .unwrap();
    let mut bytes = [0; 64];
    let count = consumer.recv(&mut bytes).unwrap();
    assert_eq!(&bytes[..count], b"local-after-pause");
    drop((
        pending,
        local,
        sink,
        receipt,
        lease,
        pending_request,
        request,
    ));
    assert_eq!(f.application.used(), 0);
}

#[tokio::test]
async fn dequeue_and_packet_creation_are_ordered_before_sink_handover() {
    let f = Fixture::new();
    let (_request, lease, mut pair) = f.active().await;
    let lease = Arc::new(lease);
    lease.try_send(b"exact-owned-packet").unwrap();
    let changes = Arc::new(Mutex::new(None));
    let during_select = changes.clone();
    let handover_lease = lease.clone();
    let inner = f.broker.inner.clone();
    *pair.control.attempt.bridge.wait_hook.lock().unwrap() = Some(Box::new(move || {
        // Old recv releases readiness locks before dequeue. Force the exact
        // real handover in that gap; the corrected broker lock excludes it.
        let unlocked = inner.state.try_lock().is_ok();
        if unlocked {
            *during_select.lock().unwrap() = Some(
                handover_lease
                    .begin_handover(None, sources(), 1420)
                    .unwrap(),
            );
        }
    }));
    let packet = pair.receive.recv().await;
    assert!(
        packet.is_ok(),
        "temporary handover suspension lost the dequeued packet"
    );
    assert!(
        changes.lock().unwrap().is_none(),
        "handover entered the atomic selection"
    );
    let mut change = lease.begin_handover(None, sources(), 1420).unwrap();
    change.rollback().unwrap();
    packet
        .unwrap()
        .handoff(|bytes| assert_eq!(bytes, b"exact-owned-packet"))
        .unwrap();
}

#[tokio::test]
async fn channel_metadata_remains_charged_through_halves_and_blocked_reply_lifetime() {
    let f = Fixture::new();
    let (request, lease, pair) = f.active().await;
    pair.send.try_send(b"retained").unwrap();
    let reply = lease.reply().await.unwrap();
    lease.retire();
    assert!(f.capture.used() >= CHANNEL_STORAGE);
    drop(pair);
    drop(lease);
    drop(request);
    assert!(f.capture.used() >= CHANNEL_STORAGE);
    drop(reply);
    assert_eq!(f.application.used(), 0);
    assert_eq!(f.capture.used(), 8192);
    drop(f.broker);
    assert_eq!(f.capture.used(), 0);
}

#[tokio::test]
async fn short_zero_and_fatal_writes_retire_exact_attempt_and_publish_unready() {
    for kind in 0..3 {
        let f = Fixture::new();
        let (_request, lease, pair) = f.active().await;
        pair.send.try_send(b"whole packet").unwrap();
        let mut reply = lease.reply().await.unwrap();
        let mut changes = f.broker.changes();
        assert!(matches!(
            reply.write(|bytes| match kind {
                0 => Ok(0),
                1 => Ok(bytes.len() - 1),
                _ => Err(io::ErrorKind::BrokenPipe.into()),
            }),
            RelayWriteOutcome::Fatal(_)
        ));
        assert!(!pair.control.current());
        pair.control.cancelled().await;
        changes.changed().await.unwrap();
        assert!(!changes.borrow().ordinary_ready);
        assert!(matches!(
            reply.write(|_| panic!("fatal packet retried")),
            RelayWriteOutcome::Stale
        ));
    }
}

#[tokio::test]
async fn absent_failed_closed_and_native_selections_never_fall_back_to_native_capture() {
    let f = Fixture::new();
    let (mut request, pending) = f.request();
    let lease = f.broker.open_capture(Some(&pending)).unwrap();
    lease.retire();
    assert!(matches!(
        request.configured().await,
        Err(ConfigurationError::Attachment(
            AttachmentError::CaptureUnready
        ))
    ));
    assert_eq!(f.broker.snapshot().mode, AttachmentMode::ManagedRequired);
    assert!(!f.broker.snapshot().capture_ready);
    f.broker.set_mode(AttachmentMode::Native).unwrap();
    assert!(matches!(
        f.broker.request_capture(config()),
        Err(AttachmentError::Disabled)
    ));
    f.broker.close();
    assert_eq!(
        f.broker.set_mode(AttachmentMode::ManagedRequired),
        Err(AttachmentError::Closed)
    );
    assert!(matches!(
        f.broker.open_capture(None),
        Err(AttachmentError::Closed)
    ));
}

#[tokio::test]
async fn readiness_watch_is_the_exact_live_attachment_and_request_projection() {
    let f = Fixture::new();
    let mut changes = f.broker.changes();
    let (_request, pending) = f.request();
    changes.changed().await.unwrap();
    assert_eq!(changes.borrow_and_update().request, Some(pending.id()));
    let (lease, receipt) = f.bind(&pending);
    changes.changed().await.unwrap();
    assert!(changes.borrow_and_update().capture_ready);
    f.broker.acknowledge(&pending, &receipt).unwrap();
    changes.changed().await.unwrap();
    assert_eq!(changes.borrow_and_update().request, None);
    let pair = f.broker.acquire(&receipt).unwrap();
    changes.changed().await.unwrap();
    let first_id = changes.borrow_and_update().attachment.unwrap();
    assert!(!changes.borrow().ordinary_ready);
    pair.control.activate().unwrap();
    changes.changed().await.unwrap();
    assert!(changes.borrow_and_update().ordinary_ready);
    pair.control.detach();
    changes.changed().await.unwrap();
    assert_eq!(changes.borrow_and_update().attachment, None);
    let next = f.broker.acquire(&receipt).unwrap();
    changes.changed().await.unwrap();
    assert_ne!(changes.borrow_and_update().attachment.unwrap(), first_id);
    next.control.activate().unwrap();
    drop(pair);
    assert!(next.control.current());
    drop(lease);
    assert!(!f.broker.snapshot().capture_ready);
    assert!(!f.broker.snapshot().ordinary_ready);
}

#[tokio::test]
async fn storage_refusal_is_immediate_and_dropping_a_half_revokes_queued_packets() {
    let f = Fixture::new();
    let (_request, lease, mut pair) = f.active().await;
    let held = f.application.reserve(f.application.limit()).unwrap();
    assert_eq!(lease.try_send(b"no credit"), Err(AttachmentError::Full));
    assert_eq!(f.broker.admission_refusals(), 1);
    assert_eq!(pair.send.try_send(b"no credit"), Err(AttachmentError::Full));
    assert_eq!(f.control.used(), 0);
    drop(held);
    lease.try_send(b"retained handoff").unwrap();
    let packet = pair.receive.recv().await.unwrap();
    drop(pair.send);
    pair.control.cancelled().await;
    assert!(matches!(
        packet.handoff(|_| panic!("closed half delivered")),
        Err(RelayFlowError::Stale)
    ));
    assert_eq!(f.application.used(), 0);
    let before = f.capture.used();
    let held = f.capture.reserve(f.capture.limit() - before).unwrap();
    let receipt = CaptureReceipt {
        inner: Arc::downgrade(&f.broker.inner),
        generation: lease.generation(),
        configuration: Arc::downgrade(
            f.broker
                .inner
                .state
                .lock()
                .unwrap()
                .capture
                .as_ref()
                .unwrap()
                .config
                .as_ref()
                .unwrap(),
        ),
    };
    assert!(matches!(
        f.broker.acquire(&receipt),
        Err(AttachmentError::Full)
    ));
    assert_eq!(f.capture.used(), before + held.bytes());
    assert_eq!(f.broker.snapshot().attachment, None);
}
