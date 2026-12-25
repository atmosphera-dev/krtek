use std::{
    io,
    net::{IpAddr, SocketAddr, UdpSocket},
    sync::Arc,
};

use gotatun::{
    packet::{Packet, PacketBufPool},
    udp::{UdpRecv, UdpSend, UdpTransportFactory, UdpTransportFactoryParams},
};
use socket2::{Domain, Protocol, Socket, Type};
use talpid_tunnel::packet_attachment::{AttemptControl, ManagedUdpSend, ManagedUdpSocket};
use talpid_types::home_network::HomeNetwork;
use tunnel_obfuscation::{
    amnezia::Codec,
    gotatun_transport::{AmneziaRecv, AmneziaSend, AmneziaUdpTransportFactory},
};

use super::retired;

pub(in crate::gotatun) trait Platform: Send + Sync + 'static {
    fn resolve(&self, token: i64, host: &str) -> io::Result<IpAddr>;
    fn protect_and_bind(&self, token: i64, socket: &Socket) -> io::Result<()>;
}

pub(super) struct Preparation {
    pub endpoint: SocketAddr,
    pub socket: UdpSocket,
}

pub(super) fn prepare(
    platform: &impl Platform,
    network: &HomeNetwork,
    host: &str,
    port: u16,
) -> io::Result<Preparation> {
    network.with_current(|| ()).ok_or_else(retired)?;
    let ip = match host.parse() {
        Ok(ip) => ip,
        Err(_) => platform.resolve(network.token(), host)?,
    };
    network.with_current(|| ()).ok_or_else(retired)?;
    let endpoint = SocketAddr::new(ip, port);
    let domain = Domain::for_address(endpoint);
    let socket = Socket::new(domain, Type::DGRAM, Some(Protocol::UDP))?;
    platform.protect_and_bind(network.token(), &socket)?;
    network.with_current(|| ()).ok_or_else(retired)?;
    let local = if ip.is_ipv4() {
        IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED)
    } else {
        socket.set_only_v6(true)?;
        IpAddr::V6(std::net::Ipv6Addr::UNSPECIFIED)
    };
    socket.bind(&SocketAddr::new(local, 0).into())?;
    socket.set_nonblocking(true)?;
    Ok(Preparation {
        endpoint,
        socket: socket.into(),
    })
}

/// A one-shot factory: refusing a rebind is preferable to silently creating a
/// socket which has no current protected/bound preparation. Roaming rebuilds
/// the entire Home device with a new factory and empty cryptographic session.
pub(super) struct PreparedUdp(Option<(CarrierSend, CarrierRecv)>);

impl PreparedUdp {
    pub(super) fn new(socket: tokio::net::UdpSocket, attempt: Arc<AttemptControl>) -> Self {
        let udp = DirectUdp {
            socket: Arc::new(socket),
            attempt,
        };
        Self(Some((
            CarrierSend::Direct(udp.clone()),
            CarrierRecv::Direct(udp),
        )))
    }

    pub(super) fn inside_mullvad(socket: ManagedUdpSocket, attempt: Arc<AttemptControl>) -> Self {
        let send = socket.sender();
        Self(Some((
            CarrierSend::Mullvad(send),
            CarrierRecv::Mullvad(socket, attempt),
        )))
    }
}

impl UdpTransportFactory for PreparedUdp {
    type Send = CarrierSend;
    type Recv = CarrierRecv;

    async fn bind(
        &mut self,
        _: &UdpTransportFactoryParams,
    ) -> io::Result<(Self::Send, Self::Recv)> {
        let (send, recv) = self.0.take().ok_or_else(retired)?;
        let attempt = match &recv {
            CarrierRecv::Direct(udp) => &udp.attempt,
            CarrierRecv::Mullvad(_, attempt) => attempt,
        };
        attempt.live().then_some((send, recv)).ok_or_else(retired)
    }
}

#[derive(Clone)]
pub(super) enum CarrierSend {
    Direct(DirectUdp),
    /// The socket is bound to the Home attempt, whose retirement ends every send.
    Mullvad(ManagedUdpSend),
}

pub(super) enum CarrierRecv {
    Direct(DirectUdp),
    Mullvad(ManagedUdpSocket, Arc<AttemptControl>),
}

impl UdpSend for CarrierSend {
    type SendManyBuf = ();

    async fn send_to(&self, packet: Packet, destination: SocketAddr) -> io::Result<()> {
        match self {
            Self::Direct(udp) => udp.send_to(packet, destination).await,
            Self::Mullvad(udp) => {
                if udp.peer_addr() != destination {
                    return Err(io::ErrorKind::PermissionDenied.into());
                }
                udp.send_to(packet.as_ref()).await
            }
        }
    }

    fn local_addr(&self) -> io::Result<Option<SocketAddr>> {
        match self {
            Self::Direct(udp) => udp.local_addr(),
            Self::Mullvad(udp) => Ok(Some(udp.local_addr())),
        }
    }
}

impl UdpRecv for CarrierRecv {
    type RecvManyBuf = ();

