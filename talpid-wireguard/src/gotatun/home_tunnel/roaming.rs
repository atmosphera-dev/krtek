//! Home exclusively owns blocking preparation and GotaTun setup/teardown.
use std::{
    io,
    net::{IpAddr, SocketAddr},
    sync::{Arc, Mutex, Weak},
    time::Duration,
};

use talpid_tunnel::packet_attachment::{
    AttachmentBroker, AttemptControl, HomeCaptureAdmission, MullvadCarrierAdmission,
};
use talpid_types::{
    home_network::HomeNetwork,
    relay_flow::{RelayAttempt, RelaySources},
};
use tokio::sync::{Notify, watch};

use self::udp::{PreparedUdp, WireUdp};
use super::{
    Activation, HomeDevice, HomeDeviceConfig, HomeTransport, HomeUdpConfig, HomeUdpEndpoint,
};
pub(in crate::gotatun) use crate::gotatun::home_carrier::Platform;
pub use crate::gotatun::home_carrier::{Amnezia, HomeCarrierStatus, HomeRoamingConfig};
use crate::gotatun::home_carrier::{
    HandshakeClock, MullvadResolver,
    patience::{Patience, Step, has_keepalive, keepalive_until_answered},
    prepare,
    requests::{NotesRequests, Requests, is_silent},
    resolve_endpoint,
};

