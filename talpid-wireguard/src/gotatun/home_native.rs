//! The Home WireGuard tunnel of a Linux system: a TUN device inside, an ordinary UDP socket
//! outside.
//!
//! The engine owns its interface, sockets and keys. Routes, rules and the firewall belong to
//! the system layer, which is asked to make way before each connection sends its first packet.
//! A tunnel through Mullvad has its socket bound to Mullvad's interface, so the kernel itself
//! has no other way to send its packets, whatever the routes and the firewall say.

use std::{
    io,
    net::{IpAddr, SocketAddr, ToSocketAddrs},
    pin::Pin,
    sync::Arc,
    time::{Duration, Instant},
};

use gotatun::{
    device::{Device, DeviceBuilder},
    tun::{IpRecv, IpSend},
    x25519::StaticSecret,
};
use talpid_types::{
    home_network::{HomeNetwork, HomeNetworkFeed, HomeNetworkObservation},
    net::amnezia::ConfigError,
    relay_flow::RelaySources,
};
use tokio::sync::{Notify, watch};
use tunnel_obfuscation::amnezia::Codec;

use self::{
    interface::{Interface, InterfaceError, InterfaceReceive, InterfaceSend},
    own::{Losses, Own},
    problem::SOMEWHERE,
    search::{Next, Search, Seen},
    socket::{InsideMullvad, OneSocket, OuterSocket, Permission},
    underlay::{Underlay, Underlays},
};
use super::{
    SourceFilter,
    home_carrier::{
        HandshakeClock, HomeCarrierStatus, HomeDeviceConfig, HomeRoamingConfig, Server, WireUdp,
        patience::{keepalive_until_answered, own_keepalive},
        prepare,
        requests::{NotesRequests, Requests},
        resolve_endpoint,
    },
};

pub(crate) use own::until_lost;
pub use problem::Problem;
pub use sleep::SleepWatch;

mod interface;
mod own;
mod problem;
mod search;
mod sleep;
mod socket;
mod underlay;

/// Look for a new address of the endpoint after this long without a handshake. A session that
/// is in use renews it every two minutes. The same value as in WireGuard's own
/// `reresolve-dns.sh`.
const STALE_HANDSHAKE: Duration = Duration::from_secs(135);
const LOOKUP_INTERVAL: Duration = Duration::from_secs(60);
const LONGEST_RETRY: Duration = Duration::from_secs(30);

/// How the system layer recognizes the tunnel.
#[derive(Clone, Debug)]
pub struct NativeNames {
    /// Name of the interface that the engine creates.
    pub interface: String,
    /// Mark on the outer socket of a direct tunnel.
    pub direct_mark: u32,
    /// Mark on the outer socket of a tunnel through Mullvad.
    pub nested_mark: u32,
}

/// Mullvad's tunnel while it is connected, with its firewall and DNS set. It must be withdrawn
/// before Mullvad's rules go.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MullvadTunnel {
    /// Name of Mullvad's interface.
    pub interface: String,
    /// This device's addresses in Mullvad's tunnel.
    pub addresses: Vec<IpAddr>,
    /// The DNS servers that Mullvad's firewall lets through its tunnel.
    pub dns_servers: Vec<IpAddr>,
}

/// One connection of the Home tunnel, as the system layer needs it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HomeLink {
    /// The tunnel's interface. It exists, with its addresses and MTU, and is up.
    pub interface: String,
    /// The only source addresses that belong into the tunnel.
    pub addresses: Vec<IpAddr>,
    /// MTU of the interface.
    pub mtu: u16,
    /// Where the outer packets go.
    pub endpoint: SocketAddr,
    /// Whether they go through Mullvad, or directly.
    pub through_mullvad: bool,
}

/// What the engine needs from the system around it.
pub trait HomeSystem: Send + Sync + 'static {
    /// Addresses of the server of a direct tunnel, best one first. May block.
    fn resolve(&self, host: &str) -> io::Result<Vec<IpAddr>> {
        Ok((host, 0)
            .to_socket_addrs()?
            .map(|address| address.ip())
            .collect())
    }

    /// Set up routes and firewall for this connection. Its packets wait until this returns, and
    /// none is sent if it fails. Called again for every new connection, also an equal one.
    ///
    /// Before that, a tunnel through Mullvad may have asked Mullvad's DNS for its endpoint,
    /// inside Mullvad's tunnel and with the nested mark.
    fn open(&self, link: HomeLink) -> impl Future<Output = io::Result<()>> + Send;
}

