//! The async poll loop and the [`SmoltcpStack`] state machine it drives.
//!
//! The loop owns the wall-clock and feeds timestamps into the stack, which is a
//! pure state machine. Each step the loop runs on every wakeup is a separate
//! method on [`SmoltcpStack`], so it can also be driven synchronously in tests.

#[cfg(test)]
use super::SmoltcpNetworkConfig;
use super::SmoltcpUdpReply;
use super::device::SmoltcpDevice;
use super::icmp_socket::SmoltcpIcmpSocket;
use super::tcp_stream::SmoltcpTcpStream;
use bytes::BytesMut;
use gotatun::packet::{Ip, Packet};
use smoltcp::{
    iface::{Config as IfaceConfig, Interface, SocketHandle, SocketSet},
    socket::{icmp, tcp, udp},
    time::Instant as SmoltcpInstant,
    wire::{IpAddress, IpCidr, IpEndpoint, IpListenEndpoint},
};
use std::{
    collections::VecDeque,
    io,
    iter::Cycle,
    net::{Ipv4Addr, Ipv6Addr, SocketAddr},
    ops::Range,
    sync::Arc,
    time::{Duration, Instant as StdInstant},
};
use talpid_types::relay_flow::RelayBufferReservation;
use tokio::sync::{Notify, mpsc, oneshot};

/// Channel capacity for TCP data between socket handles and the poll loop.
const TCP_DATA_CHANNEL_CAPACITY: usize = 64;
/// Channel capacity for ICMP between socket handles and the poll loop.
const ICMP_CHANNEL_CAPACITY: usize = 16;

/// Size of TCP socket receive and send buffers within smoltcp.
const TCP_BUFFER_SIZE: usize = 65535;
pub(super) const HOME_TCP_CHUNK: usize = 4096;
const HOME_TCP_CHANNEL_CAPACITY: usize = 2;
// Two smoltcp rings, both channels, one write backlog, one stream read tail,
// transient producer allocations, and the socket/command/channel metadata.
pub(super) const HOME_TCP_STORAGE: usize = 2 * TCP_BUFFER_SIZE + 8 * HOME_TCP_CHUNK + 4096;
const HOME_TCP_CLOSE: Duration = Duration::from_secs(5);
/// Number of ICMP packet metadata slots.
const ICMP_METADATA_SLOTS: usize = 8;
/// Size of ICMP packet buffer.
const ICMP_BUFFER_SIZE: usize = 2048;
pub(super) const UDP_REPLY_CAPACITY: usize = u16::MAX as usize;
const ACTIVE_UDP_LIMIT: usize = 16;

pub(super) struct UdpExchange {
    pub source: SocketAddr,
    pub peer: SocketAddr,
    pub request: Vec<u8>,
    pub response: oneshot::Sender<io::Result<SmoltcpUdpReply>>,
    pub storage: Arc<dyn RelayBufferReservation>,
}

pub(super) struct PrivateTcp {
    pub port: crate::home_tcp_ports::TcpPort,
    pub storage: Arc<dyn RelayBufferReservation>,
}

pub(super) enum SocketCmd {
    TcpConnect {
        addr: SocketAddr,
        response: oneshot::Sender<io::Result<SmoltcpTcpStream>>,
        timeout: Option<Duration>,
        private: Option<PrivateTcp>,
    },
    CreateIcmpSocket {
        ident: u16,
        response: oneshot::Sender<io::Result<SmoltcpIcmpSocket>>,
    },
    UdpExchange(UdpExchange),
}

struct ActiveTcpSocket {
    socket_handle: SocketHandle,
    read_tx: mpsc::Sender<io::Result<BytesMut>>,
    write_rx: mpsc::Receiver<Vec<u8>>,
    write_buf: VecDeque<u8>,
    private: Option<PrivateTcp>,
    closing: Option<StdInstant>,
}

struct ActiveIcmpSocket {
    socket_handle: SocketHandle,
    send_rx: mpsc::Receiver<(Vec<u8>, IpAddress)>,
}

struct ActiveUdpSocket {
    handle: SocketHandle,
    source: IpEndpoint,
    peer: IpEndpoint,
    response: Option<oneshot::Sender<io::Result<SmoltcpUdpReply>>>,
    storage: Arc<dyn RelayBufferReservation>,
}

fn smoltcp_now(reference: &StdInstant) -> SmoltcpInstant {
    SmoltcpInstant::from_millis(reference.elapsed().as_millis() as i64)
}

/// Sleep until the smoltcp poll deadline, or forever if there is none. An idle
/// stack needs no timer wakeups: commands, inbound packets, and `notify` all
/// wake the poll loop on their own.
async fn sleep_until(deadline: Option<Duration>) {
    match deadline {
        Some(delay) => tokio::time::sleep(delay).await,
        None => std::future::pending().await,
    }
}

