//! A userspace IP networking stack built on smoltcp, providing TCP, UDP and ICMP
//! sockets whose traffic is surfaced as gotatun [`IpSend`]/[`IpRecv`] streams.
//!
//! This lets a process talk through a tunnel without binding sockets to the
//! tunnel device, which is not possible on iOS, and without depending on the
//! OS to route traffic into the tunnel. Instead, smoltcp generates raw IP
//! packets that are fed into a GotaTun device via [`IpRecv`], and decrypted
//! return traffic is fed back via [`IpSend`].

mod device;
mod icmp_socket;
mod poll_loop;
mod tcp_stream;

pub use icmp_socket::SmoltcpIcmpSocket;
pub use tcp_stream::SmoltcpTcpStream;

use gotatun::{
    packet::{Ip, Packet, PacketBufPool},
    tun::{IpRecv, IpSend, MtuWatcher},
};
use poll_loop::{SocketCmd, poll_loop};
use std::{
    io,
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
    sync::Arc,
    time::Duration,
};
use tokio::{
    sync::{Notify, mpsc, oneshot},
    task::JoinHandle,
};

/// Channel capacity for packets between the smoltcp network and GotaTun.
const PACKET_CHANNEL_CAPACITY: usize = 256;
/// Channel capacity for socket commands.
const CMD_CHANNEL_CAPACITY: usize = 16;

/// Configuration for creating a smoltcp network stack.
pub struct SmoltcpNetworkConfig {
    /// Source IPv4 address for the virtual interface.
    pub ipv4_addr: Ipv4Addr,
    /// Optional source IPv6 address.
    pub ipv6_addr: Option<Ipv6Addr>,
    /// MTU for the virtual interface. Should be `tunnel_mtu - WIREGUARD_HEADER_SIZE`.
    pub mtu: u16,
}

/// Create a new smoltcp-based network stack.
///
/// Spawns a background tokio task that drives the smoltcp interface.
/// Returns the handle, IP recv/send halves, and a guard that aborts
/// the poll loop when dropped.
pub fn smoltcp_network(
    config: SmoltcpNetworkConfig,
) -> (
    SmoltcpHandle,
    SmoltcpIpRecv,
    SmoltcpIpSend,
    SmoltcpNetworkGuard,
) {
    network(
        config.ipv4_addr.into(),
        config.ipv6_addr,
        config.mtu,
        PACKET_CHANNEL_CAPACITY,
        None,
    )
}

/// Create a stack whose task and public handles retain prepaid storage credit.
/// This does not change the legacy buffers or enable application TCP admission.
pub fn smoltcp_network_retained(
    config: SmoltcpNetworkConfig,
    storage: Arc<dyn talpid_types::relay_flow::RelayBufferReservation>,
) -> (
    SmoltcpHandle,
    SmoltcpIpRecv,
    SmoltcpIpSend,
    SmoltcpNetworkGuard,
) {
    network(
        config.ipv4_addr.into(),
        config.ipv6_addr,
        config.mtu,
        PACKET_CHANNEL_CAPACITY,
        Some(storage),
    )
}

/// Bounded Home DNS stack. IPv6-only Home profiles have no IPv4 source or route.
pub fn home_dns_network(
    sources: talpid_types::relay_flow::RelaySources,
    mtu: u16,
    buffers: &dyn talpid_types::relay_flow::RelayBufferAllocator,
) -> Result<
    (
        SmoltcpHandle,
        SmoltcpIpRecv,
        SmoltcpIpSend,
        SmoltcpNetworkGuard,
    ),
    talpid_types::relay_flow::RelayFlowError,
> {
    const PACKETS: usize = 16;
    // Allow for packet backing on both sides of the stack, including packets
    // held by the producer/consumer, and the fixed task/channel metadata.
    let storage = buffers.try_reserve((2 * PACKETS + 4) * (usize::from(mtu) + 512) + 16384)?;
    Ok(network(
        sources.ipv4,
        sources.ipv6,
        mtu,
        PACKETS,
        Some(storage),
    ))
}

