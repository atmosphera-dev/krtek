//! Exact Mullvad DNS lease and unprotected kernel TCP sockets, registered before
//! SYN emission. Managed UDP goes directly to the same carrier via the broker.
use std::{
    collections::LinkedList,
    future::Future,
    io,
    net::{IpAddr, SocketAddr},
    sync::{Arc, Mutex, Weak},
    task::{Context, Poll},
};
use talpid_lan_forwarder::{Flow, ReceiveScope, tcp_service::TcpChannel};
use talpid_types::relay_flow::{
    RelayBufferAllocator, RelayBufferReservation, RelayCapture, RelaySocketContext, RelayTargetId,
};
use tokio::net::TcpStream;

#[derive(Default)]
pub(super) struct Registry(Mutex<LinkedList<Registration>>);
struct Registration {
    socket: Weak<OwnedTcp>,
    _charge: Arc<dyn RelayBufferReservation>,
}

use super::{
    managed::{DotAttempt, ManagedResolvers, ordered_exchange},
    response::failure,
    transport::{ExchangeError, decode_message},
};
use crate::local_delivery::home_dns::DnsInput;
use hickory_proto::op::{Message, MessageType, ResponseCode};
use talpid_tunnel::packet_attachment::AttachmentBroker;

pub(super) struct OwnedTcp {
    pub(super) flow: Flow,
    socket: TcpStream,
    scope: ReceiveScope,
    context: RelaySocketContext,
    managed: Option<Arc<MullvadDns>>,
    _charge: Arc<dyn RelayBufferReservation>,
}

impl Registry {
    pub(super) fn prune(&self) {
        let mut sockets = self.0.lock().unwrap();
        for _ in 0..sockets.len() {
            let socket = sockets.pop_front().unwrap();
            if let Some(owned) = socket.socket.upgrade() {
                if !owned.current() {
                    let _ =
                        socket2::SockRef::from(&owned.socket).shutdown(std::net::Shutdown::Both);
                }
                sockets.push_back(socket);
            }
        }
    }
    /// Some(false) is a retired, still-owned socket, not a client query and
    /// not permission to route into a successor target. Closing bytes stay out
    /// of the DNS parser even when split DNS has just been disabled.
    pub(super) fn route(&self, flow: Flow) -> Option<bool> {
        self.0
            .lock()
            .unwrap()
            .iter()
            .filter_map(|entry| entry.socket.upgrade())
            .find(|socket| socket.flow == flow)
            .map(|socket| {
                let current = socket.current();
                if !current {
                    let _ =
                        socket2::SockRef::from(&socket.socket).shutdown(std::net::Shutdown::Both);
                }
                current
            })
    }
    pub(super) fn owns(&self, flow: Flow) -> bool {
        self.route(flow) == Some(true)
    }
    pub(super) async fn connect(
        &self,
        source: SocketAddr,
        resolver: SocketAddr,
        scope: ReceiveScope,
        capture: RelayCapture,
        buffers: &dyn RelayBufferAllocator,
    ) -> io::Result<Arc<OwnedTcp>> {
        let context = capture
            .socket_context(RelayTargetId::MULLVAD)
            .ok_or(io::ErrorKind::PermissionDenied)?;
        self.connect_pinned(source.ip(), resolver, scope, context, None, buffers)
            .await
    }

