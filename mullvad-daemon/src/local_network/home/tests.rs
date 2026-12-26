//! What the Home on/off/pause policy does today. The carrier and the key store
//! are fakes; the policy, its lock and its worker are the production ones.
use super::*;
use crate::{
    local_delivery::DeliveryBuffers,
    local_network::ensure_home_worker,
    settings::home_tunnel::{CredentialRef, Unavailable},
};
use futures::FutureExt;
use mullvad_types::settings::local_network_access::{
    LocalBypassRule, SsidIdentity,
    home_tunnel::{HomeConditions, HomePauseReason},
    split_dns::SplitDnsPolicy,
};
use std::{
    sync::{
        TryLockError,
        atomic::{AtomicBool, Ordering::SeqCst},
        mpsc,
    },
    time::Duration,
};
use talpid_netstack::buffer_budget::BufferBudget;
use talpid_tunnel::{packet_attachment::AttachmentMode, tun_provider::blocking_config};
use talpid_types::{
    local_network::{LocalNetworkSnapshot, LocalPhysicalNetwork, LocalPhysicalPrefix},
    relay_flow::{RelayCaptureGeneration, RelayCaptureOwner, RelaySources},
};
use tokio::sync::watch;
use uuid::Uuid;

const WIFI: i32 = HomeNetworkObservation::WIFI;
const ETHERNET: i32 = 2;
/// Handles in [`inventory`], and one that is missing from it.
const HOME_WIFI: i64 = 1;
const OTHER_WIFI: i64 = 2;
const UNLISTED_WIFI: i64 = 9;

/// Carriers and keys are named by the profile's secret reference.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Event {
    Published,
    Read(u128),
    Spawned(u128, Option<IpAddr>),
    Revoked(u128),
    Stopping(u128),
    Joined(u128),
}
use Event::*;

#[derive(Clone, Copy)]
enum Keys {
    Available,
    Missing,
    Broken,
}

/// Records what the policy asks of its carriers and its key store.
struct World {
    events: watch::Sender<Vec<Event>>,
    hold_join: watch::Sender<bool>,
    fail_join: AtomicBool,
    keys: Mutex<Keys>,
    /// Holds the next key read until the sender fires.
    read_gate: Mutex<Option<mpsc::Receiver<()>>>,
    carrier_state: Mutex<HomeTunnelState>,
    dns_attached: AtomicBool,
}

impl World {
    fn record(&self, event: Event) {
        self.events.send_modify(|events| events.push(event));
    }

    fn take(&self) -> Vec<Event> {
        self.events.send_replace(vec![])
    }

    async fn wait_for(&self, event: Event) {
        let mut events = self.events.subscribe();
        bounded(events.wait_for(|events| events.contains(&event)))
            .await
            .unwrap();
    }

    fn hold_next_read(&self) -> mpsc::Sender<()> {
        let (release, gate) = mpsc::channel();
        *self.read_gate.lock().unwrap() = Some(gate);
        release
    }
}

impl Vault for World {
    fn stage(&self, _: CredentialRef, _: &Credentials) -> Result<(), Unavailable> {
        panic!("the policy never writes keys")
    }
    fn read(&self, reference: CredentialRef) -> Result<Credentials, Unavailable> {
        let keys = *self.keys.lock().unwrap();
        let gate = self.read_gate.lock().unwrap().take();
        self.record(Read(reference.secret.as_u128()));
        if let Some(gate) = gate {
            gate.recv().unwrap();
        }
        match keys {
            Keys::Available => Ok(Credentials::new(&[7; 32], None)),
            Keys::Missing => Err(Unavailable),
            Keys::Broken => panic!("test key store failure"),
        }
    }
    fn discard(&self, _: CredentialRef) {
        panic!("the policy never discards keys")
    }
    fn retire_profile(&self, _: Uuid) -> Result<(), Unavailable> {
        panic!("the policy never retires keys")
    }
}

struct FakeCarrier {
    secret: u128,
    target: RelayTargetId,
    world: Arc<World>,
}

#[derive(Debug, Eq, PartialEq)]
struct FakeLease {
    secret: u128,
    resolver: IpAddr,
    sink: u64,
}

impl HomeCarrier for FakeCarrier {
    type Runtime = Arc<World>;
    type Config = u128;
    type DnsLease = FakeLease;

    fn configure(credentials: Credentials, profile: HomeTunnel) -> u128 {
        assert_eq!(credentials.as_bytes()[1..33], [7; 32]);
        profile.secret_ref.as_u128()
    }
    fn spawn(
        world: &Arc<World>,
        target: RelayTargetId,
        secret: u128,
        resolver: Option<IpAddr>,
        status_changed: Arc<Notify>,
    ) -> Self {
        world.record(Spawned(secret, resolver));
        status_changed.notify_one();
        Self {
            secret,
            target,
            world: world.clone(),
        }
    }
    fn revoke(&self) {
        self.world.record(Revoked(self.secret));
    }
    async fn stop(self) -> io::Result<()> {
        self.world.record(Stopping(self.secret));
        let mut hold = self.world.hold_join.subscribe();
        hold.wait_for(|hold| !hold).await.unwrap();
        if self.world.fail_join.load(SeqCst) {
            return Err(io::Error::other("test join failure"));
        }
        self.world.record(Joined(self.secret));
        Ok(())
    }
    fn state(&self) -> HomeTunnelState {
        self.world.carrier_state.lock().unwrap().clone()
    }
    fn pin_dns(&self, capture: &RelayCapture, resolver: IpAddr) -> Option<FakeLease> {
        self.world.dns_attached.load(SeqCst).then(|| FakeLease {
            secret: self.secret,
            resolver,
            sink: capture.sink().unwrap().identity().generation,
        })
    }
}