type Storage = Option<Arc<dyn talpid_types::relay_flow::RelayBufferReservation>>;

fn network(
    ipv4_addr: Option<Ipv4Addr>,
    ipv6_addr: Option<Ipv6Addr>,
    mtu: u16,
    capacity: usize,
    storage: Storage,
) -> (
    SmoltcpHandle,
    SmoltcpIpRecv,
    SmoltcpIpSend,
    SmoltcpNetworkGuard,
) {
    let (to_gotatun_tx, to_gotatun_rx) = mpsc::channel(capacity);
    let (from_gotatun_tx, from_gotatun_rx) = mpsc::channel(capacity);
    let (cmd_tx, cmd_rx) = mpsc::channel(CMD_CHANNEL_CAPACITY);
    let notify = Arc::new(Notify::new());

    let mtu_watcher = MtuWatcher::new(mtu);

    let ip_recv = SmoltcpIpRecv {
        rx: to_gotatun_rx,
        mtu: mtu_watcher,
        _storage: storage.clone(),
    };

    let ip_send = SmoltcpIpSend {
        tx: from_gotatun_tx,
        notify: notify.clone(),
        _storage: storage.clone(),
    };

    let handle = SmoltcpHandle {
        cmd_tx,
        notify: notify.clone(),
        mtu,
        timeout: None,
        log_stats_on_drop: false,
        storage: storage.clone(),
    };

    let task_storage = storage.clone();
    let poll_task = tokio::spawn(async move {
        let _storage = task_storage;
        poll_loop(
            ipv4_addr,
            ipv6_addr,
            mtu,
            from_gotatun_rx,
            to_gotatun_tx,
            cmd_rx,
            notify,
        )
        .await;
    });

    (
        handle,
        ip_recv,
        ip_send,
        SmoltcpNetworkGuard {
            poll_task: Some(poll_task),
            _storage: storage,
        },
    )
}

/// Guard that aborts the poll loop task when dropped.
pub struct SmoltcpNetworkGuard {
    poll_task: Option<JoinHandle<()>>,
    _storage: Storage,
}

impl SmoltcpNetworkGuard {
    /// Abort and join the poll loop. The borrowed handle stays owned by this
    /// guard if the wait is cancelled; a later call resumes the same join.
    pub async fn stop(&mut self) {
        if let Some(task) = &mut self.poll_task {
            task.abort();
            let _ = task.await;
            self.poll_task = None;
        }
    }
}

impl Drop for SmoltcpNetworkGuard {
    fn drop(&mut self) {
        if let Some(task) = &self.poll_task {
            task.abort();
        }
    }
}

/// A cloneable handle for creating sockets on the smoltcp network stack.
#[derive(Clone)]
pub struct SmoltcpHandle {
    cmd_tx: mpsc::Sender<SocketCmd>,
    notify: Arc<Notify>,
    mtu: u16,
    timeout: Option<Duration>,
    log_stats_on_drop: bool,
    storage: Storage,
}

impl SmoltcpHandle {
    /// Largest UDP payload that fits without IP fragmentation on this stack.
    pub fn udp_payload_limit(&self, peer: IpAddr) -> u16 {
        self.mtu.saturating_sub(udp_overhead(peer.is_ipv4()))
    }

    /// Open a TCP connection to the given address through the smoltcp stack.
    ///
    /// The returned stream may be used immediately. Reads will pend until the
    /// TCP handshake completes and data arrives. Writes are buffered and
    /// flushed once the connection is established.
    pub async fn tcp_connect(self, addr: SocketAddr) -> io::Result<SmoltcpTcpStream> {
        let (tx, rx) = oneshot::channel();
        let timeout = self.timeout;
        self.cmd_tx
            .send(SocketCmd::TcpConnect {
                addr,
                response: tx,
                timeout,
                private: None,
            })
            .await
            .map_err(|_| io::Error::new(io::ErrorKind::BrokenPipe, "poll loop closed"))?;
        self.notify.notify_one();
        let mut stream = rx
            .await
            .map_err(|_| io::Error::new(io::ErrorKind::BrokenPipe, "poll loop dropped"))??;
        if self.log_stats_on_drop {
            stream = stream.log_stats_on_drop();
        }
        Ok(stream)
    }

