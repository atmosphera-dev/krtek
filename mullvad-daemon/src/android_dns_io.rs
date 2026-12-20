//! Keep both Hickory transports under the same route grant.
use futures::io::{AsyncRead, AsyncWrite};
use hickory_net::runtime::{
    DnsTcpStream, DnsUdpSocket, RuntimeProvider, TokioHandle, TokioRuntimeProvider, TokioTime,
    iocompat::AsyncIoTokioAsStd,
};
use mullvad_types::states::TargetState;
use std::{
    future::{Future, poll_fn},
    io,
    net::{IpAddr, SocketAddr},
    os::fd::{AsFd, BorrowedFd},
    pin::Pin,
    sync::{Arc, Mutex, RwLock},
    task::{Context, Poll},
    time::Duration,
};
use talpid_tunnel::packet_attachment::AttachmentBroker;
use tokio::net::{TcpSocket, TcpStream, UdpSocket};
use tokio::sync::watch;

fn unavailable() -> io::Error {
    io::Error::new(io::ErrorKind::NotConnected, "Android DNS route unavailable")
}

#[derive(Clone, Copy)]
enum Route {
    Upstream {
        epoch: i64,
        network: i64,
    },
    Idle(i64),
    Physical {
        epoch: i64,
        token: i64,
        interface: u32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DnsPhase {
    Disconnected,
    Transition,
    Connected,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum RouteUse {
    GeoIp,
    Weather,
    #[cfg(target_os = "android")]
    Probe,
}

impl RouteUse {
    fn needs_interface_pin(self) -> bool {
        self != Self::GeoIp
    }
}

/// Intent can withdraw a route. Only a matching observed phase can admit one.
#[derive(Clone)]
pub(crate) struct DnsTarget(Arc<RwLock<DnsState>>, watch::Sender<u64>);

struct DnsState {
    intent: TargetState,
    phase: DnsPhase,
    epoch: u64,
}

impl DnsTarget {
    pub(crate) fn new(target: TargetState) -> Self {
        Self(
            Arc::new(RwLock::new(DnsState {
                intent: target,
                phase: DnsPhase::Disconnected,
                epoch: 0,
            })),
            watch::channel(0).0,
        )
    }

    pub(crate) fn publish(&self, target: TargetState) {
        let mut state = self.0.write().unwrap();
        if state.intent != target {
            state.intent = target;
            state.phase = DnsPhase::Transition;
            state.epoch += 1;
            self.1.send_replace(state.epoch);
        }
    }

    pub(crate) fn observe(&self, phase: DnsPhase) {
        let mut state = self.0.write().unwrap();
        if state.phase != phase {
            state.phase = phase;
            state.epoch += 1;
            self.1.send_replace(state.epoch);
        }
    }
}

pub(super) struct PhysicalDns {
    pub token: i64,
    pub interface: u32,
    pub servers: Vec<IpAddr>,
}

pub(super) trait DnsPlatform: Clone + Send + Sync + Unpin + 'static {
    fn capture_broker(&self) -> &AttachmentBroker;
    fn with_service_capture<T>(&self, action: impl FnOnce(i64) -> io::Result<T>) -> io::Result<T>;
    fn vpn_default(&self) -> io::Result<i64>;
    fn physical_dns(&self) -> io::Result<Option<PhysicalDns>>;
    fn own_socket(&self, epoch: i64, token: i64, fd: Option<BorrowedFd<'_>>) -> io::Result<bool>;
    fn geoip_default(&self, vpn: bool) -> io::Result<Option<(i64, u32)>>;
    fn bind_geoip_interface(&self, fd: BorrowedFd<'_>, interface: u32) -> io::Result<()>;
    fn weather_lockdown(&self) -> io::Result<Option<bool>>;
    #[cfg(target_os = "android")]
    fn probe_plaintext_allowed(&self) -> bool;
}

fn with_capture<P: DnsPlatform, T>(
    platform: &P,
    action: impl FnOnce(i64) -> io::Result<T>,
) -> io::Result<T> {
    platform.with_service_capture(|epoch| {
        if epoch > 0 {
            // Only the service can allow physical protection. A native
            // reservation with an idle service epoch permits neither route.
            // Take the broker lock inside the service monitor, as capture
            // callbacks can enter the broker while holding that monitor.
            platform
                .capture_broker()
                .with_capture_idle(|| action(epoch))
                .unwrap_or_else(|| Err(unavailable()))
        } else {
            action(epoch)
        }
    })
}

#[derive(Clone)]
pub(super) struct DnsRuntime<P> {
    upstream: TokioRuntimeProvider,
    platform: P,
    target: DnsTarget,
    target_epoch: u64,
    route: Route,
    geoip_default: Option<(i64, u32)>,
    purpose: RouteUse,
}

impl<P: DnsPlatform> DnsRuntime<P> {
    pub fn select(
        platform: P,
        target: DnsTarget,
        purpose: RouteUse,
        default_servers: impl FnOnce() -> io::Result<Vec<IpAddr>>,
    ) -> io::Result<(Self, Vec<IpAddr>)> {
        let (route, servers, target_epoch, geoip_default) = {
            let state = target.0.read().unwrap();
            let (route, servers) = Self::select_route(&platform, &state, purpose, default_servers)?;
            // Failure to attest an HTTPS interface does not change which DNS
            // queries were eligible. It prevents use of their result for TCP.
            let default = match route {
                Route::Idle(_) => platform.geoip_default(false).ok().flatten(),
                Route::Upstream { network, .. } => platform
                    .geoip_default(true)
                    .ok()
                    .flatten()
                    .filter(|(actual, _)| *actual == network),
                Route::Physical { .. } => None,
            };
            (route, servers, state.epoch, default)
        };
        Ok((
            Self {
                upstream: TokioRuntimeProvider::default(),
                platform,
                target,
                target_epoch,
                route,
                geoip_default,
                purpose,
            },
            servers,
        ))
    }

    fn select_route(
        platform: &P,
        state: &DnsState,
        purpose: RouteUse,
        default_servers: impl FnOnce() -> io::Result<Vec<IpAddr>>,
    ) -> io::Result<(Route, Vec<IpAddr>)> {
        match (state.intent, state.phase) {
            (TargetState::Secured, DnsPhase::Connected) => with_capture(platform, |epoch| {
                let network = platform.vpn_default()?;
                if epoch >= 0 || network <= 0 {
                    return Err(unavailable());
                }
                let servers = default_servers()?;
                if platform.vpn_default()? != network {
                    return Err(unavailable());
                }
                Ok((Route::Upstream { epoch, network }, servers))
            }),
            (TargetState::Unsecured, DnsPhase::Disconnected) => with_capture(platform, |epoch| {
                Self::check_weather_lockdown(platform, purpose)?;
                match epoch {
                    1.. => Ok((Route::Idle(epoch), default_servers()?)),
                    ..0 => {
                        let physical = platform
                            .physical_dns()?
                            .filter(|snapshot| !snapshot.servers.is_empty())
                            .ok_or_else(unavailable)?;
                        Ok((
                            Route::Physical {
                                epoch,
                                token: physical.token,
                                interface: physical.interface,
                            },
                            physical.servers,
                        ))
                    }
                    0 => Err(unavailable()),
                }
            }),
            _ => Err(unavailable()),
        }
    }

    fn check_weather_lockdown(platform: &P, purpose: RouteUse) -> io::Result<()> {
        if purpose.needs_interface_pin() && platform.weather_lockdown()? != Some(false) {
            return Err(unavailable());
        }
        Ok(())
    }

    pub fn run<T>(&self, action: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
        let target = self.target.0.read().unwrap();
        if target.epoch != self.target_epoch {
            return Err(unavailable());
        }
        let action = || {
            #[cfg(target_os = "android")]
            if self.purpose == RouteUse::Probe && !self.platform.probe_plaintext_allowed() {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            if !matches!(self.route, Route::Upstream { .. }) {
                Self::check_weather_lockdown(&self.platform, self.purpose)?;
            }
            if self.purpose.needs_interface_pin() {
                self.geoip_interface()?;
            }
            action()
        };
        match self.route {
            Route::Upstream { epoch, network } => with_capture(&self.platform, |actual| {
                if actual == epoch && self.platform.vpn_default()? == network {
                    action()
                } else {
                    Err(unavailable())
                }
            }),
            Route::Idle(expected) => with_capture(&self.platform, |epoch| {
                if epoch == expected {
                    action()
                } else {
                    Err(unavailable())
                }
            }),
            Route::Physical { token, .. } => with_capture(&self.platform, |current| {
                // A capture handover does not change the binding of a prepared socket.
                // The current owner must still allow physical DNS, and the original
                // network token must still be live. Check both before polling I/O.
                if current >= 0 {
                    return Err(unavailable());
                }
                self.check_socket(current, token, None)?;
                action()
            }),
        }
    }

    fn poll_socket<S, T>(
        &self,
        socket: &mut Option<S>,
        action: impl FnOnce(&mut S) -> Poll<io::Result<T>>,
    ) -> Poll<io::Result<T>> {
        let live = socket.as_mut().ok_or_else(unavailable)?;
        match self.run(|| Ok(action(live))) {
            Ok(poll) => poll,
            Err(err) => {
                // No later poll can revive a socket after authority rejected it.
                *socket = None;
                Poll::Ready(Err(err))
            }
        }
    }

    fn check_socket(&self, epoch: i64, token: i64, fd: Option<BorrowedFd<'_>>) -> io::Result<()> {
        if self.platform.own_socket(epoch, token, fd)? {
            Ok(())
        } else {
            Err(unavailable())
        }
    }

    fn scoped(&self, mut address: SocketAddr) -> SocketAddr {
        let interface = match self.route {
            Route::Physical { interface, .. } => Some(interface),
            _ if self.purpose.needs_interface_pin() => self.geoip_default.map(|(_, index)| index),
            _ => None,
        };
        if let (Some(interface), SocketAddr::V6(v6)) = (interface, &mut address)
            && v6.ip().is_unicast_link_local()
        {
            v6.set_scope_id(interface);
        }
        address
    }

    async fn guarded<F, T>(&self, future: F) -> io::Result<T>
    where
        F: Future<Output = io::Result<T>>,
    {
        let mut future = std::pin::pin!(future);
        poll_fn(|cx| self.run(|| Ok(future.as_mut().poll(cx)))?).await
    }

    fn geoip_interface(&self) -> io::Result<u32> {
        match self.route {
            Route::Physical { interface, .. } if interface != 0 => Ok(interface),
            Route::Idle(_) | Route::Upstream { .. } => {
                let expected = self.geoip_default.ok_or_else(unavailable)?;
                let vpn = matches!(self.route, Route::Upstream { .. });
                if expected.1 != 0 && self.platform.geoip_default(vpn)? == Some(expected) {
                    Ok(expected.1)
                } else {
                    Err(unavailable())
                }
            }
            Route::Physical { .. } => Err(unavailable()),
        }
    }

    #[cfg(target_os = "android")]
    pub(super) fn pins_physical_dns(&self, token: i64, network: i64, interface: u32) -> bool {
        interface != 0
            && match self.route {
                Route::Physical {
                    token: selected,
                    interface: index,
                    ..
                } => selected == token && index == interface,
                Route::Idle(_) => self.geoip_default == Some((network, interface)),
                Route::Upstream { .. } => false,
            }
    }

    fn prepare_geoip(&self, socket: &TcpSocket) -> io::Result<()> {
        self.prepare_pinned_socket(socket.as_fd())
    }

    fn prepare_pinned_socket(&self, fd: BorrowedFd<'_>) -> io::Result<()> {
        // Called from the connector under `run`; do not take the target or
        // broker lock a second time. No traffic is submitted until this returns.
        let interface = self.geoip_interface()?;
        self.platform.bind_geoip_interface(fd, interface)?;
        if let Route::Physical { epoch, token, .. } = self.route {
            self.check_socket(epoch, token, Some(fd))?;
        }
        if self.geoip_interface()? != interface {
            return Err(unavailable());
        }
        Ok(())
    }

    fn prepare_dns_socket(&self, fd: BorrowedFd<'_>) -> io::Result<()> {
        if self.purpose.needs_interface_pin() {
            self.prepare_pinned_socket(fd)?;
        } else if let Route::Physical { epoch, token, .. } = self.route {
            self.check_socket(epoch, token, Some(fd))?;
        }
        Ok(())
    }

    fn needs_dns_socket_preparation(&self) -> bool {
        self.purpose.needs_interface_pin() || matches!(self.route, Route::Physical { .. })
    }

    async fn wait_geoip_revoked(&self) {
        let mut target = self.target.1.subscribe();
        let mut capture = self.platform.capture_broker().changes();
        loop {
            if self.run(|| self.geoip_interface()).is_err() {
                return;
            }
            // Target edits and native capture changes wake immediately. The
            // service/ConnectivityManager lookups have no common async event
            // on this side of JNI; recheck them even if the FD never wakes.
            // The kernel interface pin, not this check, fences autonomous I/O.
            tokio::select! {
                result = target.changed() => if result.is_err() { return },
                result = capture.changed() => if result.is_err() { return },
                _ = tokio::time::sleep(Duration::from_millis(250)) => {},
            }
        }
    }
}

impl<P: DnsPlatform> mullvad_api::ConnectionRoute for DnsRuntime<P> {
    fn with_io(&self, poll: &mut dyn FnMut()) -> io::Result<()> {
        self.run(|| {
            self.geoip_interface()?;
            poll();
            Ok(())
        })
    }

    fn prepare_tcp_socket(&self, socket: &TcpSocket, _peer: SocketAddr) -> io::Result<()> {
        self.prepare_geoip(socket)
    }

    fn revoked(&self) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
        Box::pin(self.wait_geoip_revoked())
    }
}

impl<P: DnsPlatform> RuntimeProvider for DnsRuntime<P> {
    type Handle = TokioHandle;
    type Timer = TokioTime;
    type Udp = DnsUdp<P>;
    type Tcp = DnsTcp<P>;

    fn create_handle(&self) -> TokioHandle {
        self.upstream.create_handle()
    }

    fn connect_tcp(
        &self,
        server: SocketAddr,
        bind: Option<SocketAddr>,
        timeout: Option<Duration>,
    ) -> Pin<Box<dyn Future<Output = io::Result<DnsTcp<P>>> + Send>> {
        let runtime = self.clone();
        Box::pin(async move {
            let socket = if runtime.needs_dns_socket_preparation() {
                let socket = runtime.run(|| {
                    let socket = if server.is_ipv4() {
                        TcpSocket::new_v4()
                    } else {
                        TcpSocket::new_v6()
                    }?;
                    runtime.prepare_dns_socket(socket.as_fd())?;
                    if let Some(bind) = bind {
                        socket.bind(bind)?;
                    }
                    socket.set_nodelay(true)?;
                    Ok(socket)
                })?;
                let connect = runtime.guarded(socket.connect(runtime.scoped(server)));
                let stream =
                    tokio::time::timeout(timeout.unwrap_or(Duration::from_secs(5)), connect)
                        .await
                        .map_err(|_| io::ErrorKind::TimedOut)??;
                AsyncIoTokioAsStd(stream)
            } else {
                runtime
                    .guarded(runtime.upstream.connect_tcp(server, bind, timeout))
                    .await?
            };
            Ok(DnsTcp {
                socket: Some(socket),
                runtime,
            })
        })
    }

    fn bind_udp(
        &self,
        local: SocketAddr,
        server: SocketAddr,
    ) -> Pin<Box<dyn Future<Output = io::Result<DnsUdp<P>>> + Send>> {
        let runtime = self.clone();
        Box::pin(async move {
            let socket = if runtime.needs_dns_socket_preparation() {
                runtime.run(|| {
                    let socket = socket2::Socket::new(
                        socket2::Domain::for_address(local),
                        socket2::Type::DGRAM,
                        Some(socket2::Protocol::UDP),
                    )?;
                    socket.set_nonblocking(true)?;
                    runtime.prepare_dns_socket(socket.as_fd())?;
                    socket.bind(&local.into())?;
                    UdpSocket::from_std(socket.into())
                })?
            } else {
                runtime
                    .guarded(runtime.upstream.bind_udp(local, server))
                    .await?
            };
            Ok(DnsUdp {
                socket: Mutex::new(Some(socket)),
                runtime,
            })
        })
    }
}

pub(super) struct DnsUdp<P> {
    // Hickory polls UDP via &self. Serialize the nonblocking poll and any fd drop.
    socket: Mutex<Option<UdpSocket>>,
    runtime: DnsRuntime<P>,
}

impl<P: DnsPlatform> DnsUdpSocket for DnsUdp<P> {
    type Time = TokioTime;

    fn poll_send_to(
        &self,
        cx: &mut Context<'_>,
        bytes: &[u8],
        server: SocketAddr,
    ) -> Poll<io::Result<usize>> {
        self.runtime
            .poll_socket(&mut self.socket.lock().unwrap(), |socket| {
                socket.poll_send_to(cx, bytes, self.runtime.scoped(server))
            })
    }

    fn poll_recv_from(
        &self,
        cx: &mut Context<'_>,
        bytes: &mut [u8],
    ) -> Poll<io::Result<(usize, SocketAddr)>> {
        self.runtime
            .poll_socket(&mut self.socket.lock().unwrap(), |socket| {
                DnsUdpSocket::poll_recv_from(socket, cx, bytes)
            })
    }
}

pub(super) struct DnsTcp<P> {
    socket: Option<AsyncIoTokioAsStd<TcpStream>>,
    runtime: DnsRuntime<P>,
}

impl<P: DnsPlatform> DnsTcpStream for DnsTcp<P> {
    type Time = TokioTime;
}

impl<P: DnsPlatform> AsyncRead for DnsTcp<P> {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &mut [u8],
    ) -> Poll<io::Result<usize>> {
        let this = self.get_mut();
        this.runtime.poll_socket(&mut this.socket, |socket| {
            Pin::new(socket).poll_read(cx, bytes)
        })
    }
}

impl<P: DnsPlatform> AsyncWrite for DnsTcp<P> {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        let this = self.get_mut();
        this.runtime.poll_socket(&mut this.socket, |socket| {
            Pin::new(socket).poll_write(cx, bytes)
        })
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        this.runtime
            .poll_socket(&mut this.socket, |socket| Pin::new(socket).poll_flush(cx))
    }

    fn poll_close(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        if this.socket.is_none() {
            return Poll::Ready(Ok(()));
        }
        this.runtime
            .poll_socket(&mut this.socket, |socket| Pin::new(socket).poll_close(cx))
    }
}

#[cfg(all(test, target_os = "linux"))]
#[path = "android_dns_io_tests.rs"]
mod tests;
