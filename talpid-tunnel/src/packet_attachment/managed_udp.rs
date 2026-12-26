//! Private UDP return custody before the carrier's packets reach Android.
use super::*;
use std::{
    collections::HashMap,
    net::{IpAddr, SocketAddr},
    sync::atomic::AtomicBool,
    time::Duration,
};
use talpid_lan_forwarder::{Flow, ReceiveScope, Transport, packet_receiver::PacketReceiver};
use tokio::{sync::mpsc, time::Instant};

// Match the existing Home UDP wire-tuple quarantine.
const HORIZON: Duration = Duration::from_secs(30);

type Hosts = (IpAddr, IpAddr);
type Ports = (u16, u16);
type Tuple = (Hosts, Ports);
type AttemptTuple = (u64, Tuple);

#[derive(Default)]
pub(super) struct Replies {
    tuples: HashMap<AttemptTuple, TupleOwner>,
    fragments: HashMap<(u64, Hosts, u32), FragmentGroup>,
}

struct TupleOwner {
    attempt: Weak<Attempt>,
    context: RelaySocketContext,
    sender: mpsc::Sender<RelayPacket>,
    // Only reserves the native port against ordinary UDP sockets. Never
    // connects, sends or receives; WireGuard alone handles the payload.
    _port: socket2::Socket,
    release: Option<Instant>,
    _credit: Arc<dyn RelayBufferReservation>,
}

impl Drop for TupleOwner {
    fn drop(&mut self) {
        if let Some(attempt) = self.attempt.upgrade() {
            attempt.managed_udp_count.fetch_sub(1, Ordering::AcqRel);
        }
    }
}

struct FragmentGroup {
    expires: Instant,
    is_private: Option<bool>,
    held: VecDeque<RelayPacket>,
    ports: Option<Ports>,
    _credit: Arc<dyn RelayBufferReservation>,
}

struct Parsed {
    hosts: Hosts,
    ports: Option<Ports>,
    fragment: Option<u32>,
}

fn inspect(bytes: &[u8]) -> Option<Parsed> {
    use smoltcp::wire::{IpProtocol, Ipv4Packet, Ipv6Packet};
    let (hosts, port_header, fragment) = match bytes.first().map(|b| b >> 4)? {
        4 => {
            let ip = Ipv4Packet::new_checked(bytes).ok()?;
            if ip.next_header() != IpProtocol::Udp {
                return None;
            }
            let fragment =
                (ip.more_frags() || ip.frag_offset() != 0).then(|| u32::from(ip.ident()));
            (
                (ip.src_addr().into(), ip.dst_addr().into()),
                (ip.frag_offset() == 0).then(|| ip.payload()),
                fragment,
            )
        }
        6 => {
            let ip = Ipv6Packet::new_checked(bytes).ok()?;
            let hosts = (ip.src_addr().into(), ip.dst_addr().into());
            match ip.next_header() {
                IpProtocol::Udp => (hosts, Some(ip.payload()), None),
                IpProtocol::Ipv6Frag => {
                    let header = ip.payload().get(..8)?;
                    if header[0] != u8::from(IpProtocol::Udp) {
                        return None;
                    }
                    let field = u16::from_be_bytes([header[2], header[3]]);
                    let id = u32::from_be_bytes(header[4..8].try_into().ok()?);
                    (
                        hosts,
                        (field & 0xfff8 == 0).then(|| &ip.payload()[8..]),
                        Some(id),
                    )
                }
                _ => return None,
            }
        }
        _ => return None,
    };
    let ports = match port_header {
        Some(udp) => Some((
            u16::from_be_bytes(udp.get(..2)?.try_into().ok()?),
            u16::from_be_bytes(udp.get(2..4)?.try_into().ok()?),
        )),
        None => None,
    };
    Some(Parsed {
        hosts,
        ports,
        fragment,
    })
}

impl Replies {
    #[cfg(all(test, any(target_os = "android", target_os = "linux")))]
    pub(super) fn expire_test_quarantine(&mut self) {
        assert_eq!(self.tuples.len(), 1);
        let owner = self.tuples.values_mut().next().unwrap();
        assert!(owner.release.is_some());
        owner.release = Some(Instant::now());
    }

    fn reap(&mut self, now: Instant) {
        self.tuples
            .retain(|_, owner| owner.release.is_none_or(|deadline| now < deadline));
        self.fragments.retain(|_, group| now < group.expires);
    }

