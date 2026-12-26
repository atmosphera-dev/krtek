//! The outer socket of the Home tunnel, and who may still use it.

use std::{
    io,
    net::{IpAddr, SocketAddr},
    sync::Arc,
};

use gotatun::udp::{UdpTransportFactory, UdpTransportFactoryParams};
use socket2::Socket;
use talpid_types::{home_network::HomeNetwork, relay_flow::RelaySources};
use tokio::{net::UdpSocket, sync::watch};

use super::{MullvadTunnel, sources_of};
use crate::gotatun::home_carrier::{
    DirectUdp, MullvadResolver, Platform, SendPermission, prepare, retired,
};

/// Permission of one connection to send. It ends when the connection's network is retired, and
/// at the very moment that Mullvad's tunnel is withdrawn or replaced.
pub(super) struct Permission {
    network: Arc<HomeNetwork>,
    mullvad: Option<watch::Receiver<Option<MullvadTunnel>>>,
}

impl Permission {
    /// `mullvad` must have been read already: any newer value ends the permission.
    pub(super) fn new(
        network: Arc<HomeNetwork>,
        mullvad: Option<watch::Receiver<Option<MullvadTunnel>>>,
    ) -> Self {
        Self { network, mullvad }
    }

    pub(super) fn network(&self) -> &HomeNetwork {
        &self.network
    }

    pub(super) fn live(&self) -> bool {
        self.with_live(|| ()).is_some()
    }
}

impl SendPermission for Permission {
    fn with_live<T>(&self, apply: impl FnOnce() -> T) -> Option<T> {
        self.network
            .with_current(|| {
                // Held while sending: whoever withdraws Mullvad's tunnel waits for this packet, and
                // no other follows it.
                let mullvad = self.mullvad.as_ref().map(|mullvad| mullvad.borrow());
                let withdrawn = mullvad.as_ref().is_some_and(watch::Ref::has_changed);
                let ended = self
                    .mullvad
                    .as_ref()
                    .is_some_and(|mullvad| mullvad.has_changed().is_err());
                (!withdrawn && !ended).then(apply)
            })
            .flatten()
    }
}

/// How the outer socket is set up before it can send.
pub(super) struct OuterSocket {
    pub mark: u32,
    /// The only interface that may carry its packets.
    pub only_through: Option<String>,
}

impl Platform for OuterSocket {
    fn resolve(&self, _: i64, _: &str) -> io::Result<IpAddr> {
        // Names are looked up before a socket is prepared.
        Err(io::ErrorKind::Unsupported.into())
    }

    fn protect_and_bind(&self, _: i64, socket: &Socket) -> io::Result<()> {
        if let Some(interface) = &self.only_through {
            // By the interface that has this name now. If it goes away, the socket can't send
            // any more, also when another one gets the same name.
            socket.bind_device(Some(interface.as_bytes()))?;
        }
        socket.set_mark(self.mark)
    }
}

/// A one-shot factory: another socket would not have been prepared.
pub(super) struct OneSocket(Option<DirectUdp<Permission>>);

impl OneSocket {
    pub(super) fn new(socket: UdpSocket, permission: Arc<Permission>) -> Self {
        Self(Some(DirectUdp {
            socket: Arc::new(socket),
            attempt: permission,
        }))
    }
}

impl UdpTransportFactory for OneSocket {
    type Send = DirectUdp<Permission>;
    type Recv = DirectUdp<Permission>;

    async fn bind(
        &mut self,
        _: &UdpTransportFactoryParams,
    ) -> io::Result<(Self::Send, Self::Recv)> {
        let udp = self.0.take().ok_or_else(retired)?;
        udp.attempt
            .live()
            .then(|| (udp.clone(), udp))
            .ok_or_else(retired)
    }
}

/// Name lookup that can only use Mullvad's tunnel.
pub(super) struct InsideMullvad {
    pub socket: OuterSocket,
    pub mullvad: MullvadTunnel,
    pub permission: Arc<Permission>,
}

impl InsideMullvad {
    async fn ask(
        &self,
        socket: &UdpSocket,
        resolver: SocketAddr,
        query: &[u8],
    ) -> io::Result<Vec<u8>> {
        // The kernel then drops answers from anyone else.
        socket.connect(resolver).await?;
        socket.writable().await?;
        self.permission
            .with_live(|| socket.try_send(query))
            .ok_or_else(retired)??;
        let mut reply = vec![0; 4096];
        let size = socket.recv(&mut reply).await?;
        reply.truncate(size);
        Ok(reply)
    }
}

impl MullvadResolver for InsideMullvad {
    fn sources(&self) -> RelaySources {
        sources_of(&self.mullvad.addresses)
    }

    fn dns_servers(&self) -> &[IpAddr] {
        &self.mullvad.dns_servers
    }

    fn current(&self) -> bool {
        self.permission.live()
    }

    async fn exchange(&self, resolver: SocketAddr, query: Vec<u8>) -> io::Result<Option<Vec<u8>>> {
        // Without a socket inside Mullvad's tunnel, another server would not help either.
        let host = resolver.ip().to_string();
        let port = resolver.port();
        let prepared = prepare(&self.socket, self.permission.network(), &host, port)?;
        let socket = UdpSocket::from_std(prepared.socket)?;
        Ok(self.ask(&socket, resolver, &query).await.ok())
    }
}
