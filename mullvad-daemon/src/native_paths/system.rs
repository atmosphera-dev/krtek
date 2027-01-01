//! Brings Linux to a plan: ranges and firewall through `krtek-native-paths`, the tunnel through
//! the WireGuard engine. System DNS is in [`forwarder`].

use super::{
    split_dns::{answers, apps_need_forwarder, dns_plan, dns_redirect, system_chooses},
    system_plan::{Mullvad, or_off, system_plan},
};
use crate::settings::home_tunnel::into_runtime;
use keys::KeyTries;
use krtek_native_paths::{
    self as native_paths, AppGroup, DnsManager, DnsPlan, DnsRedirect, Error, Guard, HookError,
    InterfaceIndex, Listed, NativePaths, Network, Networks, Path, Status, SystemPlan, Transport,
    names::{DIRECT_CARRIER_MARK, NESTED_CARRIER_MARK, TUNNEL_INTERFACE},
};
use krtek_private_paths::{
    Applied, Cause, CredentialRef, ImplementationStatus, KeyError, Plan, PrivatePaths, TunnelPhase,
    Vault, WireGuardSpec,
};
use mullvad_types::settings::local_network_access::{
    home_tunnel::{HomeTunnelProblem, HomeTunnelState},
    status::{BlockedDnsServer, LocalGuard, SplitDnsAnswers, SplitDnsState},
};
use std::{
    io,
    net::IpAddr,
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError},
    time::Duration,
};
use talpid_core::private_paths::{Hooks, MullvadConnection};
use talpid_error::ErrorExt;
use talpid_routing::RouteManagerHandle;
use talpid_types::net::wireguard::TunnelParameters;
use talpid_wireguard::{
    home_carrier::HomeCarrierStatus,
    home_native::{HomeLink, HomeNative, HomeSystem, MullvadTunnel, NativeNames, Problem},
};
use tokio::{
    sync::{Notify, watch},
    task::JoinHandle,
    time::Instant,
};

mod forwarder;
mod keys;

/// Mullvad waits this long for its addresses to be free before it connects anyway.
const LONGEST_PREPARATION: Duration = Duration::from_secs(2);

/// The private paths of this machine. Dropping it leaves the ranges blocked, like a crash.
pub struct LinuxPaths {
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
    dns_worker: Option<JoinHandle<()>>,
    observers: Vec<JoinHandle<()>>,
}

pub struct Shared {
    system: NativePaths,
    state: Mutex<State>,
    vault: Arc<dyn Vault>,
    hooks: Hooks,
    router: Arc<OnceLock<RouteManagerHandle>>,
    /// Mullvad's tunnel as the engine may use it: once the system is ready for that.
    mullvad: watch::Sender<Option<MullvadTunnel>>,
    /// Another tunnel is wanted, or none.
    wanted: Notify,
    /// Split DNS may have to be turned on or off.
    dns_wanted: Notify,
    /// Something about the engine or the DNS forwarder is new in the status.
    engine_changed: Arc<Notify>,
    /// Held by the one that brings the system to the state. Two at a time would replace each
    /// other's work without end.
    settling: tokio::sync::Mutex<()>,
    status: watch::Sender<ImplementationStatus>,
}

/// Which way everything takes at one moment, for the tools.
pub struct Ways {
    pub system: SystemPlan,
    /// Whether the system is as `system` says.
    pub ranges: Applied,
    pub connection: Option<MullvadConnection>,
    pub mullvad_interface: Option<InterfaceIndex>,
    pub networks: Networks,
    /// Whom the DNS forwarder asks, or would ask.
    pub asks: DnsPlan,
    /// Apps' questions go to the forwarder.
    pub is_redirecting: bool,
}

impl Ways {
    /// Another one means that Mullvad was not connected in between.
    pub fn connection_number(&self) -> u64 {
        self.connection
            .as_ref()
            .map_or(0, |mullvad| mullvad.generation)
    }
}

/// One lock, so that an engine that was replaced can't open anything any more.
struct State {
    plan: Arc<Plan>,
    /// What the system was last told, or is being told.
    system: SystemPlan,
    /// The last plan that the system was brought to, whether that has worked or not.
    settled: u64,
    mullvad: Mullvad,
    /// Those that `plan` was made from. A local range is only opened for the connection that the
    /// policy has looked at.
    networks: Networks,
    dns: forwarder::State,
    /// How to tell the apps that are excluded from Mullvad. `None`: there can be none.
    excluded_apps: Option<AppGroup>,
    /// Of the engine that runs. Its packets may leave.
    link: Option<HomeLink>,
    engine: Engine,
    /// No tunnel may run any more.
    stopped: bool,
    /// Listed names have no answer until there is another process, instead of another server.
    keeps_names: bool,
    /// The system stays as it is, whatever is still seen or decided. Whoever is late would
    /// otherwise put blocks back that have been removed.
    closed: bool,
}

/// The engine for a generation of the tunnel, which is the only one that is not joined yet.
enum Engine {
    None,
    Running(u64, HomeNative),
    /// They are gone, or not usable.
    WithoutKeys(u64),
    /// They are read again.
    UnreadableKeys(u64, KeyTries),
}

impl Engine {
    fn generation(&self) -> Option<u64> {
        match self {
            Self::None => None,
            Self::Running(generation, _)
            | Self::WithoutKeys(generation)
            | Self::UnreadableKeys(generation, _) => Some(*generation),
        }
    }

    fn state(&self) -> Option<HomeTunnelState> {
        match self {
            Self::None => None,
            Self::Running(_, engine) => Some(tunnel_state(engine.status())),
            Self::WithoutKeys(_) => Some(HomeTunnelState::CredentialsUnavailable),
            Self::UnreadableKeys(..) => Some(HomeTunnelState::Connecting),
        }
    }

    fn problem(&self) -> Option<HomeTunnelProblem> {
        match self {
            Self::UnreadableKeys(_, tries) if tries.is_lasting() => {
                Some(HomeTunnelProblem::KeysUnreadable)
            }
            Self::Running(_, engine) => engine.problem().map(tunnel_problem),
            _ => None,
        }
    }

    /// When its keys are read again, if nothing else happens before.
    fn next_try(&self) -> Option<Instant> {
        match self {
            Self::UnreadableKeys(_, tries) => Some(tries.next()),
            _ => None,
        }
    }

    /// The keys for `generation` could not be used.
    fn without_keys(self, generation: u64, error: KeyError, now: Instant) -> Self {
        match (error, self) {
            (KeyError::Missing | KeyError::Damaged, _) => Self::WithoutKeys(generation),
            (KeyError::Unreadable, Self::UnreadableKeys(before, mut tries))
                if before == generation =>
            {
                tries.failed(now);
                Self::UnreadableKeys(generation, tries)
            }
            (KeyError::Unreadable, _) => Self::UnreadableKeys(generation, KeyTries::new(now)),
        }
    }
}

