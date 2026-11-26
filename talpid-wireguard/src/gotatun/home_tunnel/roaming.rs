//! Home exclusively owns blocking preparation and GotaTun setup/teardown.
use std::{
    io,
    net::SocketAddr,
    sync::{Arc, Mutex, Weak},
};

use ipnetwork::IpNetwork;
use talpid_tunnel::packet_attachment::{AttachmentBroker, AttemptControl, CaptureReceipt};
use talpid_types::{
    home_network::HomeNetwork,
    net::wireguard::{PeerConfig, PresharedKey, PrivateKey, PublicKey},
    relay_flow::{RelayAttempt, RelaySources},
};
use tokio::sync::watch;

pub(in crate::gotatun) use self::udp::Platform;
use self::udp::{PreparedUdp, prepare};
use super::{HomeDevice, HomeDeviceConfig, StartError};

#[cfg(target_os = "android")]
mod android;
mod udp;

/// Runtime Home settings and secret material, before selecting a network.
pub struct HomeRoamingConfig {
    /// A DNS name or an IP literal, without brackets or the port.
    pub endpoint_host: String,
    /// WireGuard peer UDP port.
    pub endpoint_port: u16,
    /// Home interface private key.
    pub private_key: PrivateKey,
    /// Remote Home peer's public key.
    pub public_key: PublicKey,
    /// Optional WireGuard preshared key.
    pub psk: Option<PresharedKey>,
    /// WireGuard AllowedIPs, independent of capture routes.
    pub allowed_ips: Vec<IpNetwork>,
    /// Persistent keepalive in seconds; absent or zero keeps it off.
    pub keepalive: Option<u16>,
    /// Home-assigned addresses used inside the tunnel.
    pub assigned: RelaySources,
    /// Effective Home transmit MTU.
    pub mtu: u16,
}

impl HomeRoamingConfig {
    fn resolved(&self, endpoint: SocketAddr) -> HomeDeviceConfig {
        HomeDeviceConfig {
            private_key: self.private_key.clone(),
            peer: PeerConfig {
                public_key: self.public_key.clone(),
                psk: self.psk.clone(),
                allowed_ips: self.allowed_ips.clone(),
                endpoint,
                constant_packet_size: false,
            },
            keepalive: self.keepalive,
            assigned: self.assigned,
            mtu: self.mtu,
        }
    }
}

/// The independently joined Home carrier owner. Dropping closes authority;
/// callers should use [`Self::stop`] to wait for all owned work to finish.
pub struct HomeRoaming {
    owner: Arc<Owner>,
    stop: watch::Sender<bool>,
    attempt: watch::Receiver<Option<RelayAttempt>>,
    worker: Option<tokio::task::JoinHandle<()>>,
}

impl HomeRoaming {
    /// Start Home using the service's existing non-VPN Internet selection.
    /// The caller supplies capture admission, not an Android network selector.
    #[cfg(target_os = "android")]
    pub fn spawn_android(
        broker: AttachmentBroker,
        receipt: CaptureReceipt,
        config: HomeRoamingConfig,
        platform: talpid_tunnel::tun_provider::local_network::LocalNetworkPlatform,
    ) -> Self {
        let selected = platform.home_network();
        Self::spawn(broker, receipt, config, selected, platform)
    }

    pub(in crate::gotatun) fn spawn(
        broker: AttachmentBroker,
        receipt: CaptureReceipt,
        config: HomeRoamingConfig,
        network: watch::Receiver<Option<Arc<HomeNetwork>>>,
        platform: impl Platform,
    ) -> Self {
        let owner = Arc::new(Owner::default());
        let (stop, stopping) = watch::channel(false);
        let (publish, attempt) = watch::channel(None);
        let worker = Worker {
            broker,
            receipt,
            config,
            network,
            platform: Arc::new(platform),
            owner: owner.clone(),
            stopping,
            publish,
        };
        Self {
            owner,
            stop,
            attempt,
            worker: Some(tokio::spawn(worker.run())),
        }
    }

    /// Current packet attachment capability, not proof of a handshake.
    pub fn attempt(&self) -> Option<RelayAttempt> {
        self.attempt
            .borrow()
            .as_ref()
            .filter(|a| a.current())
            .cloned()
    }

    #[cfg(test)]
    pub(in crate::gotatun) fn changes(&self) -> watch::Receiver<Option<RelayAttempt>> {
        self.attempt.clone()
    }