/// What one call did, observed without a worker to consume the wake-ups.
#[derive(Debug, Eq, PartialEq)]
struct Effects {
    restarts: u64,
    revoked: bool,
    worker_woken: bool,
    status_woken: bool,
}
const NOTHING: Effects = Effects {
    restarts: 0,
    revoked: false,
    worker_woken: false,
    status_woken: false,
};
const STATUS_ONLY: Effects = Effects {
    status_woken: true,
    ..NOTHING
};
const RESTART: Effects = Effects {
    restarts: 1,
    revoked: true,
    worker_woken: true,
    status_woken: true,
};

struct Harness {
    world: Arc<World>,
    policy: Arc<HomePolicyOwner<FakeCarrier>>,
}

impl Harness {
    fn new() -> Self {
        Self {
            world: Arc::new(World {
                events: watch::channel(vec![]).0,
                hold_join: watch::channel(false).0,
                fail_join: AtomicBool::new(false),
                keys: Mutex::new(Keys::Available),
                read_gate: Mutex::default(),
                carrier_state: Mutex::new(HomeTunnelState::Connecting),
                dns_attached: AtomicBool::new(true),
            }),
            policy: Arc::default(),
        }
    }

    fn commit(&self, policy: &LocalNetworkAccess) {
        self.policy
            .commit(policy, |_| self.world.record(Event::Published));
    }

    fn start(&self) -> JoinHandle<io::Result<()>> {
        self.policy.start(self.world.clone(), self.world.clone())
    }

    /// Start the worker and wait for the committed profile's carrier.
    async fn running(&self, secret: u128, resolver: Option<IpAddr>) -> JoinHandle<io::Result<()>> {
        let worker = self.start();
        self.world.wait_for(Spawned(secret, resolver)).await;
        self.world.take();
        worker
    }

    /// Stand in for a running tunnel when no worker is needed.
    fn install_carrier(&self) {
        let mut intent = self.policy.intent.lock().unwrap();
        let Some(&id) = intent.order.first() else {
            return;
        };
        if let Some(entry) = intent.tunnels.get_mut(&id) {
            entry.carrier = Some(FakeCarrier {
                secret: 0,
                target: entry.target,
                world: self.world.clone(),
            });
        }
    }

    fn select(&self, network: Option<HomeNetworkObservation>) {
        self.policy.observe_selected(network.as_ref());
    }

    fn sample(&self, snapshot: LocalNetworkSnapshot) {
        self.policy
            .observe_local(&AuthorityObservation::Published(Some(Arc::new(snapshot))));
    }

    fn witness(&self, snapshot: LocalNetworkSnapshot) {
        self.policy
            .observe_local(&AuthorityObservation::Revalidate(Arc::new(snapshot)));
    }

    fn decision(&self) -> HomeConditionDecision {
        let intent = self.policy.intent.lock().unwrap();
        let id = intent.order[0];
        intent.tunnels[&id].decision.clone()
    }

    fn effects_of(&self, act: impl FnOnce()) -> Effects {
        let woken = |notify: &Notify| notify.notified().now_or_never().is_some();
        let revision = || self.policy.intent.lock().unwrap().revision;
        woken(&self.policy.changed);
        woken(&self.policy.status_changed);
        self.world.take();
        let before = revision();
        act();
        Effects {
            restarts: revision() - before,
            revoked: self.world.events.borrow().contains(&Revoked(0)),
            worker_woken: woken(&self.policy.changed),
            status_woken: woken(&self.policy.status_changed),
        }
    }
}

async fn bounded<T>(future: impl Future<Output = T>) -> T {
    tokio::time::timeout(Duration::from_secs(30), future)
        .await
        .expect("the policy did not get there")
}

/// Let the worker run until it waits. This does not wait for a key read on
/// another thread, so a test that expects none also has to compare the full
/// event list after its next change.
async fn settle() {
    for _ in 0..64 {
        tokio::task::yield_now().await;
    }
}

fn profile(secret: u128) -> HomeTunnel {
    HomeTunnel {
        id: Uuid::from_u128(1),
        enabled: true,
        route_through_mullvad: false,
        conditions: HomeConditions::default(),
        routed_prefixes: vec!["10.0.2.0/24".parse().unwrap()],
        peer_allowed_ips: vec!["10.0.0.0/8".parse().unwrap()],
        addresses: vec!["10.0.3.2/32".parse().unwrap()],
        endpoint_host: "192.0.2.10".into(),
        endpoint_port: 51820,
        peer_public_key: [1; 32],
        persistent_keepalive: None,
        mtu: None,
        dns_servers: vec![],
        secret_ref: Uuid::from_u128(secret),
    }
}

fn enabled(secret: u128) -> LocalNetworkAccess {
    LocalNetworkAccess {
        home_tunnels: vec![profile(secret)],
        ..Default::default()
    }
}

fn disabled(secret: u128) -> LocalNetworkAccess {
    let mut policy = enabled(secret);
    policy.home_tunnels[0].enabled = false;
    policy
}

fn resolver() -> IpAddr {
    "10.0.3.53".parse().unwrap()
}

fn association() -> TunnelDnsAssociation {
    TunnelDnsAssociation {
        profile_id: Some(Uuid::from_u128(1)),
    }
}

fn with_dns(secret: u128, resolver: IpAddr) -> LocalNetworkAccess {
    let mut policy = enabled(secret);
    policy.split_dns = SplitDnsPolicy {
        enabled: true,
        suffixes: vec!["home.".into()],
        home_resolver: Some(resolver),
        local_rule_id: None,
        home_tunnel: Some(association()),
        path_mode: None,
    };
    assert!(policy.validate().is_ok());
    policy
}

