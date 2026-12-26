//! Home exclusively owns blocking preparation and GotaTun setup/teardown.
use std::{
    io,
    net::SocketAddr,
    sync::{Arc, Mutex, Weak},
    time::{Duration, Instant, SystemTime},
};

use ipnetwork::IpNetwork;
use talpid_tunnel::packet_attachment::{
    AttachmentBroker, AttemptControl, HomeCaptureAdmission, MullvadCarrierAdmission,
};
use talpid_types::{
    home_network::HomeNetwork,
    net::{
        amnezia::ConfigError,
        wireguard::{PeerConfig, PresharedKey, PrivateKey, PublicKey},
    },
    relay_flow::{RelayAttempt, RelaySources, RelayTargetId},
};
use tokio::sync::{Notify, watch};
use tunnel_obfuscation::amnezia::Codec;

pub use self::amnezia::Amnezia;
use self::nested::{
    assigned_sources_for_mtu, effective_direct_mtu, effective_nested_mtu, resolve_endpoint,
};
pub(in crate::gotatun) use self::udp::Platform;
use self::udp::{PreparedUdp, WireUdp, prepare};
use super::{
    Activation, HomeDevice, HomeDeviceConfig, HomeTransport, HomeUdpConfig, HomeUdpEndpoint,
};

mod amnezia;
#[cfg(target_os = "android")]
mod android;
mod nested;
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
    /// User-supplied Home MTU, before applying a nested carrier's limit.
    pub configured_mtu: Option<u16>,
    /// Use only the verified Mullvad carrier, including for endpoint DNS.
    pub route_through_mullvad: bool,
    /// AmneziaWG settings; `None` speaks standard WireGuard.
    pub amnezia: Option<Amnezia>,
}

impl HomeRoamingConfig {
    fn codec(&self) -> Result<Option<Arc<Codec>>, ConfigError> {
        self.amnezia
            .as_ref()
            .map(|amnezia| amnezia.codec(&self.private_key.public_key(), &self.public_key))
            .transpose()
    }

    /// MTU and usable addresses of a direct connection, or `None` if AmneziaWG padding leaves
    /// no room for any assigned address. Plain WireGuard keeps its configured values.
    fn direct_limits(&self, endpoint_is_ipv6: bool) -> Option<(u16, RelaySources)> {
        let s4 = self.amnezia.as_ref().map(Amnezia::transport_padding);
        let mtu = effective_direct_mtu(endpoint_is_ipv6, self.configured_mtu, s4);
        if s4.is_none() {
            return Some((mtu, self.assigned));
        }
        let assigned = assigned_sources_for_mtu(self.assigned, mtu);
        (assigned.ipv4.is_some() || assigned.ipv6.is_some()).then_some((mtu, assigned))
    }

    fn resolved(&self, endpoint: SocketAddr, assigned: RelaySources, mtu: u16) -> HomeDeviceConfig {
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
            assigned,
            mtu,
            timer_params: self.amnezia.as_ref().map(Amnezia::timer_params),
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
    mullvad: Option<watch::Receiver<Option<MullvadCarrierAdmission>>>,
    worker: Option<tokio::task::JoinHandle<()>>,
}

/// Observational only; attachment and packet admission are independent.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HomeCarrierStatus {
    /// No authenticated handshake for the current inputs.
    Connecting,
    /// This profile requires a Mullvad connection which is not yet available.
    WaitingForMullvad,
    /// Last authenticated handshake for the current attempt, in Unix seconds.
    Connected(i64),
    /// Setup failed or the device stopped unexpectedly on the current inputs.
    Failed,
}

struct Observation {
    capture: watch::Receiver<Option<HomeCaptureAdmission>>,
    network: NetworkChanges,
    state: CarrierObservation,
}

enum CarrierObservation {
    Connected(RelayAttempt, i64),
    Failed,
}

impl Observation {
    fn current(&self) -> bool {
        matches!(self.capture.has_changed(), Ok(false)) && !self.network.has_changed()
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
        Self::spawn_target_android(
            broker,
            RelayTargetId::HOME,
            config,
            platform,
            dns,
            status_changed,
        )
    }

