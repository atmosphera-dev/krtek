use super::*;
use crate::gotatun::home_carrier::{Amnezia, DirectUdp, SendPermission, requests::is_request};
use gotatun::{
    packet::{Ip, Packet, PacketBufPool},
    tun::MtuWatcher,
    udp::UdpSend,
};
use std::{
    net::Ipv4Addr,
    sync::atomic::{AtomicUsize, Ordering},
};
use talpid_types::net::{
    amnezia::{AmneziaConfig, Headers, Junk, Padding},
    wireguard::PrivateKey,
};
use tokio::net::UdpSocket;

const TIMEOUT: Duration = Duration::from_secs(10);

fn config(host: &str, route_through_mullvad: bool) -> HomeRoamingConfig {
    let key = PrivateKey::new_from_random();
    HomeRoamingConfig {
        endpoint_host: host.into(),
        endpoint_port: 51820,
        public_key: key.public_key(),
        private_key: key,
        psk: None,
        allowed_ips: vec![],
        keepalive: None,
        assigned: RelaySources {
            ipv4: Some([10, 50, 0, 2].into()),
            ipv6: Some("fd50::2".parse().unwrap()),
        },
        configured_mtu: None,
        route_through_mullvad,
        amnezia: None,
    }
}

fn names() -> NativeNames {
    NativeNames {
        interface: "krtek-test".into(),
        direct_mark: 1,
        nested_mark: 2,
    }
}

fn mullvad() -> MullvadTunnel {
    MullvadTunnel {
        interface: "krtek-no-such".into(),
        addresses: vec![Ipv4Addr::new(10, 100, 0, 2).into()],
        dns_servers: vec![Ipv4Addr::new(10, 64, 0, 1).into()],
    }
}

/// Counts lookups, which never succeed, and must never be asked to open anything.
#[derive(Default)]
struct NoSystem(AtomicUsize);

impl HomeSystem for NoSystem {
    fn resolve(&self, _: &str) -> io::Result<Vec<IpAddr>> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Err(io::ErrorKind::NotFound.into())
    }

    async fn open(&self, _: HomeLink) -> io::Result<()> {
        panic!("asked to open a connection that has no endpoint");
    }
}