fn home_ssid() -> SsidIdentity {
    SsidIdentity::from_bytes(b"home".to_vec()).unwrap()
}

fn conditional(mode: HomeConditionMode, ssids: bool, cidrs: bool) -> LocalNetworkAccess {
    let mut policy = enabled(1);
    policy.home_tunnels[0].conditions = HomeConditions {
        enabled: true,
        mode,
        ssids: ssids.then(home_ssid).into_iter().collect(),
        cidrs: cidrs
            .then(|| "10.4.0.0/16".parse().unwrap())
            .into_iter()
            .collect(),
    };
    assert!(policy.validate().is_ok());
    policy
}

fn selected(handle: i64, transport: i32, address: &str) -> Option<HomeNetworkObservation> {
    Some(HomeNetworkObservation {
        handle,
        transport,
        addresses: vec![LocalPhysicalPrefix {
            address: address.parse().unwrap(),
            prefix_length: 24,
        }],
    })
}

fn wifi(handle: i64) -> Option<HomeNetworkObservation> {
    selected(handle, WIFI, "192.0.2.5")
}

/// `HOME_WIFI` carries the given name, `OTHER_WIFI` always "cafe".
fn inventory(home: Option<&str>) -> LocalNetworkSnapshot {
    let network = |handle, name: Option<&str>| LocalPhysicalNetwork {
        network_handle: handle,
        transport: WIFI,
        capabilities_fresh: true,
        links_fresh: true,
        blocked: false,
        interface_index: 1,
        addresses: vec![],
        routes: vec![],
        ssid_hex: name.map(|name| {
            SsidIdentity::from_bytes(name.as_bytes().to_vec())
                .unwrap()
                .encoded_bytes()
        }),
    };
    LocalNetworkSnapshot {
        sequence: 1,
        authority_revision: 1,
        observer_running: true,
        local_ready: true,
        fine_ready: true,
        background_ready: true,
        location_enabled: true,
        location_allowed: true,
        networks: vec![network(HOME_WIFI, home), network(OTHER_WIFI, Some("cafe"))],
    }
}

fn broker() -> AttachmentBroker {
    let buffers = DeliveryBuffers::new();
    let broker =
        AttachmentBroker::new(buffers._application, buffers._capture, buffers._control).unwrap();
    broker.set_mode(AttachmentMode::ManagedRequired).unwrap();
    broker
}

/// Mullvad connected and accepted by the state machine, until this is dropped.
async fn verified_mullvad(broker: &AttachmentBroker) -> impl Sized + use<> {
    let config = blocking_config();
    let sources = RelaySources {
        ipv4: Some("10.0.0.1".parse().unwrap()),
        ipv6: Some("fd00::1".parse().unwrap()),
    };
    let mtu = config.mtu;
    let mut request = broker.request_capture(config).unwrap();
    let pending = broker.pending_request().unwrap();
    let lease = broker.open_capture(Some(&pending)).unwrap();
    let receipt = lease
        .bind_observed_identity("tun7", 1, sources, mtu)
        .unwrap();
    broker.acknowledge(&pending, &receipt).unwrap();
    let receipt = bounded(request.configured()).await.unwrap();
    let carrier = broker.acquire(&receipt).unwrap();
    carrier.control.activate().unwrap();
    let connected = carrier
        .control
        .mullvad_candidate()
        .connected(vec!["10.64.0.1".parse().unwrap()])
        .unwrap();
    (connected, carrier, request, lease)
}

// --- Commit ---

#[test]
fn home_policy_commit_restarts_only_for_the_enabled_tunnel_and_its_resolver() {
    let harness = Harness::new();
    let other_resolver = "10.0.3.54".parse().unwrap();
    let rule = LocalBypassRule {
        id: Uuid::from_u128(5),
        name: String::new(),
        enabled: true,
        cidrs: vec!["10.9.0.0/16".parse().unwrap()],
        ssid_ids: vec![],
    };
    let dns_by_rule = {
        let mut policy = with_dns(1, "10.9.0.53".parse().unwrap());
        policy.rules = vec![rule.clone()];
        policy.split_dns.home_tunnel = None;
        policy.split_dns.local_rule_id = Some(rule.id);
        assert!(policy.validate().is_ok());
        policy
    };
    let unrelated_rule = LocalNetworkAccess {
        enabled: true,
        rules: vec![rule.clone()],
        ..enabled(1)
    };
    // Same tunnel as the step before it, so only validity can restart it.
    let invalid_rule = {
        let mut policy = LocalNetworkAccess {
            rules: vec![rule.clone()],
            ..enabled(2)
        };
        policy.rules[0].cidrs.clear();
        assert!(policy.validate().is_err());
        policy
    };
    let removed = LocalNetworkAccess::default();

    for (step, policy, expected) in [
        ("no profile", &removed, NOTHING),
        ("added, off", &disabled(1), STATUS_ONLY),
        ("edited while off", &disabled(2), NOTHING),
        ("on", &enabled(1), RESTART),
        ("on again", &enabled(1), NOTHING),
        ("unrelated Local rule", &unrelated_rule, NOTHING),
        ("tunnel DNS on", &with_dns(1, resolver()), RESTART),
        ("same resolver", &with_dns(1, resolver()), NOTHING),
        ("other resolver", &with_dns(1, other_resolver), RESTART),
        ("DNS by Local rule only", &dns_by_rule, RESTART),
        ("DNS off", &enabled(1), NOTHING),
        ("new key", &enabled(2), RESTART),
        ("invalid policy counts as off", &invalid_rule, RESTART),
        ("still invalid", &invalid_rule, NOTHING),
        ("valid again", &enabled(2), RESTART),
        ("off", &disabled(2), RESTART),
        ("removed while off", &removed, STATUS_ONLY),
        // Newly added profile had no prior carrier to revoke.
        ("added, on", &enabled(3), Effects { revoked: false, ..RESTART }),
        ("removed while on", &removed, RESTART),
    ] {
        harness.install_carrier();
        assert_eq!(
            harness.effects_of(|| harness.commit(policy)),
            expected,
            "{step}"
        );
        assert_eq!(
            harness
                .world
                .events
                .borrow()
                .iter()
                .filter(|event| **event == Published)
                .count(),
            1,
            "{step}: routes are published for every commit"
        );
    }
}

