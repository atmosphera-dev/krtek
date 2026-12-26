//! The independent Home carrier. It owns a broker target, not a TUN descriptor.

use std::{
    io,
    sync::{Arc, Mutex},
    time::Instant,
};

use gotatun::{
    device::{Device, DeviceBuilder, Peer},
    noise::TimerParams,
    packet::{Ip, Packet, PacketBufPool},
    tun::{IpRecv, IpSend, MtuWatcher},
    udp::UdpTransportFactory,
    x25519::{PublicKey, StaticSecret},
};
use talpid_netstack::{
    address_translation::{Direction, TargetConfig, TargetPacketPath},
    home_tcp_ports::TcpPorts,
    home_udp_packet::{
        HomeUdpInput, allow_private_dns_outbound, rewrite_dns_app_outbound, rewrite_dns_inbound,
    },
    home_udp_ports::{Namespace, PortAttempt},
    smoltcp_network::{self, SmoltcpIpRecv, SmoltcpIpSend, SmoltcpNetworkGuard},
};
#[cfg(test)]
use talpid_tunnel::packet_attachment::CaptureReceipt;
use talpid_tunnel::packet_attachment::{
    AttachmentBroker, AttachmentError, AttemptControl, MullvadCarrierAdmission, TransportPair,
    TransportReceive, TransportSend,
};
use talpid_types::{
    home_network::HomeNetwork,
    net::wireguard::PeerConfig,
    relay_flow::{RelayAttempt, RelayBufferAllocator, RelayFlowError, RelayPacket},
};
use zerocopy::IntoBytes;

pub use super::home_carrier::HomeDeviceConfig;
use super::{SourceFilter, home_carrier::home_peer};

mod dns_udp;
mod roaming;
pub use dns_udp::{HomeUdpConfig, HomeUdpEndpoint, HomeUdpLease};
#[cfg(test)]
pub(super) use roaming::Platform;
pub use roaming::{Amnezia, HomeCarrierStatus, HomeRoaming, HomeRoamingConfig};