    /// Open a bounded DNS stream from the exact private wire reservation. The
    /// stack owns the tuple, including while the socket is closing.
    pub async fn home_tcp_connect(
        &self,
        port: crate::home_tcp_ports::TcpPort,
        budget: &dyn talpid_types::relay_flow::RelayBufferAllocator,
    ) -> io::Result<SmoltcpTcpStream> {
        let storage = budget
            .try_reserve(poll_loop::HOME_TCP_STORAGE)
            .map_err(|_| io::ErrorKind::OutOfMemory)?;
        let (response, rx) = oneshot::channel();
        self.cmd_tx
            .try_send(SocketCmd::TcpConnect {
                addr: port.peer(),
                response,
                timeout: None,
                private: Some(poll_loop::PrivateTcp { port, storage }),
            })
            .map_err(|err| match err {
                mpsc::error::TrySendError::Full(_) => io::ErrorKind::WouldBlock,
                mpsc::error::TrySendError::Closed(_) => io::ErrorKind::BrokenPipe,
            })?;
        let mut pending = PendingReply {
            rx,
            notify: &self.notify,
        };
        self.notify.notify_one();
        (&mut pending.rx)
            .await
            .map_err(|_| io::ErrorKind::BrokenPipe)?
    }

    /// Send one UDP datagram from an already reserved source to one exact peer.
    /// The caller owns port reservation and supplies the deadline by cancelling
    /// this future. This stack does not open or use an OS socket.
    pub async fn udp_exchange(
        &self,
        source: SocketAddr,
        peer: SocketAddr,
        request: Vec<u8>,
        budget: &dyn talpid_types::relay_flow::RelayBufferAllocator,
    ) -> io::Result<SmoltcpUdpReply> {
        use poll_loop::{UDP_REPLY_CAPACITY, UdpExchange};

        let storage = budget
            .try_reserve(
                (UDP_REPLY_CAPACITY * 2 + 4096)
                    .saturating_add(request.capacity())
                    .saturating_add(request.len()),
            )
            .map_err(|_| io::ErrorKind::OutOfMemory)?;
        let (response, rx) = oneshot::channel();
        self.cmd_tx
            .try_send(SocketCmd::UdpExchange(UdpExchange {
                source,
                peer,
                request,
                response,
                storage,
            }))
            .map_err(|err| match err {
                mpsc::error::TrySendError::Full(_) => io::ErrorKind::WouldBlock,
                mpsc::error::TrySendError::Closed(_) => io::ErrorKind::BrokenPipe,
            })?;
        // Wake the stack on cancellation too, so a quiet socket is reaped.
        let mut pending = PendingReply {
            rx,
            notify: &self.notify,
        };
        (&mut pending.rx)
            .await
            .map_err(|_| io::ErrorKind::BrokenPipe)?
    }

    /// See [`smoltcp::socket::tcp::Socket::set_timeout`].
    pub fn set_timeout(mut self, timeout: Option<Duration>) -> Self {
        self.timeout = timeout;
        self
    }

    /// Log stats (rx and tx bytes) when stream is dropped.
    pub fn log_stats(mut self) -> Self {
        self.log_stats_on_drop = true;
        self
    }