impl State {
    fn wanted(&self) -> Option<&Arc<WireGuardSpec>> {
        self.plan.wireguard.spec().filter(|_| !self.stopped)
    }

    fn is_wanted(&self, generation: u64) -> bool {
        self.wanted()
            .is_some_and(|spec| spec.generation == generation)
    }

    /// Whether apps can't reach the network's DNS server without the forwarder. `next` is what the
    /// system is about to be.
    fn apps_need_forwarder(&self, next: &SystemPlan) -> bool {
        let (link, apps) = (self.link.as_ref(), self.excluded_apps);
        let networks = Some(&self.networks);
        let opened = system_plan(0, &self.plan, link, networks, &self.mullvad, apps);
        let has_forwarder = self.dns.has_forwarder();
        !self.stopped && apps_need_forwarder(has_forwarder, &opened, next, &self.networks)
    }

    /// Returns whether the system has to do anything else than before.
    fn decide(&mut self) -> bool {
        if self.closed {
            return false;
        }
        let revision = self.system.revision + 1;
        let (link, apps) = (self.link.as_ref(), self.excluded_apps);
        let networks = self.open_networks();
        let mut next = system_plan(revision, &self.plan, link, networks, &self.mullvad, apps);
        let connection = self.mullvad.connection.as_ref();
        let asks = dns_plan(&self.plan, &next, connection, &self.networks, networks);
        if self.keeps_names {
            // Neither the names nor what is refused because of them.
            let dns = self.system.dns.clone();
            next.dns = dns.map(|dns| DnsRedirect {
                is_answered: false,
                home_servers: vec![],
                ..dns
            });
            return self.replace(next);
        }
        let is_wanted = self.wants_split_dns() || self.apps_need_forwarder(&next);
        // While Mullvad is on, they are claimed with all others.
        let chooses = system_chooses(&self.plan.dns, &self.networks);
        self.dns.leave_names(
            chooses && asks.listed_by == Listed::LikeOthers,
            &asks.listed,
        );
        let names = self.claimed_names();
        self.dns.want(is_wanted, names);
        if self.dns.is_redirecting() {
            let is_system_dns = self.dns.is_active();
            let redirect = dns_redirect(
                &asks,
                connection,
                &self.networks,
                is_system_dns,
                self.dns.has_forwarder(),
                self.dns.gate(&self.kept_names(), &self.networks),
            );
            let redirect = DnsRedirect {
                is_left: self.dns.is_waiting(&self.networks),
                ..redirect
            };
            next.dns = Some(match self.dns.is_finishing() {
                true => redirect.with_last_answers_only(),
                false => redirect,
            });
        }
        let has_changed = self.replace(next);
        // It stops asking a server before the way there is closed. One that it asks too early is asked
        // again once the system is settled.
        self.dns.set_plan(DnsPlan {
            is_changing: self.is_changing(),
            ..asks
        });
        has_changed
    }

    /// Whether names may have no answer only because something is on its way: the system to its plan,
    /// the DNS servers of a network that has just changed, or Mullvad.
    fn is_changing(&self) -> bool {
        self.system.revision != self.settled
            || !self.networks.just_changed.is_empty()
            || self.mullvad.is_changing()
    }

    /// The system was brought to the plan of `revision`, or that has failed.
    fn settled(&mut self, revision: u64) {
        self.settled = self.settled.max(revision);
        self.dns.set_changing(self.is_changing());
    }

    /// Those that something may be open to.
    fn open_networks(&self) -> Option<&Networks> {
        let may_open = !self.stopped && self.networks.with_counts;
        may_open.then_some(&self.networks)
    }

    fn replace(&mut self, next: SystemPlan) -> bool {
        let next = or_off(next);
        let same = SystemPlan {
            revision: self.system.revision,
            ..next.clone()
        };
        if same == self.system {
            return false;
        }
        self.system = next;
        true
    }
}

impl LinuxPaths {
    /// Changes nothing on the system before the first plan is restricted to.
    pub fn new(plan: Arc<Plan>, vault: Arc<dyn Vault>) -> Result<Self, Error> {
        let hooks = Hooks::default();
        let router = Arc::<OnceLock<RouteManagerHandle>>::default();
        let openings = hooks.openings.clone();
        let hook = router.clone();
        let system = NativePaths::new(
            move |wanted| openings.set(wanted).map_err(HookError::from),
            move |rules| {
                let router = hook.get().cloned();
                async move {
                    match router {
                        Some(router) => unless_stopped(router.set_first_rules(rules).await),
                        // Nobody adds rules ahead of the private ones yet.
                        None => Ok(()),
                    }
                }
            },
        )?;
        let listed = plan.dns.matcher.clone().unwrap_or_default();
        let dns = match native_paths::has_left_dns() {
            true => forwarder::State::after_another(&listed),
            false => forwarder::State::at_start(&listed),
        };
        let first = SystemPlan::off(first_revision());
        let shared = Arc::new(Shared {
            system,
            state: Mutex::new(State {
                plan,
                settled: first.revision,
                system: first,
                mullvad: Mullvad::default(),
                networks: Networks::default(),
                dns,
                excluded_apps: None,
                link: None,
                engine: Engine::None,
                stopped: false,
                keeps_names: false,
                closed: false,
            }),
            vault,
            hooks,
            router,
            mullvad: watch::Sender::default(),
            wanted: Notify::new(),
            dns_wanted: Notify::new(),
            engine_changed: Arc::default(),
            settling: tokio::sync::Mutex::default(),
            status: watch::Sender::default(),
        });
        Ok(Self {
            worker: Some(tokio::spawn(shared.clone().replace_engines())),
            dns_worker: Some(tokio::spawn(shared.clone().manage_dns())),
            observers: vec![
                tokio::spawn(shared.clone().follow_mullvad()),
                tokio::spawn(shared.clone().publish_changes()),
            ],
            shared,
        })
    }

    /// End this one too before anything is removed.
    pub fn end_with_paths(&mut self, observer: JoinHandle<()>) {
        self.observers.push(observer);
    }

    /// For the parts that take something away on their own.
    pub fn shared(&self) -> Arc<Shared> {
        self.shared.clone()
    }

    /// What Mullvad's tunnel state machine needs.
    pub fn hooks(&self) -> Hooks {
        self.shared.hooks.clone()
    }