/// Failure to attach or start the Home device.
#[derive(Debug, thiserror::Error)]
pub enum StartError {
    /// The broker rejected this target acquisition or activation.
    #[error("Home capture admission failed: {0}")]
    Attachment(#[source] AttachmentError),
    /// The target's address translation could not be initialized.
    #[error("Home packet path setup failed")]
    PacketPath,
    /// GotaTun could not start with the supplied configuration and transport.
    #[error("Home WireGuard device setup failed")]
    Device(#[source] gotatun::device::Error),
    /// The selected network or owning attempt was retired during setup.
    #[error("Home network retired during setup")]
    Retired,
}

/// A second GotaTun device attached to the Home target of an existing capture.
pub struct HomeDevice<Udp: UdpTransportFactory> {
    // Drop revokes this exact target before the device's fallback shutdown.
    control: DetachOnDrop,
    _retire: Option<Arc<dyn Fn() + Send + Sync>>,
    device: Device<(Udp, HomeSend, SourceFilter<HomeReceive>)>,
    dns: Option<HomeUdpEndpoint>,
    stack: Option<SmoltcpNetworkGuard>,
    server: Server,
}

/// What the engine needs to begin anew with the same server.
struct Server {
    peer: PeerConfig,
    timer_params: Option<TimerParams>,
}

struct HomeTransport {
    control: DetachOnDrop,
    receive: TransportReceive,
    send: TransportSend,
}

impl From<TransportPair> for HomeTransport {
    fn from(pair: TransportPair) -> Self {
        Self {
            control: DetachOnDrop(Arc::new(pair.control)),
            receive: pair.receive,
            send: pair.send,
        }
    }
}

enum Activation<'a> {
    Home(&'a HomeNetwork),
    Mullvad(&'a MullvadCarrierAdmission),
    #[cfg(test)]
    Fixture(&'a CaptureReceipt),
}

impl Activation<'_> {
    fn bind(&self, control: &Arc<AttemptControl>) -> Result<Option<Arc<Retire>>, StartError> {
        match self {
            Self::Home(network) => {
                let weak = Arc::downgrade(control);
                let retire: Arc<Retire> = Arc::new(move || {
                    if let Some(control) = weak.upgrade() {
                        control.detach();
                    }
                });
                if !network.bind_attempt(&retire) || !control.live() {
                    return Err(StartError::Retired);
                }
                Ok(Some(retire))
            }
            Self::Mullvad(admission) if admission.bind_home(control) => Ok(None),
            Self::Mullvad(_) => Err(StartError::Retired),
            #[cfg(test)]
            Self::Fixture(_) => Ok(None),
        }
    }

    fn activate(self, control: &AttemptControl) -> Result<(), StartError> {
        match self {
            Self::Home(network) => network
                .with_current(|| control.activate())
                .ok_or(StartError::Retired)?,
            Self::Mullvad(_) => control.activate(),
            #[cfg(test)]
            Self::Fixture(receipt) => control.activate_with_receipt(receipt),
        }
        .map_err(StartError::Attachment)
    }
}

type Retire = dyn Fn() + Send + Sync;

impl<Udp: UdpTransportFactory> HomeDevice<Udp> {
    /// Start on the existing capture receipt. The required UDP factory owns physical
    /// preparation; this layer never creates an alternate, unprepared transport.
    #[cfg(test)]
    pub async fn start(
        broker: &AttachmentBroker,
        receipt: &CaptureReceipt,
        config: HomeDeviceConfig,
        udp: Udp,
    ) -> Result<Self, StartError> {
        let transport = broker
            .acquire_target(
                receipt,
                talpid_types::relay_flow::RelayTargetId::HOME,
                config.assigned,
                config.mtu,
            )
            .map_err(StartError::Attachment)?;
        Self::start_inner(
            broker,
            transport.into(),
            config,
            Activation::Fixture(receipt),
            None,
            |_| udp,
        )
        .await
    }

    async fn start_inner(
        broker: &AttachmentBroker,
        transport: HomeTransport,
        config: HomeDeviceConfig,
        activation: Activation<'_>,
        dns_config: Option<&HomeUdpConfig>,
        udp: impl FnOnce(Arc<AttemptControl>) -> Udp,
    ) -> Result<Self, StartError> {
        let HomeDeviceConfig {
            private_key,
            peer,
            keepalive,
            assigned,
            mtu,
            timer_params,
        } = config;
        let HomeTransport {
            control: detach,
            receive,
            send,
        } = transport;
        let control = &detach.0;
        let retire = activation.bind(control)?;
        let attempt = control.capability();
        let buffers = broker.application_buffers();
        let path = TargetPacketPath::new(
            TargetConfig {
                target_id: attempt.target().get(),
                fixed: attempt.identity().sources,
                assigned,
                mtu,
            },
            attempt.clone(),
            buffers.clone(),
        )
        .map_err(|_| StartError::PacketPath)?;
        let path = Arc::new(Mutex::new(path));
        let ports = dns_config.map(|dns| dns.ports.attempt(dns.resolver, Instant::now()));
        let tcp = dns_config.map(|dns| dns.tcp.attempt(dns.resolver, Instant::now()));
        let namespace = dns_config.and_then(|dns| {
            let resolver = dns.resolver?;
            let assigned = if resolver.is_ipv4() {
                assigned.ipv4?.into()
            } else {
                assigned.ipv6?.into()
            };
            Some(Namespace { assigned, resolver })
        });
        let mut stack = None;
        let (mut dns, mut private_recv, mut private_send) = (None, None, None);
        if let (Some(namespace), Some(ports), Some(tcp)) = (namespace, ports.as_ref(), tcp.as_ref())
        {
            match smoltcp_network::home_dns_network(assigned, mtu, &*broker.control_buffers()) {
                Ok((handle, recv, send, guard)) => {
                    dns = Some(HomeUdpEndpoint {
                        control: control.clone(),
                        stack: handle,
                        ports: ports.clone(),
                        tcp: tcp.clone(),
                        namespace,
                    });
                    private_recv = Some(recv);
                    private_send = Some(send);
                    stack = Some(guard);
                }
                Err(_) => log::warn!("Home DNS stack storage unavailable"),
            }
        }
        let server = Server { peer, timer_params };
        let device = DeviceBuilder::new()
            .with_private_key(StaticSecret::from(private_key.to_bytes()))
            .with_peer(server.with_keepalive(keepalive))
            .with_udp(udp(control.clone()))
            .with_ip_pair(
                HomeSend {
                    transport: send,
                    path: path.clone(),
                    attempt: attempt.clone(),
                    ports: ports.clone(),
                    tcp: tcp.clone(),
                    private: private_send,
                    mtu,
                },
                SourceFilter::new(
                    HomeReceive {
                        transport: receive,
                        path,
                        buffers,
                        mtu,
                        attempt,
                        control: control.clone(),
                        ports,
                        tcp,
                        private: private_recv,
                    },
                    assigned.ipv4,
                    assigned.ipv6,
                ),
            )
            .build()
            .await;
        let device = match device {
            Ok(device) => device,
            Err(error) => {
                control.detach();
                stop_stack(&mut stack).await;
                return Err(StartError::Device(error));
            }
        };
        if let Err(error) = activation.activate(control) {
            control.detach();
            device.stop().await;
            stop_stack(&mut stack).await;
            return Err(error);
        }
        Ok(Self {
            control: detach,
            _retire: retire,
            device,
            dns,
            stack,
            server,
        })
    }

    /// Begin anew with the server. With a keepalive the engine asks it for a handshake now,
    /// without one only when an app sends something.
    async fn restart_server(&self, keepalive: Option<u16>) {
        let key = PublicKey::from(*self.server.peer.public_key.as_bytes());
        let restarted = self
            .device
            .write(async |device| {
                device.remove_peer(&key).await;
                device.add_peer(self.server.with_keepalive(keepalive))
            })
            .await;
        if !restarted.unwrap_or(false) {
            log::warn!("The WireGuard server could not be asked again");
        }
    }

    async fn set_keepalive(&self, keepalive: Option<u16>) {
        let key = PublicKey::from(*self.server.peer.public_key.as_bytes());
        let changed = self
            .device
            .write(async |device| {
                device
                    .modify_peer(&key, |server| server.set_keepalive(keepalive))
                    .await
            })
            .await;
        if !changed.unwrap_or(false) {
            log::warn!("The WireGuard tunnel keeps sending keepalives");
        }
    }

    /// Return the capability for this exact attachment attempt.
    pub fn attempt(&self) -> RelayAttempt {
        self.control.0.capability()
    }

    fn dns(&self) -> Option<HomeUdpEndpoint> {
        self.dns.clone()
    }

    /// Carrier activation admits packets; only an authenticated handshake establishes connectivity.
    #[cfg(test)]
    pub async fn has_handshake(&self) -> bool {
        super::home_carrier::handshake_age(&self.device)
            .await
            .is_some()
            && self.control.0.current()
    }

    /// Detach this attempt without waiting for the device tasks to stop.
    pub fn revoke(&self) {
        self.control.0.detach();
    }

    /// Revoke this attempt, then stop and join its device tasks.
    pub async fn stop(mut self) {
        self.revoke();
        self.device.stop().await;
        stop_stack(&mut self.stack).await;
    }
}

async fn stop_stack(stack: &mut Option<SmoltcpNetworkGuard>) {
    if let Some(stack) = stack {
        stack.stop().await;
    }
}

impl Server {
    fn with_keepalive(&self, keepalive: Option<u16>) -> Peer {
        home_peer(&self.peer, keepalive, self.timer_params.clone())
    }
}

struct DetachOnDrop(Arc<AttemptControl>);

impl Drop for DetachOnDrop {
    fn drop(&mut self) {
        self.0.detach();
    }
}

type PacketPath = Arc<Mutex<TargetPacketPath>>;

struct HomeSend {
    transport: TransportSend,
    path: PacketPath,
    attempt: RelayAttempt,
    ports: Option<PortAttempt>,
    tcp: Option<TcpPorts>,
    private: Option<SmoltcpIpSend>,
    mtu: u16,
}

impl IpSend for HomeSend {
    async fn send(&mut self, packet: Packet<Ip>) -> io::Result<()> {
        self.transport
            .ready()
            .await
            .map_err(|err| io::Error::new(io::ErrorKind::BrokenPipe, err))?;
        let mut bytes = packet.into_bytes();
        if let Some(ports) = &self.ports {
            match rewrite_dns_inbound(ports, self.tcp.as_ref(), &mut bytes, Instant::now()) {
                HomeUdpInput::Drop => return Ok(()),
                HomeUdpInput::Private => {
                    if let Some(stack) = &self.private
                        && bytes.len() <= usize::from(self.mtu)
                        && let Ok(packet) = bytes.try_into_ip()
                    {
                        let _ = self.attempt.with_current(|| stack.try_send_packet(packet));
                    }
                    return Ok(());
                }
                HomeUdpInput::App => {}
            }
        }
        let result = self
            .path
            .lock()
            .expect("Home packet path")
            .process(&bytes, Direction::Inbound);
        match result {
            Ok(packet) => {
                drop(bytes);
                self.transport
                    .send_packet(packet)
                    .await
                    .map_err(|err| io::Error::new(io::ErrorKind::BrokenPipe, err))
            }
            // Suspension can race translation after readiness; discard this
            // packet rather than ending the owner's I/O on a recoverable handover.
            Err(_) => Ok(()),
        }
    }
}

struct HomeReceive {
    transport: TransportReceive,
    path: PacketPath,
    buffers: Arc<dyn RelayBufferAllocator>,
    mtu: u16,
    attempt: RelayAttempt,
    control: Arc<AttemptControl>,
    ports: Option<PortAttempt>,
    tcp: Option<TcpPorts>,
    private: Option<SmoltcpIpRecv>,
}

enum Outbound {
    App(RelayPacket),
    Private(Packet<Ip>),
}

impl IpRecv for HomeReceive {
    async fn recv<'a>(
        &'a mut self,
        _: &mut PacketBufPool,
    ) -> io::Result<impl Iterator<Item = Packet<Ip>> + Send + 'a> {
        loop {
            // Revocation ends this packet source. GotaTun treats BrokenPipe as
            // terminal; retryable errors would spin on the same detached attempt.
            let next = tokio::select! {
                _ = self.control.cancelled() => return Err(io::ErrorKind::BrokenPipe.into()),
                result = self.transport.recv() => Outbound::App(result.map_err(io::Error::other)?),
                result = async {
                    match &mut self.private {
                        Some(stack) => stack.recv_packet().await,
                        None => std::future::pending().await,
                    }
                } => Outbound::Private(result?),
            };
            let packet = match next {
                Outbound::App(packet) => packet,
                Outbound::Private(packet) => {
                    let allowed = self.attempt.with_current(|| {
                        self.ports.as_ref().is_some_and(|ports| {
                            allow_private_dns_outbound(
                                ports,
                                self.tcp.as_ref(),
                                packet.as_bytes(),
                                Instant::now(),
                            )
                        })
                    });
                    if allowed == Ok(true) {
                        return Ok(std::iter::once(packet));
                    }
                    tokio::task::yield_now().await;
                    continue;
                }
            };
            let result = self
                .path
                .lock()
                .expect("Home packet path")
                .process_owned(packet, Direction::Outbound);
            let result = result.ok().and_then(|packet| {
                let packet = match &self.ports {
                    Some(ports) => packet
                        .try_rewrite(&self.attempt, &*self.buffers, |bytes| {
                            rewrite_dns_app_outbound(
                                ports,
                                self.tcp.as_ref(),
                                bytes,
                                Instant::now(),
                            )
                            .then_some(())
                            .ok_or(RelayFlowError::Invalid)
                        })
                        .ok()?,
                    None => packet,
                };
                talpid_netstack::raw_packet::handoff(packet, self.buffers.as_ref(), |packet| packet)
                    .ok()
            });
            if let Some(packet) = result {
                return Ok(std::iter::once(packet));
            }
            tokio::task::yield_now().await;
        }
    }

    fn mtu(&self) -> MtuWatcher {
        MtuWatcher::new(self.mtu)
    }
}