    /// Create an ICMP socket bound to the given identifier.
    ///
    /// Only ICMP echo replies matching this identifier will be delivered.
    pub async fn icmp_socket(&self, ident: u16) -> io::Result<SmoltcpIcmpSocket> {
        let (tx, rx) = oneshot::channel();
        self.cmd_tx
            .send(SocketCmd::CreateIcmpSocket {
                ident,
                response: tx,
            })
            .await
            .map_err(|_| io::Error::new(io::ErrorKind::BrokenPipe, "poll loop closed"))?;
        self.notify.notify_one();
        let mut socket = rx
            .await
            .map_err(|_| io::Error::new(io::ErrorKind::BrokenPipe, "poll loop dropped"))??;
        socket.storage = self.storage.clone();
        Ok(socket)
    }
}

fn udp_overhead(ipv4: bool) -> u16 {
    if ipv4 { 28 } else { 48 }
}

/// A complete received datagram retaining its backing allocation credit.
pub struct SmoltcpUdpReply {
    payload: Vec<u8>,
    _storage: Arc<dyn talpid_types::relay_flow::RelayBufferReservation>,
}

impl AsRef<[u8]> for SmoltcpUdpReply {
    fn as_ref(&self) -> &[u8] {
        &self.payload
    }
}

struct PendingReply<'a, T> {
    rx: oneshot::Receiver<io::Result<T>>,
    notify: &'a Notify,
}

impl<T> Drop for PendingReply<'_, T> {
    fn drop(&mut self) {
        self.rx.close();
        self.notify.notify_one();
    }
}

/// [`IpRecv`] implementation that yields IP packets generated by smoltcp.
///
/// These packets (TCP SYN, ICMP echo requests, etc.) are ready to be
/// encrypted and sent by GotaTun.
pub struct SmoltcpIpRecv {
    rx: mpsc::Receiver<Packet<Ip>>,
    mtu: MtuWatcher,
    _storage: Storage,
}

impl IpRecv for SmoltcpIpRecv {
    async fn recv<'a>(
        &'a mut self,
        _pool: &mut PacketBufPool,
    ) -> io::Result<impl Iterator<Item = Packet<Ip>> + Send + 'a> {
        let packet = self.recv_packet().await?;
        Ok(std::iter::once(packet))
    }

    fn mtu(&self) -> MtuWatcher {
        self.mtu.clone()
    }
}

impl SmoltcpIpRecv {
    /// Cancellation-safe packet receive for a carrier multiplexing plaintext sources.
    pub async fn recv_packet(&mut self) -> io::Result<Packet<Ip>> {
        self.rx
            .recv()
            .await
            .ok_or_else(|| io::ErrorKind::BrokenPipe.into())
    }
}

/// [`IpSend`] implementation that feeds decrypted return traffic into smoltcp.
///
/// Packets sent here (TCP SYN-ACK, ICMP echo replies, etc.) are delivered
/// to the smoltcp stack for processing by TCP/ICMP sockets.
pub struct SmoltcpIpSend {
    tx: mpsc::Sender<Packet<Ip>>,
    notify: Arc<Notify>,
    _storage: Storage,
}

impl SmoltcpIpSend {
    /// Never block carrier ingress on a saturated private plaintext queue.
    pub fn try_send_packet(&self, packet: Packet<Ip>) {
        if self.tx.try_send(packet).is_ok() {
            self.notify.notify_one();
        }
    }
}