    /// Start an auxiliary WireGuard/AmneziaWG carrier on an explicit broker target slot.
    #[cfg(target_os = "android")]
    pub fn spawn_target_android(
        broker: AttachmentBroker,
        target: RelayTargetId,
        config: HomeRoamingConfig,
        platform: talpid_tunnel::tun_provider::local_network::LocalNetworkPlatform,
        dns: HomeUdpConfig,
        status_changed: Arc<Notify>,
    ) -> Self {
        let direct = platform.clone();
        Self::spawn_inner(
            broker,
            target,
            config,
            move || direct.home_network(),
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
        Self::spawn_inner(
            broker,
            RelayTargetId::HOME,
            config,
            || network,
            platform,
            None,
            Arc::default(),
        )
    }

    fn spawn_inner(
        broker: AttachmentBroker,
        target: RelayTargetId,
        config: HomeRoamingConfig,
        direct: impl FnOnce() -> watch::Receiver<Option<Arc<HomeNetwork>>>,
        platform: impl Platform,
        dns: Option<HomeUdpConfig>,
        status_changed: Arc<Notify>,
    ) -> Self {
        let owner = Arc::new(Owner::default());
        let (stop, stopping) = watch::channel(false);
        let (publish, attempt) = watch::channel(None);
        let (observe, observation) = watch::channel(None);
        let mullvad = config
            .route_through_mullvad
            .then(|| broker.mullvad_carrier_changes());
        let network = match &mullvad {
            Some(mullvad) => NetworkChanges::Mullvad(mullvad.clone()),
            None => NetworkChanges::Direct(direct()),
        };
        let worker = Worker {
            capture: broker.home_admission_changes(),
            broker,
            target,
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
            mullvad,
            worker: Some(tokio::spawn(worker.run())),
        }
    }

    /// A retired attempt or superseded input cannot project a handshake or error.
    pub fn status(&self) -> HomeCarrierStatus {
        if *self.stop.borrow() {
            return HomeCarrierStatus::Connecting;
        }
        if self.mullvad.as_ref().is_some_and(|carrier| {
            !carrier
                .borrow()
                .as_ref()
                .is_some_and(MullvadCarrierAdmission::current)
        }) {
            return HomeCarrierStatus::WaitingForMullvad;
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
            .filter(|attached| attached.attempt.current())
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
        target: RelayTargetId,
        config: &HomeDeviceConfig,
    ) -> Option<HomeTransport> {
        let mut state = self.0.lock().expect("Home owner");
        if state.closed {
            return None;
        }
        let transport = HomeTransport::from(
            broker
                .acquire_independent(admission, target, config.assigned, config.mtu)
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
    target: RelayTargetId,
    config: HomeRoamingConfig,
    network: NetworkChanges,
    platform: Arc<P>,
    owner: Arc<Owner>,
    stopping: watch::Receiver<bool>,
    publish: watch::Sender<Option<Attached>>,
    observe: watch::Sender<Option<Observation>>,
    status_changed: Arc<Notify>,
    dns: Option<HomeUdpConfig>,
}

#[derive(Clone)]
enum NetworkChanges {
    Direct(watch::Receiver<Option<Arc<HomeNetwork>>>),
    Mullvad(watch::Receiver<Option<MullvadCarrierAdmission>>),
}

enum Network {
    Direct(Arc<HomeNetwork>),
    Mullvad(MullvadCarrierAdmission),
}

impl NetworkChanges {
    fn selected(&mut self) -> Option<Network> {
        match self {
            Self::Direct(network) => network.borrow_and_update().clone().map(Network::Direct),
            Self::Mullvad(carrier) => carrier.borrow_and_update().clone().map(Network::Mullvad),
        }
    }

    fn has_changed(&self) -> bool {
        !matches!(
            match self {
                Self::Direct(network) => network.has_changed(),
                Self::Mullvad(carrier) => carrier.has_changed(),
            },
            Ok(false)
        )
    }

    async fn changed(&mut self) -> bool {
        match self {
            Self::Direct(network) => network.changed().await.is_ok(),
            Self::Mullvad(carrier) => carrier.changed().await.is_ok(),
        }
    }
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
            let selected = self.network.selected();
            self.status_changed.notify_one();
            let mut device = if let (Some(admission), Some(network)) = (admission, selected) {
                let device = match network {
                    Network::Direct(network) => self.build(admission, network).await,
                    Network::Mullvad(carrier) => {
                        let mut stopping = self.stopping.clone();
                        let mut capture = self.capture.clone();
                        let mut network = self.network.clone();
                        let endpoint = tokio::select! { biased;
                            change = inputs_changed(&mut stopping, &mut capture, &mut network) => {
                                if change { continue; }
                                break;
                            }
                            endpoint = resolve_endpoint(&self.broker, &carrier, &self.config.endpoint_host) => endpoint,
                        };
                        match endpoint {
                            Ok(endpoint) => self.build_nested(admission, &carrier, endpoint).await,
                            Err(_) => None,
                        }
                    }
                };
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
        device: &mut Option<HomeDevice<WireUdp>>,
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
    ) -> Option<HomeDevice<WireUdp>> {
        let codec = self.config.codec().ok()?;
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
        let (mtu, assigned) = self.config.direct_limits(prepared.endpoint.is_ipv6())?;
        let config = self.config.resolved(prepared.endpoint, assigned, mtu);
        let transport = network
            .with_current(|| self.owner.acquire(&self.broker, admission, self.target, &config))??;
        HomeDevice::start_inner(
            &self.broker,
            transport,
            config,
            Activation::Home(&network),
            self.dns.as_ref(),
            |attempt| WireUdp::new(PreparedUdp::new(socket, attempt), codec),
        )
        .await
        .ok()
    }

    async fn build_nested(
        &self,
        admission: HomeCaptureAdmission,
        carrier: &MullvadCarrierAdmission,
        address: std::net::IpAddr,
    ) -> Option<HomeDevice<WireUdp>> {
        let codec = self.config.codec().ok()?;
        let endpoint = SocketAddr::new(address, self.config.endpoint_port);
        let s4 = self
            .config
            .amnezia
            .as_ref()
            .map_or(0, Amnezia::transport_padding);
        let mtu = effective_nested_mtu(
            carrier.mtu,
            address.is_ipv6(),
            self.config.configured_mtu,
            s4,
        );
        let assigned = assigned_sources_for_mtu(self.config.assigned, mtu);
        if assigned.ipv4.is_none() && assigned.ipv6.is_none() {
            return None;
        }
        let config = self.config.resolved(endpoint, assigned, mtu);
        let socket = self
            .broker
            .open_managed_udp(&carrier.context, endpoint)
            .ok()?;
        let transport = self
            .owner
            .acquire(&self.broker, admission, self.target, &config)?;
        HomeDevice::start_inner(
            &self.broker,
            transport,
            config,
            Activation::Mullvad(carrier),
            self.dns.as_ref(),
            |attempt| WireUdp::new(PreparedUdp::inside_mullvad(socket, attempt), codec),
        )
        .await
        .ok()
    }
}

async fn inputs_changed(
    stopping: &mut watch::Receiver<bool>,
    capture: &mut watch::Receiver<Option<HomeCaptureAdmission>>,
    network: &mut NetworkChanges,
) -> bool {
    tokio::select! {
        biased;
        _ = stopping.changed() => false,
        change = capture.changed() => change.is_ok(),
        change = network.changed() => change,
    }
}

async fn wait_for_device(device: &mut Option<HomeDevice<WireUdp>>) -> bool {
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

fn retired() -> io::Error {
    io::ErrorKind::BrokenPipe.into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use talpid_types::net::amnezia::{AmneziaConfig, Padding};

    #[test]
    fn home_direct_limits_drop_families_only_for_amnezia() {
        let dual = RelaySources {
            ipv4: Some([10, 0, 0, 2].into()),
            ipv6: Some("fd00::2".parse().unwrap()),
        };
        let v4 = RelaySources { ipv6: None, ..dual };
        let v6 = RelaySources { ipv4: None, ..dual };
        let limits = |s4: Option<usize>, assigned, mtu| {
            let key = PrivateKey::new_from_random();
            HomeRoamingConfig {
                endpoint_host: "192.0.2.1".into(),
                endpoint_port: 51820,
                public_key: key.public_key(),
                private_key: key,
                psk: None,
                allowed_ips: vec![],
                keepalive: None,
                assigned,
                configured_mtu: Some(mtu),
                route_through_mullvad: false,
                amnezia: s4.map(|transport| {
                    let padding = Padding {
                        transport,
                        ..Default::default()
                    };
                    let config = AmneziaConfig {
                        padding,
                        ..Default::default()
                    };
                    Amnezia::new(config, None).ok().unwrap()
                }),
            }
            .direct_limits(false)
        };
        assert_eq!(limits(None, dual, 1000), Some((1000, dual)));
        assert_eq!(limits(None, v6, 500), Some((500, v6)));
        assert_eq!(limits(Some(60), dual, 1420), Some((1380, dual)));
        assert_eq!(limits(Some(200), dual, 1420), Some((1240, v4)));
        assert_eq!(limits(Some(200), v6, 1420), None);
        assert_eq!(limits(Some(0), dual, 500), None);
    }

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
