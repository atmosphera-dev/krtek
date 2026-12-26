//! The outer datagrams of the Home tunnel, over an ordinary socket.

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

pub(in crate::gotatun) struct Preparation {
    pub endpoint: SocketAddr,
    pub socket: UdpSocket,
}

pub(in crate::gotatun) fn prepare(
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

/// Whether one attempt may still use its socket.
pub(in crate::gotatun) trait SendPermission: Send + Sync + 'static {
    /// Run `apply` unless the attempt is retired. Retiring waits for it, so nothing is sent
    /// once that has returned.
    fn with_live<T>(&self, apply: impl FnOnce() -> T) -> Option<T>;
}

pub(in crate::gotatun) struct DirectUdp<P> {
    pub socket: Arc<tokio::net::UdpSocket>,
    pub attempt: Arc<P>,
}

impl<P> Clone for DirectUdp<P> {
    fn clone(&self) -> Self {
        Self {
            socket: self.socket.clone(),
            attempt: self.attempt.clone(),
        }
    }
}

impl<P: SendPermission> UdpSend for DirectUdp<P> {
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

impl<P: SendPermission> UdpRecv for DirectUdp<P> {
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
pub(in crate::gotatun) enum WireUdp<U> {
    Plain(U),
    Amnezia(AmneziaUdpTransportFactory<U>),
}

impl<U> WireUdp<U> {
    pub(in crate::gotatun) fn new(inner: U, codec: Option<Arc<Codec>>) -> Self {
        match codec {
            None => Self::Plain(inner),
            Some(codec) => Self::Amnezia(AmneziaUdpTransportFactory { inner, codec }),
        }
    }
}

impl<U: UdpTransportFactory> UdpTransportFactory for WireUdp<U> {
    type Send = WireSend<U::Send>;
    type Recv = WireRecv<U::Recv>;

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
pub(in crate::gotatun) enum WireSend<S> {
    Plain(S),
    Amnezia(AmneziaSend<S>),
}

pub(in crate::gotatun) enum WireRecv<R> {
    Plain(R),
    Amnezia(AmneziaRecv<R>),
}

impl<S: UdpSend> UdpSend for WireSend<S> {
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

impl<R: UdpRecv> UdpRecv for WireRecv<R> {
    type RecvManyBuf = ();

    async fn recv_from(&mut self, pool: &mut PacketBufPool) -> io::Result<(Packet, SocketAddr)> {
        match self {
            Self::Plain(udp) => udp.recv_from(pool).await,
            Self::Amnezia(udp) => udp.recv_from(pool).await,
        }
    }
}