    /// From the next `apply` on, `router` keeps the private rules ahead of Mullvad's.
    pub fn set_route_manager(&self, router: RouteManagerHandle) {
        if self.shared.router.set(router).is_err() {
            log::error!("The private paths have a route manager already");
        }
    }

    /// Put the blocks in place, and start no tunnel yet.
    pub async fn block(&self) {
        self.shared.settle_and_report().await;
        self.shared.dns_wanted.notify_one();
    }

    /// Has to be applied.
    pub fn set_excluded_apps(&self, apps: Option<AppGroup>) {
        let mut state = self.shared.lock();
        state.excluded_apps = apps;
        self.shared.restrict_to_state(&mut state);
    }

    /// Who answers listed names right now. `None` while split DNS is not in place.
    pub fn split_dns_answers(&self) -> Option<SplitDnsAnswers> {
        let is_answering = self.shared.lock().answers_listed_names();
        is_answering.then(|| answers(&self.shared.ways().asks.listed_by))
    }

    pub fn blocked_dns_servers(&self) -> Vec<BlockedDnsServer> {
        let state = self.shared.lock();
        match state.dns.is_redirecting() {
            true => {
                let kept = state.kept_names();
                state.dns.blocked_servers(&kept, &state.networks)
            }
            false => vec![],
        }
    }

    pub fn split_dns_state(&self) -> SplitDnsState {
        let state = self.shared.lock();
        let redirect = state.system.dns.as_ref();
        let is_held_back = redirect.is_some_and(|dns| dns.only_over.is_some())
            && !state.networks.unsettled.is_empty();
        state.dns.reported(state.wants_split_dns(), is_held_back)
    }

    pub fn observe_phase(&self, phase: TunnelPhase) {
        let mut state = self.shared.lock();
        state.mullvad.observe(phase);
        self.shared.restrict_to_state(&mut state);
    }

    /// This process is ending, and the next one will be there soon. Until then systemd-resolved goes
    /// on asking for listed names here, and nobody else. Where something else manages DNS, every name
    /// would be without an answer, so nothing is kept there.
    pub fn keep_names(&self) {
        let mut state = self.shared.lock();
        let is_resolved = matches!(state.networks.dns_manager, DnsManager::Resolved(_));
        if is_resolved && state.dns.is_redirecting() {
            state.keeps_names = true;
            self.shared.hooks.keep_forwarder();
            self.shared.dns_wanted.notify_one();
        }
    }

    /// Stop the tunnel and split DNS, and wait until they are gone. The private ranges stay
    /// blocked, and nothing changes that any more.
    pub async fn close(&mut self) {
        {
            let mut state = self.shared.lock();
            state.stopped = true;
            self.shared.retire_engine(&mut state);
            self.shared.restrict_to_state(&mut state);
        }
        self.shared.wanted.notify_one();
        self.shared.dns_wanted.notify_one();
        if let Some(worker) = self.worker.take()
            && let Err(error) = worker.await
        {
            log::error!("The owner of the WireGuard tunnel failed: {error}");
        }
        if let Some(worker) = self.dns_worker.take()
            && let Err(error) = worker.await
        {
            log::error!("The owner of the DNS forwarder failed: {error}");
        }
        // They end only when they are told to: they hold what they wait for themselves.
        for observer in self.observers.drain(..) {
            observer.abort();
            let _ = observer.await;
        }
        self.shared.settle_and_report().await;
        self.shared.lock().closed = true;
        self.shared.guard().set_needed(false);
        if let Err(error) = self.shared.system.let_go() {
            log::error!("The private ranges stay blocked by a table that is not let go: {error}");
        }
    }
}

impl PrivatePaths for LinuxPaths {
    fn restrict(&self, plan: &Arc<Plan>) {
        self.shared.restrict(plan);
    }

    async fn apply(&mut self, plan: Arc<Plan>, cause: Cause) {
        self.shared.restrict(&plan);
        // The system layer repairs and tries again by itself, so there is nothing to revive.
        if cause == Cause::UserOrTunnel || !self.shared.is_settled() {
            self.shared.settle_and_report().await;
        }
        self.shared.wanted.notify_one();
    }

    fn status(&self) -> watch::Receiver<ImplementationStatus> {
        self.shared.status.subscribe()
    }

    async fn shutdown(&mut self) -> io::Result<()> {
        self.close().await;
        // Someone who was not told in time may still be settling. After that nobody does.
        let _last = self.shared.settling.lock().await;
        self.shared.system.clear().await.map_err(io::Error::other)
    }
}

impl Drop for LinuxPaths {
    fn drop(&mut self) {
        for observer in &self.observers {
            observer.abort();
        }
        let mut state = self.shared.lock();
        state.stopped = true;
        self.shared.retire_engine(&mut state);
        self.shared.wanted.notify_one();
        self.shared.dns_wanted.notify_one();
    }
}

impl Shared {
    /// Take away what `plan` does not allow, before this returns.
    pub fn restrict(&self, plan: &Arc<Plan>) {
        self.restrict_with(plan, None);
    }

    /// The same for a plan that was made because of these networks.
    pub fn restrict_on(&self, plan: &Arc<Plan>, networks: &Networks) {
        self.restrict_with(plan, Some(networks));
    }

    fn restrict_with(&self, plan: &Arc<Plan>, networks: Option<&Networks>) {
        let mut state = self.lock();
        if plan.revision < state.plan.revision {
            return;
        }
        state.plan = plan.clone();
        if let Some(networks) = networks {
            state.networks = networks.clone();
            state.look_at_claims();
            if state.has_lost_names() {
                state.dns.renew();
                self.dns_wanted.notify_one();
            }
        }
        if let Some(running) = state.engine.generation()
            && !state.is_wanted(running)
        {
            self.retire_engine(&mut state);
        }
        self.restrict_to_state(&mut state);
        if networks.is_none() {
            // The user changed something, which is a reason to try at once what has failed.
            self.dns_wanted.notify_one();
        }
        self.guard()
            .set_needed(plan.may_go_directly && !state.stopped);
    }

    pub fn current_status(&self) -> ImplementationStatus {
        let state = self.lock();
        let system = self.system.status().borrow().clone();
        let ranges = applied(&system, state.system.revision);
        let local = guard_of(&system, &state.system, &state.networks);
        ImplementationStatus {
            ranges_direct: ranges == Applied::Active
                && local != LocalGuard::Closed
                && has_direct_ranges(&state.plan, &state.system),
            local,
            applied: (ranges == Applied::Active || ranges == Applied::Idle)
                .then_some(state.plan.revision),
            ranges,
            is_unprotected: is_unprotected(&system),
            dns: state.dns.applied(),
            wireguard: state.engine.state(),
            wireguard_problem: state.engine.problem(),
        }
    }

