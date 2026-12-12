//! Private UDP return custody before the carrier's packets reach Android.
use super::*;
use std::{
    collections::HashMap,
    net::{IpAddr, SocketAddr},
    time::Duration,
};
use talpid_lan_forwarder::{Flow, ReceiveScope, Transport, packet_receiver::PacketReceiver};
use tokio::{sync::mpsc, time::Instant};

// Match the existing Home UDP wire-tuple quarantine.
const HORIZON: Duration = Duration::from_secs(30);

type Hosts = (IpAddr, IpAddr);
type Tuple = (Hosts, u16);

#[derive(Default)]
pub(super) struct Replies {
    tuples: HashMap<Tuple, TupleOwner>,
    fragments: HashMap<(u64, Hosts, u32), FragmentGroup>,
}

struct TupleOwner {
    context: RelaySocketContext,
    sender: mpsc::Sender<RelayPacket>,
    // Only reserves the native port against ordinary UDP sockets. Never
    // connects, sends or receives; WireGuard alone handles the payload.
    _port: socket2::Socket,
    release: Option<Instant>,
    _credit: Arc<dyn RelayBufferReservation>,
}

struct FragmentGroup {
    expires: Instant,
    is_private: Option<bool>,
    held: VecDeque<RelayPacket>,
    port: Option<u16>,
    _credit: Arc<dyn RelayBufferReservation>,
}

struct Parsed {
    hosts: Hosts,
    port: Option<u16>,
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
    let port = match port_header {
        Some(udp) if udp.get(..2)? == 53u16.to_be_bytes() => {
            Some(u16::from_be_bytes(udp.get(2..4)?.try_into().ok()?))
        }
        Some(_) if fragment.is_some() => Some(0), // known stock first fragment
        Some(_) => return None,
        None => None,
    };
    Some(Parsed {
        hosts,
        port,
        fragment,
    })
}

impl Replies {
    #[cfg(test)]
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
        let mut port = parsed.port;
        if let Some(key) = key
            && (self.fragments.contains_key(&key)
                || self.tuples.keys().any(|(hosts, _)| *hosts == parsed.hosts))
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
                        port: None,
                        _credit: credit,
                    })
                }
            };
            if let Some(first_port) = port {
                let private = self.tuples.contains_key(&(parsed.hosts, first_port));
                group.is_private = Some(private);
                group.port = Some(first_port);
                pending = std::mem::take(&mut group.held);
            } else {
                match group.is_private {
                    None => {
                        if group.held.len() < PACKET_CAPACITY {
                            group.held.push_back(packet);
                        }
                        return output;
                    }
                    Some(true) => port = group.port,
                    Some(false) => return [packet].into(),
                }
            }
        }
        pending.push_back(packet);
        let Some(owner) = port.and_then(|port| self.tuples.get(&(parsed.hosts, port))) else {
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
    tuple: Tuple,
    queued: bool,
}

impl Drop for Registration {
    fn drop(&mut self) {
        let mut replies = self.inner.managed_udp.lock().expect("managed UDP replies");
        if !self.queued {
            replies.tuples.remove(&self.tuple);
            return;
        }
        if let Some(owner) = replies.tuples.get_mut(&self.tuple) {
            owner.release = Some(Instant::now() + HORIZON);
        }
    }
}

impl TransportSend {
    pub(super) fn managed_dns_return(
        &self,
        packet: RelayPacket,
    ) -> Result<VecDeque<RelayPacket>, AttachmentError> {
        if self.control.attempt.target != RelayTargetId::MULLVAD {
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

impl AttachmentBroker {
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
        let sources = context.sink().identity().sources;
        let source = if peer.is_ipv4() {
            sources.ipv4.map(IpAddr::from)
        } else {
            sources.ipv6.map(IpAddr::from)
        }
        .ok_or(io::ErrorKind::AddrNotAvailable)?;
        let (capture, mtu) = {
            let state = self.inner.state.lock().expect("attachment state");
            let attempt = state
                .attempt(RelayTargetId::MULLVAD)
                .filter(|a| context.matches_attempt(&a.owner.capability()))
                .ok_or(io::ErrorKind::PermissionDenied)?;
            let capture = state
                .capture
                .as_ref()
                .ok_or(io::ErrorKind::PermissionDenied)?;
            let capability = attempt.owner.capability();
            let sources = capability.sources();
            if (peer.is_ipv4() && sources.ipv4.is_none())
                || (peer.is_ipv6() && sources.ipv6.is_none())
            {
                return Err(io::ErrorKind::AddrNotAvailable.into());
            }
            (capture.generation, capability.mtu())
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
        let tuple = ((peer.ip(), source), port);
        let (sender, mut packets) = mpsc::channel(PACKET_CAPACITY);
        let mut registration = {
            let mut replies = self.inner.managed_udp.lock().expect("managed UDP replies");
            replies.reap(Instant::now());
            let std::collections::hash_map::Entry::Vacant(entry) = replies.tuples.entry(tuple)
            else {
                return Err(io::ErrorKind::AddrInUse.into());
            };
            entry.insert(TupleOwner {
                context: context.clone(),
                sender,
                _port: socket,
                release: None,
                _credit: charge,
            });
            Registration {
                inner: self.inner.clone(),
                tuple,
                queued: false,
            }
        };
        let mut changes = self.inner.changes.subscribe();
        let mut receiver = PacketReceiver::new(self.inner.application.clone(), mtu)
            .map_err(|_| io::ErrorKind::OutOfMemory)?;
        let mut query = receiver
            .udp_ingress(
                scope.clone(),
                Flow {
                    source: local,
                    destination: peer,
                    transport: Transport::Udp,
                },
                mtu,
                &payload,
            )
            .map_err(|_| io::ErrorKind::InvalidData)?;
        let reply_scope = ReceiveScope::new(peer.ip(), source, self.inner.application.as_ref())
            .map_err(|_| io::ErrorKind::OutOfMemory)?;
        while let Some(packet) = query
            .take_packet(self.inner.application.as_ref())
            .map_err(|_| io::ErrorKind::Interrupted)?
        {
            let mut pending = super::pinned_ingress(&self.inner, capture, context, packet)
                .map_err(io::Error::other)?;
            pending.send().await.map_err(io::Error::other)?;
            // A successful send means the carrier may already have observed
            // the tuple, even if the rest of the exchange is cancelled.
            registration.queued = true;
        }
        loop {
            if !scope.current() || !context.current() {
                return Err(io::ErrorKind::Interrupted.into());
            }
            let packet = tokio::select! { biased;
                restored = changes.changed() => { restored.map_err(|_| io::ErrorKind::BrokenPipe)?; continue; }
                packet = packets.recv() => packet.ok_or(io::ErrorKind::BrokenPipe)?,
            };
            if !context.matches_attempt(packet.view().attempt()) {
                return Err(io::ErrorKind::Interrupted.into());
            }
            let reply = context
                .with_current(|| {
                    scope.with_current(|| receiver.ingest(&reply_scope, packet.view().bytes()))
                })
                .map_err(|_| io::ErrorKind::Interrupted)?
                .ok_or(io::ErrorKind::Interrupted)?;
            if let Ok(Some(reply)) = reply
                && let Ok(reply) = reply.packet()
                && reply.flow.source == peer
                && reply.flow.destination == local
            {
                return Ok(reply.payload.to_vec());
            }
        }
    }
}