fn to_smoltcp_endpoint(addr: SocketAddr) -> IpEndpoint {
    IpEndpoint {
        addr: match addr {
            SocketAddr::V4(v4) => IpAddress::Ipv4(*v4.ip()),
            SocketAddr::V6(v6) => IpAddress::Ipv6(*v6.ip()),
        },
        port: addr.port(),
    }
}

pub(super) async fn poll_loop(
    ipv4_addr: Option<Ipv4Addr>,
    ipv6_addr: Option<Ipv6Addr>,
    mtu: u16,
    mut from_gotatun_rx: mpsc::Receiver<Packet<Ip>>,
    to_gotatun_tx: mpsc::Sender<Packet<Ip>>,
    mut cmd_rx: mpsc::Receiver<SocketCmd>,
    notify: Arc<Notify>,
) {
    // The loop owns the wall-clock; the stack is a pure state machine driven by
    // the timestamps we feed it.
    let reference = StdInstant::now();
    let now = || smoltcp_now(&reference);

    let mut stack = SmoltcpStack::with_sources(ipv4_addr, ipv6_addr, mtu, now(), to_gotatun_tx);

    loop {
        // Block until there's something to do: a socket command, an inbound
        // packet, an explicit wakeup, or smoltcp's next timer deadline (if any).
        let deadline = stack.poll_delay(now());
        tokio::select! {
            biased;
            Some(cmd) = cmd_rx.recv() => stack.handle_cmd(cmd, &notify),
            Some(pkt) = from_gotatun_rx.recv() => stack.enqueue_rx(pkt),
            _ = notify.notified() => {}
            _ = sleep_until(deadline) => {}
        }

        // Drain whatever else is already queued so a burst of commands or
        // packets is serviced by a single poll below, rather than one wakeup
        // (and one full `iface.poll`) per item.
        while let Ok(cmd) = cmd_rx.try_recv() {
            stack.handle_cmd(cmd, &notify);
        }
        for _ in 0..from_gotatun_rx.len() {
            let Ok(pkt) = from_gotatun_rx.try_recv() else {
                break;
            };
            stack.enqueue_rx(pkt);
        }

        // One full servicing pass over the stack.
        stack.pump_tcp_writes();
        stack.pump_icmp_sends();
        stack.reap_udp();
        stack.poll(now());
        stack.reap_udp();
        stack.reap_tcp();
        stack.reap_icmp();
    }
}

/// Owns the smoltcp interface and the sockets created on it, and exposes each
/// step that [`poll_loop`] runs on every wakeup as a separate method.
struct SmoltcpStack {
    device: SmoltcpDevice,
    iface: Interface,
    sockets: SocketSet<'static>,
    active_tcp: Vec<ActiveTcpSocket>,
    active_icmp: Vec<ActiveIcmpSocket>,
    active_udp: Vec<ActiveUdpSocket>,
    mtu: usize,
    /// Next ephemeral source port to hand out for outgoing TCP connections.
    next_local_port: Cycle<Range<u16>>,
}

const LINUX_HIGH_PORT_RANGE: Range<u16> = 32768..61000;

impl SmoltcpStack {
    #[cfg(test)]
    fn new(
        config: &SmoltcpNetworkConfig,
        now: SmoltcpInstant,
        to_gotatun_tx: mpsc::Sender<Packet<Ip>>,
    ) -> Self {
        Self::with_sources(
            Some(config.ipv4_addr),
            config.ipv6_addr,
            config.mtu,
            now,
            to_gotatun_tx,
        )
    }

    fn with_sources(
        ipv4_addr: Option<Ipv4Addr>,
        ipv6_addr: Option<Ipv6Addr>,
        mtu: u16,
        now: SmoltcpInstant,
        to_gotatun_tx: mpsc::Sender<Packet<Ip>>,
    ) -> Self {
        let mut device = SmoltcpDevice::new(mtu, to_gotatun_tx);
        let iface_config = IfaceConfig::new(smoltcp::wire::HardwareAddress::Ip);
        let mut iface = Interface::new(iface_config, &mut device, now);

        iface.update_ip_addrs(|addrs| {
            if let Some(v4) = ipv4_addr {
                addrs
                    .push(IpCidr::new(IpAddress::Ipv4(v4), 32))
                    .expect("enough space for IPv4 address");
            }
            if let Some(v6) = ipv6_addr {
                addrs
                    .push(IpCidr::new(IpAddress::Ipv6(v6), 128))
                    .expect("enough space for IPv6 address");
            }
        });

        if ipv4_addr.is_some() {
            iface
                .routes_mut()
                .add_default_ipv4_route(smoltcp::wire::Ipv4Address::new(0, 0, 0, 1))
                .expect("enough space for default IPv4 route");
        }
        if ipv6_addr.is_some() {
            iface
                .routes_mut()
                .add_default_ipv6_route(smoltcp::wire::Ipv6Address::new(0, 0, 0, 0, 0, 0, 0, 1))
                .expect("enough space for default IPv6 route");
        }

        Self {
            device,
            iface,
            sockets: SocketSet::new(Vec::new()),
            active_tcp: Vec::new(),
            active_icmp: Vec::new(),
            active_udp: Vec::new(),
            mtu: usize::from(mtu),
            next_local_port: LINUX_HIGH_PORT_RANGE.cycle(),
        }
    }