/// The Home tunnel. It connects again by itself after a change of network, of the endpoint's
/// address or of Mullvad's tunnel, and after a failure.
///
/// Dropping it ends all sending at once. Use [`Self::stop`] to also wait until its interface
/// and sockets are gone, before another engine uses the same key.
pub struct HomeNative {
    networks: Arc<HomeNetworkFeed>,
    stop: watch::Sender<bool>,
    observation: watch::Receiver<Observation>,
    mullvad: Option<watch::Receiver<Option<MullvadTunnel>>>,
    worker: Option<tokio::task::JoinHandle<()>>,
}

enum Observation {
    Connecting(Option<Problem>),
    Connected(Arc<Permission>, i64),
    Failed(Option<Problem>),
}

impl HomeNative {
    /// Start with a valid, enabled profile. `mullvad` is used only if the profile goes through
    /// Mullvad; it then waits for that tunnel and never sends anything outside of it.
    pub fn spawn(
        config: HomeRoamingConfig,
        names: NativeNames,
        system: Arc<impl HomeSystem>,
        mullvad: watch::Receiver<Option<MullvadTunnel>>,
        status_changed: Arc<Notify>,
    ) -> Self {
        let mullvad = config.route_through_mullvad.then_some(mullvad);
        let networks = Arc::<HomeNetworkFeed>::default();
        let (stop, stopping) = watch::channel(false);
        let (observe, observation) = watch::channel(Observation::Connecting(None));
        let worker = Worker {
            config,
            names,
            system,
            inputs: Inputs {
                stopping,
                mullvad: mullvad.clone(),
            },
            networks: networks.clone(),
            attempts: 0,
            interface: None,
            losses: Losses::new(),
            problem: None,
            sleep: SleepWatch::start(),
            observe,
            status_changed,
        };
        Self {
            networks,
            stop,
            observation,
            mullvad,
            worker: Some(tokio::spawn(worker.run())),
        }
    }

    /// A retired connection cannot report a handshake.
    pub fn status(&self) -> HomeCarrierStatus {
        if *self.stop.borrow() {
            return HomeCarrierStatus::Connecting;
        }
        if self
            .mullvad
            .as_ref()
            .is_some_and(|mullvad| mullvad.borrow().is_none() || mullvad.has_changed().is_err())
        {
            return HomeCarrierStatus::WaitingForMullvad;
        }
        match &*self.observation.borrow() {
            Observation::Connected(permission, seconds) if permission.live() => {
                HomeCarrierStatus::Connected(*seconds)
            }
            Observation::Failed(_) => HomeCarrierStatus::Failed,
            _ => HomeCarrierStatus::Connecting,
        }
    }

    /// What keeps it from connecting. Belongs to the status of the same moment, and is only known
    /// while that is `Connecting` or `Failed`.
    pub fn problem(&self) -> Option<Problem> {
        match &*self.observation.borrow() {
            Observation::Connecting(problem) | Observation::Failed(problem) => *problem,
            Observation::Connected(..) => None,
        }
    }

    /// End all sending for good, before this returns.
    pub fn revoke(&self) {
        self.networks.close();
        self.stop.send_replace(true);
    }

    /// End all sending, then wait until the interface and the sockets are gone.
    pub async fn stop(mut self) -> Result<(), tokio::task::JoinError> {
        self.revoke();
        self.worker.take().expect("Home worker").await
    }
}

impl Drop for HomeNative {
    fn drop(&mut self) {
        self.revoke();
    }
}

type DeviceOver<S, R> = Device<(NotesRequests<WireUdp<OneSocket>>, S, R)>;
type HomeDevice = DeviceOver<InterfaceSend, SourceFilter<InterfaceReceive>>;

struct Connection {
    device: HomeDevice,
    requests: Requests,
    server: Server,
    permission: Arc<Permission>,
    endpoint: IpAddr,
    interface: Own,
    /// What carries the outer packets.
    underlay: Option<Underlay>,
    underlays: Underlays,
}

