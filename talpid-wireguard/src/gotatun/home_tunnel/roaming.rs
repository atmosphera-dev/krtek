//! Home exclusively owns blocking preparation and GotaTun setup/teardown.
use std::{
    io,
    net::SocketAddr,
    sync::{Arc, Mutex, Weak},
    time::{Duration, Instant, SystemTime},
};

use ipnetwork::IpNetwork;
use talpid_tunnel::packet_attachment::{AttachmentBroker, AttemptControl, HomeCaptureAdmission};
use talpid_types::{
    home_network::HomeNetwork,
    net::wireguard::{PeerConfig, PresharedKey, PrivateKey, PublicKey},
    relay_flow::{RelayAttempt, RelaySources},
};
use tokio::sync::{Notify, watch};

pub(in crate::gotatun) use self::udp::Platform;
use self::udp::{PreparedUdp, prepare};
use super::{
    Activation, HomeDevice, HomeDeviceConfig, HomeTransport, HomeUdpConfig, HomeUdpEndpoint,
};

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
    attached: watch::Receiver<Option<Attached>>,
    observation: watch::Receiver<Option<Observation>>,
    worker: Option<tokio::task::JoinHandle<()>>,
}

/// Observational only; attachment and packet admission are independent.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HomeCarrierStatus {
    /// No authenticated handshake for the current inputs.
    Connecting,
    /// Last authenticated handshake for the current attempt, in Unix seconds.
    Connected(i64),
    /// Setup failed or the device stopped unexpectedly on the current inputs.
    Failed,
}

struct Observation {
    capture: watch::Receiver<Option<HomeCaptureAdmission>>,
    network: watch::Receiver<Option<Arc<HomeNetwork>>>,
    state: CarrierObservation,
}

enum CarrierObservation {
    Connected(RelayAttempt, i64),
    Failed,
}

impl Observation {
    fn current(&self) -> bool {
        matches!(self.capture.has_changed(), Ok(false))
            && matches!(self.network.has_changed(), Ok(false))
    }
}

pub(in crate::gotatun) struct Attached {
    pub(in crate::gotatun) attempt: RelayAttempt,
    dns: Option<HomeUdpEndpoint>,
}

impl HomeRoaming {
    /// Start Home using the service's existing non-VPN Internet selection.
    /// The caller supplies a validated, enabled policy. The owner independently
    /// waits for the exact bound capture and physical-network selection.
    #[cfg(target_os = "android")]
    pub fn spawn_android(
        broker: AttachmentBroker,
        config: HomeRoamingConfig,
        platform: talpid_tunnel::tun_provider::local_network::LocalNetworkPlatform,
        dns: HomeUdpConfig,
        status_changed: Arc<Notify>,
    ) -> Self {
        let selected = platform.home_network();
        Self::spawn_inner(
            broker,
            config,
            selected,
            platform,
            Some(dns),
            status_changed,
        )
    }

    #[cfg(test)]
    pub(in crate::gotatun) fn spawn(
        broker: AttachmentBroker,
        config: HomeRoamingConfig,
        network: watch::Receiver<Option<Arc<HomeNetwork>>>,
        platform: impl Platform,
    ) -> Self {
        Self::spawn_inner(broker, config, network, platform, None, Arc::default())
    }

    fn spawn_inner(
        broker: AttachmentBroker,
        config: HomeRoamingConfig,
        network: watch::Receiver<Option<Arc<HomeNetwork>>>,
        platform: impl Platform,
        dns: Option<HomeUdpConfig>,
        status_changed: Arc<Notify>,
    ) -> Self {
        let owner = Arc::new(Owner::default());
        let (stop, stopping) = watch::channel(false);
        let (publish, attempt) = watch::channel(None);
        let (observe, observation) = watch::channel(None);
        let worker = Worker {
            capture: broker.home_admission_changes(),
            broker,
            config,
            network,
            platform: Arc::new(platform),
            owner: owner.clone(),
            stopping,
            publish,
            observe,
            status_changed,
            dns,
        };
        Self {
            owner,
            stop,
            attached: attempt,
            observation,
            worker: Some(tokio::spawn(worker.run())),
        }
    }