async fn wait_for(home: &HomeNative, changed: &Notify, expected: HomeCarrierStatus) {
    tokio::time::timeout(TIMEOUT, async {
        while home.status() != expected {
            changed.notified().await;
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn a_tunnel_through_mullvad_waits_and_never_uses_the_plain_network() {
    let system = Arc::new(NoSystem::default());
    let changed = Arc::<Notify>::default();
    let (connected, mullvad_changes) = watch::channel(None);
    let home = HomeNative::spawn(
        config("home.example", true),
        names(),
        system.clone(),
        mullvad_changes,
        changed.clone(),
    );
    wait_for(&home, &changed, HomeCarrierStatus::WaitingForMullvad).await;

    // Its interface does not exist, so nothing can be sent, and nothing else may be tried.
    connected.send_replace(Some(mullvad()));
    wait_for(&home, &changed, HomeCarrierStatus::Failed).await;
    assert_eq!(home.problem(), Some(Problem::NoMullvad));
    connected.send_replace(None);
    wait_for(&home, &changed, HomeCarrierStatus::WaitingForMullvad).await;
    tokio::time::timeout(TIMEOUT, home.stop())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        system.0.load(Ordering::SeqCst),
        0,
        "asked the plain network"
    );
}

#[tokio::test]
async fn the_engine_stops_when_nobody_can_tell_it_about_mullvad_any_more() {
    let (connected, mullvad_changes) = watch::channel(Some(mullvad()));
    drop(connected);
    let mut home = HomeNative::spawn(
        config("home.example", true),
        names(),
        Arc::new(NoSystem::default()),
        mullvad_changes,
        Arc::default(),
    );
    tokio::time::timeout(TIMEOUT, home.worker.as_mut().unwrap())
        .await
        .expect("kept running")
        .unwrap();
    assert_eq!(home.status(), HomeCarrierStatus::WaitingForMullvad);
    home.worker = None;
}

/// Mullvad's rules go after the withdrawal. So it has to wait for a packet that is being sent.
#[test]
fn nothing_is_sent_after_mullvads_tunnel_is_withdrawn() {
    use std::{sync::mpsc, thread};
    let networks = HomeNetworkFeed::default();
    networks.publish(
        1,
        Some(HomeNetworkObservation {
            handle: 1,
            transport: 0,
            addresses: vec![],
        }),
    );
    let network = networks.subscribe().borrow().clone().unwrap();
    let (connected, changes) = watch::channel(Some(mullvad()));
    let permission = Permission::new(network, Some(changes));
    let (sending, is_sending) = mpsc::channel();
    let (finish, finished) = mpsc::channel::<()>();
    let (withdrawn, is_withdrawn) = mpsc::channel();
    thread::scope(|scope| {
        let permission = &permission;
        scope.spawn(move || {
            let sent = permission.with_live(|| {
                sending.send(()).unwrap();
                finished.recv().unwrap();
            });
            assert!(sent.is_some());
        });
        is_sending.recv().unwrap();
        let connected = &connected;
        scope.spawn(move || {
            connected.send_replace(None);
            withdrawn.send(()).unwrap();
        });
        let early = is_withdrawn.recv_timeout(Duration::from_millis(100));
        finish.send(()).unwrap();
        assert!(early.is_err(), "withdrawn while a packet was being sent");
        is_withdrawn.recv().unwrap();
    });
    assert!(permission.with_live(|| ()).is_none());
}

#[tokio::test]
async fn a_failed_lookup_is_reported_and_tried_again() {
    let system = Arc::new(NoSystem::default());
    let changed = Arc::<Notify>::default();
    let (_mullvad, mullvad_changes) = watch::channel(None);
    let home = HomeNative::spawn(
        config("home.example", false),
        names(),
        system.clone(),
        mullvad_changes,
        changed.clone(),
    );
    wait_for(&home, &changed, HomeCarrierStatus::Failed).await;
    // A machine for tests may have no network.
    let problem = home.problem();
    assert!(
        matches!(problem, Some(Problem::ServerNotFound | Problem::NoNetwork)),
        "{problem:?}"
    );
    tokio::time::timeout(TIMEOUT, async {
        while system.0.load(Ordering::SeqCst) < 2 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    home.revoke();
    assert_eq!(home.status(), HomeCarrierStatus::Connecting);
    home.stop().await.unwrap();
}

#[test]
fn the_reason_stays_until_the_server_answers() {
    let no_answer = Some(Problem::NoAnswer);
    for (before, offline, silent, had_handshake, expected) in [
        (None, false, false, false, None),
        (None, false, true, false, no_answer),
        (None, false, true, true, no_answer),
        (no_answer, false, false, false, no_answer),
        (no_answer, false, false, true, None),
        (no_answer, true, true, true, Some(Problem::NoNetwork)),
        (Some(Problem::NoNetwork), false, false, false, None),
    ] {
        let now = problem_now(before, offline, silent, had_handshake);
        assert_eq!(
            now, expected,
            "{before:?} {offline} {silent} {had_handshake}"
        );
    }
}

/// A socket to `peer` that sends only while its connection may.
async fn permitted(
    mullvad: Option<watch::Receiver<Option<MullvadTunnel>>>,
) -> (HomeNetworkFeed, DirectUdp<Permission>) {
    let networks = HomeNetworkFeed::default();
    networks.publish(
        1,
        Some(HomeNetworkObservation {
            handle: 1,
            transport: 0,
            addresses: vec![],
        }),
    );
    let network = networks.subscribe().borrow().clone().unwrap();
    let udp = DirectUdp {
        socket: Arc::new(UdpSocket::bind("127.0.0.1:0").await.unwrap()),
        attempt: Arc::new(Permission::new(network, mullvad)),
    };
    (networks, udp)
}

/// An interface that no program uses.
struct Unused;

impl IpSend for Unused {
    async fn send(&mut self, _: Packet<Ip>) -> io::Result<()> {
        Ok(())
    }
}

impl IpRecv for Unused {
    async fn recv<'a>(
        &'a mut self,
        _: &mut PacketBufPool,
    ) -> io::Result<impl Iterator<Item = Packet<Ip>> + Send + 'a> {
        std::future::pending::<()>().await;
        Ok(std::iter::empty())
    }

    fn mtu(&self) -> MtuWatcher {
        MtuWatcher::new(1420)
    }
}

/// The first datagrams that a server gets from the engine.
async fn first_datagrams(amnezia: Option<AmneziaConfig>, count: usize) -> Vec<Vec<u8>> {
    let server = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let mut config = config("127.0.0.1", false);
    config.amnezia = amnezia.map(|amnezia| Amnezia::new(amnezia, None).ok().unwrap());
    let codec = config.codec().unwrap();
    let (_networks, DirectUdp { socket, attempt }) = permitted(None).await;
    let socket = OneSocket::new(Arc::into_inner(socket).unwrap(), attempt);
    let config = config.resolved(server.local_addr().unwrap(), config.assigned, 1420);
    let (device, ..) = start_device(config, codec, socket, Unused, Unused)
        .await
        .unwrap();
    let mut datagrams = vec![];
    for _ in 0..count {
        let mut frame = [0; 2048];
        let received = tokio::time::timeout(TIMEOUT, server.recv(&mut frame)).await;
        datagrams.push(frame[..received.unwrap().unwrap()].to_vec());
    }
    device.stop().await;
    datagrams
}

#[tokio::test]
async fn an_amneziawg_tunnel_never_sends_a_plain_handshake() {
    let headers = Headers {
        init: 1_000_001..=1_000_001,
        response: 1_000_002..=1_000_002,
        cookie: 1_000_003..=1_000_003,
        transport: 1_000_004..=1_000_004,
    };
    let only_headers = AmneziaConfig {
        headers: headers.clone(),
        ..Default::default()
    };
    let everything = AmneziaConfig {
        junk: Junk {
            count: 3,
            min: 40,
            max: 70,
        },
        padding: Padding {
            init: 15,
            ..Default::default()
        },
        headers,
        ..Default::default()
    };
    for (config, junk, padding) in [(only_headers, 0, 0), (everything, 3, 15)] {
        let datagrams = first_datagrams(Some(config), junk + 1).await;
        assert!(!datagrams.iter().any(|sent| is_request(sent)));
        let handshake = &datagrams[junk];
        assert_eq!(handshake.len(), padding + 148);
        assert_eq!(handshake[padding..][..4], 1_000_001_u32.to_le_bytes());
    }
    // Without the settings, the same engine does send one.
    let datagrams = first_datagrams(None, 1).await;
    assert!(is_request(&datagrams[0]));
}

#[tokio::test]
async fn sending_ends_when_mullvad_is_withdrawn_or_replaced() {
    let peer = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let to = peer.local_addr().unwrap();
    for next in [None, Some(mullvad())] {
        let (signal, mut changes) = watch::channel(Some(mullvad()));
        changes.borrow_and_update();
        let (_networks, udp) = permitted(Some(changes)).await;
        udp.send_to(Packet::copy_from(b"before".as_slice()), to)
            .await
            .unwrap();
        // The worker has not run yet, and need not.
        signal.send_replace(next);
        udp.send_to(Packet::copy_from(b"after".as_slice()), to)
            .await
            .unwrap_err();
        assert!(!udp.attempt.live());
    }
    let mut seen = [0; 16];
    for _ in 0..2 {
        let size = peer.recv(&mut seen).await.unwrap();
        assert_eq!(&seen[..size], b"before");
    }
    assert!(peer.try_recv(&mut seen).is_err());
}

#[tokio::test]
async fn sending_ends_when_the_connection_or_the_engine_is_retired() {
    let retire: [fn(&HomeNetworkFeed); 2] = [|feed| feed.publish(2, None), HomeNetworkFeed::close];
    for retire in retire {
        let (networks, udp) = permitted(None).await;
        assert_eq!(udp.attempt.with_live(|| 1), Some(1));
        retire(&networks);
        assert_eq!(udp.attempt.with_live(|| 1), None);
    }
}

#[test]
fn a_direct_tunnel_uses_the_profile_or_the_network_for_its_mtu() {
    let limits = |configured, link, padding: Option<usize>, ipv6| {
        let mut config = config("192.0.2.1", false);
        config.configured_mtu = configured;
        config.amnezia = padding.map(|transport| {
            let padding = Padding {
                transport,
                ..Default::default()
            };
            let config = AmneziaConfig {
                padding,
                ..Default::default()
            };
            Amnezia::new(config, None).ok().unwrap()
        });
        let (mtu, assigned) = direct_limits(&config, link, ipv6)?;
        Some((mtu, assigned.ipv4.is_some(), assigned.ipv6.is_some()))
    };
    assert_eq!(limits(None, None, None, false), Some((1420, true, true)));
    assert_eq!(
        limits(None, Some(1500), None, true),
        Some((1420, true, true))
    );
    assert_eq!(
        limits(None, Some(9000), None, false),
        Some((1420, true, true))
    );
    assert_eq!(
        limits(None, Some(1492), None, false),
        Some((1412, true, true))
    );
    assert_eq!(
        limits(None, Some(1500), Some(60), true),
        Some((1360, true, true))
    );
    assert_eq!(
        limits(None, Some(1300), None, false),
        Some((1220, true, false))
    );
    assert_eq!(
        limits(Some(1380), Some(1500), None, false),
        Some((1380, true, true))
    );
    assert_eq!(limits(Some(500), Some(1500), None, false), None);
}

#[test]
fn only_a_different_network_means_a_new_connection() {
    let first = Underlay::default();
    let mut second = first.clone();
    second.mtu = Some(1);
    assert!(!network_changed(Some(&first), Some(&first)));
    assert!(!network_changed(Some(&first), None));
    assert!(!network_changed(None, None));
    assert!(network_changed(Some(&first), Some(&second)));
    assert!(network_changed(None, Some(&first)));
}

/// The network becomes another one while the system gets ready for the first connection.
#[derive(Default)]
struct Arriving(AtomicUsize);

impl HomeSystem for Arriving {
    async fn open(&self, _: HomeLink) -> io::Result<()> {
        if self.0.fetch_add(1, Ordering::SeqCst) == 0 {
            ip(&["link", "set", "lo", "mtu", "1500"]);
        }
        Ok(())
    }
}

fn ip(arguments: &[&str]) {
    let done = std::process::Command::new("ip").args(arguments).status();
    assert!(done.unwrap().success(), "ip {arguments:?}");
}

/// The server drops a handshake that comes right after another one.
#[test]
#[ignore = "needs root in a disposable machine"]
fn the_server_gets_one_handshake_when_the_network_changes_meanwhile() {
    nix::sched::unshare(nix::sched::CloneFlags::CLONE_NEWNET).expect("needs root");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        ip(&["link", "set", "lo", "up"]);
        let server = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let mut config = config("127.0.0.1", false);
        config.endpoint_port = server.local_addr().unwrap().port();
        let system = Arc::new(Arriving::default());
        let (_mullvad, changes) = watch::channel(None);
        let home = HomeNative::spawn(config, names(), system.clone(), changes, Arc::default());

        let mut frame = [0; 2048];
        let first = tokio::time::timeout(TIMEOUT, server.recv(&mut frame)).await;
        assert!(is_request(&frame[..first.unwrap().unwrap()]));
        // By itself it asks again after five seconds.
        let second = tokio::time::timeout(Duration::from_secs(2), server.recv(&mut frame)).await;
        assert!(second.is_err(), "another one right after the first");
        assert_eq!(
            system.0.load(Ordering::SeqCst),
            2,
            "the network changed once"
        );
        home.stop().await.unwrap();
    });
}

/// Nothing to prepare.
struct AnySystem;

impl HomeSystem for AnySystem {
    async fn open(&self, _: HomeLink) -> io::Result<()> {
        Ok(())
    }
}

/// A server in a namespace of its own, at the other end of the link `lan`. Tells who sent the first packet.
fn server_behind_lan(server: Ipv4Addr, port: u16) -> tokio::sync::oneshot::Receiver<IpAddr> {
    let (namespace_sender, namespace) = std::sync::mpsc::channel();
    let (link_sender, link) = std::sync::mpsc::channel::<()>();
    let (ready_sender, ready) = std::sync::mpsc::channel::<()>();
    let (sender, first) = tokio::sync::oneshot::channel();
    std::thread::spawn(move || {
        nix::sched::unshare(nix::sched::CloneFlags::CLONE_NEWNET).expect("needs root");
        // SAFETY: It only returns a number.
        namespace_sender.send(unsafe { libc::gettid() }).unwrap();
        link.recv().unwrap();
        ip(&["link", "set", "far", "up"]);
        ip(&["address", "add", &server.to_string(), "dev", "far"]);
        ip(&["route", "add", "default", "dev", "far"]);
        let socket = std::net::UdpSocket::bind((server, port)).unwrap();
        ready_sender.send(()).unwrap();
        let (_, from) = socket.recv_from(&mut [0; 2048]).unwrap();
        let _ = sender.send(from.ip());
    });
    let namespace = namespace.recv().unwrap().to_string();
    ip(&[
        "link", "add", "lan", "type", "veth", "peer", "name", "far", "netns", &namespace,
    ]);
    ip(&["link", "set", "lan", "up"]);
    link_sender.send(()).unwrap();
    // Whatever is sent before that is lost, and nobody would notice that it was too early.
    ready.recv().unwrap();
    first
}

/// NetworkManager sets the route of a new network before its address. In between the kernel takes the one of
/// any other link, and the server's answer to that can't come back.
#[test]
#[ignore = "needs root in a disposable machine"]
fn the_first_handshake_has_the_address_of_the_new_network() {
    nix::sched::unshare(nix::sched::CloneFlags::CLONE_NEWNET).expect("needs root");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        ip(&["link", "add", "other", "type", "dummy"]);
        ip(&["link", "set", "other", "up"]);
        ip(&["address", "add", "192.0.0.54", "dev", "other"]);
        let server = Ipv4Addr::new(198, 51, 100, 22);
        let config = config(&server.to_string(), false);
        let mut first = server_behind_lan(server, config.endpoint_port);
        ip(&["route", "add", &server.to_string(), "dev", "lan"]);
        let (_mullvad, changes) = watch::channel(None);
        let home = HomeNative::spawn(
            config,
            names(),
            Arc::new(AnySystem),
            changes,
            Arc::default(),
        );

        let early = tokio::time::timeout(Duration::from_millis(500), &mut first).await;
        assert!(early.is_err(), "sent before there is an address: {early:?}");
        ip(&["address", "add", "10.4.10.104", "dev", "lan"]);
        let from = tokio::time::timeout(TIMEOUT, first).await.unwrap();
        assert_eq!(from.unwrap(), IpAddr::from([10, 4, 10, 104]));
        home.stop().await.unwrap();
    });
}

