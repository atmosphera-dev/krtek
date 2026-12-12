use std::{
    io,
    net::{IpAddr, SocketAddr},
    sync::Arc,
    time::Instant,
};

use talpid_netstack::{
    home_tcp_ports::{HomeTcpPorts, TcpPorts},
    home_udp_ports::{HomeUdpPorts, Namespace, PortAttempt},
    smoltcp_network::{SmoltcpHandle, SmoltcpTcpStream, SmoltcpUdpReply},
};
use talpid_tunnel::packet_attachment::AttemptControl;
use talpid_types::relay_flow::{RelayBufferAllocator, RelayCapture, RelaySocketContext};

/// DNS state carried by each roaming attempt. The port ledger outlives carriers.
pub struct HomeUdpConfig {
    /// Shared port ownership, including direct history when DNS is disabled.
    pub ports: Arc<HomeUdpPorts>,
    /// Separate, retained TCP tuple ownership.
    pub tcp: Arc<HomeTcpPorts>,
    /// Resolver selected for the current Home policy, if any.
    pub resolver: Option<IpAddr>,
}

/// Plaintext UDP endpoint coupled to one Home attachment, not a roaming selector.
#[derive(Clone)]
pub struct HomeUdpEndpoint {
    pub(super) control: Arc<AttemptControl>,
    pub(super) stack: SmoltcpHandle,
    pub(super) ports: PortAttempt,
    pub(super) tcp: TcpPorts,
    pub(super) namespace: Namespace,
}

impl HomeUdpEndpoint {
    /// Pin the exact attached attempt and descriptor epoch for this classified input.
    pub fn pin(&self, capture: &RelayCapture, resolver: IpAddr) -> Option<HomeUdpLease> {
        if self.namespace.resolver != resolver {
            return None;
        }
        let context = self.control.capability().socket_context()?;
        if !capture.sink()?.same_sink(context.sink()) {
            return None;
        }
        Some(HomeUdpLease {
            endpoint: self.clone(),
            context,
        })
    }
}

/// Irreversible lease for a particular Home DNS attempt and capture sink.
pub struct HomeUdpLease {
    endpoint: HomeUdpEndpoint,
    context: RelaySocketContext,
}

impl HomeUdpLease {
    /// Connect only to this lease's resolver on this same carrier.
    pub async fn connect_tcp(
        &self,
        buffers: &dyn RelayBufferAllocator,
    ) -> io::Result<SmoltcpTcpStream> {
        let port = self
            .context
            .with_current(|| {
                self.endpoint
                    .tcp
                    .reserve(self.endpoint.namespace, Instant::now())
            })
            .map_err(|_| io::ErrorKind::BrokenPipe)?
            .ok_or(io::ErrorKind::WouldBlock)?;
        self.endpoint.stack.home_tcp_connect(port, buffers).await
    }

    /// Resolver bound to this lease, never a newly selected path.
    pub fn peer(&self) -> SocketAddr {
        SocketAddr::new(self.endpoint.namespace.resolver, 53)
    }

    /// Unfragmented UDP payload budget of this exact attempt and resolver family.
    pub fn udp_payload_limit(&self) -> u16 {
        self.endpoint
            .stack
            .udp_payload_limit(self.endpoint.namespace.resolver)
    }

    /// Final emission must use this context rather than pinning a fresh sink.
    pub fn context(&self) -> &RelaySocketContext {
        &self.context
    }

    /// Wake on exact attempt retirement even while the resolver is silent.
    pub async fn cancelled(&self) {
        self.endpoint.control.cancelled().await;
    }

    /// A single bounded datagram exchange. The private tuple remains owned until
    /// success or cancellation; queued stack output must still pass ownership checks.
    pub async fn exchange(
        &self,
        bytes: Vec<u8>,
        buffers: &dyn RelayBufferAllocator,
    ) -> io::Result<SmoltcpUdpReply> {
        let namespace = self.endpoint.namespace;
        let port = self
            .context
            .with_current(|| self.endpoint.ports.reserve(namespace, Instant::now()))
            .map_err(|_| io::ErrorKind::BrokenPipe)?
            .ok_or(io::ErrorKind::WouldBlock)?;
        self.endpoint
            .stack
            .udp_exchange(
                SocketAddr::new(namespace.assigned, port.source_port()),
                SocketAddr::new(namespace.resolver, 53),
                bytes,
                buffers,
            )
            .await
    }
}