    /// A retired attempt or superseded input cannot project a handshake or error.
    pub fn status(&self) -> HomeCarrierStatus {
        if *self.stop.borrow() {
            return HomeCarrierStatus::Connecting;
        }
        match self
            .observation
            .borrow()
            .as_ref()
            .filter(|sample| sample.current())
        {
            Some(Observation {
                state: CarrierObservation::Connected(attempt, seconds),
                ..
            }) if attempt.current() => HomeCarrierStatus::Connected(*seconds),
            Some(Observation {
                state: CarrierObservation::Failed,
                ..
            }) => HomeCarrierStatus::Failed,
            _ => HomeCarrierStatus::Connecting,
        }
    }

    /// Current packet attachment capability, not proof of a handshake.
    pub fn attempt(&self) -> Option<RelayAttempt> {
        self.attached
            .borrow()
            .as_ref()
            .filter(|attached| attached.attempt.current())
            .map(|attached| attached.attempt.clone())
    }

    /// DNS endpoint from the same publication as the exact attachment attempt.
    pub fn dns(&self) -> Option<HomeUdpEndpoint> {
        self.attached
            .borrow()
            .as_ref()
            .and_then(|attached| attached.dns.clone())
    }

    #[cfg(test)]
    pub(in crate::gotatun) fn changes(&self) -> watch::Receiver<Option<Attached>> {
        self.attached.clone()
    }

    /// Permanently retire this policy's attempt before any asynchronous join.
    pub fn revoke(&self) {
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
    fn acquire(
        &self,
        broker: &AttachmentBroker,
        admission: HomeCaptureAdmission,
        config: &HomeRoamingConfig,
    ) -> Option<HomeTransport> {
        let mut state = self.0.lock().expect("Home owner");
        if state.closed {
            return None;
        }
        let transport = HomeTransport::from(
            broker
                .acquire_home(admission, config.assigned, config.mtu)
                .ok()?,
        );
        state.attempt = Arc::downgrade(&transport.control.0);
        Some(transport)
    }

    fn close(&self) {
        let mut state = self.0.lock().expect("Home owner");
        state.closed = true;
        if let Some(attempt) = state.attempt.upgrade() {
            attempt.detach();
        }
    }
}

struct Worker<P> {
    broker: AttachmentBroker,
    capture: watch::Receiver<Option<HomeCaptureAdmission>>,
    config: HomeRoamingConfig,
    network: watch::Receiver<Option<Arc<HomeNetwork>>>,
    platform: Arc<P>,
    owner: Arc<Owner>,
    stopping: watch::Receiver<bool>,
    publish: watch::Sender<Option<Attached>>,
    observe: watch::Sender<Option<Observation>>,
    status_changed: Arc<Notify>,
    dns: Option<HomeUdpConfig>,
}

impl<P: Platform> Worker<P> {
    fn publish_observation(&self, state: Option<CarrierObservation>) {
        self.observe.send_replace(state.map(|state| Observation {
            capture: self.capture.clone(),
            network: self.network.clone(),
            state,
        }));
        self.status_changed.notify_one();
    }

    async fn run(mut self) {
        while !*self.stopping.borrow() {
            let admission = self.capture.borrow_and_update().clone();
            let selected = self.network.borrow_and_update().clone();
            let mut device = if let (Some(admission), Some(network)) = (admission, selected) {
                let device = self.build(admission, network).await;
                if device.is_none() {
                    self.publish_observation(Some(CarrierObservation::Failed));
                }
                device
            } else {
                None
            };
            self.publish
                .send_replace(device.as_ref().map(|device| Attached {
                    attempt: device.attempt(),
                    dns: device.dns(),
                }));
            let (next, failed) = self.observe_until_change(&mut device).await;
            if let Some(device) = &device {
                device.revoke();
            }
            self.publish.send_replace(None);
            self.publish_observation(failed.then_some(CarrierObservation::Failed));
            if let Some(device) = device {
                device.stop().await;
            }
            let changed = match next {
                Some(changed) => changed,
                // Exact attempt retirement wakes us even when the Ordinary
                // snapshot hasn't changed. Never retry on the same inputs.
                None => {
                    inputs_changed(&mut self.stopping, &mut self.capture, &mut self.network).await
                }
            };
            if !changed {
                break;
            }
        }
    }

