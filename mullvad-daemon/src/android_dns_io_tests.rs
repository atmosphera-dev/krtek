use super::*;
use crate::local_delivery::DeliveryBuffers;
use futures::{
    FutureExt,
    io::{AsyncReadExt, AsyncWriteExt},
};
use std::sync::{
    Mutex,
    atomic::{AtomicUsize, Ordering},
};
use talpid_tunnel::packet_attachment::AttachmentBroker;
use tokio::{
    io::{AsyncReadExt as _, AsyncWriteExt as _},
    net::TcpListener,
};

const LOCAL: SocketAddr = SocketAddr::new(IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), 0);
const DEFAULT: IpAddr = IpAddr::V4(std::net::Ipv4Addr::new(192, 0, 2, 1));
const PHYSICAL: IpAddr = IpAddr::V4(std::net::Ipv4Addr::new(192, 0, 2, 2));
const MARKER: u32 = 0x68;

#[derive(Clone)]
struct Platform(
    Arc<Mutex<State>>,
    Option<i64>,
    Arc<Mutex<()>>,
    AttachmentBroker,
);

struct State {
    epoch: i64,
    vpn_default: i64,
    token: Option<i64>,
    deny_prepare: bool,
    prepared: usize,
    geoip_interface: u32,
    geoip_bound: Vec<u32>,
    lockdown: Option<bool>,
}

impl Platform {
    fn new(epoch: i64, token: Option<i64>) -> Self {
        let buffers = DeliveryBuffers::new();
        let broker =
            AttachmentBroker::new(buffers._application, buffers._capture, buffers._control)
                .unwrap();
        Self(
            Arc::new(Mutex::new(State {
                epoch,
                vpn_default: 0,
                token,
                deny_prepare: false,
                prepared: 0,
                geoip_interface: 10,
                geoip_bound: Vec::new(),
                lockdown: Some(false),
            })),
            token.map(|_| 11),
            Arc::new(Mutex::new(())),
            broker,
        )
    }
}

impl DnsPlatform for Platform {
    fn capture_broker(&self) -> &AttachmentBroker {
        &self.3
    }

    fn with_service_capture<T>(&self, action: impl FnOnce(i64) -> io::Result<T>) -> io::Result<T> {
        let _capture = self.2.lock().unwrap();
        let epoch = self.0.lock().unwrap().epoch;
        action(epoch)
    }

    fn physical_dns(&self) -> io::Result<Option<PhysicalDns>> {
        // The capture monitor is held here, like Kotlin's reentrant service monitor.
        assert!(self.2.try_lock().is_err());
        Ok(self.1.map(|token| PhysicalDns {
            token,
            interface: 12,
            servers: vec![PHYSICAL],
        }))
    }

    fn vpn_default(&self) -> io::Result<i64> {
        assert!(self.2.try_lock().is_err());
        Ok(self.0.lock().unwrap().vpn_default)
    }

    fn own_socket(&self, epoch: i64, token: i64, fd: Option<BorrowedFd<'_>>) -> io::Result<bool> {
        let mut state = self.0.lock().unwrap();
        if state.epoch != epoch || state.token != Some(token) {
            return Ok(false);
        }
        if let Some(fd) = fd {
            state.prepared += 1;
            if state.deny_prepare {
                return Ok(false);
            }
            let socket = socket2::SockRef::from(&fd);
            assert_eq!(socket.local_addr()?.as_socket().unwrap().port(), 0);
            // Mark the actual live socket without needing Android or root in the builder.
            socket.set_tos_v4(MARKER)?;
        }
        Ok(true)
    }

    fn geoip_default(&self, vpn: bool) -> io::Result<Option<(i64, u32)>> {
        let state = self.0.lock().unwrap();
        let network = if vpn { state.vpn_default } else { 2 };
        Ok((network > 0 && state.geoip_interface != 0).then_some((network, state.geoip_interface)))
    }