    /// How long the poll loop may sleep before smoltcp next needs servicing,
    /// or `None` if no timer is pending.
    fn poll_delay(&mut self, now: SmoltcpInstant) -> Option<Duration> {
        let stack = self
            .iface
            .poll_delay(now, &self.sockets)
            .map(|d| Duration::from_millis(d.total_millis()));
        let clock = StdInstant::now();
        stack
            .into_iter()
            .chain(self.active_tcp.iter().filter_map(|tcp| {
                tcp.closing
                    .map(|deadline| deadline.saturating_duration_since(clock))
            }))
            .min()
    }

    /// Queue an inbound (decrypted) IP packet for smoltcp to process.
    fn enqueue_rx(&mut self, packet: Packet<Ip>) {
        self.device.enqueue_rx(packet.into_bytes());
    }

    /// Advance smoltcp: process all queued ingress and generate egress.
    fn poll(&mut self, now: SmoltcpInstant) {
        let _ = self.iface.poll(now, &mut self.device, &mut self.sockets);
    }

    /// Feed buffered writes from the TCP stream handles into their sockets.
    fn pump_tcp_writes(&mut self) {
        let sockets = &mut self.sockets;
        for tcp_sock in self.active_tcp.iter_mut() {
            let socket = sockets.get_mut::<tcp::Socket<'_>>(tcp_sock.socket_handle);
            if tcp_sock.private.is_some() && tcp_sock.read_tx.is_closed() {
                // No application bytes after cancellation. Retain tuple and
                // credit until FIN processing or the bounded closing deadline.
                if let Some(deadline) = tcp_sock.closing {
                    if deadline <= StdInstant::now() {
                        socket.abort();
                    }
                } else {
                    socket.close();
                    tcp_sock.closing = Some(StdInstant::now() + HOME_TCP_CLOSE);
                }
                continue;
            }
            // Drain channel into per-socket write buffer
            while (tcp_sock.private.is_none() || tcp_sock.write_buf.is_empty())
                && let Ok(data) = tcp_sock.write_rx.try_recv()
            {
                tcp_sock.write_buf.extend(data.iter());
            }

            // Write from buffer into smoltcp socket
            while !tcp_sock.write_buf.is_empty() && socket.can_send() {
                let data = tcp_sock.write_buf.make_contiguous();
                match socket.send_slice(data) {
                    Ok(0) => break,
                    Ok(n) => {
                        tcp_sock.write_buf.drain(..n);
                    }
                    Err(e) => {
                        log::warn!("smoltcp tcp send error: {e}");
                        break;
                    }
                }
            }
        }
    }