    pub fn ways(&self) -> Ways {
        let state = self.lock();
        let connection = state.mullvad.connection.clone();
        let index = |mullvad: &MullvadConnection| {
            nix::net::if_::if_nametoindex(mullvad.tunnel.interface.as_str()).ok()
        };
        Ways {
            ranges: applied(&self.system.status().borrow(), state.system.revision),
            mullvad_interface: connection.as_ref().and_then(index).map(InterfaceIndex),
            asks: dns_plan(
                &state.plan,
                &state.system,
                connection.as_ref(),
                &state.networks,
                state.open_networks(),
            ),
            is_redirecting: state.dns.is_redirecting(),
            system: state.system.clone(),
            networks: state.networks.clone(),
            connection,
        }
    }

    /// Counts the changes of the networks, once a range can go directly somewhere.
    pub fn guard(&self) -> Guard {
        self.system.guard()
    }

    pub fn is_mullvad_connected(&self) -> bool {
        self.hooks.mullvad_connection().borrow().is_some()
    }

    /// Free Mullvad's own addresses before it uses them. Without private ranges around them this
    /// does nothing.
    pub async fn prepare_mullvad(&self, parameters: &TunnelParameters) {
        {
            let mut state = self.lock();
            state.mullvad.prepare(parameters);
            if !self.restrict_to_state(&mut state) {
                return;
            }
        }
        let settled = tokio::time::timeout(LONGEST_PREPARATION, self.settle_and_report());
        if settled.await.is_err() {
            log::error!("The private paths did not make way for Mullvad in time");
        }
    }

    /// It sends nothing after this returns. The worker joins it.
    fn retire_engine(&self, state: &mut State) {
        if let Engine::Running(_, engine) = &state.engine {
            engine.revoke();
        }
        state.link = None;
    }

    /// Whether the system has to change. The DNS forwarder's owner is told if that has to.
    fn decide(&self, state: &mut State) -> bool {
        let has_changed = state.decide();
        if state.dns.has_news() {
            self.dns_wanted.notify_one();
        }
        has_changed
    }

    /// Returns whether anything changed.
    fn restrict_to_state(&self, state: &mut State) -> bool {
        if !self.decide(state) {
            return false;
        }
        if let Err(error) = self.system.restrict(&state.system) {
            let message = "The private paths could not be restricted";
            log::error!("{}", error.display_chain_with_msg(message));
        }
        true
    }

    fn is_settled(&self) -> bool {
        let revision = self.lock().system.revision;
        !matches!(
            applied(&self.system.status().borrow(), revision),
            Applied::Working | Applied::Failed(_)
        )
    }

    /// Bring the system to the latest state, also if that changes meanwhile.
    async fn settle(&self) -> Result<(), Error> {
        let _only_one = self.settling.lock().await;
        loop {
            let plan = {
                let state = self.lock();
                if state.closed {
                    return Ok(());
                }
                state.system.clone()
            };
            let revision = plan.revision;
            let applied = self.system.apply(plan).await;
            self.lock().settled(revision);
            match applied {
                Err(Error::Superseded) if self.lock().system.revision != revision => (),
                result => return result,
            }
        }
    }

    async fn settle_and_report(&self) {
        if let Err(error) = self.settle().await {
            let message = "The private paths are not in place, their ranges stay blocked";
            log::error!("{}", error.display_chain_with_msg(message));
        }
    }

    /// One engine at a time, joined before the next: two with one key confuse the server.
    async fn replace_engines(self: Arc<Self>) {
        loop {
            let next_try = self.lock().engine.next_try();
            tokio::select! {
                () = self.wanted.notified() => (),
                () = until(next_try) => (),
            }
            let previous = {
                let mut state = self.lock();
                let running = state.engine.generation();
                match running.is_some_and(|running| state.is_wanted(running)) {
                    // It stays as it is until the keys were read again.
                    true if next_try.is_some() => Engine::None,
                    true => continue,
                    false => std::mem::replace(&mut state.engine, Engine::None),
                }
            };
            if let Engine::Running(_, engine) = previous
                && let Err(error) = engine.stop().await
            {
                log::error!("The WireGuard engine failed: {error}");
            }
            let spec = {
                let state = self.lock();
                if state.stopped {
                    return;
                }
                state.wanted().cloned()
            };
            if let Some(spec) = spec {
                self.start_engine(&spec).await;
            }
            self.engine_changed.notify_one();
        }
    }

    async fn start_engine(self: &Arc<Self>, spec: &WireGuardSpec) {
        let vault = self.vault.clone();
        let profile = spec.profile.clone();
        let config = tokio::task::spawn_blocking(move || {
            let credentials = vault.read(CredentialRef::from(&profile))?;
            Ok(into_runtime(credentials, profile)?)
        });
        // Nothing was read if it was stopped.
        let config = config.await.unwrap_or(Err(KeyError::Unreadable));
        let mut state = self.lock();
        if !state.is_wanted(spec.generation) {
            // Whoever changed that has asked for the next one already.
            return;
        }
        state.engine = match config {
            Ok(config) => {
                let engine = HomeNative::spawn(
                    config,
                    names(),
                    Arc::new(System {
                        shared: self.clone(),
                        generation: spec.generation,
                    }),
                    self.mullvad.subscribe(),
                    self.engine_changed.clone(),
                );
                Engine::Running(spec.generation, engine)
            }
            Err(error) => {
                log::warn!("The WireGuard tunnel can't start: {error}");
                let previous = std::mem::replace(&mut state.engine, Engine::None);
                previous.without_keys(spec.generation, error, Instant::now())
            }
        };
    }

    /// The way of one connection of the engine for `generation`.
    async fn open(&self, generation: u64, link: HomeLink) -> io::Result<()> {
        {
            let mut state = self.lock();
            if !state.is_wanted(generation) {
                return Err(replaced());
            }
            state.link = Some(link.clone());
            self.decide(&mut state);
        }
        self.settle().await.map_err(io::Error::other)?;
        let state = self.lock();
        if state.is_wanted(generation) && state.link.as_ref() == Some(&link) {
            Ok(())
        } else {
            Err(replaced())
        }
    }

    async fn follow_mullvad(self: Arc<Self>) {
        let mut connection = self.hooks.mullvad_connection();
        loop {
            let current = connection.borrow_and_update().clone();
            self.mullvad_changed(current).await;
            if connection.changed().await.is_err() {
                return self.mullvad_changed(None).await;
            }
        }
    }