/// It never gets one of its own.
#[test]
#[ignore = "needs root in a disposable machine"]
fn a_link_that_borrows_its_address_gets_a_handshake_too() {
    nix::sched::unshare(nix::sched::CloneFlags::CLONE_NEWNET).expect("needs root");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        ip(&["link", "add", "other", "type", "dummy"]);
        ip(&["link", "set", "other", "up"]);
        ip(&["address", "add", "192.0.2.7", "dev", "other"]);
        let server = Ipv4Addr::new(198, 51, 100, 22);
        let config = config(&server.to_string(), false);
        let first = server_behind_lan(server, config.endpoint_port);
        ip(&["route", "add", &server.to_string(), "dev", "lan"]);
        let (_mullvad, changes) = watch::channel(None);
        let home = HomeNative::spawn(
            config,
            names(),
            Arc::new(AnySystem),
            changes,
            Arc::default(),
        );
        let from = tokio::time::timeout(TIMEOUT, first).await.unwrap();
        assert_eq!(from.unwrap(), IpAddr::from([192, 0, 2, 7]));
        home.stop().await.unwrap();
    });
}

#[test]
fn an_endpoint_has_moved_only_if_its_address_is_no_longer_listed() {
    let ip = |last| IpAddr::from([192, 0, 2, last]);
    assert!(!endpoint_moved(ip(1), &[ip(2), ip(1)]));
    assert!(endpoint_moved(ip(1), &[ip(2)]));
    assert!(
        !endpoint_moved(ip(1), &[]),
        "a failed lookup changes nothing"
    );
}