    /// Feed buffered ICMP send requests into their sockets.
    fn pump_icmp_sends(&mut self) {
        let sockets = &mut self.sockets;
        for icmp_sock in self.active_icmp.iter_mut() {
            let socket = sockets.get_mut::<icmp::Socket<'_>>(icmp_sock.socket_handle);
            while socket.can_send() {
                match icmp_sock.send_rx.try_recv() {
                    Ok((data, dest)) => {
                        if let Err(e) = socket.send_slice(&data, dest) {
                            log::warn!("smoltcp icmp send error: {e}");
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
        }
    }

    /// Push received TCP data up to the stream handles and drop dead sockets.
    fn reap_tcp(&mut self) {
        let sockets = &mut self.sockets;
        self.active_tcp.retain_mut(|tcp_sock| {
            let socket = sockets.get_mut::<tcp::Socket<'_>>(tcp_sock.socket_handle);

            // Push received data to the stream handle. Reserve a channel slot *before* draining
            // smoltcp.
            if socket.can_recv() && socket.recv_queue() > 0 {
                match tcp_sock.read_tx.try_reserve() {
                    Ok(permit) => {
                        let queue_len = if tcp_sock.private.is_some() {
                            socket.recv_queue().min(HOME_TCP_CHUNK)
                        } else {
                            socket.recv_queue()
                        };
                        let mut buf = BytesMut::zeroed(queue_len);
                        match socket.recv_slice(&mut buf) {
                            Ok(n) => {
                                if n > 0 {
                                    buf.truncate(n);
                                    permit.send(Ok(buf));
                                }
                            }
                            Err(e) => {
                                permit.send(Err(io::Error::other(e.to_string())));
                            }
                        }
                    }
                    // Channel full: leave the bytes in smoltcp and retry on the
                    // next poll, once the consumer has drained the channel.
                    Err(mpsc::error::TrySendError::Full(())) => {}
                    // Stream dropped: the cleanup below removes the socket.
                    Err(mpsc::error::TrySendError::Closed(())) => {}
                }
            }

            // Clean up closed sockets or sockets whose stream was dropped
            let state = socket.state();
            let stream_dropped = tcp_sock.read_tx.is_closed();
            if state == tcp::State::Closed
                || state == tcp::State::TimeWait
                || (stream_dropped && tcp_sock.private.is_none())
            {
                if stream_dropped {
                    socket.close();
                }
                sockets.remove(tcp_sock.socket_handle);
                false
            } else {
                true
            }
        });
    }

    /// Drop ICMP sockets whose handle has been dropped.
    fn reap_icmp(&mut self) {
        self.active_icmp.retain(|s| {
            if s.send_rx.is_closed() {
                self.sockets.remove(s.socket_handle);
                false
            } else {
                true
            }
        });
    }

    fn reap_udp(&mut self) {
        self.active_udp.retain_mut(|owned| {
            if owned.response.as_ref().is_some_and(|tx| !tx.is_closed()) {
                let socket = self.sockets.get_mut::<udp::Socket<'_>>(owned.handle);
                while let Ok((bytes, metadata)) = socket.recv() {
                    if metadata.endpoint == owned.peer {
                        // Move the sender out after removing the matching socket.
                        let reply = SmoltcpUdpReply {
                            payload: bytes.to_vec(),
                            _storage: owned.storage.clone(),
                        };
                        self.sockets.remove(owned.handle);
                        if let Some(response) = owned.response.take() {
                            let _ = response.send(Ok(reply));
                        }
                        return false;
                    }
                }
                return true;
            }
            self.sockets.remove(owned.handle);
            false
        });
    }

    fn start_udp(&mut self, cmd: UdpExchange) {
        if cmd.response.is_closed() {
            return;
        }
        self.reap_udp();
        let source = to_smoltcp_endpoint(cmd.source);
        let peer = to_smoltcp_endpoint(cmd.peer);
        let overhead = usize::from(super::udp_overhead(cmd.source.is_ipv4()));
        let refusal = if cmd.source.ip().is_unspecified()
            || cmd.source.is_ipv4() != cmd.peer.is_ipv4()
            || !self.iface.has_ip_addr(source.addr)
            || cmd.request.len() > self.mtu.saturating_sub(overhead)
        {
            Some(io::ErrorKind::InvalidInput)
        } else if self.active_udp.iter().any(|socket| socket.source == source) {
            Some(io::ErrorKind::AddrInUse)
        } else if self.active_udp.len() >= ACTIVE_UDP_LIMIT {
            Some(io::ErrorKind::WouldBlock)
        } else {
            None
        };
        if let Some(error) = refusal {
            let _ = cmd.response.send(Err(error.into()));
            return;
        }

        let rx = udp::PacketBuffer::new(
            vec![udp::PacketMetadata::EMPTY],
            vec![0; UDP_REPLY_CAPACITY],
        );
        let tx =
            udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY], vec![0; cmd.request.len()]);
        let mut socket = udp::Socket::new(rx, tx);
        if socket
            .bind(IpListenEndpoint {
                addr: Some(source.addr),
                port: source.port,
            })
            .is_err()
            || socket.send_slice(&cmd.request, peer).is_err()
        {
            let _ = cmd.response.send(Err(io::ErrorKind::InvalidInput.into()));
            return;
        }
        self.active_udp.push(ActiveUdpSocket {
            handle: self.sockets.add(socket),
            source,
            peer,
            response: Some(cmd.response),
            storage: cmd.storage,
        });
    }

    fn handle_cmd(&mut self, cmd: SocketCmd, notify: &Arc<Notify>) {
        match cmd {
            SocketCmd::UdpExchange(cmd) => self.start_udp(cmd),
            SocketCmd::TcpConnect {
                addr,
                response,
                timeout,
                private,
            } => {
                if response.is_closed() {
                    return;
                }
                let rx_buffer = tcp::SocketBuffer::new(vec![0u8; TCP_BUFFER_SIZE]);
                let tx_buffer = tcp::SocketBuffer::new(vec![0u8; TCP_BUFFER_SIZE]);
                let mut tcp_socket = tcp::Socket::new(rx_buffer, tx_buffer);

                tcp_socket.set_timeout(timeout.map(Into::into));

                let (local_endpoint, capacity) = if let Some(private) = &private {
                    let source = to_smoltcp_endpoint(private.port.source());
                    if !self.iface.has_ip_addr(source.addr) {
                        let _ = response.send(Err(io::ErrorKind::AddrNotAvailable.into()));
                        return;
                    }
                    (
                        IpListenEndpoint {
                            addr: Some(source.addr),
                            port: source.port,
                        },
                        HOME_TCP_CHANNEL_CAPACITY,
                    )
                } else {
                    let port = self.next_local_port.next().expect("ephemeral port range");
                    (
                        IpListenEndpoint { addr: None, port },
                        TCP_DATA_CHANNEL_CAPACITY,
                    )
                };
                let remote_endpoint = to_smoltcp_endpoint(addr);

                let cx = self.iface.context();
                if let Err(e) = tcp_socket.connect(cx, remote_endpoint, local_endpoint) {
                    let _ =
                        response.send(Err(io::Error::other(format!("smoltcp connect error: {e}"))));
                    return;
                }

                let socket_handle = self.sockets.add(tcp_socket);

                let (read_tx, read_rx) = mpsc::channel(capacity);
                let (write_tx, write_rx) = mpsc::channel(capacity);

                // Return stream immediately. Reads pend until handshake completes
                // and data arrives. Writes buffer in the channel and are flushed
                // once can_send() returns true (after Established state).
                let stream = SmoltcpTcpStream::new(
                    read_rx,
                    write_tx,
                    notify.clone(),
                    private.as_ref().map(|tcp| tcp.storage.clone()),
                );

                self.active_tcp.push(ActiveTcpSocket {
                    socket_handle,
                    read_tx,
                    write_rx,
                    write_buf: VecDeque::new(),
                    private,
                    closing: None,
                });

                let _ = response.send(Ok(stream));
            }

            SocketCmd::CreateIcmpSocket { ident, response } => {
                let rx_buffer = icmp::PacketBuffer::new(
                    vec![icmp::PacketMetadata::EMPTY; ICMP_METADATA_SLOTS],
                    vec![0u8; ICMP_BUFFER_SIZE],
                );
                let tx_buffer = icmp::PacketBuffer::new(
                    vec![icmp::PacketMetadata::EMPTY; ICMP_METADATA_SLOTS],
                    vec![0u8; ICMP_BUFFER_SIZE],
                );
                let mut icmp_socket = icmp::Socket::new(rx_buffer, tx_buffer);

                if let Err(e) = icmp_socket.bind(icmp::Endpoint::Ident(ident)) {
                    let _ = response.send(Err(io::Error::other(format!(
                        "smoltcp icmp bind error: {e}"
                    ))));
                    return;
                }

                let socket_handle = self.sockets.add(icmp_socket);

                let (send_tx, send_rx) = mpsc::channel(ICMP_CHANNEL_CAPACITY);

                self.active_icmp.push(ActiveIcmpSocket {
                    socket_handle,
                    send_rx,
                });

                let _ = response.send(Ok(SmoltcpIcmpSocket::new(send_tx, notify.clone())));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buffer_budget::BufferBudget;
    use gotatun::packet::Ipv4;
    use std::net::Ipv4Addr;
    use talpid_types::relay_flow::RelayBufferAllocator;

    fn udp_stack(host: u8) -> (SmoltcpStack, mpsc::Receiver<Packet<Ip>>) {
        let (tx, rx) = mpsc::channel(64);
        let config = SmoltcpNetworkConfig {
            ipv4_addr: Ipv4Addr::new(10, 0, 0, host),
            ipv6_addr: Some(format!("fd00::{host}").parse().unwrap()),
            mtu: 1280,
        };
        (
            SmoltcpStack::new(&config, SmoltcpInstant::from_millis(0), tx),
            rx,
        )
    }

    fn udp(
        stack: &mut SmoltcpStack,
        source: SocketAddr,
        peer: SocketAddr,
        bytes: &[u8],
        budget: &BufferBudget,
    ) -> oneshot::Receiver<io::Result<SmoltcpUdpReply>> {
        let (response, rx) = oneshot::channel();
        stack.start_udp(UdpExchange {
            source,
            peer,
            request: bytes.to_vec(),
            response,
            storage: budget.try_reserve(UDP_REPLY_CAPACITY * 2 + 8192).unwrap(),
        });
        rx
    }

    #[test]
    fn home_dns_udp_plaintext_round_trip_requires_exact_peer_in_both_families() {
        let now = SmoltcpInstant::from_millis(0);
        for (local, peer, wrong_ip) in [
            ("10.0.0.1:49152", "10.0.0.2:53", "10.0.0.3:53"),
            ("[fd00::1]:49152", "[fd00::2]:53", "[fd00::3]:53"),
        ] {
            let local = local.parse().unwrap();
            let peer: SocketAddr = peer.parse().unwrap();
            let (mut client, mut client_out) = udp_stack(1);
            let (mut server, mut server_out) = udp_stack(2);
            let (mut other, mut other_out) = udp_stack(3);
            let client_budget = BufferBudget::new(1024 * 1024);
            let server_budget = BufferBudget::new(1024 * 1024);
            let mut reply = udp(&mut client, local, peer, b"query", &client_budget);
            client.poll(now);

            let _wrong_ip = udp(
                &mut other,
                wrong_ip.parse().unwrap(),
                local,
                b"wrong address",
                &server_budget,
            );
            other.poll(now);
            client.enqueue_rx(other_out.try_recv().unwrap());
            client.poll(now);
            client.reap_udp();
            assert!(matches!(
                reply.try_recv(),
                Err(oneshot::error::TryRecvError::Empty)
            ));

            let wrong_port = SocketAddr::new(peer.ip(), 54);
            let _wrong_port = udp(
                &mut server,
                wrong_port,
                local,
                b"wrong port",
                &server_budget,
            );
            server.poll(now);
            client.enqueue_rx(server_out.try_recv().unwrap());
            client.poll(now);
            client.reap_udp();
            assert!(matches!(
                reply.try_recv(),
                Err(oneshot::error::TryRecvError::Empty)
            ));

            let mut request = udp(&mut server, peer, local, b"answer", &server_budget);
            server.enqueue_rx(client_out.try_recv().unwrap());
            server.poll(now);
            server.reap_udp();
            assert_eq!(request.try_recv().unwrap().unwrap().as_ref(), b"query");
            client.enqueue_rx(server_out.try_recv().unwrap());
            client.poll(now);
            client.reap_udp();
            let reply = reply.try_recv().unwrap().unwrap();
            assert_eq!(reply.as_ref(), b"answer");
            assert_eq!(client.sockets.iter().count(), 0);
            assert!(client_budget.used() > 0);
            drop(reply);
            assert_eq!(client_budget.used(), 0);
        }
    }

    #[test]
    fn home_dns_udp_plaintext_admission_is_bounded_and_reuses_cancelled_slot() {
        let (mut stack, _packets) = udp_stack(1);
        let budget = BufferBudget::new(8 * 1024 * 1024);
        let mut source: SocketAddr = "10.0.0.1:49152".parse().unwrap();
        let peer = "10.0.0.2:53".parse().unwrap();
        let mut active = Vec::new();
        for _ in 0..ACTIVE_UDP_LIMIT {
            active.push(udp(&mut stack, source, peer, &[1], &budget));
            source.set_port(source.port() + 1);
        }
        let used = budget.used();
        let refused = udp(&mut stack, source, peer, &[1], &budget).try_recv();
        assert!(matches!(refused, Ok(Err(error)) if error.kind() == io::ErrorKind::WouldBlock));
        source.set_port(source.port() - 1);
        let duplicate = udp(&mut stack, source, peer, &[1], &budget).try_recv();
        assert!(matches!(duplicate, Ok(Err(error)) if error.kind() == io::ErrorKind::AddrInUse));
        assert_eq!(budget.used(), used);
        drop(active.pop().unwrap());
        let mut replacement = udp(&mut stack, source, peer, &[1], &budget);
        assert!(matches!(
            replacement.try_recv(),
            Err(oneshot::error::TryRecvError::Empty)
        ));
        assert_eq!(stack.sockets.iter().count(), ACTIVE_UDP_LIMIT);
        assert_eq!(budget.used(), used);
        drop((active, replacement));
        stack.reap_udp();
        assert_eq!(stack.sockets.iter().count(), 0);
        assert_eq!(budget.used(), 0);
    }

    #[test]
    fn repeated_icmp_reap_removes_actual_socket_and_preserves_live_sender() {
        let (tx, mut packets) = mpsc::channel(64);
        let now = SmoltcpInstant::from_millis(0);
        let mut stack = SmoltcpStack::new(
            &SmoltcpNetworkConfig {
                ipv4_addr: Ipv4Addr::new(10, 0, 0, 1),
                ipv6_addr: None,
                mtu: 1280,
            },
            now,
            tx,
        );
        let notify = Arc::new(Notify::new());
        let mut create = |ident| {
            let (response, mut rx) = oneshot::channel();
            stack.handle_cmd(SocketCmd::CreateIcmpSocket { ident, response }, &notify);
            rx.try_recv().unwrap().unwrap()
        };
        let live = create(123);
        let live_handle = stack.active_icmp[0].socket_handle;
        for ident in 1000..1100 {
            let (response, mut rx) = oneshot::channel();
            stack.handle_cmd(SocketCmd::CreateIcmpSocket { ident, response }, &notify);
            let socket = rx.try_recv().unwrap().unwrap();
            assert_eq!(stack.sockets.iter().count(), 2);
            drop(socket);
            stack.reap_icmp();
            assert_eq!(stack.sockets.iter().count(), 1);
        }
        let socket = stack.sockets.get_mut::<icmp::Socket<'_>>(live_handle);
        socket
            .send_slice(
                &[8, 0, 0, 0, 0, 123, 0, 1],
                IpAddress::Ipv4(Ipv4Addr::new(10, 0, 0, 2)),
            )
            .unwrap();
        stack.poll(now);
        let packet = packets.try_recv().unwrap().into_bytes();
        assert_eq!(&packet[24..28], &[0, 123, 0, 1]);
        drop(live);
        stack.reap_icmp();
        assert_eq!(stack.sockets.iter().count(), 0);
    }

    /// Retransmissions are driven by the timestamps fed to `poll`, not by real
    /// time. With no SYN-ACK arriving, advancing the virtual clock past the RTO
    /// and polling re-emits the SYN. This is the deterministic, instant
    /// counterpart to the old wall-clock-bound retransmission test, and it
    /// confirms the poll loop drives smoltcp independently of the stream ever
    /// being read (the stream is created but never polled).
    #[test]
    fn stack_retransmits_syn_on_virtual_clock() {
        fn count_syns(rx: &mut mpsc::Receiver<Packet<Ip>>) -> u32 {
            let mut syns = 0;
            while let Ok(pkt) = rx.try_recv() {
                let is_syn = Packet::<Ipv4>::try_from(pkt)
                    .and_then(|v4| v4.try_into_tcp())
                    .is_ok_and(|tcp| tcp.payload.header.syn());
                if is_syn {
                    syns += 1;
                }
            }
            syns
        }

        let mut now_ms: i64 = 0;
        let (tx, mut rx) = mpsc::channel(1024);
        let mut stack = SmoltcpStack::new(
            &SmoltcpNetworkConfig {
                ipv4_addr: Ipv4Addr::new(10, 0, 0, 1),
                ipv6_addr: None,
                mtu: 1420,
            },
            SmoltcpInstant::from_millis(now_ms),
            tx,
        );

        let notify = std::sync::Arc::new(tokio::sync::Notify::new());
        let (resp_tx, mut resp_rx) = tokio::sync::oneshot::channel();
        stack.handle_cmd(
            SocketCmd::TcpConnect {
                addr: "10.0.0.2:1337".parse().unwrap(),
                response: resp_tx,
                timeout: None,
                private: None,
            },
            &notify,
        );
        // Keep the stream alive (but never read it) so the socket isn't reaped.
        let _stream = resp_rx.try_recv().unwrap().unwrap();

        // Initial poll emits the first SYN; no SYN-ACK ever comes back.
        stack.poll(SmoltcpInstant::from_millis(now_ms));
        let mut syns = count_syns(&mut rx);

        // Jump the virtual clock well past each (backing-off) RTO; every poll
        // past a pending retransmit deadline re-emits the SYN.
        for _ in 0..5 {
            now_ms += 2_000;
            stack.poll(SmoltcpInstant::from_millis(now_ms));
            syns += count_syns(&mut rx);
        }

        assert!(
            syns >= 2,
            "expected initial SYN + at least one retransmission, got {syns}"
        );
    }

    /// The [`SmoltcpStack`] can be driven synchronously, without the async poll
    /// loop or any timeouts: issuing a `TcpConnect` and polling once makes
    /// smoltcp emit a SYN onto the outbound channel. This exercises the
    /// `handle_cmd` → `poll` → `transmit` seam directly.
    #[test]
    fn stack_connect_emits_syn() {
        let now = SmoltcpInstant::from_millis(0);
        let (tx, mut rx) = mpsc::channel(64);
        let mut stack = SmoltcpStack::new(
            &SmoltcpNetworkConfig {
                ipv4_addr: Ipv4Addr::new(10, 0, 0, 1),
                ipv6_addr: None,
                mtu: 1420,
            },
            now,
            tx,
        );
        let notify = std::sync::Arc::new(tokio::sync::Notify::new());
        let (resp_tx, _resp_rx) = tokio::sync::oneshot::channel();

        stack.handle_cmd(
            SocketCmd::TcpConnect {
                addr: "10.0.0.2:1337".parse().unwrap(),
                response: resp_tx,
                timeout: None,
                private: None,
            },
            &notify,
        );
        stack.poll(now);

        let saw_syn = std::iter::from_fn(|| rx.try_recv().ok())
            .filter_map(|pkt| {
                Packet::<Ipv4>::try_from(pkt)
                    .and_then(|v4| v4.try_into_tcp())
                    .ok()
            })
            .any(|tcp| tcp.payload.header.syn());
        assert!(saw_syn, "a TCP SYN packet should have been emitted");
    }

    /// Regression test for silent TCP data loss under read backpressure.
    ///
    /// A real smoltcp "server" interface is wired to our [`SmoltcpStack`] by
    /// shuttling packets between their devices. After the handshake, the server
    /// sends more distinct segments than the read channel can hold while the
    /// consumer never reads the stream.
    #[test]
    fn reap_tcp_does_not_drop_bytes_under_backpressure() {
        use smoltcp::{
            iface::{Config as IfaceConfig, Interface, SocketSet},
            socket::tcp,
            wire::{HardwareAddress, IpAddress, IpCidr, Ipv4Address},
        };

        // Move all packets server -> client.
        fn server_to_client(client: &mut SmoltcpStack, srv_rx: &mut mpsc::Receiver<Packet<Ip>>) {
            while let Ok(p) = srv_rx.try_recv() {
                client.device.enqueue_rx(p.into_bytes());
            }
        }

        // --- Client: the stack under test (10.0.0.1), connecting out ---
        let client_ref = StdInstant::now();
        let (client_tx, mut client_rx) = mpsc::channel(2048);
        let mut client = SmoltcpStack::new(
            &SmoltcpNetworkConfig {
                ipv4_addr: Ipv4Addr::new(10, 0, 0, 1),
                ipv6_addr: None,
                mtu: 1420,
            },
            smoltcp_now(&client_ref),
            client_tx,
        );
        let notify = std::sync::Arc::new(tokio::sync::Notify::new());
        let (resp_tx, mut resp_rx) = tokio::sync::oneshot::channel();
        client.handle_cmd(
            SocketCmd::TcpConnect {
                addr: "10.0.0.2:1337".parse().unwrap(),
                response: resp_tx,
                timeout: None,
                private: None,
            },
            &notify,
        );
        let mut stream = resp_rx.try_recv().unwrap().unwrap();

        // --- Server: a plain smoltcp interface (10.0.0.2) with a listener ---
        let srv_ref = StdInstant::now();
        let (srv_tx, mut srv_rx) = mpsc::channel(2048);
        let mut srv_device = SmoltcpDevice::new(1420, srv_tx);
        let mut srv_iface = Interface::new(
            IfaceConfig::new(HardwareAddress::Ip),
            &mut srv_device,
            smoltcp_now(&srv_ref),
        );
        srv_iface.update_ip_addrs(|addrs| {
            addrs
                .push(IpCidr::new(IpAddress::Ipv4(Ipv4Addr::new(10, 0, 0, 2)), 32))
                .unwrap();
        });
        srv_iface
            .routes_mut()
            .add_default_ipv4_route(Ipv4Address::new(0, 0, 0, 1))
            .unwrap();
        let mut srv_sockets = SocketSet::new(Vec::new());
        let mut srv_tcp = tcp::Socket::new(
            tcp::SocketBuffer::new(vec![0u8; 65535]),
            tcp::SocketBuffer::new(vec![0u8; 65535]),
        );
        srv_tcp.listen(1337).unwrap();
        srv_tcp.set_nagle_enabled(false);
        let srv_handle = srv_sockets.add(srv_tcp);

        // --- Handshake: shuttle SYN / SYN-ACK / ACK back and forth ---
        for _ in 0..16 {
            client.poll(smoltcp_now(&client_ref));
            while let Ok(p) = client_rx.try_recv() {
                srv_device.enqueue_rx(p.into_bytes());
            }
            srv_iface.poll(smoltcp_now(&srv_ref), &mut srv_device, &mut srv_sockets);
            server_to_client(&mut client, &mut srv_rx);
        }
        assert_eq!(
            srv_sockets.get::<tcp::Socket<'_>>(srv_handle).state(),
            tcp::State::Established,
            "server should be connected after handshake"
        );

        // --- Server sends TOTAL bytes, one segment each, and the client reaps
        // once per byte without the consumer ever reading the stream. That
        // forces one read-channel message per byte, so the bounded channel
        // (capacity TCP_DATA_CHANNEL_CAPACITY) fills long before all bytes are
        // delivered. The client's receive window stays wide open (65535), so
        // the server can send everything without waiting on ACKs. ---
        const TOTAL: usize = 200;
        const { assert!(TOTAL > TCP_DATA_CHANNEL_CAPACITY) };
        for i in 0..TOTAL {
            let srv = srv_sockets.get_mut::<tcp::Socket<'_>>(srv_handle);
            assert_eq!(srv.send_slice(&[i as u8]).unwrap(), 1);
            srv_iface.poll(smoltcp_now(&srv_ref), &mut srv_device, &mut srv_sockets);
            server_to_client(&mut client, &mut srv_rx);

            client.poll(smoltcp_now(&client_ref));
            client.reap_tcp();
            // Discard the client's outgoing ACKs; the server doesn't need them
            // to keep sending within the open window.
            while client_rx.try_recv().is_ok() {}
        }

        // --- Now drain the consumer. Each freed slot lets `reap_tcp` move more
        // out of smoltcp's receive buffer. Nothing may be lost. ---
        let mut received: Vec<u8> = Vec::new();
        for _ in 0..(TOTAL * 4) {
            while let Ok(msg) = stream.upstream_rx.try_recv() {
                received.extend(msg.expect("no io error on the stream"));
            }
            if received.len() >= TOTAL {
                break;
            }
            client.reap_tcp();
            while client_rx.try_recv().is_ok() {}
        }

        let expected: Vec<u8> = (0..TOTAL).map(|i| i as u8).collect();
        assert_eq!(
            received, expected,
            "every byte the server sent must be delivered in order, none dropped"
        );
    }
}