    /// A lost connection stops a tunnel through it before anything else happens. A new one is
    /// offered once the system is ready for it.
    async fn mullvad_changed(&self, connection: Option<MullvadConnection>) {
        {
            let mut state = self.lock();
            if state.mullvad.connection == connection {
                return;
            }
            self.mullvad.send_replace(None);
            state.mullvad.connection = connection.clone();
            state.link.take_if(|link| link.through_mullvad);
            self.restrict_to_state(&mut state);
        }
        self.settle_and_report().await;
        if let Some(connection) = connection {
            self.mullvad.send_replace(Some(MullvadTunnel {
                interface: connection.tunnel.interface,
                addresses: connection.tunnel.ips,
                dns_servers: connection.dns_servers,
            }));
        }
        self.engine_changed.notify_one();
    }

    async fn publish_changes(self: Arc<Self>) {
        let mut system = self.system.status();
        loop {
            self.status.send_replace(self.current_status());
            tokio::select! {
                () = self.engine_changed.notified() => (),
                changed = system.changed() => if changed.is_err() {
                    return;
                },
            }
        }
    }

    /// Every change is complete before the lock is released, so a panic elsewhere is no reason
    /// to stop blocking.
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The system as one engine sees it.
struct System {
    shared: Arc<Shared>,
    generation: u64,
}

impl HomeSystem for System {
    fn resolve(&self, host: &str) -> io::Result<Vec<IpAddr>> {
        self.shared.resolve(host)
    }