    async fn recv_from(&mut self, pool: &mut PacketBufPool) -> io::Result<(Packet, SocketAddr)> {
        match self {
            Self::Direct(udp) => udp.recv_from(pool).await,
            Self::Mullvad(udp, attempt) => {
                let mut packet = pool.get();
                let (size, source) = tokio::select! { biased;
                    _ = attempt.cancelled() => return Err(retired()),
                    result = udp.recv_from(packet.buf_mut()) => result?,
                };
                packet.truncate(size);
                Ok((packet, source))
            }
        }
    }
}

#[derive(Clone)]
pub(super) struct DirectUdp {
    socket: Arc<tokio::net::UdpSocket>,
    attempt: Arc<AttemptControl>,
}

impl UdpSend for DirectUdp {
    type SendManyBuf = ();

    async fn send_to(&self, packet: Packet, destination: SocketAddr) -> io::Result<()> {
        loop {
            self.socket.writable().await?;
            let result = self
                .attempt
                .with_live(|| self.socket.try_send_to(packet.as_ref(), destination));
            match result.ok_or_else(retired)? {
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => (),
                result => return result.map(|_| ()),
            }
        }
    }

    fn local_addr(&self) -> io::Result<Option<SocketAddr>> {
        self.socket.local_addr().map(Some)
    }
}

impl UdpRecv for DirectUdp {
    type RecvManyBuf = ();

    async fn recv_from(&mut self, pool: &mut PacketBufPool) -> io::Result<(Packet, SocketAddr)> {
        let mut packet = pool.get();
        loop {
            self.socket.readable().await?;
            let result = self
                .attempt
                .with_live(|| self.socket.try_recv_from(packet.buf_mut()));
            match result.ok_or_else(retired)? {
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => (),
                Err(e) => return Err(e),
                Ok((size, source)) => {
                    packet.truncate(size);
                    return Ok((packet, source));
                }
            }
        }
    }
}

/// The Home transport as it appears on the wire. AmneziaWG wraps the same prepared socket, so
/// the attempt's permission checks also cover signature and junk datagrams.
pub(super) enum WireUdp {
    Plain(PreparedUdp),
    Amnezia(AmneziaUdpTransportFactory<PreparedUdp>),
}

impl WireUdp {
    pub(super) fn new(inner: PreparedUdp, codec: Option<Arc<Codec>>) -> Self {
        match codec {
            None => Self::Plain(inner),
            Some(codec) => Self::Amnezia(AmneziaUdpTransportFactory { inner, codec }),
        }
    }
}

impl UdpTransportFactory for WireUdp {
    type Send = WireSend;
    type Recv = WireRecv;

    async fn bind(
        &mut self,
        params: &UdpTransportFactoryParams,
    ) -> io::Result<(Self::Send, Self::Recv)> {
        Ok(match self {
            Self::Plain(udp) => {
                let (send, recv) = udp.bind(params).await?;
                (WireSend::Plain(send), WireRecv::Plain(recv))
            }
            Self::Amnezia(udp) => {
                let (send, recv) = udp.bind(params).await?;
                (WireSend::Amnezia(send), WireRecv::Amnezia(recv))
            }
        })
    }
}

#[derive(Clone)]
pub(super) enum WireSend {
    Plain(CarrierSend),
    Amnezia(AmneziaSend<CarrierSend>),
}

pub(super) enum WireRecv {
    Plain(CarrierRecv),
    Amnezia(AmneziaRecv<CarrierRecv>),
}

impl UdpSend for WireSend {
    type SendManyBuf = ();

    async fn send_to(&self, packet: Packet, destination: SocketAddr) -> io::Result<()> {
        match self {
            Self::Plain(udp) => udp.send_to(packet, destination).await,
            Self::Amnezia(udp) => udp.send_to(packet, destination).await,
        }
    }

    fn local_addr(&self) -> io::Result<Option<SocketAddr>> {
        match self {
            Self::Plain(udp) => udp.local_addr(),
            Self::Amnezia(udp) => udp.local_addr(),
        }
    }
}

impl UdpRecv for WireRecv {
    type RecvManyBuf = ();