    fn return_packet(
        &mut self,
        id: u64,
        packet: RelayPacket,
        buffers: &dyn RelayBufferAllocator,
    ) -> VecDeque<RelayPacket> {
        if self.tuples.is_empty() && self.fragments.is_empty() {
            return [packet].into();
        }
        let now = Instant::now();
        self.reap(now);
        let Some(parsed) = inspect(packet.view().bytes()) else {
            return [packet].into();
        };
        let output = VecDeque::new();
        let mut pending = VecDeque::new();
        let key = parsed.fragment.map(|fragment| (id, parsed.hosts, fragment));
        let mut ports = parsed.ports;
        if let Some(key) = key
            && (self.fragments.contains_key(&key)
                || self
                    .tuples
                    .keys()
                    .any(|(attempt_id, (hosts, _))| *attempt_id == id && *hosts == parsed.hosts))
        {
            let group = match self.fragments.entry(key) {
                std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
                std::collections::hash_map::Entry::Vacant(entry) => {
                    let Ok(credit) = buffers.try_reserve(4096) else {
                        return [packet].into();
                    };
                    entry.insert(FragmentGroup {
                        expires: now + HORIZON,
                        is_private: None,
                        held: VecDeque::new(),
                        ports: None,
                        _credit: credit,
                    })
                }
            };
            if let Some(first_ports) = ports {
                let private = self.tuples.contains_key(&(id, (parsed.hosts, first_ports)));
                group.is_private = Some(private);
                group.ports = Some(first_ports);
                pending = std::mem::take(&mut group.held);
            } else {
                match group.is_private {
                    None => {
                        if group.held.len() < PACKET_CAPACITY {
                            group.held.push_back(packet);
                        }
                        return output;
                    }
                    Some(true) => ports = group.ports,
                    Some(false) => return [packet].into(),
                }
            }
        }
        pending.push_back(packet);
        let Some(owner) = ports.and_then(|ports| self.tuples.get(&(id, (parsed.hosts, ports))))
        else {
            return pending;
        };
        for packet in pending {
            if owner.release.is_none()
                && owner.context.matches_attempt(packet.view().attempt())
                && owner.context.current()
            {
                let _ = owner.sender.try_send(packet);
            }
        }
        output
    }
}

struct Registration {
    inner: Arc<Inner>,
    tuple: AttemptTuple,
    queued: AtomicBool,
}

impl Drop for Registration {
    fn drop(&mut self) {
        let mut replies = self.inner.managed_udp.lock().expect("managed UDP replies");
        if !*self.queued.get_mut() {
            replies.tuples.remove(&self.tuple);
            return;
        }
        if let Some(owner) = replies.tuples.get_mut(&self.tuple) {
            owner.release = Some(Instant::now() + HORIZON);
        }
    }
}

impl TransportSend {
    pub(super) fn managed_udp_return(
        &self,
        packet: RelayPacket,
    ) -> Result<VecDeque<RelayPacket>, AttachmentError> {
        if self.control.attempt.managed_udp_count.load(Ordering::Acquire) == 0 {
            return Ok([packet].into());
        }
        let inner = self
            .control
            .inner
            .upgrade()
            .ok_or(AttachmentError::Closed)?;
        if !packet
            .view()
            .attempt()
            .same_attempt(&self.control.capability())
        {
            return Err(AttachmentError::Stale);
        }
        let mut replies = inner.managed_udp.lock().expect("managed UDP replies");
        Ok(replies.return_packet(self.control.attempt.id, packet, inner.application.as_ref()))
    }
}

pub(super) fn source(
    context: &RelaySocketContext,
    assigned: RelaySources,
    peer: IpAddr,
) -> io::Result<IpAddr> {
    let fixed = context.sink().identity().sources;
    match peer {
        IpAddr::V4(_) if assigned.ipv4.is_some() => fixed.ipv4.map(IpAddr::from),
        IpAddr::V6(_) if assigned.ipv6.is_some() => fixed.ipv6.map(IpAddr::from),
        _ => None,
    }
    .ok_or_else(|| io::ErrorKind::AddrNotAvailable.into())
}

/// One bidirectional UDP tuple on the plaintext side of Mullvad. The kernel
/// only reserves its local port; it never connects, sends, or receives traffic.
pub struct ManagedUdpSocket {
    send: ManagedUdpSend,
    reply_scope: ReceiveScope,
    packets: mpsc::Receiver<RelayPacket>,
}

