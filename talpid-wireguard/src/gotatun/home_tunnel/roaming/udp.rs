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
use talpid_tunnel::packet_attachment::AttemptControl;
use talpid_types::home_network::HomeNetwork;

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
pub(super) struct PreparedUdp(Option<DirectUdp>);

impl PreparedUdp {
    pub(super) fn new(socket: tokio::net::UdpSocket, attempt: Arc<AttemptControl>) -> Self {
        Self(Some(DirectUdp {
            socket: Arc::new(socket),
            attempt,
        }))
    }
}

impl UdpTransportFactory for PreparedUdp {
    type Send = DirectUdp;
    type Recv = DirectUdp;

    async fn bind(
        &mut self,
        _: &UdpTransportFactoryParams,
    ) -> io::Result<(Self::Send, Self::Recv)> {
        let udp = self.0.take().ok_or_else(retired)?;
        if !udp.attempt.live() {
            return Err(retired());
        }
        Ok((udp.clone(), udp))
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