    async fn connect_pinned(
        &self,
        source: IpAddr,
        resolver: SocketAddr,
        scope: ReceiveScope,
        context: RelaySocketContext,
        managed: Option<Arc<MullvadDns>>,
        buffers: &dyn RelayBufferAllocator,
    ) -> io::Result<Arc<OwnedTcp>> {
        let charge = buffers
            .try_reserve(16 * 1024)
            .map_err(|_| io::ErrorKind::OutOfMemory)?;
        let registration = buffers
            .try_reserve(size_of::<Registration>() + 512)
            .map_err(|_| io::ErrorKind::OutOfMemory)?;
        let socket = socket2::Socket::new(
            socket2::Domain::for_address(resolver),
            socket2::Type::STREAM,
            Some(socket2::Protocol::TCP),
        )?;
        // This is a source-address bind, never a protect() or underlying Network
        // bind. The socket itself owns the port; no reservation descriptor exists.
        if resolver.is_ipv6() {
            socket.set_only_v6(true)?;
        }
        if managed.is_some() {
            // The daemon UID can otherwise fall through to its physical
            // default route after an Android route or UID coverage change.
            socket.bind_device(Some(context.sink().identity().interface.as_bytes()))?;
        }
        socket.bind(&SocketAddr::new(source, 0).into())?;
        socket.set_nonblocking(true)?;
        socket.set_linger(Some(std::time::Duration::ZERO))?;
        let local = socket
            .local_addr()?
            .as_socket()
            .ok_or(io::ErrorKind::AddrNotAvailable)?;
        let owned = Arc::new(OwnedTcp {
            flow: Flow {
                source: local,
                destination: resolver,
                transport: talpid_lan_forwarder::Transport::Tcp,
            },
            socket: TcpStream::from_std(socket.into())?,
            scope,
            context,
            managed,
            _charge: charge,
        });
        self.prune();
        {
            let mut sockets = self.0.lock().unwrap();
            sockets.push_back(Registration {
                socket: Arc::downgrade(&owned),
                _charge: registration,
            });
        }
        // Registry publication precedes connect: the SYN can reach TUN before
        // writable/connect completion. Never obtain a new target on a retry.
        let result = owned
            .with_current(|| socket2::SockRef::from(&owned.socket).connect(&resolver.into()))?;
        match result {
            Ok(()) => {}
            Err(error) if error.raw_os_error() == Some(libc::EINPROGRESS) => {
                owned.socket.writable().await?;
                if let Some(error) = owned.socket.take_error()? {
                    return Err(error);
                }
            }
            Err(error) => return Err(error),
        }
        owned.with_current(|| ())?;
        Ok(owned)
    }
}
impl OwnedTcp {
    pub(super) fn current(&self) -> bool {
        self.scope.current()
            && self.context.current()
            && self.managed.as_ref().is_none_or(|query| query.current())
    }
    fn with_current<T>(&self, operation: impl FnOnce() -> T) -> io::Result<T> {
        if !self.current() {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        self.context
            .with_current(|| {
                if !self.scope.current() {
                    return Err(io::ErrorKind::PermissionDenied.into());
                }
                Ok(operation())
            })
            .map_err(|_| io::Error::from(io::ErrorKind::PermissionDenied))?
    }
}

/// Exact already-Connected attempt. No attempt lookup is repeated during
/// alternate-resolver attempts or TLS stream I/O.
pub(super) struct MullvadDns {
    input: DnsInput,
    context: RelaySocketContext,
    pub(super) resolvers: Arc<ManagedResolvers>,
}

impl MullvadDns {
    pub(super) fn pin(
        input: &DnsInput,
        capture: &RelayCapture,
        resolvers: Arc<ManagedResolvers>,
    ) -> Result<Arc<Self>, ExchangeError> {
        if input.scope().destination() != resolvers.alias {
            return Err(ExchangeError::Closed);
        }
        let context = capture
            .socket_context(RelayTargetId::MULLVAD)
            .ok_or(ExchangeError::Closed)?;
        let query = Arc::new(Self {
            input: input.clone(),
            context,
            resolvers,
        });
        query
            .current()
            .then_some(query)
            .ok_or(ExchangeError::Closed)
    }

    pub(super) fn current(&self) -> bool {
        self.input.mullvad_allowed() && self.resolvers.current() && self.context.current()
    }

    pub(super) fn output_fence(&self) -> (&RelaySocketContext, &ReceiveScope) {
        (&self.context, self.input.scope())
    }

    fn source(&self, peer: IpAddr) -> Option<IpAddr> {
        if peer == self.resolvers.alias
            || peer.is_unspecified()
            || peer.is_loopback()
            || peer.is_multicast()
        {
            return None;
        }
        let sources = self.context.sink().identity().sources;
        match peer {
            IpAddr::V4(_) => sources.ipv4.map(IpAddr::from),
            IpAddr::V6(ip) if !ip.is_unicast_link_local() => sources.ipv6.map(IpAddr::from),
            IpAddr::V6(_) => None,
        }
    }

    pub(super) fn dot_resolver(&self) -> Option<(DotAttempt, SocketAddr)> {
        self.resolvers.dot_order().find_map(|(index, peer)| {
            self.source(peer)
                .map(|_| (index, SocketAddr::new(peer, 853)))
        })
    }

    fn candidates(&self) -> impl Iterator<Item = IpAddr> + '_ {
        self.resolvers
            .addresses
            .iter()
            .copied()
            .filter_map(|peer| self.source(peer).map(|_| peer))
    }

    pub(super) async fn exchange_udp(
        &self,
        broker: &AttachmentBroker,
        bytes: Vec<u8>,
        request: &Message,
    ) -> Result<Vec<u8>, ExchangeError> {
        exchange_mullvad_udp(
            self.candidates(),
            || self.current(),
            bytes,
            request,
            |peer, bytes| {
                broker.exchange_managed_dns_udp(
                    &self.context,
                    self.input.scope().clone(),
                    peer,
                    bytes,
                )
            },
        )
        .await
    }