#[cfg(target_os = "android")]
mod android;
mod udp;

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
        let direct = platform.clone();
        Self::spawn_inner(
            broker,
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
        Self::spawn_inner(broker, config, || network, platform, None, Arc::default())
    }

    fn spawn_inner(
        broker: AttachmentBroker,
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
        config: &HomeDeviceConfig,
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

type RoamingDevice = HomeDevice<NotesRequests<WireUdp>>;

/// A device, and how long the server has not answered it.
struct Connection {
    device: RoamingDevice,
    requests: Requests,
}

/// Why a connection has ended.
enum End {
    /// The inputs changed, or `false`: there will be no more.
    Inputs(bool),
    /// Neither the inputs nor the profile are to blame, so try the same again.
    StartOver,
    /// The device or its attachment is gone. Only other inputs can help.
    Device { failed: bool },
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
        let mut unanswered = 0;
        while !*self.stopping.borrow() {
            let admission = self.capture.borrow_and_update().clone();
            let selected = self.network.selected();
            self.status_changed.notify_one();
            let mut patience = Patience::after(unanswered);
            let mut connection = if let (Some(admission), Some(network)) = (admission, selected) {
                let connection = match network {
                    Network::Direct(network) => self.build(admission, network).await,
                    Network::Mullvad(carrier) => {
                        let mut stopping = self.stopping.clone();
                        let mut capture = self.capture.clone();
                        let mut network = self.network.clone();
                        let resolver = InsideMullvad(&self.broker, &carrier);
                        let endpoint = tokio::select! { biased;
                            change = inputs_changed(&mut stopping, &mut capture, &mut network) => {
                                unanswered = 0;
                                if change { continue; }
                                break;
                            }
                            endpoint = resolve_endpoint(&resolver, &self.config.endpoint_host) => endpoint,
                        };
                        match endpoint {
                            Ok(endpoint) => self.build_nested(admission, &carrier, endpoint).await,
                            Err(_) => None,
                        }
                    }
                };
                if connection.is_none() {
                    patience = Patience::without_connection(unanswered);
                    self.publish_observation(Some(CarrierObservation::Failed));
                }
                Some(connection)
            } else {
                None
            };
            self.publish
                .send_replace(
                    connection
                        .iter()
                        .flatten()
                        .next()
                        .map(|connection| Attached {
                            attempt: connection.device.attempt(),
                            dns: connection.device.dns(),
                        }),
                );
            let end = match &mut connection {
                Some(connection) => self.observe(connection, &mut patience).await,
                None => End::Inputs(self.inputs_changed().await),
            };
            let connection = connection.flatten();
            if let Some(connection) = &connection {
                connection.device.revoke();
            }
            self.publish.send_replace(None);
            let failed = match end {
                End::Device { failed } => failed,
                End::StartOver => connection.is_none(),
                End::Inputs(_) => false,
            };
            self.publish_observation(failed.then_some(CarrierObservation::Failed));
            if let Some(connection) = connection {
                connection.device.stop().await;
            }
            unanswered = 0;
            let changed = match end {
                End::Inputs(changed) => changed,
                End::StartOver => {
                    unanswered = patience.unanswered();
                    true
                }
                // Exact attempt retirement wakes us even when the Ordinary
                // snapshot hasn't changed. Never retry on the same inputs.
                End::Device { .. } => self.inputs_changed().await,
            };
            if !changed {
                break;
            }
        }
    }

    async fn inputs_changed(&mut self) -> bool {
        inputs_changed(&mut self.stopping, &mut self.capture, &mut self.network).await
    }

    /// Watch a connection, or wait to try again if there is none.
    async fn observe(
        &mut self,
        connection: &mut Option<Connection>,
        patience: &mut Patience,
    ) -> End {
        let own_keepalive = self.config.keepalive;
        let clock = Requests::new();
        let mut handshakes = HandshakeClock::start();
        let mut silent = false;
        let mut tick = tokio::time::interval(Duration::from_secs(1));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                biased;
                change = self.inputs_changed() => return End::Inputs(change),
                failed = wait_for_device(connection) => return End::Device { failed },
                _ = tick.tick() => {}
            }
            let Some(Connection { device, requests }) = connection else {
                if patience.step(clock.now(), None) == Step::StartOver {
                    return End::StartOver;
                }
                continue;
            };
            if let Some(seconds) = handshakes.sample(&device.device).await
                && device.control.0.current()
            {
                requests.answered();
                patience.answered(requests.now());
                silent = false;
                if !has_keepalive(own_keepalive) {
                    device.set_keepalive(None).await;
                }
                self.publish_observation(Some(CarrierObservation::Connected(
                    device.attempt(),
                    seconds,
                )));
            }
            let now = requests.now();
            let waiting = requests.waiting(now);
            if is_silent(waiting) && !silent {
                silent = true;
                log::info!("The WireGuard server does not answer");
                self.publish_observation(None);
            }
            match patience.step(now, waiting) {
                Step::Wait => {}
                Step::Ask => {
                    device
                        .restart_server(keepalive_until_answered(own_keepalive))
                        .await;
                }
                Step::BeQuiet => device.restart_server(None).await,
                Step::StartOver => return End::StartOver,
            }
        }
    }

    /// The server is asked at once, so that the status does not wait for an app's traffic.
    fn resolved(&self, endpoint: SocketAddr, assigned: RelaySources, mtu: u16) -> HomeDeviceConfig {
        let mut config = self.config.resolved(endpoint, assigned, mtu);
        config.keepalive = keepalive_until_answered(config.keepalive);
        config
    }

    async fn build(
        &self,
        admission: HomeCaptureAdmission,
        network: Arc<HomeNetwork>,
    ) -> Option<Connection> {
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
        let config = self.resolved(prepared.endpoint, assigned, mtu);
        let requests = Requests::new();
        let transport =
            network.with_current(|| self.owner.acquire(&self.broker, admission, &config))??;
        HomeDevice::start_inner(
            &self.broker,
            transport,
            config,
            Activation::Home(&network),
            self.dns.as_ref(),
            |attempt| NotesRequests {
                inner: WireUdp::new(PreparedUdp::new(socket, attempt), codec),
                requests: requests.clone(),
            },
        )
        .await
        .ok()
        .map(|device| Connection { device, requests })
    }

    async fn build_nested(
        &self,
        admission: HomeCaptureAdmission,
        carrier: &MullvadCarrierAdmission,
        address: IpAddr,
    ) -> Option<Connection> {
        let codec = self.config.codec().ok()?;
        let endpoint = SocketAddr::new(address, self.config.endpoint_port);
        let (mtu, assigned) = self.config.nested_limits(carrier.mtu, address.is_ipv6())?;
        let config = self.resolved(endpoint, assigned, mtu);
        let requests = Requests::new();
        let transport = self.owner.acquire(&self.broker, admission, &config)?;
        let socket = self
            .broker
            .open_managed_udp(&carrier.context, &transport.control.0, endpoint)
            .ok()?;
        HomeDevice::start_inner(
            &self.broker,
            transport,
            config,
            Activation::Mullvad(carrier),
            self.dns.as_ref(),
            |attempt| NotesRequests {
                inner: WireUdp::new(PreparedUdp::inside_mullvad(socket, attempt), codec),
                requests: requests.clone(),
            },
        )
        .await
        .ok()
        .map(|device| Connection { device, requests })
    }
}

/// Endpoint lookup on one Mullvad connection of the broker.
struct InsideMullvad<'a>(&'a AttachmentBroker, &'a MullvadCarrierAdmission);

impl MullvadResolver for InsideMullvad<'_> {
    fn sources(&self) -> RelaySources {
        self.1.sources
    }

    fn dns_servers(&self) -> &[IpAddr] {
        &self.1.dns_servers
    }

    fn current(&self) -> bool {
        self.1.current()
    }

    async fn exchange(&self, resolver: SocketAddr, query: Vec<u8>) -> io::Result<Option<Vec<u8>>> {
        let Self(broker, carrier) = self;
        let scope = carrier.scope(resolver.ip())?;
        let reply = broker.exchange_managed_dns_udp(&carrier.context, scope, resolver, query);
        Ok(reply.await.ok())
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

async fn wait_for_device(connection: &mut Option<Connection>) -> bool {
    match connection {
        Some(Connection { device, .. }) => tokio::select! {
            biased;
            _ = device.control.0.cancelled() => false,
            _ = device.device.wait() => true,
        },
        None => std::future::pending().await,
    }
}