#[test]
fn home_policy_commit_after_stop_publishes_routes_and_starts_nothing() {
    let harness = Harness::new();
    harness.commit(&enabled(1));
    harness.install_carrier();
    assert_eq!(
        harness.effects_of(|| harness.policy.revoke()),
        Effects {
            restarts: 0,
            ..RESTART
        }
    );
    assert_eq!(harness.effects_of(|| harness.commit(&enabled(2))), NOTHING);
    assert_eq!(harness.world.take(), [Published]);
    harness.commit(&conditional(HomeConditionMode::PauseOnMatch, true, true));
    assert_eq!(harness.effects_of(|| harness.select(None)), NOTHING);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn home_policy_publishes_routes_before_the_new_tunnel_can_start() {
    let harness = Harness::new();
    harness.commit(&enabled(1));
    let worker = harness.running(1, None).await;
    harness.policy.commit(&enabled(2), |_| {
        assert!(
            matches!(
                harness.policy.intent.try_lock(),
                Err(TryLockError::WouldBlock)
            ),
            "the worker could start the new tunnel before its routes"
        );
        assert_eq!(*harness.world.events.borrow(), [Revoked(1)]);
        harness.world.record(Published);
    });
    harness.world.wait_for(Spawned(2, None)).await;
    assert_eq!(
        harness.world.take(),
        [
            Revoked(1),
            Published,
            Stopping(1),
            Joined(1),
            Read(2),
            Spawned(2, None)
        ]
    );
    harness.policy.revoke();
    bounded(worker).await.unwrap().unwrap();
}

// --- Conditions ---

#[test]
fn home_policy_conditions_restart_only_when_crossing_allow() {
    use HomeConditionDecision::{Allow, Pause, WaitForNetwork};
    let pause_on_match = [
        (wifi(OTHER_WIFI), Allow),
        (
            wifi(HOME_WIFI),
            Pause(HomePauseReason::MatchingSsid(home_ssid())),
        ),
        (
            selected(3, ETHERNET, "10.4.1.2"),
            Pause(HomePauseReason::MatchingCidr(
                "10.4.0.0/16".parse().unwrap(),
            )),
        ),
        (None, WaitForNetwork),
    ];
    let connect_on_match = [
        (wifi(HOME_WIFI), Allow),
        (wifi(OTHER_WIFI), Pause(HomePauseReason::NoMatch)),
        (wifi(UNLISTED_WIFI), Pause(HomePauseReason::Unknown)),
        (None, WaitForNetwork),
    ];
    for (mode, networks) in [
        (HomeConditionMode::PauseOnMatch, pause_on_match),
        (HomeConditionMode::ConnectOnlyOnMatch, connect_on_match),
    ] {
        for (from, old) in &networks {
            for (to, new) in &networks {
                let harness = Harness::new();
                harness.sample(inventory(Some("home")));
                harness.commit(&conditional(mode, true, true));
                harness.select(from.clone());
                assert_eq!(harness.decision(), *old);
                harness.install_carrier();
                let effects = harness.effects_of(|| harness.select(to.clone()));
                assert_eq!(harness.decision(), *new);
                assert_eq!(
                    effects,
                    if (*old == Allow) == (*new == Allow) {
                        STATUS_ONLY
                    } else {
                        RESTART
                    },
                    "{mode:?}: {old:?} -> {new:?}"
                );
            }
        }
    }
}

#[test]
fn home_policy_network_changes_without_a_profile_wake_nobody() {
    let harness = Harness::new();
    assert_eq!(
        harness.effects_of(|| {
            harness.select(wifi(HOME_WIFI));
            harness.sample(inventory(Some("home")));
        }),
        NOTHING
    );
    // What was seen before the commit still decides.
    harness.commit(&conditional(HomeConditionMode::PauseOnMatch, true, false));
    assert_eq!(
        harness.decision(),
        HomeConditionDecision::Pause(HomePauseReason::MatchingSsid(home_ssid()))
    );
}

#[test]
fn home_policy_incomplete_sample_can_pause_but_not_resume() {
    let paused = HomeConditionDecision::Pause(HomePauseReason::MatchingSsid(home_ssid()));
    let harness = Harness::new();
    harness.commit(&conditional(HomeConditionMode::PauseOnMatch, true, false));
    harness.sample(inventory(None));
    harness.select(wifi(HOME_WIFI));
    assert_eq!(harness.decision(), HomeConditionDecision::Allow);
    harness.install_carrier();

    assert_eq!(
        harness.effects_of(|| harness.witness(inventory(Some("home")))),
        RESTART,
        "a match pauses at once"
    );
    assert_eq!(harness.decision(), paused);
    assert_eq!(
        harness.effects_of(|| harness.witness(inventory(Some("cafe")))),
        NOTHING,
        "another name has to be confirmed first"
    );
    assert_eq!(harness.decision(), paused);
    assert_eq!(
        harness.effects_of(|| harness.sample(inventory(Some("cafe")))),
        RESTART
    );
    assert_eq!(harness.decision(), HomeConditionDecision::Allow);
}

#[test]
fn home_policy_pending_wifi_name_keeps_a_pause() {
    let paused = HomeConditionDecision::Pause(HomePauseReason::MatchingSsid(home_ssid()));
    let paused_with_pending_name = |ssids, cidrs| {
        let harness = Harness::new();
        harness.commit(&conditional(HomeConditionMode::PauseOnMatch, ssids, cidrs));
        harness.sample(inventory(Some("home")));
        harness.select(selected(HOME_WIFI, WIFI, "10.4.1.2"));
        assert_ne!(harness.decision(), HomeConditionDecision::Allow);
        harness.witness(inventory(Some("home")));
        harness.install_carrier();
        harness
    };

    let harness = paused_with_pending_name(true, false);
    assert_eq!(
        harness.effects_of(|| harness.select(wifi(HOME_WIFI))),
        STATUS_ONLY
    );
    assert_eq!(harness.decision(), paused);
    // An edit restarts the worker, but it stays paused.
    let mut edited = conditional(HomeConditionMode::PauseOnMatch, true, false);
    edited.home_tunnels[0].mtu = Some(1300);
    assert_eq!(harness.effects_of(|| harness.commit(&edited)), RESTART);
    assert_eq!(harness.decision(), paused);
    assert_eq!(
        harness.effects_of(|| harness.sample(inventory(Some("cafe")))),
        RESTART
    );
    assert_eq!(harness.decision(), HomeConditionDecision::Allow);

    // Nothing to wait for: no name in the conditions, or not on Wi-Fi.
    for (ssids, cidrs, next) in [
        (false, true, wifi(HOME_WIFI)),
        (true, false, selected(3, ETHERNET, "192.0.2.5")),
    ] {
        let harness = paused_with_pending_name(ssids, cidrs);
        assert_eq!(harness.effects_of(|| harness.select(next)), RESTART);
        assert_eq!(harness.decision(), HomeConditionDecision::Allow);
    }
}

/// A matching range is enough for "only on match", whatever the name turns out
/// to be.
#[test]
fn home_policy_range_match_resumes_while_the_wifi_name_is_pending() {
    let harness = Harness::new();
    harness.commit(&conditional(
        HomeConditionMode::ConnectOnlyOnMatch,
        true,
        true,
    ));
    harness.sample(inventory(Some("cafe")));
    harness.select(wifi(HOME_WIFI));
    harness.witness(inventory(Some("cafe")));
    assert_eq!(
        harness.decision(),
        HomeConditionDecision::Pause(HomePauseReason::NoMatch)
    );
    harness.install_carrier();
    assert_eq!(
        harness.effects_of(|| harness.select(selected(HOME_WIFI, WIFI, "10.4.1.2"))),
        RESTART
    );
    assert_eq!(harness.decision(), HomeConditionDecision::Allow);
}

/// Today's behavior in three corners that look surprising. Kept as they are.
#[test]
fn home_policy_missing_wifi_name_today() {
    let paused = HomeConditionDecision::Pause(HomePauseReason::MatchingSsid(home_ssid()));

    // "Pause on this Wi-Fi" resumes when the observer goes away.
    for lost in [
        None,
        Some(Arc::new(LocalNetworkSnapshot {
            observer_running: false,
            ..inventory(Some("home"))
        })),
    ] {
        let harness = Harness::new();
        harness.commit(&conditional(HomeConditionMode::PauseOnMatch, true, false));
        harness.sample(inventory(Some("home")));
        harness.select(wifi(HOME_WIFI));
        assert_eq!(harness.decision(), paused);
        harness.install_carrier();
        assert_eq!(
            harness.effects_of(|| harness
                .policy
                .observe_local(&AuthorityObservation::Published(lost))),
            RESTART
        );
        assert_eq!(harness.decision(), HomeConditionDecision::Allow);
    }

    // Turning the tunnel on while the name is pending does not see the match.
    let harness = Harness::new();
    let on = conditional(HomeConditionMode::PauseOnMatch, true, false);
    let mut off = on.clone();
    off.home_tunnels[0].enabled = false;
    harness.commit(&off);
    harness.sample(inventory(Some("home")));
    harness.select(wifi(HOME_WIFI));
    harness.witness(inventory(Some("home")));
    harness.commit(&on);
    assert_eq!(harness.decision(), HomeConditionDecision::Allow);
    harness.sample(inventory(Some("home")));
    assert_eq!(harness.decision(), paused);

    // "Only on this Wi-Fi" stops while the name is pending.
    let harness = Harness::new();
    harness.commit(&conditional(
        HomeConditionMode::ConnectOnlyOnMatch,
        true,
        false,
    ));
    harness.sample(inventory(Some("home")));
    harness.select(wifi(HOME_WIFI));
    harness.install_carrier();
    assert_eq!(
        harness.effects_of(|| harness.witness(inventory(Some("home")))),
        NOTHING
    );
    assert_eq!(
        harness.effects_of(|| harness.select(wifi(HOME_WIFI))),
        RESTART
    );
    assert_eq!(
        harness.decision(),
        HomeConditionDecision::Pause(HomePauseReason::Unknown)
    );
    harness.sample(inventory(Some("home")));
    assert_eq!(harness.decision(), HomeConditionDecision::Allow);
}

// --- Worker ---

#[tokio::test]
async fn home_worker_joins_the_old_carrier_before_reading_the_next_key() {
    let harness = Harness::new();
    harness.commit(&enabled(1));
    let worker = harness.running(1, None).await;

    harness.world.hold_join.send_replace(true);
    harness.commit(&with_dns(2, resolver()));
    harness.world.wait_for(Stopping(1)).await;
    settle().await;
    assert_eq!(harness.world.take(), [Revoked(1), Published, Stopping(1)]);

    // Changes made while joining are not started one by one.
    harness.commit(&with_dns(3, resolver()));
    harness.commit(&with_dns(4, resolver()));
    harness.world.hold_join.send_replace(false);
    harness.world.wait_for(Spawned(4, Some(resolver()))).await;
    assert_eq!(
        harness.world.take(),
        [
            Published,
            Published,
            Joined(1),
            Read(4),
            Spawned(4, Some(resolver()))
        ]
    );

    // Waking up without a change leaves the carrier alone.
    harness.policy.changed.notify_one();
    settle().await;
    assert!(harness.world.take().is_empty());

    harness.policy.revoke();
    bounded(worker).await.unwrap().unwrap();
    assert_eq!(harness.world.take(), [Revoked(4), Stopping(4), Joined(4)]);
}

#[tokio::test]
async fn home_worker_drops_a_key_read_for_an_old_revision() {
    for keys in [Keys::Available, Keys::Missing] {
        let harness = Harness::new();
        harness.commit(&enabled(1));
        *harness.world.keys.lock().unwrap() = keys;
        let release = harness.world.hold_next_read();
        let worker = harness.start();
        harness.world.wait_for(Read(1)).await;

        *harness.world.keys.lock().unwrap() = Keys::Available;
        harness.commit(&enabled(2));
        release.send(()).unwrap();
        harness.world.wait_for(Spawned(2, None)).await;
        assert_eq!(
            harness.world.take(),
            [Published, Read(1), Published, Read(2), Spawned(2, None)]
        );
        assert_eq!(
            harness.policy.sample_status(&broker()).0.state,
            HomeTunnelState::Connecting,
            "a stale failure is not reported"
        );
        harness.policy.revoke();
        bounded(worker).await.unwrap().unwrap();
    }
}

#[tokio::test]
async fn home_worker_stopped_during_a_key_read_starts_nothing() {
    let harness = Harness::new();
    harness.commit(&enabled(1));
    let release = harness.world.hold_next_read();
    let worker = harness.start();
    harness.world.wait_for(Read(1)).await;
    harness.policy.revoke();
    release.send(()).unwrap();
    bounded(worker).await.unwrap().unwrap();
    assert_eq!(harness.world.take(), [Published, Read(1)]);
}

#[tokio::test]
async fn home_worker_pause_joins_the_carrier_and_resume_reads_the_key_again() {
    let harness = Harness::new();
    harness.sample(inventory(Some("home")));
    harness.select(wifi(OTHER_WIFI));
    harness.commit(&conditional(HomeConditionMode::PauseOnMatch, true, false));
    let worker = harness.running(1, None).await;

    harness.select(wifi(HOME_WIFI));
    harness.world.wait_for(Joined(1)).await;
    settle().await;
    assert_eq!(harness.world.take(), [Revoked(1), Stopping(1), Joined(1)]);

    harness.select(wifi(OTHER_WIFI));
    harness.world.wait_for(Spawned(1, None)).await;
    assert_eq!(harness.world.take(), [Read(1), Spawned(1, None)]);
    harness.policy.revoke();
    bounded(worker).await.unwrap().unwrap();
}

#[tokio::test]
async fn home_worker_failure_is_replaced_and_the_same_intent_starts_again() {
    for join_fails in [true, false] {
        let harness = Harness::new();
        harness.commit(&enabled(1));
        let failed = if join_fails {
            let worker = harness.running(1, None).await;
            harness.world.fail_join.store(true, SeqCst);
            harness.commit(&enabled(2));
            worker
        } else {
            *harness.world.keys.lock().unwrap() = Keys::Broken;
            harness.commit(&enabled(2));
            harness.start()
        };
        let mut worker = Some(failed);
        bounded(async {
            while !worker.as_ref().unwrap().is_finished() {
                tokio::task::yield_now().await;
            }
        })
        .await;
        harness.world.fail_join.store(false, SeqCst);
        *harness.world.keys.lock().unwrap() = Keys::Available;
        harness.world.take();

        // As in `refresh_home`: the committed policy has not changed.
        ensure_home_worker(&mut worker, || {
            harness.policy.commit(&enabled(2), |_| {});
            harness.start()
        });
        harness.world.wait_for(Spawned(2, None)).await;
        assert_eq!(harness.world.take(), [Read(2), Spawned(2, None)]);
        harness.policy.revoke();
        bounded(worker.unwrap()).await.unwrap().unwrap();
    }
}

#[tokio::test]
async fn home_worker_missing_key_is_reported_and_waits_for_a_change() {
    let harness = Harness::new();
    let broker = broker();
    harness.commit(&enabled(1));
    *harness.world.keys.lock().unwrap() = Keys::Missing;
    let worker = harness.start();
    bounded(async {
        while harness.policy.sample_status(&broker).0.state
            != HomeTunnelState::CredentialsUnavailable
        {
            harness.policy.status_changed.notified().await;
        }
    })
    .await;
    harness.world.take();

    *harness.world.keys.lock().unwrap() = Keys::Available;
    harness.commit(&enabled(1));
    settle().await;
    assert_eq!(harness.world.take(), [Published], "no retry by itself");

    harness.commit(&enabled(2));
    assert_eq!(
        harness.policy.sample_status(&broker).0.state,
        HomeTunnelState::Connecting,
        "a change clears the old failure"
    );
    harness.world.wait_for(Spawned(2, None)).await;
    assert_eq!(harness.world.take(), [Published, Read(2), Spawned(2, None)]);
    harness.policy.revoke();
    bounded(worker).await.unwrap().unwrap();
}

// --- Status ---

#[tokio::test]
async fn home_status_order_and_revision() {
    use HomeTunnelState::*;
    let harness = Harness::new();
    let broker = broker();
    let mut last: Option<HomeTunnelStatus> = None;
    let mut expect = |state: HomeTunnelState, why: &str| {
        let (status, changed) = harness.policy.sample_status(&broker);
        assert_eq!(status.state, state, "{why}");
        let same = last.as_ref().is_some_and(|last| last.state == state);
        assert_eq!(changed, !same, "{why}");
        assert_eq!(
            status.revision,
            last.as_ref().map_or(0, |last| last.revision) + u64::from(!same),
            "{why}"
        );
        last = Some(status);
    };
    let intent = || harness.policy.intent.lock().unwrap();
    let carrier_says = |state| *harness.world.carrier_state.lock().unwrap() = state;
    let connected = Connected {
        last_handshake_unix_seconds: 7,
    };

    // Every reason at once, then remove the strongest one each time.
    let mut through_mullvad = profile(1);
    through_mullvad.route_through_mullvad = true;
    let id = through_mullvad.id;
    harness.commit(&disabled(1));
    harness.install_carrier();
    carrier_says(connected.clone());
    {
        let mut intent = intent();
        intent.stopped = true;
        let entry = intent.tunnels.get_mut(&id).unwrap();
        entry.profile = Some(through_mullvad.clone());
        entry.decision = HomeConditionDecision::Pause(HomePauseReason::NoMatch);
        entry.credentials_unavailable = true;
    }
    expect(Inactive, "stopped");
    {
        let mut intent = intent();
        intent.stopped = false;
        intent.tunnels.get_mut(&id).unwrap().profile = None;
    }
    expect(Inactive, "no enabled profile");
    intent().tunnels.get_mut(&id).unwrap().profile = Some(through_mullvad);
    expect(
        PausedByCondition {
            reason: HomePauseReason::NoMatch,
        },
        "paused",
    );
    intent().tunnels.get_mut(&id).unwrap().decision = HomeConditionDecision::WaitForNetwork;
    expect(WaitingForNetwork, "no network");
    intent().tunnels.get_mut(&id).unwrap().decision = HomeConditionDecision::Allow;
    expect(WaitingForMullvad, "Mullvad is not verified");
    let mullvad = verified_mullvad(&broker).await;
    expect(CredentialsUnavailable, "no key");
    intent().tunnels.get_mut(&id).unwrap().credentials_unavailable = false;
    expect(connected.clone(), "the carrier decides");
    expect(connected, "unchanged");
    for state in [CarrierFailed, WaitingForMullvad, Connecting] {
        carrier_says(state.clone());
        expect(state, "the carrier decides");
    }
    carrier_says(CarrierFailed);
    expect(CarrierFailed, "the carrier decides");
    intent().tunnels.get_mut(&id).unwrap().carrier = None;
    expect(Connecting, "no carrier yet");
    drop(mullvad);
    expect(WaitingForMullvad, "Mullvad is gone");
    intent()
        .tunnels
        .get_mut(&id)
        .unwrap()
        .profile
        .as_mut()
        .unwrap()
        .route_through_mullvad = false;
    expect(Connecting, "a direct tunnel does not wait for Mullvad");
}

#[test]
fn home_status_shows_the_network_while_a_profile_exists() {
    let harness = Harness::new();
    let broker = broker();
    let sample = || harness.policy.sample_status(&broker);
    harness.sample(inventory(Some("home")));
    harness.select(wifi(HOME_WIFI));
    let (status, changed) = sample();
    assert_eq!((status.revision, changed), (1, true));
    assert_eq!(status.network, None);

    harness.commit(&disabled(1));
    let (status, changed) = sample();
    assert_eq!((status.revision, changed), (2, true));
    assert_eq!(status.state, HomeTunnelState::Inactive);
    assert_eq!(status.network.unwrap().ssid, Some(home_ssid()));
    let (status, changed) = sample();
    assert_eq!((status.revision, changed), (2, false));
    assert!(status.network.is_some());

    // An incomplete sample hides the name until it is confirmed.
    harness.witness(inventory(Some("home")));
    let (status, changed) = sample();
    assert_eq!((status.revision, changed), (3, true));
    assert_eq!(status.network.unwrap().ssid, None);

    harness.commit(&LocalNetworkAccess::default());
    let (status, changed) = sample();
    assert_eq!((status.revision, changed), (4, true));
    assert_eq!(status.network, None);
}

// --- DNS lease ---

#[test]
fn home_dns_lease_needs_the_running_allowed_tunnel_and_its_resolver() {
    type Change = fn(&Harness);
    let capture = RelayCaptureOwner::new(
        RelayCaptureGeneration::fresh().unwrap(),
        "tun7",
        1,
        RelaySources {
            ipv4: Some("172.27.1.1".parse().unwrap()),
            ipv6: None,
        },
        1280,
        &BufferBudget::new(65536),
    )
    .unwrap();
    let sink = capture.identity().generation.get();
    let pin = |change: Change, association, resolver| {
        let harness = Harness::new();
        harness.commit(&with_dns(1, self::resolver()));
        harness.install_carrier();
        change(&harness);
        harness
            .policy
            .pin_dns(association, resolver, &capture.capability())
    };
    let unchanged: Change = |_| {};

    assert_eq!(
        pin(unchanged, association(), resolver()),
        Some(FakeLease {
            secret: 0,
            resolver: resolver(),
            sink
        })
    );
    let refusals: [(&str, Change); 7] = [
        ("stopped", |h| h.policy.revoke()),
        ("paused", |h| {
            h.policy
                .intent
                .lock()
                .unwrap()
                .tunnels
                .get_mut(&Uuid::from_u128(1))
                .unwrap()
                .decision = HomeConditionDecision::Pause(HomePauseReason::NoMatch)
        }),
        ("no network", |h| {
            h.policy
                .intent
                .lock()
                .unwrap()
                .tunnels
                .get_mut(&Uuid::from_u128(1))
                .unwrap()
                .decision = HomeConditionDecision::WaitForNetwork
        }),
        ("DNS no longer uses the tunnel", |h| h.commit(&enabled(1))),
        ("turned off, resolver still set", |h| {
            h.policy
                .intent
                .lock()
                .unwrap()
                .tunnels
                .get_mut(&Uuid::from_u128(1))
                .unwrap()
                .profile = None
        }),
        ("no carrier", |h| {
            h.policy
                .intent
                .lock()
                .unwrap()
                .tunnels
                .get_mut(&Uuid::from_u128(1))
                .unwrap()
                .carrier = None
        }),
        ("carrier has no DNS for this capture", |h| {
            h.world.dns_attached.store(false, SeqCst)
        }),
    ];
    for (why, change) in refusals {
        assert_eq!(pin(change, association(), resolver()), None, "{why}");
    }
    assert_eq!(
        pin(unchanged, association(), "10.0.3.54".parse().unwrap()),
        None,
        "another resolver"
    );
    for profile_id in [None, Some(Uuid::from_u128(2))] {
        assert_eq!(
            pin(unchanged, TunnelDnsAssociation { profile_id }, resolver()),
            None,
            "another profile"
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn multi_tunnel_workers_run_independently_with_stable_targets() {
    let harness = Harness::new();
    let mut first = profile(10);
    first.id = Uuid::from_u128(100);
    first.routed_prefixes = vec!["0.0.0.0/0".parse().unwrap()];
    first.conditions = HomeConditions {
        enabled: true,
        mode: HomeConditionMode::PauseOnMatch,
        ssids: vec![home_ssid()],
        cidrs: vec![],
    };

    let mut second = profile(20);
    second.id = Uuid::from_u128(200);
    second.routed_prefixes = vec!["10.20.0.0/16".parse().unwrap()];

    let mut both = LocalNetworkAccess {
        home_tunnels: vec![first.clone(), second.clone()],
        ..Default::default()
    };
    both.split_dns = SplitDnsPolicy {
        enabled: true,
        suffixes: vec!["home.".into()],
        home_resolver: Some(resolver()),
        local_rule_id: None,
        home_tunnel: Some(TunnelDnsAssociation {
            profile_id: Some(second.id),
        }),
        path_mode: None,
    };
    assert!(both.validate().is_ok());

    harness.sample(inventory(Some("cafe")));
    harness.select(wifi(OTHER_WIFI));
    let mut targets_seen = HashMap::new();
    harness.policy.commit(&both, |targets| {
        targets_seen = targets.clone();
    });
    assert_eq!(targets_seen.get(&first.id), Some(&RelayTargetId::HOME));
    assert_eq!(
        targets_seen.get(&second.id),
        RelayTargetId::auxiliary_slot(1).as_ref()
    );

    let worker = harness.start();
    harness.world.wait_for(Spawned(10, None)).await;
    harness.world.wait_for(Spawned(20, Some(resolver()))).await;
    harness.world.take();

    // Verify both carriers got distinct RelayTargetId slots.
    {
        let intent = harness.policy.intent.lock().unwrap();
        assert_eq!(
            intent.tunnels[&first.id].carrier.as_ref().unwrap().target,
            RelayTargetId::HOME
        );
        assert_eq!(
            intent.tunnels[&second.id].carrier.as_ref().unwrap().target,
            RelayTargetId::auxiliary_slot(1).unwrap()
        );
    }

    // Pausing tunnel 1 via Wi-Fi condition must NOT revoke or disturb tunnel 2.
    harness.sample(inventory(Some("home")));
    harness.select(wifi(HOME_WIFI));
    harness.world.wait_for(Joined(10)).await;
    settle().await;
    assert_eq!(harness.world.take(), [Revoked(10), Stopping(10), Joined(10)]);

    // Removing tunnel 1 leaves tunnel 2 running on its exact same RelayTargetId slot!
    let mut only_second = both.clone();
    only_second.home_tunnels.retain(|t| t.id == second.id);
    harness.policy.commit(&only_second, |targets| {
        targets_seen = targets.clone();
    });
    assert_eq!(targets_seen.len(), 1);
    assert_eq!(
        targets_seen.get(&second.id),
        RelayTargetId::auxiliary_slot(1).as_ref()
    );
    settle().await;
    assert!(harness.world.take().is_empty());

    // Sample statuses reports only tunnel 2.
    let broker = broker();
    let statuses = harness.policy.sample_statuses(&broker);
    assert_eq!(statuses.len(), 1);
    assert_eq!(statuses[0].0, second.id);

    harness.policy.revoke();
    bounded(worker).await.unwrap().unwrap();
    assert_eq!(harness.world.take(), [Revoked(20), Stopping(20), Joined(20)]);
}
