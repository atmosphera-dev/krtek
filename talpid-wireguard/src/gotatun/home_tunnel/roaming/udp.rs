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
            CarrierSend::Mullvad(send, attempt.clone()),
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
        let attempt = match &send {
            CarrierSend::Direct(udp) => &udp.attempt,
            CarrierSend::Mullvad(_, attempt) => attempt,
        };
        attempt.live().then_some((send, recv)).ok_or_else(retired)
    }
}

#[derive(Clone)]
pub(super) enum CarrierSend {
    Direct(DirectUdp),
    Mullvad(ManagedUdpSend, Arc<AttemptControl>),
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
            Self::Mullvad(udp, attempt) => {
                if udp.peer_addr() != destination {
                    return Err(io::ErrorKind::PermissionDenied.into());
                }
                tokio::select! { biased;
                    _ = attempt.cancelled() => Err(retired()),
                    result = udp.send_to(packet.as_ref()) => result,
                }
            }
        }
    }

    fn local_addr(&self) -> io::Result<Option<SocketAddr>> {
        match self {
            Self::Direct(udp) => udp.local_addr(),
            Self::Mullvad(udp, _) => Ok(Some(udp.local_addr())),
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
    use talpid_types::net::amnezia::AmneziaConfig;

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