    fn revoke(&self) {
        self.owner.close();
        self.stop.send_replace(true);
    }

    /// Retire immediately and join setup, any blocking platform work and the device.
    pub async fn stop(mut self) -> Result<(), tokio::task::JoinError> {
        self.revoke();
        self.worker.take().expect("Home worker").await
    }
}

impl Drop for HomeRoaming {
    fn drop(&mut self) {
        self.revoke();
    }
}

#[derive(Default)]
struct Owner(Mutex<OwnerState>);

#[derive(Default)]
struct OwnerState {
    closed: bool,
    attempt: Weak<AttemptControl>,
}

impl Owner {
    fn install(&self, attempt: &Arc<AttemptControl>) -> bool {
        let mut state = self.0.lock().expect("Home owner");
        if state.closed {
            return false;
        }
        state.attempt = Arc::downgrade(attempt);
        true
    }

    fn close(&self) {
        let mut state = self.0.lock().expect("Home owner");
        state.closed = true;
        if let Some(attempt) = state.attempt.upgrade() {
            attempt.detach();
        }
    }
}

pub(super) struct SetupAuthority<'a> {
    pub(super) network: &'a HomeNetwork,
    owner: &'a Owner,
}

impl SetupAuthority<'_> {
    pub(super) fn bind(
        &self,
        attempt: &Arc<AttemptControl>,
    ) -> Result<Arc<dyn Fn() + Send + Sync>, StartError> {
        let weak = Arc::downgrade(attempt);
        let retire: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
            if let Some(attempt) = weak.upgrade() {
                attempt.detach();
            }
        });
        if !self.owner.install(attempt) || !self.network.bind_attempt(&retire) || !attempt.live() {
            return Err(StartError::Retired);
        }
        Ok(retire)
    }
}

struct Worker<P> {
    broker: AttachmentBroker,
    receipt: CaptureReceipt,
    config: HomeRoamingConfig,
    network: watch::Receiver<Option<Arc<HomeNetwork>>>,
    platform: Arc<P>,
    owner: Arc<Owner>,
    stopping: watch::Receiver<bool>,
    publish: watch::Sender<Option<RelayAttempt>>,
}

impl<P: Platform> Worker<P> {
    async fn run(mut self) {
        while !*self.stopping.borrow() {
            let selected = self.network.borrow_and_update().clone();
            let mut device = match selected {
                Some(network) => self.build(network).await,
                None => None,
            };
            self.publish
                .send_replace(device.as_ref().map(HomeDevice::attempt));
            let next = tokio::select! {
                biased;
                _ = self.stopping.changed() => Some(false),
                change = self.network.changed() => Some(change.is_ok()),
                _ = wait_for_device(&mut device) => None,
            };
            if let Some(device) = device {
                device.stop().await;
            }
            self.publish.send_replace(None);
            let changed = match next {
                Some(changed) => changed,
                // A failed device cannot reenter on the same selection.
                None => tokio::select! {
                    biased;
                    _ = self.stopping.changed() => false,
                    change = self.network.changed() => change.is_ok(),
                },
            };
            if !changed {
                break;
            }
        }
    }

    async fn build(&self, network: Arc<HomeNetwork>) -> Option<HomeDevice<PreparedUdp>> {
        let platform = self.platform.clone();
        let host = self.config.endpoint_host.clone();
        let port = self.config.endpoint_port;
        let request = network.clone();
        // Retain and join this handle even after network loss or shutdown. The
        // blocked Android resolver cannot hold the native event or broker lock.
        let prepared =
            tokio::task::spawn_blocking(move || prepare(&*platform, &request, &host, port))
                .await
                .ok()?
                .ok()?;
        if *self.stopping.borrow() || network.with_current(|| ()).is_none() {
            return None;
        }
        let socket = tokio::net::UdpSocket::from_std(prepared.socket).ok()?;
        HomeDevice::start_inner(
            &self.broker,
            &self.receipt,
            self.config.resolved(prepared.endpoint),
            Some(SetupAuthority {
                network: &network,
                owner: &self.owner,
            }),
            |attempt| PreparedUdp::new(socket, attempt),
        )
        .await
        .ok()
    }
}

async fn wait_for_device(device: &mut Option<HomeDevice<PreparedUdp>>) {
    match device {
        Some(device) => device.device.wait().await,
        None => std::future::pending().await,
    }
}

fn retired() -> io::Error {
    io::ErrorKind::BrokenPipe.into()
}