    fn bind_geoip_interface(&self, fd: BorrowedFd<'_>, interface: u32) -> io::Result<()> {
        assert!(self.2.try_lock().is_err());
        let socket = socket2::SockRef::from(&fd);
        assert_eq!(socket.local_addr()?.as_socket().unwrap().port(), 0);
        let mut state = self.0.lock().unwrap();
        if state.deny_prepare {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        state.geoip_bound.push(interface);
        Ok(())
    }

    fn weather_lockdown(&self) -> io::Result<Option<bool>> {
        assert!(self.2.try_lock().is_err());
        Ok(self.0.lock().unwrap().lockdown)
    }
}

#[tokio::test]
async fn weather_connected_pins_dns_and_https_and_refuses_a_withdrawn_route() {
    use mullvad_api::ConnectionRoute as _;

    let platform = Platform::new(-1, None);
    platform.0.lock().unwrap().vpn_default = 5;
    let target = DnsTarget::new(TargetState::Secured);
    target.observe(DnsPhase::Connected);
    let (grant, _) =
        DnsRuntime::select(platform.clone(), target.clone(), RouteUse::Weather, || {
            Ok(vec![DEFAULT])
        })
        .unwrap();

    let _dns = grant.bind_udp(LOCAL, (DEFAULT, 53).into()).await.unwrap();
    let socket = TcpSocket::new_v4().unwrap();
    grant
        .run(|| grant.prepare_tcp_socket(&socket, LOCAL))
        .unwrap();
    assert_eq!(platform.0.lock().unwrap().geoip_bound, [10, 10]);

    target.observe(DnsPhase::Transition);
    assert!(
        grant
            .with_io(&mut || panic!("stale Weather route"))
            .is_err()
    );
    target.observe(DnsPhase::Connected);
    assert!(
        grant
            .with_io(&mut || panic!("revived Weather route"))
            .is_err()
    );
}

#[test]
fn weather_disconnected_refuses_lockdown_on_or_unknown_before_resolution() {
    let platform = Platform::new(1, None);
    let target = DnsTarget::new(TargetState::Unsecured);
    for lockdown in [Some(true), None] {
        platform.0.lock().unwrap().lockdown = lockdown;
        let denied =
            DnsRuntime::select(platform.clone(), target.clone(), RouteUse::Weather, || {
                panic!("Weather under lockdown must not resolve")
            });
        assert!(denied.is_err());
    }

    platform.0.lock().unwrap().lockdown = Some(false);
    let (grant, _) = DnsRuntime::select(platform.clone(), target, RouteUse::Weather, || {
        Ok(vec![DEFAULT])
    })
    .unwrap();
    platform.0.lock().unwrap().lockdown = Some(true);
    assert!(
        grant
            .run::<()>(|| panic!("Weather used a revoked physical grant"))
            .is_err()
    );
}

#[test]
fn weather_refuses_transition_even_with_internet_and_lockdown_off() {
    for intent in [TargetState::Unsecured, TargetState::Secured] {
        let platform = Platform::new(-1, Some(11));
        platform.0.lock().unwrap().vpn_default = 5;
        let target = DnsTarget::new(intent);
        target.observe(DnsPhase::Transition);
        assert!(
            DnsRuntime::select(platform, target, RouteUse::Weather, || {
                panic!("Weather must not resolve during transitions")
            })
            .is_err()
        );
    }
}

#[tokio::test]
async fn geoip_prepares_exact_route_before_connect_and_fails_closed() {
    for (epoch, token, secured, expected_index) in [
        (1, None, false, 10),
        (-1, Some(11), false, 12),
        (-1, None, true, 10),
    ] {
        let platform = Platform::new(epoch, token);
        let state = if secured {
            TargetState::Secured
        } else {
            TargetState::Unsecured
        };
        let target = DnsTarget::new(state);
        if secured {
            platform.0.lock().unwrap().vpn_default = 5;
            target.observe(DnsPhase::Connected);
        }
        let runtime = select(
            &platform,
            &target,
            if token.is_some() { PHYSICAL } else { DEFAULT },
        );
        let socket = TcpSocket::new_v4().unwrap();
        runtime.run(|| runtime.prepare_geoip(&socket)).unwrap();
        {
            let mut state = platform.0.lock().unwrap();
            assert_eq!(state.geoip_bound, [expected_index]);
            assert_eq!(state.prepared, usize::from(token.is_some()));
            state.deny_prepare = true;
        }
        assert!(runtime.run(|| runtime.prepare_geoip(&socket)).is_err());
    }
}

#[tokio::test]
async fn geoip_revocation_wakes_a_pending_route_and_never_revives_on_return() {
    let platform = Platform::new(-1, Some(11));
    let target = DnsTarget::new(TargetState::Unsecured);
    let runtime = select(&platform, &target, PHYSICAL);
    let revoked = runtime.wait_geoip_revoked();
    let mut revoked = std::pin::pin!(revoked);
    assert!(futures::poll!(&mut revoked).is_pending());
    target.publish(TargetState::Secured);
    target.publish(TargetState::Unsecured);
    target.observe(DnsPhase::Disconnected);
    assert!(futures::poll!(&mut revoked).is_ready());
    assert!(
        runtime
            .run::<()>(|| panic!("revoked GeoIP route returned"))
            .is_err()
    );
}

fn select(platform: &Platform, target: &DnsTarget, expected: IpAddr) -> DnsRuntime<Platform> {
    let defaults = AtomicUsize::new(0);
    let (adapter, servers) =
        DnsRuntime::select(platform.clone(), target.clone(), RouteUse::GeoIp, || {
            defaults.fetch_add(1, Ordering::Relaxed);
            Ok(vec![DEFAULT])
        })
        .unwrap();
    assert_eq!(servers, [expected]);
    assert_eq!(defaults.into_inner(), usize::from(expected == DEFAULT));
    adapter
}

async fn round_trip(adapter: &DnsRuntime<Platform>, marker: u32) {
    tokio::time::timeout(Duration::from_secs(5), async {
        let udp = UdpSocket::bind(LOCAL).await.unwrap();
        let server = udp.local_addr().unwrap();
        let socket = adapter.bind_udp(LOCAL, server).await.unwrap();
        let (tos, local_addr) = {
            let inner = socket.socket.lock().unwrap();
            let inner = inner.as_ref().unwrap();
            (
                socket2::SockRef::from(inner).tos_v4().unwrap(),
                inner.local_addr().unwrap(),
            )
        };
        assert_eq!(tos, marker);
        assert_eq!(
            poll_fn(|cx| socket.poll_send_to(cx, b"udp", server))
                .await
                .unwrap(),
            3
        );
        let mut buffer = [0; 3];
        let (len, source) = udp.recv_from(&mut buffer).await.unwrap();
        assert_eq!((len, &buffer), (3, b"udp"));
        assert_eq!(source, local_addr);
        udp.send_to(b"UDP", source).await.unwrap();
        assert_eq!(
            poll_fn(|cx| socket.poll_recv_from(cx, &mut buffer))
                .await
                .unwrap(),
            (3, server)
        );
        assert_eq!(&buffer, b"UDP");

        let tcp = TcpListener::bind(LOCAL).await.unwrap();
        let mut socket = adapter
            .connect_tcp(tcp.local_addr().unwrap(), Some(LOCAL), None)
            .await
            .unwrap();
        let inner = &socket.socket.as_ref().unwrap().0;
        assert_eq!(socket2::SockRef::from(inner).tos_v4().unwrap(), marker);
        let (mut peer, source) = tcp.accept().await.unwrap();
        assert_eq!(source, inner.local_addr().unwrap());
        socket.write_all(b"tcp").await.unwrap();
        peer.read_exact(&mut buffer).await.unwrap();
        assert_eq!(&buffer, b"tcp");
        peer.write_all(b"TCP").await.unwrap();
        socket.read_exact(&mut buffer).await.unwrap();
        assert_eq!(&buffer, b"TCP");
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn off_without_capture_uses_stock_sockets() {
    let platform = Platform::new(1, None);
    let adapter = select(&platform, &DnsTarget::new(TargetState::Unsecured), DEFAULT);
    round_trip(&adapter, 0).await;
    assert_eq!(platform.0.lock().unwrap().prepared, 0);
}

#[tokio::test]
async fn native_reservation_fences_stock_dns_before_service_open() {
    let platform = Platform::new(1, Some(11));
    let target = DnsTarget::new(TargetState::Unsecured);
    let idle = select(&platform, &target, DEFAULT);
    let peer = UdpSocket::bind(LOCAL).await.unwrap();
    let server = peer.local_addr().unwrap();
    let socket = idle.bind_udp(LOCAL, server).await.unwrap();

    let reservation = platform.3.open_capture(None).unwrap();
    assert_eq!(
        platform.3.snapshot().capture_generation,
        Some(reservation.generation())
    );
    assert!(!platform.3.snapshot().capture_ready);
    assert!(
        matches!(DnsRuntime::select(platform.clone(), target.clone(), RouteUse::GeoIp, || panic!("stock DNS during reservation")),
            Err(error) if error.kind() == io::ErrorKind::NotConnected)
    );
    assert_eq!(
        poll_fn(|cx| socket.poll_send_to(cx, b"old", server))
            .await
            .unwrap_err()
            .kind(),
        io::ErrorKind::NotConnected
    );
    assert!(peer.recv_from(&mut [0; 3]).now_or_never().is_none());

    platform.0.lock().unwrap().epoch = -2;
    round_trip(&select(&platform, &target, PHYSICAL), MARKER).await;
    drop(reservation);
    // Native packet retirement is not Android's acknowledgement of fd closure.
    round_trip(&select(&platform, &target, PHYSICAL), MARKER).await;
    platform.0.lock().unwrap().epoch = 3;
    round_trip(&select(&platform, &target, DEFAULT), 0).await;
}

#[tokio::test]
async fn off_with_capture_uses_only_prepared_sockets() {
    for epoch in [-1, -2] {
        let platform = Platform::new(epoch, Some(11));
        let adapter = select(&platform, &DnsTarget::new(TargetState::Unsecured), PHYSICAL);
        round_trip(&adapter, MARKER).await;
        assert_eq!(platform.0.lock().unwrap().prepared, 2);
    }
}

#[tokio::test]
async fn off_unavailable_stale_or_denied_never_falls_back() {
    let target = DnsTarget::new(TargetState::Unsecured);
    let tcp = TcpListener::bind(LOCAL).await.unwrap();
    let server = tcp.local_addr().unwrap();
    let unknown = Platform::new(0, None);
    assert!(
        matches!(DnsRuntime::select(unknown, target.clone(), RouteUse::GeoIp, || panic!("default fallback")), Err(e) if e.kind() == io::ErrorKind::NotConnected)
    );
    let missing = Platform::new(-1, None);
    assert!(
        matches!(DnsRuntime::select(missing, target.clone(), RouteUse::GeoIp, || panic!("default fallback")), Err(e) if e.kind() == io::ErrorKind::NotConnected)
    );
    for (token, deny, preparations) in [(None, false, 0), (Some(12), false, 0), (Some(11), true, 2)]
    {
        let platform = Platform::new(-1, Some(11));
        let adapter = select(&platform, &target, PHYSICAL);
        {
            let mut state = platform.0.lock().unwrap();
            state.token = token;
            state.deny_prepare = deny;
        }
        assert!(
            matches!(adapter.bind_udp(LOCAL, server).await, Err(e) if e.kind() == io::ErrorKind::NotConnected)
        );
        assert!(
            matches!(adapter.connect_tcp(server, None, None).await, Err(e) if e.kind() == io::ErrorKind::NotConnected)
        );
        assert_eq!(platform.0.lock().unwrap().prepared, preparations);
        assert!(tcp.accept().now_or_never().is_none());
    }
}

#[tokio::test]
async fn mullvad_on_keeps_upstream_servers_and_sockets() {
    let target = DnsTarget::new(TargetState::Secured);
    target.observe(DnsPhase::Connected);
    let platform = Platform::new(-1, Some(11));
    {
        let mut physical = platform.0.lock().unwrap();
        physical.deny_prepare = true;
        physical.vpn_default = 7;
    }
    // A secured lookup validates the VPN default but never prepares a bypass.
    let adapter = select(&platform, &target, DEFAULT);
    round_trip(&adapter, 0).await;
    target.publish(TargetState::Unsecured);
    target.publish(TargetState::Secured);
    assert!(
        matches!(adapter.run::<()>(|| panic!("retired upstream grant")), Err(e) if e.kind() == io::ErrorKind::NotConnected)
    );
    assert_eq!(platform.0.lock().unwrap().prepared, 0);
}

#[test]
fn home_admission_does_not_treat_target_intent_as_dns_route() {
    let target = DnsTarget::new(TargetState::Unsecured);
    let platform = Platform::new(1, None);
    let idle = select(&platform, &target, DEFAULT);
    target.publish(TargetState::Secured);

    assert_eq!(
        idle.run(|| Ok(())).unwrap_err().kind(),
        io::ErrorKind::NotConnected
    );
    let defaults = AtomicUsize::new(0);
    let pending = DnsRuntime::select(platform, target, RouteUse::GeoIp, || {
        defaults.fetch_add(1, Ordering::Relaxed);
        Ok(vec![DEFAULT])
    });
    assert!(matches!(pending, Err(e) if e.kind() == io::ErrorKind::NotConnected));
    assert_eq!(defaults.into_inner(), 0);
}

#[test]
fn home_admission_dns_connection_retains_its_exact_default_route() {
    use mullvad_api::ConnectionRoute;

    let target = DnsTarget::new(TargetState::Secured);
    let platform = Platform::new(1, None);
    target.observe(DnsPhase::Connected);
    let denied = || {
        assert!(matches!(
            DnsRuntime::select(platform.clone(), target.clone(), RouteUse::GeoIp, || panic!("no proved VPN default")),
            Err(e) if e.kind() == io::ErrorKind::NotConnected
        ));
    };
    denied();
    platform.0.lock().unwrap().epoch = -2;
    denied();
    platform.0.lock().unwrap().vpn_default = 7;
    let previous = select(&platform, &target, DEFAULT);
    let mut polls = 0;
    previous.with_io(&mut || polls += 1).unwrap();
    assert_eq!(polls, 1);
    platform.0.lock().unwrap().vpn_default = 8;
    let deny_io = |route: &DnsRuntime<Platform>| {
        assert_eq!(
            route
                .with_io(&mut || panic!("stale HTTPS poll"))
                .unwrap_err()
                .kind(),
            io::ErrorKind::NotConnected
        );
    };
    deny_io(&previous);
    let successor = select(&platform, &target, DEFAULT);
    target.observe(DnsPhase::Transition);
    target.observe(DnsPhase::Connected);
    deny_io(&successor);
    target.publish(TargetState::Unsecured);
    denied();
    target.observe(DnsPhase::Disconnected);
    platform.0.lock().unwrap().epoch = 3;
    select(&platform, &target, DEFAULT);
}

#[tokio::test]
async fn capture_establishment_changes_next_tcp_attempt() {
    let target = DnsTarget::new(TargetState::Unsecured);
    let platform = Platform::new(1, Some(11));
    let idle = select(&platform, &target, DEFAULT);
    let tcp = TcpListener::bind(LOCAL).await.unwrap();
    let server = tcp.local_addr().unwrap();
    let mut socket = idle.connect_tcp(server, None, None).await.unwrap();
    platform.0.lock().unwrap().epoch = -2;
    // No new application I/O via the retired idle grant. Already-submitted kernel
    // work belongs to Android, as with stock sockets during VPN establishment.
    assert_eq!(
        socket.write(b"old").await.unwrap_err().kind(),
        io::ErrorKind::NotConnected
    );
    assert!(
        matches!(idle.connect_tcp(server, None, None).await, Err(e) if e.kind() == io::ErrorKind::NotConnected)
    );
    round_trip(&select(&platform, &target, PHYSICAL), MARKER).await;
}

#[tokio::test]
async fn prepared_sockets_survive_handover_on_the_same_network() {
    tokio::time::timeout(Duration::from_secs(5), async {
        let platform = Platform::new(-1, Some(11));
        let adapter = select(&platform, &DnsTarget::new(TargetState::Unsecured), PHYSICAL);
        let udp = UdpSocket::bind(LOCAL).await.unwrap();
        let server = udp.local_addr().unwrap();
        let socket = adapter.bind_udp(LOCAL, server).await.unwrap();
        let tcp = TcpListener::bind(LOCAL).await.unwrap();
        let mut stream = adapter
            .connect_tcp(tcp.local_addr().unwrap(), None, None)
            .await
            .unwrap();
        let (mut peer, _) = tcp.accept().await.unwrap();

        platform.0.lock().unwrap().epoch = -2;
        poll_fn(|cx| socket.poll_send_to(cx, b"udp", server))
            .await
            .unwrap();
        let mut buffer = [0; 3];
        let (len, source) = udp.recv_from(&mut buffer).await.unwrap();
        assert_eq!((len, &buffer), (3, b"udp"));
        udp.send_to(b"UDP", source).await.unwrap();
        poll_fn(|cx| socket.poll_recv_from(cx, &mut buffer))
            .await
            .unwrap();
        assert_eq!(&buffer, b"UDP");
        stream.write_all(b"tcp").await.unwrap();
        peer.read_exact(&mut buffer).await.unwrap();
        assert_eq!(&buffer, b"tcp");
        peer.write_all(b"TCP").await.unwrap();
        stream.read_exact(&mut buffer).await.unwrap();
        assert_eq!(&buffer, b"TCP");
        assert_eq!(platform.0.lock().unwrap().prepared, 2);
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn rejected_prepared_io_closes_both_transports() {
    tokio::time::timeout(Duration::from_secs(5), async {
        for (epoch, token) in [(-2, Some(12)), (2, Some(11)), (0, Some(11))] {
            let platform = Platform::new(-1, Some(11));
            let adapter = select(&platform, &DnsTarget::new(TargetState::Unsecured), PHYSICAL);
            let udp = UdpSocket::bind(LOCAL).await.unwrap();
            let server = udp.local_addr().unwrap();
            let socket = adapter.bind_udp(LOCAL, server).await.unwrap();
            let tcp = TcpListener::bind(LOCAL).await.unwrap();
            let mut stream = adapter
                .connect_tcp(tcp.local_addr().unwrap(), None, None)
                .await
                .unwrap();
            let (mut peer, _) = tcp.accept().await.unwrap();
            poll_fn(|cx| socket.poll_send_to(cx, b"before", server))
                .await
                .unwrap();
            let mut buffer = [0; 8];
            let (_, source) = udp.recv_from(&mut buffer).await.unwrap();
            udp.send_to(b"reply", source).await.unwrap();
            {
                let mut state = platform.0.lock().unwrap();
                state.epoch = epoch;
                state.token = token;
            }

            assert_eq!(
                poll_fn(|cx| socket.poll_recv_from(cx, &mut buffer))
                    .await
                    .unwrap_err()
                    .kind(),
                io::ErrorKind::NotConnected
            );
            assert_eq!(
                stream.write(b"rejected").await.unwrap_err().kind(),
                io::ErrorKind::NotConnected
            );
            let _rebound = UdpSocket::bind(source)
                .await
                .expect("retired UDP fd closed");
            assert_eq!(
                peer.read(&mut buffer).await.unwrap(),
                0,
                "retired TCP fd closed"
            );
            assert!(udp.recv_from(&mut buffer).now_or_never().is_none());
        }
    })
    .await
    .unwrap();
}

#[test]
fn prepared_action_runs_under_capture_monitor() {
    let platform = Platform::new(-1, Some(11));
    let adapter = select(&platform, &DnsTarget::new(TargetState::Unsecured), PHYSICAL);
    adapter
        .run(|| {
            assert!(platform.2.try_lock().is_err());
            Ok(())
        })
        .unwrap();
}