/// Why there is no connection. Never contains keys, names or addresses.
#[derive(Debug, thiserror::Error)]
enum ConnectError {
    #[error("an input changed")]
    Changed,
    #[error("unusable AmneziaWG settings")]
    Amnezia(#[source] ConfigError),
    #[error("the endpoint was not found")]
    Lookup(#[source] io::Error),
    #[error("no address fits into the tunnel")]
    TooSmall,
    #[error("no access to the routing table")]
    Underlay(#[source] io::Error),
    #[error("Mullvad's interface is missing")]
    NoMullvadInterface,
    #[error("the outer socket could not be prepared")]
    Socket(#[source] io::Error),
    #[error("the interface could not be created")]
    Interface(#[source] InterfaceError),
    #[error("the system was not made ready")]
    System(#[source] io::Error),
    #[error("the WireGuard device could not be started")]
    Device(#[source] gotatun::device::Error),
}

#[derive(Debug, Eq, PartialEq)]
enum End {
    /// An input changed, or the engine has to stop.
    Changed,
    /// The server is to be looked up and asked again, after this many searches in vain.
    StartOver(u32),
    /// Something took the interface away, or apart.
    Lost,
    Failed,
}

/// Everything that ends a connection from the outside.
#[derive(Clone)]
struct Inputs {
    stopping: watch::Receiver<bool>,
    mullvad: Option<watch::Receiver<Option<MullvadTunnel>>>,
}

impl Inputs {
    /// `false` once the engine has to stop.
    async fn changed(&mut self) -> bool {
        let Self { stopping, mullvad } = self;
        let mullvad = async {
            match mullvad {
                Some(mullvad) => mullvad.changed().await.is_ok(),
                None => std::future::pending().await,
            }
        };
        tokio::select! { biased;
            _ = stopping.changed() => false,
            open = mullvad => open,
        }
    }

    /// The result of `work`, unless an input changes first.
    async fn unless_changed<T>(&self, work: impl Future<Output = T>) -> Result<T, ConnectError> {
        let mut inputs = self.clone();
        tokio::select! { biased;
            _ = inputs.changed() => Err(ConnectError::Changed),
            result = work => Ok(result),
        }
    }
}

type Lookup = Pin<Box<dyn Future<Output = io::Result<Vec<IpAddr>>> + Send>>;

struct Worker<S> {
    config: HomeRoamingConfig,
    names: NativeNames,
    system: Arc<S>,
    inputs: Inputs,
    networks: Arc<HomeNetworkFeed>,
    attempts: i64,
    /// Kept over a reconnect, so that routes to it and open connections survive.
    interface: Option<Interface>,
    losses: Losses,
    /// What went wrong last. It stays the reason until the server answers or an input changes.
    problem: Option<Problem>,
    /// Longer than a connection, so that a sleep which ends one doesn't count for the next one too.
    sleep: SleepWatch,
    observe: watch::Sender<Observation>,
    status_changed: Arc<Notify>,
}

impl<S: HomeSystem> Worker<S> {
    async fn run(mut self) {
        let mut failures = 0;
        let mut unanswered = 0;
        while !*self.inputs.stopping.borrow() {
            let mullvad = match &mut self.inputs.mullvad {
                None => None,
                Some(mullvad) => {
                    let current = mullvad.borrow_and_update().clone();
                    if mullvad.has_changed().is_err() {
                        // Nobody can tell any more whether Mullvad is connected.
                        break;
                    }
                    if current.is_none() {
                        self.close_interface().await;
                        self.connecting(None);
                        if !self.inputs.changed().await {
                            break;
                        }
                        continue;
                    }
                    current
                }
            };
            let Some(network) = self.next_network() else {
                break;
            };
            let permission = Arc::new(Permission::new(network, self.inputs.mullvad.clone()));
            let end = match self.connect(mullvad.as_ref(), permission.clone()).await {
                Ok(mut connection) => {
                    // That the server didn't answer before is still all there is to say.
                    self.connecting(self.problem.filter(|_| unanswered > 0));
                    let search = Search::after(unanswered);
                    let watched = self.observe(mullvad.as_ref(), &mut connection, search);
                    let (end, connected) = watched.await;
                    if connected {
                        failures = 0;
                    }
                    self.retire_network();
                    // Joined before the next one: two devices with one key confuse the server.
                    connection.device.stop().await;
                    end
                }
                Err(ConnectError::Changed) => End::Changed,
                // Whatever failed, it was for a connection that is no longer wanted.
                Err(_) if !permission.live() => End::Changed,
                Err(error) => {
                    log::warn!("The WireGuard tunnel could not start: {}", describe(&error));
                    let is_open = self.is_open(mullvad.as_ref()).await;
                    self.problem = Problem::of(&error, is_open, mullvad.is_some());
                    End::Failed
                }
            };
            self.retire_network();
            // A setup that failed says nothing about the server.
            unanswered = 0;
            match end {
                End::Changed => self.connecting(None),
                End::StartOver(searches) => {
                    unanswered = searches;
                    self.connecting(self.problem.filter(|_| searches > 0));
                }
                End::Lost => {
                    let delay = self.losses.pause_after(Instant::now());
                    self.fail(delay).await;
                }
                End::Failed => {
                    let delay = retry_delay(failures);
                    failures = failures.saturating_add(1);
                    self.fail(delay).await;
                }
            }
        }
        self.close_interface().await;
    }

    /// Until the next try, which gets a new interface.
    async fn fail(&mut self, delay: Duration) {
        self.close_interface().await;
        self.publish(Observation::Failed(self.problem));
        let _ = self.inputs.unless_changed(tokio::time::sleep(delay)).await;
    }

    fn publish(&self, observation: Observation) {
        self.observe.send_replace(observation);
        self.status_changed.notify_one();
    }

    fn connecting(&mut self, problem: Option<Problem>) {
        self.problem = problem;
        self.publish(Observation::Connecting(problem));
    }

    /// Whether the packets of the tunnel have any way out of this system, or into Mullvad.
    async fn is_open(&self, mullvad: Option<&MullvadTunnel>) -> bool {
        let Ok(underlays) = Underlays::new() else {
            return true;
        };
        if let Some(mullvad) = mullvad {
            return underlays.interface(&mullvad.interface).await.is_some();
        }
        for address in SOMEWHERE {
            let way = underlays.towards(address, self.names.direct_mark).await;
            if way.is_some() {
                return true;
            }
        }
        false
    }

    /// Lets one more connection send. `None` once the engine is revoked.
    fn next_network(&mut self) -> Option<Arc<HomeNetwork>> {
        self.replace_network(Some(HomeNetworkObservation {
            handle: self.attempts,
            transport: 0,
            addresses: vec![],
        }));
        self.networks.subscribe().borrow().clone()
    }

    /// The last connection sends nothing after this returns.
    fn retire_network(&mut self) {
        self.replace_network(None);
    }

    fn replace_network(&mut self, next: Option<HomeNetworkObservation>) {
        self.attempts += 1;
        self.networks.publish(self.attempts, next);
    }

    fn outer_socket(&self, mullvad: Option<&MullvadTunnel>) -> OuterSocket {
        match mullvad {
            None => OuterSocket {
                mark: self.names.direct_mark,
                only_through: None,
            },
            Some(mullvad) => OuterSocket {
                mark: self.names.nested_mark,
                only_through: Some(mullvad.interface.clone()),
            },
        }
    }

    /// What carries the outer packets now: the network towards the server, or Mullvad's
    /// interface. `None` if there is nothing.
    async fn underlay(
        &self,
        underlays: &Underlays,
        mullvad: Option<&MullvadTunnel>,
        endpoint: IpAddr,
    ) -> Option<Underlay> {
        match mullvad {
            None => underlays.towards(endpoint, self.names.direct_mark).await,
            Some(mullvad) => underlays.interface(&mullvad.interface).await,
        }
    }

    /// Addresses of the server, asked inside Mullvad if the tunnel goes through it.
    fn lookup(&self, mullvad: Option<&MullvadTunnel>, permission: &Arc<Permission>) -> Lookup {
        let host = self.config.endpoint_host.clone();
        if let Some(mullvad) = mullvad {
            let resolver = InsideMullvad {
                socket: self.outer_socket(Some(mullvad)),
                mullvad: mullvad.clone(),
                permission: permission.clone(),
            };
            return Box::pin(async move { Ok(vec![resolve_endpoint(&resolver, &host).await?]) });
        }
        if let Ok(address) = host.parse() {
            return Box::pin(std::future::ready(Ok(vec![address])));
        }
        let system = self.system.clone();
        // An abandoned lookup may finish in the background; it has no key and no socket.
        Box::pin(async move {
            tokio::task::spawn_blocking(move || system.resolve(&host))
                .await
                .map_err(io::Error::other)?
        })
    }

    async fn connect(
        &mut self,
        mullvad: Option<&MullvadTunnel>,
        permission: Arc<Permission>,
    ) -> Result<Connection, ConnectError> {
        let codec = self.config.codec().map_err(ConnectError::Amnezia)?;
        let addresses = self
            .inputs
            .unless_changed(self.lookup(mullvad, &permission))
            .await?
            .map_err(ConnectError::Lookup)?;
        let address = *addresses
            .first()
            .ok_or_else(|| ConnectError::Lookup(io::ErrorKind::NotFound.into()))?;
        let underlays = Underlays::new().map_err(ConnectError::Underlay)?;
        if mullvad.is_none() {
            let has_address = underlays.wait_for_address(address, self.names.direct_mark);
            self.inputs.unless_changed(has_address).await?;
        }
        let underlay = self.underlay(&underlays, mullvad, address).await;
        let link_mtu = underlay.as_ref().and_then(|underlay| underlay.mtu);
        let (mtu, assigned) = match (mullvad, link_mtu) {
            (None, link_mtu) => direct_limits(&self.config, link_mtu, address.is_ipv6()),
            (Some(_), Some(link_mtu)) => {
                let link_mtu = u16::try_from(link_mtu).unwrap_or(u16::MAX);
                self.config.nested_limits(link_mtu, address.is_ipv6())
            }
            (Some(_), None) => return Err(ConnectError::NoMullvadInterface),
        }
        .ok_or(ConnectError::TooSmall)?;
        let outer = prepare(
            &self.outer_socket(mullvad),
            permission.network(),
            &address.to_string(),
            self.config.endpoint_port,
        )
        .map_err(ConnectError::Socket)?;
        let socket = tokio::net::UdpSocket::from_std(outer.socket).map_err(ConnectError::Socket)?;

        let assigned = self.open_interface(assigned, mtu).await?;
        // Not cancelled half way: the system layer must know what it has applied.
        self.system
            .open(HomeLink {
                interface: self.names.interface.clone(),
                addresses: addresses_of(assigned),
                mtu,
                endpoint: outer.endpoint,
                through_mullvad: mullvad.is_some(),
            })
            .await
            .map_err(ConnectError::System)?;
        // That took a moment, and a computer that arrives somewhere is still getting its addresses. The
        // server drops a handshake that follows another one at once, and the next comes five seconds
        // later. So the first one only goes out over the network that the tunnel stays on.
        let now = self.underlay(&underlays, mullvad, address).await;
        if !permission.live() || network_changed(underlay.as_ref(), now.as_ref()) {
            return Err(ConnectError::Changed);
        }

        let config = self.config.resolved(outer.endpoint, assigned, mtu);
        let interface = self.interface.as_ref().expect("opened above");
        let receiver = SourceFilter::new(interface.receiver(), assigned.ipv4, assigned.ipv6);
        let socket = OneSocket::new(socket, permission.clone());
        let (device, requests, server) =
            start_device(config, codec, socket, interface.sender(), receiver)
                .await
                .map_err(ConnectError::Device)?;
        Ok(Connection {
            device,
            requests,
            server,
            permission,
            endpoint: address,
            interface: Own::new(
                underlays.interface(&self.names.interface).await,
                addresses_of(assigned),
            ),
            underlay,
            underlays,
        })
    }

    /// Have an interface with exactly this MTU and these addresses. Returns the addresses it
    /// got: none for IPv6 where the system has it switched off.
    async fn open_interface(
        &mut self,
        assigned: RelaySources,
        mtu: u16,
    ) -> Result<RelaySources, ConnectError> {
        if let Some(interface) = &self.interface
            && interface.fits(assigned, mtu)
        {
            return Ok(interface.assigned());
        }
        self.close_interface().await;
        let interface = Interface::open(&self.names.interface, assigned, mtu)
            .map_err(ConnectError::Interface)?;
        Ok(self.interface.insert(interface).assigned())
    }

    async fn close_interface(&mut self) {
        if let Some(interface) = self.interface.take() {
            interface.close().await;
        }
    }

    /// Watch a connection until it has to end. Also tells whether it ever had a handshake.
    async fn observe(
        &mut self,
        mullvad: Option<&MullvadTunnel>,
        connection: &mut Connection,
        mut search: Search,
    ) -> (End, bool) {
        let keepalive = self.config.keepalive;
        self.sleep.forget();
        let mut handshakes = HandshakeClock::start();
        let mut handshake = None;
        let mut last_handshake = Instant::now();
        let mut last_lookup = Instant::now();
        let mut lookup: Option<Lookup> = None;
        let is_name = self.config.endpoint_host.parse::<IpAddr>().is_err();
        let mut tick = tokio::time::interval(Duration::from_secs(1));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            let found = tokio::select! { biased;
                _ = self.inputs.changed() => return (End::Changed, handshake.is_some()),
                _ = connection.device.wait() => {
                    log::warn!("The interface of the WireGuard tunnel is gone");
                    self.problem = Some(Problem::SystemRefused);
                    return (End::Lost, handshake.is_some());
                }
                found = finished(&mut lookup) => Some(found),
                _ = tick.tick() => None,
            };
            if let Some(found) = found {
                lookup = None;
                if endpoint_moved(connection.endpoint, &found.unwrap_or_default()) {
                    log::info!("The WireGuard server has a new address");
                    return (End::Changed, handshake.is_some());
                }
                continue;
            }

            let new = handshakes.sample(&connection.device).await;
            if new.is_some() {
                // From now on only the profile decides about keepalives.
                let own = own_keepalive(keepalive);
                connection
                    .server
                    .set_keepalive(&connection.device, own)
                    .await;
                handshake = new;
                last_handshake = Instant::now();
                connection.requests.clear();
            }
            // The device does not notice that its interface was deleted or changed.
            let look = connection.underlays.look(&self.names.interface).await;
            if connection.interface.is_lost(&look) {
                log::warn!("Something changed or removed the interface of the WireGuard tunnel");
                self.problem = Some(Problem::SystemRefused);
                return (End::Lost, handshake.is_some());
            }
            // Mullvad can also lower the MTU of its interface while it is connected.
            let now = self
                .underlay(&connection.underlays, mullvad, connection.endpoint)
                .await;
            if network_changed(connection.underlay.as_ref(), now.as_ref()) {
                log::info!("The network under the WireGuard tunnel changed");
                return (End::Changed, handshake.is_some());
            }
            let offline = now.is_none();
            let now = connection.requests.now();
            let was_silent = search.is_silent();
            let next = search.next(Seen {
                now,
                waiting: connection.requests.waiting(now),
                answered: new.is_some(),
                online: !offline,
                slept: self.sleep.has_slept(),
            });
            let ask = keepalive_until_answered(keepalive);
            match next {
                Next::Wait => {}
                Next::Ask => connection.server.restart(&connection.device, ask).await,
                Next::BeQuiet => {
                    log::info!("The WireGuard server does not answer");
                    connection.server.restart(&connection.device, None).await;
                    connection.requests.clear();
                }
                Next::StartOver(searches) => {
                    log::info!("Looking for the WireGuard server again");
                    return (End::StartOver(searches), handshake.is_some());
                }
            }
            let silent = search.is_silent();
            let problem = problem_now(self.problem, offline, silent, handshake.is_some());
            if new.is_some() || silent != was_silent || problem != self.problem {
                match handshake {
                    Some(seconds) if !silent => {
                        self.problem = None;
                        let permission = connection.permission.clone();
                        self.publish(Observation::Connected(permission, seconds));
                    }
                    _ => self.connecting(problem),
                }
            }

            let has_request = connection.requests.waiting(now).is_some();
            let app_asks = search.is_quiet().then_some(has_request);
            if is_name
                && !offline
                && lookup.is_none()
                && wants_lookup(app_asks, last_handshake.elapsed(), last_lookup.elapsed())
            {
                last_lookup = Instant::now();
                lookup = Some(self.lookup(mullvad, &connection.permission));
                if search.is_quiet() {
                    // Until the next request, which comes only while an app needs one.
                    connection.requests.clear();
                }
            }
        }
    }
}

/// Start WireGuard over `socket`. With a `codec`, everything it sends is AmneziaWG, from the first
/// handshake on.
async fn start_device<S: IpSend, R: IpRecv>(
    config: HomeDeviceConfig,
    codec: Option<Arc<Codec>>,
    socket: OneSocket,
    send: S,
    receive: R,
) -> Result<(DeviceOver<S, R>, Requests, Server), gotatun::device::Error> {
    let requests = Requests::new();
    let server = Server {
        peer: config.peer,
        timer_params: config.timer_params,
    };
    let ask = keepalive_until_answered(config.keepalive);
    let device = DeviceBuilder::new()
        .with_private_key(StaticSecret::from(config.private_key.to_bytes()))
        .with_peer(server.with_keepalive(ask))
        .with_udp(NotesRequests {
            inner: WireUdp::new(socket, codec),
            requests: requests.clone(),
        })
        .with_ip_pair(send, receive)
        .build()
        .await?;
    Ok((device, requests, server))
}

/// The result of a running lookup. Waits forever if there is none.
async fn finished(lookup: &mut Option<Lookup>) -> io::Result<Vec<IpAddr>> {
    match lookup {
        Some(lookup) => lookup.await,
        None => std::future::pending().await,
    }
}

/// Whether the server can have another address by now. In a pause that matters only for an app,
/// which `app_asks` tells, and which does not wait until the last handshake is old.
fn wants_lookup(app_asks: Option<bool>, handshake: Duration, last_lookup: Duration) -> bool {
    last_lookup >= LOOKUP_INTERVAL && app_asks.unwrap_or(handshake >= STALE_HANDSHAKE)
}

/// The profile's MTU, or else what the network under the tunnel carries, up to WireGuard's
/// usual 1420.
fn direct_limits(
    config: &HomeRoamingConfig,
    link_mtu: Option<u32>,
    endpoint_is_ipv6: bool,
) -> Option<(u16, RelaySources)> {
    let wanted = config
        .configured_mtu
        .unwrap_or_else(|| default_direct_mtu(link_mtu, config.data_padding()));
    config.usable_at(config.direct_mtu(endpoint_is_ipv6, Some(wanted)))
}

/// Leaves room for the larger outer headers, those of IPv6.
fn default_direct_mtu(link: Option<u32>, padding: u16) -> u16 {
    let link = u16::try_from(link.unwrap_or(1500).min(1500)).expect("limited above");
    link.saturating_sub(80).saturating_sub(padding)
}

/// One address per family, the last one of each.
fn sources_of(addresses: &[IpAddr]) -> RelaySources {
    let mut sources = RelaySources {
        ipv4: None,
        ipv6: None,
    };
    for address in addresses {
        match address {
            IpAddr::V4(address) => sources.ipv4 = Some(*address),
            IpAddr::V6(address) => sources.ipv6 = Some(*address),
        }
    }
    sources
}

fn addresses_of(assigned: RelaySources) -> Vec<IpAddr> {
    let ipv4 = assigned.ipv4.map(IpAddr::from);
    ipv4.into_iter()
        .chain(assigned.ipv6.map(IpAddr::from))
        .collect()
}

/// What to say about a connection that is watched, after `before`.
fn problem_now(
    before: Option<Problem>,
    offline: bool,
    silent: bool,
    had_handshake: bool,
) -> Option<Problem> {
    if offline {
        Some(Problem::NoNetwork)
    } else if silent {
        Some(Problem::NoAnswer)
    } else {
        // It is asked again, and has not answered yet.
        before.filter(|problem| *problem == Problem::NoAnswer && !had_handshake)
    }
}

/// Losing the network is no reason to connect again, getting a different one is.
fn network_changed(before: Option<&Underlay>, now: Option<&Underlay>) -> bool {
    now.is_some() && now != before
}

/// A name with several addresses can list them in any order.
fn endpoint_moved(current: IpAddr, found: &[IpAddr]) -> bool {
    !found.is_empty() && !found.contains(&current)
}

fn retry_delay(failures: u32) -> Duration {
    Duration::from_secs(1)
        .saturating_mul(2_u32.saturating_pow(failures))
        .min(LONGEST_RETRY)
}

/// The step that failed and the system's reason. Settings errors name a field, never a value.
fn describe(error: &ConnectError) -> String {
    use talpid_error::ErrorExt;
    error.display_chain()
}

#[cfg(test)]
mod tests;