    async fn open(&self, link: HomeLink) -> io::Result<()> {
        self.shared.open(self.generation, link).await
    }
}

fn names() -> NativeNames {
    NativeNames {
        interface: TUNNEL_INTERFACE.to_owned(),
        direct_mark: DIRECT_CARRIER_MARK,
        nested_mark: NESTED_CARRIER_MARK,
    }
}

async fn until(time: Option<Instant>) {
    match time {
        Some(time) => tokio::time::sleep_until(time).await,
        None => std::future::pending().await,
    }
}

fn replaced() -> io::Error {
    io::Error::new(io::ErrorKind::Interrupted, "another tunnel is wanted")
}

/// A route manager that has stopped adds no rules any more, so nothing is missing.
fn unless_stopped(result: Result<(), talpid_routing::Error>) -> Result<(), HookError> {
    use talpid_routing::Error::{ManagerChannelDown, RouteManagerDown};
    match result {
        Err(RouteManagerDown | ManagerChannelDown) => Ok(()),
        result => result.map_err(HookError::from),
    }
}

fn applied(status: &Status, wanted: u64) -> Applied {
    match status {
        Status::Unknown => Applied::Working,
        Status::Off => Applied::Idle,
        Status::Applied { revision, .. } if *revision == wanted => Applied::Active,
        Status::Applied { .. } => Applied::Working,
        Status::NotApplied { reason: None, .. } => Applied::Working,
        Status::NotApplied {
            reason: Some(reason),
            ..
        } => Applied::Failed(reason.clone()),
    }
}

fn is_unprotected(status: &Status) -> bool {
    matches!(
        status,
        Status::NotApplied {
            ranges_held: false,
            ..
        }
    )
}

fn tunnel_state(status: HomeCarrierStatus) -> HomeTunnelState {
    match status {
        HomeCarrierStatus::Connecting => HomeTunnelState::Connecting,
        HomeCarrierStatus::WaitingForMullvad => HomeTunnelState::WaitingForMullvad,
        HomeCarrierStatus::Connected(last_handshake_unix_seconds) => HomeTunnelState::Connected {
            last_handshake_unix_seconds,
        },
        HomeCarrierStatus::Failed => HomeTunnelState::CarrierFailed,
    }
}

fn tunnel_problem(problem: Problem) -> HomeTunnelProblem {
    match problem {
        Problem::NoNetwork => HomeTunnelProblem::NoNetwork,
        Problem::ServerNotFound => HomeTunnelProblem::ServerNotFound,
        Problem::NoAnswer => HomeTunnelProblem::NoAnswer,
        Problem::SystemRefused => HomeTunnelProblem::SystemRefused,
        Problem::Unusable => HomeTunnelProblem::ConfigurationUnusable,
        Problem::NoMullvad => HomeTunnelProblem::MullvadNotConnected,
    }
}

/// What closes the local networks that are open, and if that is only Krtek, why.
fn guard_of(status: &Status, plan: &SystemPlan, networks: &Networks) -> LocalGuard {
    let Status::Applied { local, .. } = status else {
        return LocalGuard::Closed;
    };
    match local {
        native_paths::LocalGuard::Closed | native_paths::LocalGuard::Ended => LocalGuard::Closed,
        native_paths::LocalGuard::Kernel => LocalGuard::System,
        native_paths::LocalGuard::BestEffort => {
            let ranges = plan.paths.iter().filter_map(|(_, path)| match path {
                Path::Local(local) => Some(local),
                Path::Blocked | Path::WireGuard => None,
            });
            let servers = plan.dns.iter().flat_map(|dns| &dns.home_servers);
            let open = ranges.chain(servers.map(|server| &server.local));
            let mut open = open.filter_map(|local| networks.get(local.connection.interface));
            match open.any(has_several_cables) {
                true => LocalGuard::SeveralCables,
                false => LocalGuard::BestEffort,
            }
        }
    }
}

/// Whether the ranges of the tunnel go into the network that is home, as `system` has it.
fn has_direct_ranges(plan: &Plan, system: &SystemPlan) -> bool {
    let mut paths = system.paths.iter();
    plan.ranges.is_at_home()
        && paths.any(|(range, path)| {
            matches!(path, Path::Local(_)) && plan.ranges.overlaps_tunnel(*range)
        })
}

/// Such as a bond, or a bridge with two cables. The kernel counts each cable for itself.
fn has_several_cables(network: &Network) -> bool {
    network.transport == Transport::Cable && network.carrier_losses.is_none()
}

/// Revisions have to grow, also over a restart of the daemon. Microseconds since boot do: no
/// daemon makes a plan every microsecond.
fn first_revision() -> u64 {
    use nix::time::{ClockId, clock_gettime};
    let since_boot = clock_gettime(ClockId::CLOCK_BOOTTIME).map(Duration::from);
    let since_boot = since_boot.unwrap_or_default().as_micros();
    u64::try_from(since_boot).unwrap_or_default()
}

#[cfg(test)]
mod home_tests;
#[cfg(test)]
mod lost_server_tests;
#[cfg(test)]
mod stripped_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        native_paths::{
            LocalNetworkRuntime,
            fixtures::{
                condition, connection, home_policy, local_rule, network, networks, parameters,
            },
            observation::observed,
            policy::Policy,
        },
        settings::file_vault::FileVault,
    };
    use krtek_private_paths::Credentials;
    use mullvad_types::{
        settings::local_network_access::{
            LocalNetworkAccess,
            home_tunnel::{HomeAmnezia, HomeConditionMode, HomeConditions},
        },
        states::TargetState,
    };
    use talpid_types::net::wireguard::PrivateKey;

    #[test]
    fn the_status_says_why_only_krtek_guards_a_local_network() {
        use native_paths::LocalGuard::{BestEffort, Closed, Ended, Kernel};
        let mut cable = network(3, Transport::Cable, "192.168.7.5/24", None);
        let mut guard = |local, losses| {
            cable.carrier_losses = losses;
            let path = Path::Local(native_paths::LocalPath {
                connection: cable.confirmed().unwrap(),
                gateway: None,
            });
            let plan = SystemPlan {
                paths: vec![("192.168.7.0/24".parse().unwrap(), path)],
                ..SystemPlan::off(1)
            };
            let status = Status::Applied {
                revision: 1,
                tunnel_ready: false,
                local,
            };
            guard_of(&status, &plan, &networks(&[cable.clone()]))
        };
        assert_eq!(guard(Kernel, Some(0)), LocalGuard::System);
        assert_eq!(guard(BestEffort, Some(0)), LocalGuard::BestEffort);
        assert_eq!(guard(BestEffort, None), LocalGuard::SeveralCables);
        for local in [Closed, Ended] {
            assert_eq!(guard(local, Some(0)), LocalGuard::Closed);
        }
        let changing = Status::NotApplied {
            revision: 1,
            reason: None,
            ranges_held: true,
        };
        let nothing = (SystemPlan::off(1), Networks::default());
        let closed = guard_of(&changing, &nothing.0, &nothing.1);
        assert_eq!(closed, LocalGuard::Closed);
    }

    #[test]
    fn the_ranges_count_as_direct_only_at_home_and_once_the_system_has_opened_them() {
        let mut saved = home_policy(&["192.168.7.0/24"]);
        saved.enabled = true;
        saved.rules = vec![local_rule("Part", "192.168.7.0/25")];
        let cable = network(3, Transport::Cable, "192.168.7.5/24", None);
        let seen = networks(&[cable]);
        let mullvad = Mullvad::default();
        for is_home in [true, false] {
            if is_home {
                saved.home_tunnels[0].conditions = condition("192.168.7.0/24");
            } else {
                // The rule opens a part of the range here, but that is not what this is about.
                saved.home_tunnels[0].conditions = Default::default();
            }
            let policy = Policy::new(&saved);
            let _ = policy.observe_networks(observed(Some(&seen)), |_| ());
            let plan = policy.plan();
            let system = |networks| system_plan(1, &plan, None, networks, &mullvad, None);
            let open = system(Some(&seen));
            let mut paths = open.paths.iter();
            assert!(paths.any(|(_, path)| matches!(path, Path::Local(_))));
            assert_eq!(has_direct_ranges(&plan, &open), is_home);
            assert!(!has_direct_ranges(&plan, &system(None)));
        }
    }

    /// Then both have one way, and are one path that is wider than the range of the tunnel.
    #[test]
    fn a_wider_rule_does_not_hide_that_the_ranges_go_directly() {
        let mut saved = home_policy(&["192.168.7.0/26"]);
        saved.enabled = true;
        saved.rules = vec![local_rule("Wide", "192.168.7.0/24")];
        saved.home_tunnels[0].conditions = condition("192.168.7.0/24");
        assert!(saved.validate().is_ok());
        let seen = networks(&[network(3, Transport::Cable, "192.168.7.5/24", None)]);
        let policy = Policy::new(&saved);
        let _ = policy.observe_networks(observed(Some(&seen)), |_| ());
        let plan = policy.plan();
        let system = system_plan(1, &plan, None, Some(&seen), &Mullvad::default(), None);
        let of_tunnel = saved.home_tunnels[0].routed_prefixes[0];
        let mut paths = system.paths.iter();
        assert!(paths.all(|(range, _)| *range != of_tunnel), "they are one");
        assert!(has_direct_ranges(&plan, &system));
    }

    /// On these networks, before anything was done for it.
    pub(super) fn state(saved: &LocalNetworkAccess, seen: Networks) -> State {
        let policy = Policy::new(saved);
        let _ = policy.observe_networks(observed(Some(&seen)), |_| ());
        State {
            plan: policy.plan(),
            system: SystemPlan::off(1),
            settled: 1,
            mullvad: Mullvad::default(),
            networks: seen,
            dns: forwarder::State::default(),
            excluded_apps: None,
            link: None,
            engine: Engine::None,
            stopped: false,
            keeps_names: false,
            closed: false,
        }
    }

    /// The router is also the network's DNS server, as in most homes.
    #[test]
    fn the_forwarder_does_not_come_for_the_moment_before_a_range_is_open() {
        let saved = LocalNetworkAccess {
            enabled: true,
            rules: vec![local_rule("Home", "192.168.7.0/24")],
            ..Default::default()
        };
        let mut cable = network(3, Transport::Cable, "192.168.7.5/24", None);
        cable.dns_servers = vec!["192.168.7.1".parse().unwrap()];
        let seen = networks(&[cable]);
        let mut state = state(&saved, seen);
        for (with_counts, is_open) in [(false, false), (true, true)] {
            state.networks.with_counts = with_counts;
            assert!(state.decide());
            let path = state.system.paths[0].1;
            assert_eq!(matches!(path, Path::Local(_)), is_open);
            assert!(!state.dns.is_redirecting());
            // Names wait for an answer until the system is like that.
            assert!(state.is_changing());
            state.settled(state.system.revision - 1);
            assert!(state.is_changing(), "that was an older plan");
            state.settled(state.system.revision);
            assert!(!state.is_changing());
        }
        state.networks.just_changed = vec![state.networks.list[0].interface];
        assert!(state.is_changing());
        state.networks.just_changed.clear();
        state.mullvad.observe(TunnelPhase::Connecting);
        assert!(state.is_changing());
        state.mullvad.observe(TunnelPhase::Disconnected);
        assert!(!state.is_changing());
        // The rule is for another network, so its range stays blocked here.
        state.networks.list[0].interface = InterfaceIndex(4);
        assert!(state.decide());
        assert!(state.dns.is_redirecting());
    }

    #[test]
    fn only_the_wanted_revision_is_active() {
        let applied_revision = |revision| Status::Applied {
            revision,
            tunnel_ready: true,
            local: krtek_native_paths::LocalGuard::Closed,
        };
        let not_applied = |reason: Option<&str>| Status::NotApplied {
            revision: 3,
            reason: reason.map(str::to_owned),
            ranges_held: true,
        };
        for (status, expected) in [
            (Status::Unknown, Applied::Working),
            (Status::Off, Applied::Idle),
            (applied_revision(3), Applied::Active),
            (applied_revision(2), Applied::Working),
            (not_applied(None), Applied::Working),
            (not_applied(Some("why")), Applied::Failed("why".to_owned())),
        ] {
            assert_eq!(applied(&status, 3), expected, "{status:?}");
        }
    }

    #[test]
    fn only_a_block_that_is_missing_leaves_the_ranges_unprotected() {
        let problem = |reason: Option<&str>, ranges_held| Status::NotApplied {
            revision: 3,
            reason: reason.map(str::to_owned),
            ranges_held,
        };
        for reason in [None, Some("why")] {
            assert!(is_unprotected(&problem(reason, false)));
            assert!(!is_unprotected(&problem(reason, true)));
        }
        for status in [Status::Unknown, Status::Off] {
            assert!(!is_unprotected(&status));
        }
    }

    /// From the firewall to what the app and the command line get.
    #[test]
    #[ignore = "needs root in a disposable machine"]
    fn the_status_says_when_the_system_refuses_to_block_the_ranges() {
        use mullvad_types::settings::local_network_access::status::UnprotectedReason;
        use std::{io::Write, process::Stdio};
        in_namespace(async || {
            // Nobody else can change a table that has an owner, so it has to be there before the
            // one of Krtek. It goes when the owner does.
            let mut owner = std::process::Command::new("nft")
                .arg("-i")
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .spawn()
                .unwrap();
            let command = b"add table inet krtek-private { flags owner; }\n";
            owner.stdin.as_mut().unwrap().write_all(command).unwrap();
            let is_there = async {
                while !left().contains("krtek-private") {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            };
            let is_there = tokio::time::timeout(Duration::from_secs(10), is_there).await;
            assert!(is_there.is_ok(), "nft has not made the table");

            let mut saved = home_policy(&["10.0.0.0/8"]);
            saved.home_tunnels[0].enabled = false;
            let vault = Arc::new(FileVault::new(std::env::temp_dir()));
            let mut runtime = LocalNetworkRuntime::new(&saved, vault).unwrap();
            runtime.block().await;
            let (target, phase) = (TargetState::Unsecured, TunnelPhase::Disconnected);
            runtime.update(&saved, target, phase).await;
            for expected in [Some(UnprotectedReason::Interrupted), None] {
                let changed = async {
                    while runtime.status().unprotected != expected {
                        // As the daemon does it: it updates whenever it is told to.
                        runtime.notifications().0.await;
                        runtime.internal_update(&saved, target, phase).await;
                    }
                };
                let changed = tokio::time::timeout(Duration::from_secs(10), changed).await;
                assert!(changed.is_ok(), "never became {expected:?}");
                let _ = owner.kill();
                let _ = owner.wait();
            }
            runtime.shutdown().await.unwrap();
        });
    }

    /// With its ranges blocked, and no tunnel started.
    async fn blocked_paths() -> LinuxPaths {
        // Nothing reads or writes a key here.
        let vault = Arc::new(FileVault::new(std::env::temp_dir()));
        let plan = Policy::new(&home_policy(&["10.0.0.0/8", "198.51.100.0/24"])).plan();
        let paths = LinuxPaths::new(plan.clone(), vault).unwrap();
        paths.restrict(&plan);
        paths.block().await;
        assert!(left().contains("krtek-private"), "{}", left());
        paths
    }

    pub(super) fn sh(command: &str) -> String {
        let done = std::process::Command::new("sh")
            .args(["-c", command])
            .output()
            .unwrap();
        String::from_utf8(done.stdout).unwrap()
    }

    /// What of the private paths is on the system.
    fn left() -> String {
        sh("nft list tables; ip rule | grep 27506; ip route show table 27506")
    }

    /// In a network namespace of its own, which belongs to this thread.
    pub(super) fn in_namespace<F: Future<Output = ()>>(test: impl FnOnce() -> F) {
        nix::sched::unshare(nix::sched::CloneFlags::CLONE_NEWNET).expect("needs root");
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(test());
    }

    /// Everyone who holds the shared part can be late: the observer of Mullvad's connection, the
    /// listener of the settings and Mullvad's preparation.
    #[test]
    #[ignore = "needs root in a disposable machine"]
    fn nobody_who_is_late_puts_blocks_back_after_the_removal() {
        in_namespace(async || {
            let mut paths = blocked_paths().await;
            paths.shutdown().await.unwrap();
            assert_eq!(left(), "");
            assert!(paths.observers.is_empty(), "an observer is still running");

            let shared = paths.shared();
            let saved = Policy::new(&home_policy(&["10.0.0.0/8"]));
            saved.commit(&home_policy(&["192.168.50.0/24"]), |plan| {
                shared.restrict(plan);
            });
            assert_eq!(left(), "", "after a change of the settings");
            shared.mullvad_changed(Some(connection(1))).await;
            assert_eq!(left(), "", "after a connection");
            shared.mullvad_changed(None).await;
            assert_eq!(left(), "", "after a withdrawal");
            shared.prepare_mullvad(&parameters()).await;
            assert_eq!(left(), "", "after a preparation");
            paths.observe_phase(TunnelPhase::Connecting);
            shared.settle().await.unwrap();
            assert_eq!(left(), "", "after settling");
        });
    }

    /// The observer of the networks decides by itself when a tunnel starts and stops.
    #[test]
    #[ignore = "needs root in a disposable machine"]
    fn a_network_that_comes_after_the_removal_changes_nothing() {
        let plug_in = |address: &str| {
            sh(&format!(
                "ip link add wire type veth peer name far
                 ip link add link wire name lan type vlan id 5
                 ip link set far up; ip link set wire up; ip link set lan up
                 ip addr add {address}/24 dev lan
                 ip route add default via 192.168.8.1 dev lan"
            ))
        };
        in_namespace(async || {
            let mut saved = home_policy(&["10.0.0.0/8"]);
            saved.home_tunnels[0].conditions = HomeConditions {
                mode: HomeConditionMode::ConnectOnlyOnMatch,
                ..condition("192.168.8.0/24")
            };
            let vault = Arc::new(FileVault::new(std::env::temp_dir()));
            let mut runtime = LocalNetworkRuntime::new(&saved, vault).unwrap();
            runtime.block().await;
            runtime.observe_networks();
            let state = |runtime: &LocalNetworkRuntime| runtime.sample_home_status().0.state;
            let (target, phase) = (TargetState::Unsecured, TunnelPhase::Disconnected);
            assert_eq!(state(&runtime), HomeTunnelState::WaitingForNetwork);

            plug_in("192.168.8.2");
            // As the daemon does it: it updates whenever it is told to. Without keys the tunnel gets
            // as far as looking for them.
            let started = async {
                while state(&runtime) != HomeTunnelState::CredentialsUnavailable {
                    let pause = Duration::from_millis(20);
                    let told = tokio::time::timeout(pause, runtime.notifications().0).await;
                    if told.is_ok() {
                        runtime.internal_update(&saved, target, phase).await;
                    }
                }
            };
            let started = tokio::time::timeout(Duration::from_secs(5), started).await;
            assert!(started.is_ok(), "the network was not noticed");
            sh("ip link del wire");

            runtime.shutdown().await.unwrap();
            assert_eq!(left(), "");
            assert!(runtime.paths.observers.is_empty(), "one is still running");
            let last = runtime.sample_home_status().0;
            // With another address, which would show in the status.
            plug_in("192.168.8.3");
            // Whoever still watches has seen it by then too.
            let guard = Guard::default();
            let mut networks = krtek_native_paths::watch_networks(&guard).unwrap();
            let is_there = |networks: &Option<krtek_native_paths::Networks>| {
                let selected = networks.as_ref().and_then(|networks| networks.selected());
                selected.is_some_and(|network| !network.addresses.is_empty())
            };
            let seen = networks.wait_for(is_there);
            let seen = tokio::time::timeout(Duration::from_secs(5), seen).await;
            // Not kept: nobody can report a network while somebody holds one.
            assert!(seen.map(drop).is_ok(), "there is no other network");
            tokio::time::sleep(Duration::from_secs(1)).await;
            assert_eq!(left(), "", "after another network");
            assert_eq!(runtime.sample_home_status(), (last, false));
        });
    }

    #[test]
    #[ignore = "needs root in a disposable machine"]
    fn changes_during_the_removal_leave_nothing_behind() {
        in_namespace(async || {
            for _ in 0..10 {
                let mut paths = blocked_paths().await;
                let shared = paths.shared();
                let changes = tokio::spawn(async move {
                    for generation in 1..10 {
                        shared.mullvad_changed(Some(connection(generation))).await;
                        shared.prepare_mullvad(&parameters()).await;
                        shared.mullvad_changed(None).await;
                    }
                });
                tokio::task::yield_now().await;
                paths.shutdown().await.unwrap();
                changes.await.unwrap();
                assert_eq!(left(), "");
            }
        });
    }

    /// The server of [`home_policy`], in a network of its own behind a cable.
    fn server() -> tokio::net::UdpSocket {
        let name = "krtek-test-server";
        sh(&format!(
            "ip netns add {name}
             ip link add cable type veth peer name far netns {name}
             ip addr add 198.51.100.1/24 dev cable; ip link set cable up
             ip -n {name} addr add 198.51.100.22/24 dev far; ip -n {name} link set far up"
        ));
        let bind = move || {
            let namespace = std::fs::File::open(format!("/run/netns/{name}")).unwrap();
            nix::sched::setns(namespace, nix::sched::CloneFlags::CLONE_NEWNET).unwrap();
            std::net::UdpSocket::bind("198.51.100.22:51820").unwrap()
        };
        let socket = std::thread::spawn(bind).join().unwrap();
        // The socket keeps it.
        sh(&format!("ip netns del {name}"));
        socket.set_nonblocking(true).unwrap();
        tokio::net::UdpSocket::from_std(socket).unwrap()
    }

    /// Everything from the saved tunnel and its keys to what the server receives.
    #[test]
    #[ignore = "needs root in a disposable machine"]
    fn an_amneziawg_tunnel_reaches_the_server_in_disguise_or_not_at_all() {
        let is_plain = |sent: &[u8]| sent.len() == 148 && sent.starts_with(&[1, 0, 0, 0]);
        let text = "Jc = 3\nJmin = 40\nJmax = 70\nS1 = 15\nH1 = 1000001\n";
        let settings = Some(HomeAmnezia {
            parameters: text.into(),
            header_protection: false,
        });
        let key = [7; 32];
        let disguised = || Credentials::for_amnezia(&key, None, None);
        let plain = || Credentials::new(&key, None);
        let patience = Duration::from_secs(10);
        in_namespace(async || {
            let server = server();
            for (amnezia, keys, datagrams) in [
                (settings.clone(), disguised(), 4),
                // It lost its settings, or its keys.
                (None, disguised(), 0),
                (settings, plain(), 0),
                (None, plain(), 1),
            ] {
                let is_amnezia = amnezia.is_some();
                let directory = std::env::temp_dir().join(format!("awg-{}", uuid::Uuid::new_v4()));
                std::fs::create_dir(&directory).unwrap();
                let vault = Arc::new(FileVault::new(&directory));
                let mut saved = home_policy(&["10.0.0.0/8"]);
                let tunnel = &mut saved.home_tunnels[0];
                tunnel.amnezia = amnezia;
                let server_key = PrivateKey::new_from_random().public_key();
                tunnel.peer_public_key = *server_key.as_bytes();
                vault.stage(CredentialRef::from(&*tunnel), &keys).unwrap();
                assert!(saved.validate().is_ok());

                let plan = Policy::new(&saved).plan();
                let mut paths = LinuxPaths::new(plan.clone(), vault).unwrap();
                paths.apply(plan, Cause::UserOrTunnel).await;
                let mut frame = [0; 2048];
                for index in 0..datagrams {
                    let received = tokio::time::timeout(patience, server.recv(&mut frame)).await;
                    let sent = &frame[..received.unwrap().unwrap()];
                    assert_eq!(is_plain(sent), !is_amnezia, "datagram {index}");
                    if is_amnezia && index == datagrams - 1 {
                        assert_eq!(sent.len(), 15 + 148);
                        assert_eq!(sent[15..19], 1_000_001_u32.to_le_bytes());
                    }
                }
                if datagrams == 0 {
                    let mut status = paths.status();
                    let refused = status.wait_for(|status| {
                        status.wireguard == Some(HomeTunnelState::CredentialsUnavailable)
                    });
                    let refused = tokio::time::timeout(patience, refused).await;
                    assert!(refused.map(drop).is_ok(), "it was not refused");
                }
                paths.shutdown().await.unwrap();
                if datagrams == 0 {
                    assert!(server.try_recv(&mut frame).is_err(), "something was sent");
                }
                while server.try_recv(&mut frame).is_ok() {}
                std::fs::remove_dir_all(&directory).unwrap();
            }
        });
    }

    #[test]
    fn revisions_grow_over_a_restart() {
        let before = first_revision();
        assert!(before > 1_000_000, "a second after boot at the least");
        std::thread::sleep(Duration::from_millis(1));
        assert!(first_revision() > before + 100);
    }
}