/// Clonable sending half for the exact tuple.
#[derive(Clone)]
pub struct ManagedUdpSend(Arc<Socket>);

struct Socket {
    registration: Registration,
    capture: u64,
    mtu: u16,
    context: RelaySocketContext,
    scope: ReceiveScope,
    owns_scope: bool,
    receiver: Mutex<PacketReceiver>,
    local: SocketAddr,
    peer: SocketAddr,
}

impl Drop for Socket {
    fn drop(&mut self) {
        if self.owns_scope {
            self.scope.revoke();
        }
    }
}

impl ManagedUdpSend {
    pub fn local_addr(&self) -> SocketAddr {
        self.0.local
    }

    pub fn peer_addr(&self) -> SocketAddr {
        self.0.peer
    }

    pub async fn send_to(&self, payload: &[u8]) -> io::Result<()> {
        let socket = &self.0;
        let inner = &socket.registration.inner;
        let mut changes = inner.carrier_subscribe(socket.context.target());
        let mut query = socket
            .receiver
            .lock()
            .expect("managed UDP receiver")
            .udp_ingress(
                socket.scope.clone(),
                Flow {
                    source: socket.local,
                    destination: socket.peer,
                    transport: Transport::Udp,
                },
                socket.mtu,
                payload,
            )
            .map_err(|_| io::ErrorKind::InvalidData)?;
        while let Some(packet) = query
            .take_packet(inner.application.as_ref())
            .map_err(|_| io::ErrorKind::Interrupted)?
        {
            let mut pending = pinned_ingress(inner, socket.capture, &socket.context, packet)
                .map_err(io::Error::other)?;
            tokio::select! { biased;
                _ = changes.wait_for(|_| !socket.scope.current() || !socket.context.current()) => {
                    return Err(io::ErrorKind::BrokenPipe.into());
                }
                result = pending.send() => result.map_err(io::Error::other)?,
            }
            // The carrier may already have observed the tuple.
            socket.registration.queued.store(true, Ordering::Relaxed);
        }
        Ok(())
    }
}

impl ManagedUdpSocket {
    pub fn sender(&self) -> ManagedUdpSend {
        self.send.clone()
    }

    pub async fn recv_from(&mut self, buffer: &mut [u8]) -> io::Result<(usize, SocketAddr)> {
        let peer = self.send.peer_addr();
        self.recv_with(|payload| {
            let out = buffer
                .get_mut(..payload.len())
                .ok_or(io::ErrorKind::InvalidData)?;
            out.copy_from_slice(payload);
            Ok((out.len(), peer))
        })
        .await
    }

    async fn recv_with<T>(
        &mut self,
        receive: impl FnOnce(&[u8]) -> io::Result<T>,
    ) -> io::Result<T> {
        let socket = &self.send.0;
        let mut changes = socket.registration.inner.changes.subscribe();
        let mut carrier = socket
            .registration
            .inner
            .carrier_subscribe(socket.context.target());
        loop {
            if !socket.scope.current() || !socket.context.current() {
                return Err(io::ErrorKind::BrokenPipe.into());
            }
            let packet = tokio::select! { biased;
                changed = carrier.changed() => { changed.map_err(|_| io::ErrorKind::BrokenPipe)?; continue; }
                changed = changes.changed() => { changed.map_err(|_| io::ErrorKind::BrokenPipe)?; continue; }
                packet = self.packets.recv() => packet.ok_or(io::ErrorKind::BrokenPipe)?,
            };
            if !socket.context.matches_attempt(packet.view().attempt()) {
                return Err(io::ErrorKind::BrokenPipe.into());
            }
            // Reassembly stays private. Acquire the authority fences only
            // at handoff, never while waiting for the shared packet receiver.
            let reply = socket
                .receiver
                .lock()
                .expect("managed UDP receiver")
                .ingest(&self.reply_scope, packet.view().bytes());
            if let Ok(Some(reply)) = reply
                && let Ok(reply) = reply.packet()
                && reply.flow.source == socket.peer
                && reply.flow.destination == socket.local
            {
                return socket
                    .context
                    .with_current(|| socket.scope.with_current(|| receive(reply.payload)))
                    .map_err(|_| io::ErrorKind::BrokenPipe)?
                    .ok_or(io::ErrorKind::BrokenPipe)?;
            }
        }
    }
}

