//! The independent Home carrier. It owns a broker target, not a TUN descriptor.

use std::{
    io,
    sync::{Arc, Mutex},
};

use gotatun::{
    device::{Device, DeviceBuilder},
    packet::{Ip, Packet, PacketBufPool},
    tun::{IpRecv, IpSend, MtuWatcher},
    udp::UdpTransportFactory,
    x25519::StaticSecret,
};
use talpid_netstack::address_translation::{Direction, TargetConfig, TargetPacketPath};
use talpid_tunnel::packet_attachment::{
    AttachmentBroker, AttachmentError, AttemptControl, CaptureReceipt, TransportPair,
    TransportReceive, TransportSend,
};
use talpid_types::{
    net::wireguard::{PeerConfig, PrivateKey},
    relay_flow::{RelayAttempt, RelayBufferAllocator, RelaySources, RelayTargetId},
};

use super::{SourceFilter, to_gotatun_peer};

mod roaming;
#[cfg(test)]
pub(super) use roaming::Platform;
pub use roaming::{HomeRoaming, HomeRoamingConfig};

/// Runtime configuration after resolving the endpoint on the selected physical network.
pub struct HomeDeviceConfig {
    /// Private key of the local Home WireGuard interface.
    pub private_key: PrivateKey,
    /// Home peer and its resolved UDP endpoint and AllowedIPs.
    pub peer: PeerConfig,
    /// Persistent keepalive interval in seconds; `None` and zero disable it.
    pub keepalive: Option<u16>,
    /// Home-assigned source addresses used inside WireGuard.
    pub assigned: RelaySources,
    /// Home interface MTU, independent of the shared capture MTU.
    pub mtu: u16,
}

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
}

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
        Self::start_inner(broker, receipt, config, None, |_| udp).await
    }

    async fn start_inner(
        broker: &AttachmentBroker,
        receipt: &CaptureReceipt,
        config: HomeDeviceConfig,
        authority: Option<roaming::SetupAuthority<'_>>,
        udp: impl FnOnce(Arc<AttemptControl>) -> Udp,
    ) -> Result<Self, StartError> {
        let HomeDeviceConfig {
            private_key,
            peer,
            keepalive,
            assigned,
            mtu,
        } = config;
        let TransportPair {
            control,
            receive,
            send,
        } = broker
            .acquire_target(receipt, RelayTargetId::HOME, assigned, mtu)
            .map_err(StartError::Attachment)?;
        let control = Arc::new(control);
        let retire = authority
            .as_ref()
            .map(|authority| authority.bind(&control))
            .transpose()?;
        let detach = DetachOnDrop(control.clone());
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
        let mut peer = to_gotatun_peer(&peer, None);
        peer.keepalive = keepalive.filter(|seconds| *seconds != 0);
        let device = DeviceBuilder::new()
            .with_private_key(StaticSecret::from(private_key.to_bytes()))
            .with_peer(peer)
            .with_udp(udp(control.clone()))
            .with_ip_pair(
                HomeSend {
                    transport: send,
                    path: path.clone(),
                },
                SourceFilter::new(
                    HomeReceive {
                        transport: receive,
                        path,
                        buffers,
                        mtu,
                    },
                    assigned.ipv4,
                    assigned.ipv6,
                ),
            )
            .build()
            .await
            .map_err(StartError::Device)?;
        let activate = || {
            control
                .activate_with_receipt(receipt)
                .map_err(StartError::Attachment)
        };
        let activation = if let Some(authority) = authority {
            authority
                .network
                .with_current(activate)
                .unwrap_or(Err(StartError::Retired))
        } else {
            activate()
        };
        if let Err(error) = activation {
            control.detach();
            device.stop().await;
            return Err(error);
        }
        Ok(Self {
            control: detach,
            _retire: retire,
            device,
        })
    }

    /// Return the capability for this exact attachment attempt.
    pub fn attempt(&self) -> RelayAttempt {
        self.control.0.capability()
    }

    /// Carrier activation admits packets; only an authenticated handshake establishes connectivity.
    pub async fn has_handshake(&self) -> bool {
        self.device
            .read(async |device| device.peers().await)
            .await
            .iter()
            .any(|peer| peer.stats.last_handshake.is_some())
            && self.control.0.current()
    }

    /// Detach this attempt without waiting for the device tasks to stop.
    pub fn revoke(&self) {
        self.control.0.detach();
    }

    /// Revoke this attempt, then stop and join its device tasks.
    pub async fn stop(self) {
        self.revoke();
        self.device.stop().await;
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
}

impl IpSend for HomeSend {
    async fn send(&mut self, packet: Packet<Ip>) -> io::Result<()> {
        self.transport
            .ready()
            .await
            .map_err(|err| io::Error::new(io::ErrorKind::BrokenPipe, err))?;
        let bytes = packet.into_bytes();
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
}

impl IpRecv for HomeReceive {
    async fn recv<'a>(
        &'a mut self,
        _: &mut PacketBufPool,
    ) -> io::Result<impl Iterator<Item = Packet<Ip>> + Send + 'a> {
        loop {
            // Revocation ends this packet source. GotaTun treats BrokenPipe as
            // terminal; retryable errors would spin on the same detached attempt.
            let packet = self
                .transport
                .recv()
                .await
                .map_err(|err| io::Error::new(io::ErrorKind::BrokenPipe, err))?;
            let result = self
                .path
                .lock()
                .expect("Home packet path")
                .process_owned(packet, Direction::Outbound);
            let result = result.ok().and_then(|packet| {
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