#[test]
fn an_address_is_looked_up_for_an_app_in_a_pause_and_for_an_old_handshake() {
    let wants = |app_asks, handshake, last_lookup| {
        let seconds = Duration::from_secs;
        wants_lookup(app_asks, seconds(handshake), seconds(last_lookup))
    };
    assert!(!wants(None, 134, 200));
    assert!(wants(None, 135, 200));
    assert!(wants(Some(true), 100, 100), "an app waits for it");
    assert!(!wants(Some(false), 1000, 1000), "nobody needs it");
    for app_asks in [None, Some(true)] {
        assert!(!wants(app_asks, 1000, 59), "asked a moment ago");
        assert!(wants(app_asks, 1000, 60));
    }
}

#[test]
fn retries_slow_down_to_a_limit() {
    let delays = [0, 1, 2, 4, 5, 40, u32::MAX].map(|n| retry_delay(n).as_secs());
    assert_eq!(delays, [1, 2, 4, 16, 30, 30, 30]);
}

#[test]
fn errors_name_the_step_and_no_key_name_or_address() {
    let error = ConnectError::Lookup(io::ErrorKind::NotFound.into());
    let text = describe(&error);
    assert!(text.contains("the endpoint was not found"), "{text}");
    assert!(!text.contains("home.example"));
}