impl IpSend for SmoltcpIpSend {
    async fn send(&mut self, packet: Packet<Ip>) -> io::Result<()> {
        self.tx
            .send(packet)
            .await
            .map_err(|_| io::Error::new(io::ErrorKind::BrokenPipe, "channel closed"))?;
        self.notify.notify_one();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gotatun::packet::PacketBufPool;
    use std::net::Ipv4Addr;

    #[tokio::test]
    async fn home_dns_udp_cancellation_wakes_idle_stack_and_returns_credit() {
        use crate::buffer_budget::BufferBudget;
        use tokio::time::timeout;

        let limit = Duration::from_secs(2);
        let budget = BufferBudget::new(1024 * 1024);
        let (handle, mut outbound, _inbound, _guard) = make_network(Ipv4Addr::new(10, 0, 0, 1));
        let source = "10.0.0.1:49152".parse().unwrap();
        let peer = "10.0.0.2:53".parse().unwrap();
        assert!(matches!(
            handle
                .udp_exchange(source, peer, vec![0], &BufferBudget::new(0))
                .await,
            Err(error) if error.kind() == io::ErrorKind::OutOfMemory
        ));
        {
            let exchange = handle.udp_exchange(source, peer, vec![1], &budget);
            tokio::pin!(exchange);
            timeout(limit, async {
                let mut pool = PacketBufPool::new(1);
                tokio::select! {
                    _ = &mut exchange => panic!("exchange must wait for a reply"),
                    packet = outbound.recv(&mut pool) => assert_eq!(packet.unwrap().count(), 1),
                }
            })
            .await
            .unwrap();
            assert!(budget.used() > 0);
        }
        // No more packets or commands: only cancelling the exchange can wake
        // the idle loop to remove the socket and release its reservation.
        timeout(limit, async {
            while budget.used() != 0 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn cancelled_stop_resumes_join_and_retains_credit_until_last_producer() {
        use crate::buffer_budget::BufferBudget;
        use talpid_types::relay_flow::RelayBufferAllocator;
        let budget = BufferBudget::new(8 * 1024 * 1024);
        let baseline = budget.used();
        let storage = budget.try_reserve(4 * 1024 * 1024).unwrap();
        let (handle, receive, send, mut guard) = smoltcp_network_retained(
            SmoltcpNetworkConfig {
                ipv4_addr: Ipv4Addr::new(10, 0, 0, 1),
                ipv6_addr: None,
                mtu: 1280,
            },
            storage,
        );
        let socket = handle.icmp_socket(123).await.unwrap();
        // Abort has been issued, but this current-thread runtime cannot process
        // the task's cancellation until we yield. Cancel that pending join.
        {
            use std::{
                future::{Future, poll_fn},
                task::Poll,
            };
            let stop = guard.stop();
            tokio::pin!(stop);
            poll_fn(|cx| {
                assert!(stop.as_mut().poll(cx).is_pending());
                Poll::Ready(())
            })
            .await;
        }
        assert!(guard.poll_task.is_some());
        guard.stop().await;
        assert!(guard.poll_task.is_none());
        assert!(
            socket
                .send_to_v4(&[8; 8], Ipv4Addr::LOCALHOST)
                .await
                .is_err()
        );
        drop((guard, handle, receive, send));
        assert_eq!(budget.used(), baseline + 4 * 1024 * 1024);
        drop(socket);
        assert_eq!(budget.used(), baseline);
    }

    fn make_network(
        addr: Ipv4Addr,
    ) -> (
        SmoltcpHandle,
        SmoltcpIpRecv,
        SmoltcpIpSend,
        SmoltcpNetworkGuard,
    ) {
        smoltcp_network(SmoltcpNetworkConfig {
            ipv4_addr: addr,
            ipv6_addr: None,
            mtu: 1420,
        })
    }

    /// Test that the SmoltcpNetwork produces valid IP packets when a TCP
    /// connection is initiated. This verifies the end-to-end path from
    /// tcp_connect -> smoltcp -> SmoltcpDevice TX -> IpRecv channel.
    #[tokio::test]
    async fn tcp_connect_produces_syn_packet() {
        let (handle, mut ip_recv, _ip_send, _guard) = make_network(Ipv4Addr::new(10, 0, 0, 1));

        // Start a TCP connection to trigger a SYN packet send
        let connect_task =
            tokio::spawn(async move { handle.tcp_connect("10.0.0.2:1337".parse().unwrap()).await });

        // Read the SYN packet from IpRecv
        let mut pool = PacketBufPool::new(4);

        let result =
            tokio::time::timeout(std::time::Duration::from_secs(2), ip_recv.recv(&mut pool)).await;

        assert!(result.is_ok(), "Should receive a SYN packet within timeout");
        let iter = result.unwrap().unwrap();
        let packets: Vec<_> = iter.collect();
        assert!(!packets.is_empty(), "Should have at least one packet");

        // Verify it's a valid IPv4 TCP SYN packet
        let first_pkt = packets.into_iter().next().unwrap();
        let raw_pkt = first_pkt.into_bytes();
        let raw: &[u8] = &raw_pkt;
        assert!(
            raw.len() >= 40,
            "Packet should be at least IPv4 + TCP header"
        );
        assert_eq!(raw[0] >> 4, 4, "Should be IPv4");
        assert_eq!(raw[9], 6, "Should be TCP (protocol 6)");

        let ihl = (raw[0] & 0x0f) as usize * 4;
        let tcp_flags = raw[ihl + 13];
        assert_eq!(tcp_flags & 0x02, 0x02, "SYN flag should be set");

        connect_task.abort();
    }

    /// Test that an ICMP echo request can be sent through the SmoltcpNetwork
    /// and received via IpRecv as a valid IP packet.
    #[tokio::test]
    async fn icmp_echo_request_produces_ip_packet() {
        let (handle, mut ip_recv, _ip_send, _guard) = make_network(Ipv4Addr::new(10, 0, 0, 1));

        let icmp_ident: u16 = 0x1234;
        let icmp_socket = handle.icmp_socket(icmp_ident).await.unwrap();

        // Construct an ICMP echo request
        let mut icmp_packet = vec![0u8; 16];
        icmp_packet[0] = 8; // Type: Echo Request
        icmp_packet[1] = 0; // Code: 0
        icmp_packet[4] = (icmp_ident >> 8) as u8;
        icmp_packet[5] = (icmp_ident & 0xff) as u8;
        icmp_packet[6] = 0; // Sequence high
        icmp_packet[7] = 1; // Sequence low
        icmp_packet[8..16].copy_from_slice(&[0xDE, 0xAD, 0xBE, 0xEF, 0xCA, 0xFE, 0xBA, 0xBE]);

        // Compute ICMP checksum
        let checksum = internet_checksum(&icmp_packet);
        icmp_packet[2] = (checksum >> 8) as u8;
        icmp_packet[3] = (checksum & 0xff) as u8;

        icmp_socket
            .send_to_v4(&icmp_packet, Ipv4Addr::new(1, 1, 1, 1))
            .await
            .unwrap();

        // Read the IP packet from IpRecv
        let mut pool = PacketBufPool::new(4);

        let result =
            tokio::time::timeout(std::time::Duration::from_secs(2), ip_recv.recv(&mut pool)).await;

        assert!(result.is_ok(), "Should receive ICMP packet within timeout");
        let iter = result.unwrap().unwrap();
        let packets: Vec<_> = iter.collect();
        assert!(!packets.is_empty());

        let first_pkt = packets.into_iter().next().unwrap();
        let raw_pkt = first_pkt.into_bytes();
        let raw: &[u8] = &raw_pkt;
        assert_eq!(raw[0] >> 4, 4, "Should be IPv4");
        assert_eq!(raw[9], 1, "Should be ICMP (protocol 1)");

        let ihl = (raw[0] & 0x0f) as usize * 4;
        let icmp_data = &raw[ihl..];
        assert_eq!(icmp_data[0], 8, "Should be echo request");
        assert_eq!(
            u16::from_be_bytes([icmp_data[4], icmp_data[5]]),
            icmp_ident,
            "ICMP identifier should match"
        );
    }

    fn internet_checksum(data: &[u8]) -> u16 {
        let mut sum: u32 = 0;
        let mut i = 0;
        while i + 1 < data.len() {
            sum += u16::from_be_bytes([data[i], data[i + 1]]) as u32;
            i += 2;
        }
        if i < data.len() {
            sum += (data[i] as u32) << 8;
        }
        while sum >> 16 != 0 {
            sum = (sum & 0xffff) + (sum >> 16);
        }
        !sum as u16
    }
}