    async fn recv_from(&mut self, pool: &mut PacketBufPool) -> io::Result<(Packet, SocketAddr)> {
        match self {
            Self::Plain(udp) => udp.recv_from(pool).await,
            Self::Amnezia(udp) => udp.recv_from(pool).await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::FutureExt;
    use std::sync::Mutex;
    use talpid_netstack::buffer_budget::BufferBudget;
    use talpid_tunnel::{
        packet_attachment::{AttachmentBroker, AttachmentMode},
        tun_provider::blocking_config,
    };
    use talpid_types::{
        net::amnezia::{AmneziaConfig, Junk},
        relay_flow::{
            RelayBufferAllocator, RelayBufferReservation, RelayFlowError, RelaySources,
            RelayTargetId,
        },
    };

    /// Runs one action when a send takes its next datagram buffer: after the send's own
    /// permission checks and before the broker queues the datagram for Mullvad. The test
    /// controls the order this way, without a pause or a hook in the sender.
    struct Interrupting {
        budget: BufferBudget,
        action: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    }

    impl RelayBufferAllocator for Interrupting {
        fn try_reserve(
            &self,
            bytes: usize,
        ) -> Result<Arc<dyn RelayBufferReservation>, RelayFlowError> {
            // The packet encoder's own reservations are far larger than these datagrams.
            if bytes < 1024 {
                let action = self.action.lock().unwrap().take();
                if let Some(action) = action {
                    action();
                }
            }
            self.budget.try_reserve(bytes)
        }
    }

    /// Retire Home on another thread in the middle of a send, and count the datagrams that
    /// still leave through Mullvad.
    async fn departures_after_retirement(codec: Option<Arc<Codec>>) -> usize {
        let sources = RelaySources {
            ipv4: Some([172, 27, 1, 1].into()),
            ipv6: None,
        };
        let application = Arc::new(Interrupting {
            budget: BufferBudget::new(22 * 1024 * 1024),
            action: Mutex::new(None),
        });
        let broker = AttachmentBroker::new(
            application.clone(),
            Arc::new(BufferBudget::new(2 * 1024 * 1024)),
            Arc::new(BufferBudget::new(8 * 1024 * 1024)),
        )
        .unwrap();
        broker.set_mode(AttachmentMode::ManagedRequired).unwrap();
        let mut config = blocking_config();
        config.addresses = vec![[172, 27, 1, 1].into()];
        config.mtu = 1420;
        let mut request = broker.request_capture(config).unwrap();
        let pending = broker.pending_request().unwrap();
        let capture = broker.open_capture(Some(&pending)).unwrap();
        let receipt = capture
            .bind_observed_identity("tun7", 99, sources, 1420)
            .unwrap();
        broker.acknowledge(&pending, &receipt).unwrap();
        let receipt = request.configured().await.unwrap();
        let mut mullvad = broker.acquire(&receipt).unwrap();
        mullvad.control.activate().unwrap();
        let _connected = mullvad
            .control
            .mullvad_candidate()
            .connected(vec![])
            .unwrap();
        let admission = broker.mullvad_carrier_changes().borrow().clone().unwrap();

        let peer = "192.0.2.90:51820".parse().unwrap();
        let home = broker
            .acquire_home(broker.home_admission().unwrap(), sources, 1280)
            .unwrap();
        let home = Arc::new(home.control);
        let socket = broker
            .open_managed_udp(&admission.context, &home, peer)
            .unwrap();
        assert!(admission.bind_home(&home));
        home.activate().unwrap();
        let params = UdpTransportFactoryParams {
            addr: None,
            port: 0,
            #[cfg(target_os = "linux")]
            fwmark: None,
        };
        let (send, _recv) = WireUdp::new(PreparedUdp::inside_mullvad(socket, home.clone()), codec)
            .bind(&params)
            .await
            .unwrap();

        let retired = home.clone();
        *application.action.lock().unwrap() = Some(Box::new(move || {
            std::thread::spawn(move || retired.detach()).join().unwrap();
        }));
        // Shaped like a handshake initiation, which AmneziaWG precedes with junk.
        let mut initiation = [0; 148];
        initiation[0] = 1;
        let _ = send.send_to(Packet::copy_from(&initiation), peer).await;
        assert!(!home.live(), "Home retired during the send");
        let mut left = 0;
        while let Some(packet) = mullvad.receive.recv().now_or_never() {
            left += usize::from(packet.unwrap().handoff(|_| ()).is_ok());
        }

        capture.try_send_to(RelayTargetId::MULLVAD, b"app").unwrap();
        let app = mullvad.receive.recv().now_or_never().unwrap().unwrap();
        assert_eq!(app.handoff(<[u8]>::to_vec).unwrap(), b"app");
        left
    }

    #[tokio::test]
    async fn home_nested_send_in_progress_stops_when_home_retires() {
        let (own, peer) = ([1; 32].into(), [2; 32].into());
        let junk = AmneziaConfig {
            junk: Junk {
                count: 3,
                min: 40,
                max: 70,
            },
            ..Default::default()
        };
        let codec = Arc::new(Codec::new(junk, None, &own, &peer).unwrap());
        let plain = departures_after_retirement(None).await;
        let amnezia = departures_after_retirement(Some(codec)).await;
        assert_eq!((plain, amnezia), (0, 0));
    }

    #[test]
    fn home_without_amnezia_uses_the_plain_transport() {
        assert!(matches!(
            WireUdp::new(PreparedUdp(None), None),
            WireUdp::Plain(_)
        ));
        let (own, peer) = ([1; 32].into(), [2; 32].into());
        let codec = Codec::new(AmneziaConfig::default(), None, &own, &peer).unwrap();
        assert!(matches!(
            WireUdp::new(PreparedUdp(None), Some(Arc::new(codec))),
            WireUdp::Amnezia(_)
        ));
    }
}