    async fn observe_until_change(
        &mut self,
        device: &mut Option<HomeDevice<PreparedUdp>>,
    ) -> (Option<bool>, bool) {
        // A fixed clock anchor per attempt avoids wall-clock jumps changing a
        // timestamp when GotaTun reports the same handshake with an older age.
        let anchor = (Instant::now(), SystemTime::now());
        let mut previous = None;
        let mut tick = tokio::time::interval(Duration::from_secs(1));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                biased;
                change = inputs_changed(&mut self.stopping, &mut self.capture, &mut self.network) => return (Some(change), false),
                failed = wait_for_device(device) => return (None, failed),
                _ = tick.tick(), if device.is_some() => {}
            }
            if let Some(device) = device.as_ref() {
                let before = Instant::now();
                let age = tokio::time::timeout(Duration::from_millis(50), device.handshake_age())
                    .await
                    .ok()
                    .flatten();
                if let Some(age) = age {
                    let after = Instant::now();
                    let seconds = handshake_time(anchor, before, after, age, &mut previous);
                    if let Some(seconds) = seconds
                        && device.control.0.current()
                    {
                        self.publish_observation(Some(CarrierObservation::Connected(
                            device.attempt(),
                            seconds,
                        )));
                    }
                }
            }
        }
    }

    async fn build(
        &self,
        admission: HomeCaptureAdmission,
        network: Arc<HomeNetwork>,
    ) -> Option<HomeDevice<PreparedUdp>> {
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
        let socket = tokio::net::UdpSocket::from_std(prepared.socket).ok()?;
        let transport = network
            .with_current(|| self.owner.acquire(&self.broker, admission, &self.config))??;
        HomeDevice::start_inner(
            &self.broker,
            transport,
            self.config.resolved(prepared.endpoint),
            Activation::Home(&network),
            self.dns.as_ref(),
            |attempt| PreparedUdp::new(socket, attempt),
        )
        .await
        .ok()
    }
}

async fn inputs_changed(
    stopping: &mut watch::Receiver<bool>,
    capture: &mut watch::Receiver<Option<HomeCaptureAdmission>>,
    network: &mut watch::Receiver<Option<Arc<HomeNetwork>>>,
) -> bool {
    tokio::select! {
        biased;
        _ = stopping.changed() => false,
        change = capture.changed() => change.is_ok(),
        change = network.changed() => change.is_ok(),
    }
}

async fn wait_for_device(device: &mut Option<HomeDevice<PreparedUdp>>) -> bool {
    match device {
        Some(device) => tokio::select! {
            biased;
            _ = device.control.0.cancelled() => false,
            _ = device.device.wait() => true,
        },
        None => std::future::pending().await,
    }
}

fn handshake_time(
    (monotonic, wall): (Instant, SystemTime),
    before: Instant,
    after: Instant,
    age: Duration,
    previous: &mut Option<(Instant, Instant)>,
) -> Option<i64> {
    let lower = before.checked_sub(age)?;
    let upper = after.checked_sub(age)?;
    if let Some((last_lower, last_upper)) = previous.as_mut()
        && lower <= *last_upper
        && *last_lower <= upper
    {
        *last_lower = (*last_lower).max(lower);
        *last_upper = (*last_upper).min(upper);
        return None;
    }
    let wall = if upper >= monotonic {
        wall.checked_add(upper - monotonic)?
    } else {
        wall.checked_sub(monotonic - upper)?
    };
    let seconds =
        i64::try_from(wall.duration_since(SystemTime::UNIX_EPOCH).ok()?.as_secs()).ok()?;
    *previous = Some((lower, upper));
    (seconds > 0).then_some(seconds)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_tunnel_status_dates_and_deduplicates_the_same_handshake_age() {
        let now = Instant::now();
        let anchor = (now, SystemTime::UNIX_EPOCH + Duration::from_secs(100));
        let mut previous = None;
        let mut observe = |before, after, age| {
            handshake_time(
                anchor,
                now + Duration::from_millis(before),
                now + Duration::from_millis(after),
                Duration::from_millis(age),
                &mut previous,
            )
        };
        assert_eq!(observe(1_990, 2_010, 1_000), Some(101));
        assert_eq!(
            observe(2_975, 2_995, 2_000),
            None,
            "the same age sample straddles a wall-second boundary"
        );
        assert_eq!(observe(3_500, 3_510, 100), Some(103));
    }
}

fn retired() -> io::Error {
    io::ErrorKind::BrokenPipe.into()
}