    pub(super) async fn connect(
        self: &Arc<Self>,
        registry: &Registry,
        peer: SocketAddr,
        buffers: &dyn RelayBufferAllocator,
    ) -> io::Result<Arc<OwnedTcp>> {
        if !self.current()
            || !matches!(peer.port(), 53 | 853)
            || !self.resolvers.addresses.contains(&peer.ip())
        {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let source = self
            .source(peer.ip())
            .ok_or(io::ErrorKind::AddrNotAvailable)?;
        registry
            .connect_pinned(
                source,
                peer,
                self.input.scope().clone(),
                self.context.clone(),
                Some(self.clone()),
                buffers,
            )
            .await
    }

    pub(super) async fn exchange(
        self: &Arc<Self>,
        registry: &Registry,
        bytes: Vec<u8>,
        request: &Message,
        buffers: &dyn RelayBufferAllocator,
    ) -> Result<Vec<u8>, ExchangeError> {
        use futures::StreamExt;
        use hickory_net::{tcp::TcpStream, xfer::DnsStreamHandle};
        use hickory_proto::op::SerialMessage;

        let response = ordered_exchange(
            self.candidates(),
            || self.current(),
            |peer| {
                let bytes = bytes.clone();
                async move {
                    let peer = SocketAddr::new(peer, 53);
                    let socket = self.connect(registry, peer, buffers).await?;
                    let (mut stream, mut sender) =
                        TcpStream::from_stream(super::tcp_io::CodecIo(Upstream(socket)), peer);
                    sender.send(SerialMessage::new(bytes, peer))?;
                    let (bytes, _) = stream
                        .next()
                        .await
                        .ok_or(ExchangeError::Closed)??
                        .into_parts();
                    super::tcp::check(&decode_message(&bytes)?, request)?;
                    Ok(bytes)
                }
            },
        )
        .await?;
        match response {
            Some(bytes) => Ok(bytes),
            None => failure(request, ResponseCode::ServFail),
        }
    }
}

/// The broker owns the real tuple and returns a complete datagram from that
/// peer. Verify DNS identity here before releasing the original wire response.
async fn exchange_mullvad_udp<F: Future<Output = io::Result<Vec<u8>>>>(
    candidates: impl IntoIterator<Item = IpAddr>,
    current: impl Fn() -> bool,
    bytes: Vec<u8>,
    request: &Message,
    mut exchange: impl FnMut(SocketAddr, Vec<u8>) -> F,
) -> Result<Vec<u8>, ExchangeError> {
    if request.metadata.message_type != MessageType::Query {
        return Err(ExchangeError::Malformed);
    }
    let answer = ordered_exchange(candidates, current, |peer| {
        let exchange = exchange(SocketAddr::new(peer, 53), bytes.clone());
        async move {
            let bytes = exchange.await.map_err(|error| {
                // The capture may have a family the pinned carrier does not.
                // The broker rejects that candidate before queuing any packet.
                if error.kind() == io::ErrorKind::AddrNotAvailable {
                    io::Error::new(io::ErrorKind::NetworkUnreachable, error)
                } else {
                    error
                }
            })?;
            super::tcp::check(&decode_message(&bytes)?, request)?;
            Ok(bytes)
        }
    })
    .await?;
    match answer {
        Some(bytes) => Ok(bytes),
        None => failure(request, ResponseCode::ServFail),
    }
}
impl Drop for OwnedTcp {
    fn drop(&mut self) {
        let _ = socket2::SockRef::from(&self.socket).shutdown(std::net::Shutdown::Both);
    }
}

pub(super) struct Upstream(pub Arc<OwnedTcp>);
impl TcpChannel for Upstream {
    fn current(&self) -> bool {
        self.0.current()
    }
    fn try_read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        self.0.with_current(|| self.0.socket.try_read(bytes))?
    }
    fn try_write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.with_current(|| self.0.socket.try_write(bytes))?
    }
    fn shutdown(&mut self) -> io::Result<()> {
        socket2::SockRef::from(&self.0.socket).shutdown(std::net::Shutdown::Write)
    }
    fn abort(&mut self) {
        let _ = socket2::SockRef::from(&self.0.socket).shutdown(std::net::Shutdown::Both);
    }
    fn poll_read_ready(&mut self, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        if !self.current() {
            return Poll::Ready(Err(io::ErrorKind::PermissionDenied.into()));
        }
        self.0.socket.poll_read_ready(cx)
    }
    fn poll_write_ready(&mut self, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        if !self.current() {
            return Poll::Ready(Err(io::ErrorKind::PermissionDenied.into()));
        }
        self.0.socket.poll_write_ready(cx)
    }
}

#[cfg(test)]
#[path = "mullvad_udp_tests.rs"]
mod udp_tests;
