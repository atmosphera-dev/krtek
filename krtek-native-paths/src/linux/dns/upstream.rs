//! Sockets that can only reach a server on its own way. Most are bound to its interface, so there is
//! no other way out even if routes and firewall are wrong. The questions to a network's server are
//! those that any app could ask, and go where the system sends them, also into another VPN.

use crate::{
    dns::{Asker, Way},
    names::{DNS_DIRECT_MARK, DNS_LISTED_MARK, DNS_TUNNEL_MARK},
};
use hickory_net::runtime::{RuntimeProvider, TokioHandle, TokioTime, iocompat::AsyncIoTokioAsStd};
use socket2::{Domain, SockRef, Socket, Type};
use std::{
    io,
    net::SocketAddr,
    os::fd::{AsFd, AsRawFd},
    pin::Pin,
    time::Duration,
};
use tokio::net::{TcpSocket, TcpStream, UdpSocket};

/// Longer than anybody waits for an answer.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone)]
pub struct Sockets {
    pub way: Way,
    pub asker: Asker,
}

impl Way {
    /// Tells the firewall whose query it is, and the routing rules which way it goes.
    fn mark(&self) -> u32 {
        match self {
            Way::Network(_) => DNS_DIRECT_MARK,
            Way::WireGuard(_) | Way::Home(_) => DNS_LISTED_MARK,
            Way::Local(_) | Way::Tunnel(_) => DNS_TUNNEL_MARK,
        }
    }
}

impl Sockets {
    fn prepare(&self, socket: &impl AsFd) -> io::Result<()> {
        let socket = SockRef::from(socket);
        if self.asker == Asker::Forwarder {
            socket.set_mark(self.way.mark())?;
        }
        match &self.way {
            Way::Network(_) => Ok(()),
            Way::Local(interface) => bind_to(&socket, interface.0),
            Way::Home(local) => bind_to(&socket, local.connection.interface.0),
            Way::WireGuard(name) | Way::Tunnel(name) => socket.bind_device(Some(name.as_bytes())),
        }
    }

    fn udp(&self, server: SocketAddr) -> io::Result<UdpSocket> {
        let socket = Socket::new(Domain::for_address(server), Type::DGRAM, None)?;
        self.prepare(&socket)?;
        socket.set_nonblocking(true)?;
        // From now on nobody else's packets are accepted, and an unreachable server is an error.
        socket.connect(&server.into())?;
        UdpSocket::from_std(socket.into())
    }

    fn tcp(&self, server: SocketAddr) -> io::Result<TcpSocket> {
        let socket = match server {
            SocketAddr::V4(_) => TcpSocket::new_v4(),
            SocketAddr::V6(_) => TcpSocket::new_v6(),
        }?;
        self.prepare(&socket)?;
        socket.set_nodelay(true)?;
        Ok(socket)
    }
}

/// By number, not by name: a name can be given to another interface.
fn bind_to(socket: &Socket, interface: u32) -> io::Result<()> {
    let interface = libc::c_int::try_from(interface).map_err(io::Error::other)?;
    // SAFETY: The descriptor is open for as long as `socket` is borrowed, and the kernel reads one
    // integer, which outlives the call.
    let result = unsafe {
        libc::setsockopt(
            socket.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_BINDTOIFINDEX,
            (&raw const interface).cast(),
            size_of_val(&interface) as libc::socklen_t,
        )
    };
    match result {
        0 => Ok(()),
        _ => Err(io::Error::last_os_error()),
    }
}

type Soon<T> = Pin<Box<dyn Future<Output = io::Result<T>> + Send>>;

impl RuntimeProvider for Sockets {
    type Handle = TokioHandle;
    type Timer = TokioTime;
    type Udp = UdpSocket;
    type Tcp = AsyncIoTokioAsStd<TcpStream>;

    fn create_handle(&self) -> Self::Handle {
        TokioHandle::default()
    }

    fn connect_tcp(
        &self,
        server: SocketAddr,
        _: Option<SocketAddr>,
        timeout: Option<Duration>,
    ) -> Soon<Self::Tcp> {
        let socket = self.tcp(server);
        let timeout = timeout.unwrap_or(CONNECT_TIMEOUT);
        Box::pin(async move {
            let stream = tokio::time::timeout(timeout, socket?.connect(server)).await??;
            Ok(AsyncIoTokioAsStd(stream))
        })
    }

    fn bind_udp(&self, _: SocketAddr, server: SocketAddr) -> Soon<Self::Udp> {
        let socket = self.udp(server);
        Box::pin(async move { socket })
    }
}