impl AttachmentBroker {
    /// Reserve a bidirectional tuple for the exact connected Mullvad carrier.
    pub fn open_managed_udp(
        &self,
        context: &RelaySocketContext,
        peer: SocketAddr,
    ) -> io::Result<ManagedUdpSocket> {
        let admission = self
            .inner
            .carrier_admission(context.target())
            .filter(|admission| {
                admission.context.same_attempt_and_sink(context) && context.current()
            })
            .ok_or(io::ErrorKind::PermissionDenied)?;
        let scope = admission.scope(peer.ip())?;
        self.register_managed_udp(context, scope, peer, true)
    }

    /// Exchange through the already selected Mullvad attempt, not a protected
    /// physical socket or another network path. The daemon chooses the exact
    /// eligible resolver and owns the deadline and DNS message validation.
    pub async fn exchange_managed_dns_udp(
        &self,
        context: &RelaySocketContext,
        scope: ReceiveScope,
        peer: SocketAddr,
        payload: Vec<u8>,
    ) -> io::Result<Vec<u8>> {
        if !scope.current() || !context.current() || peer.port() != 53 {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let mut socket = self.register_managed_udp(context, scope, peer, false)?;
        socket.send.send_to(&payload).await?;
        socket.recv_with(|reply| Ok(reply.to_vec())).await
    }

    fn register_managed_udp(
        &self,
        context: &RelaySocketContext,
        scope: ReceiveScope,
        peer: SocketAddr,
        owns_scope: bool,
    ) -> io::Result<ManagedUdpSocket> {
        let (attempt, capture, mtu, source) = {
            let state = self.inner.state.lock().expect("attachment state");
            let attempt = state
                .attempt(context.target())
                .filter(|a| context.matches_attempt(&a.owner.capability()))
                .cloned()
                .ok_or(io::ErrorKind::PermissionDenied)?;
            let capture = state
                .capture
                .as_ref()
                .ok_or(io::ErrorKind::PermissionDenied)?;
            let capability = attempt.owner.capability();
            (
                attempt,
                capture.generation,
                capability.mtu(),
                source(context, capability.sources(), peer.ip())?,
            )
        };
        self.inner
            .managed_udp
            .lock()
            .expect("managed UDP replies")
            .reap(Instant::now());
        let charge = self
            .inner
            .application
            .try_reserve(65536)
            .map_err(|_| io::ErrorKind::OutOfMemory)?;
        let socket = socket2::Socket::new(
            socket2::Domain::for_address(peer),
            socket2::Type::DGRAM,
            Some(socket2::Protocol::UDP),
        )?;
        if peer.is_ipv6() {
            socket.set_only_v6(true)?;
        }
        let any = if peer.is_ipv4() {
            IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED)
        } else {
            IpAddr::V6(std::net::Ipv6Addr::UNSPECIFIED)
        };
        socket.bind(&SocketAddr::new(any, 0).into())?;
        let port = socket
            .local_addr()?
            .as_socket()
            .ok_or(io::ErrorKind::AddrNotAvailable)?
            .port();
        let local = SocketAddr::new(source, port);
        let tuple = (attempt.id, ((peer.ip(), source), (peer.port(), port)));
        let (sender, packets) = mpsc::channel(PACKET_CAPACITY);
        let registration = {
            let mut replies = self.inner.managed_udp.lock().expect("managed UDP replies");
            replies.reap(Instant::now());
            let std::collections::hash_map::Entry::Vacant(entry) = replies.tuples.entry(tuple)
            else {
                return Err(io::ErrorKind::AddrInUse.into());
            };
            entry.insert(TupleOwner {
                attempt: Arc::downgrade(&attempt),
                context: context.clone(),
                sender,
                _port: socket,
                release: None,
                _credit: charge,
            });
            attempt.managed_udp_count.fetch_add(1, Ordering::AcqRel);
            Registration {
                inner: self.inner.clone(),
                tuple,
                queued: AtomicBool::new(false),
            }
        };
        let receiver = PacketReceiver::new(self.inner.application.clone(), mtu)
            .map_err(|_| io::ErrorKind::OutOfMemory)?;
        let reply_scope = ReceiveScope::new(peer.ip(), source, self.inner.application.as_ref())
            .map_err(|_| io::ErrorKind::OutOfMemory)?;
        Ok(ManagedUdpSocket {
            send: ManagedUdpSend(Arc::new(Socket {
                registration,
                capture,
                mtu,
                context: context.clone(),
                scope,
                owns_scope,
                receiver: Mutex::new(receiver),
                local,
                peer,
            })),
            reply_scope,
            packets,
        })
    }
}
