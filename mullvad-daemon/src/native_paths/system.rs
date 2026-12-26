//! Brings Linux to a plan: ranges and firewall through `krtek-native-paths`, the tunnel through
//! the WireGuard engine.

use super::system_plan::{Mullvad, system_plan};
use crate::settings::home_tunnel::into_runtime;
use krtek_native_paths::{
    Error, HookError, NativePaths, Status, SystemPlan,
    names::{DIRECT_CARRIER_MARK, NESTED_CARRIER_MARK, TUNNEL_INTERFACE},
};
use krtek_private_paths::{
    Applied, Cause, CredentialRef, ImplementationStatus, Plan, PrivatePaths, TunnelPhase, Vault,
    WireGuardSpec,
};
use mullvad_types::settings::local_network_access::home_tunnel::HomeTunnelState;
use std::{
    io,
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError},
    time::Duration,
};
use talpid_core::private_paths::{Hooks, MullvadConnection};
use talpid_error::ErrorExt;
use talpid_routing::RouteManagerHandle;
use talpid_types::net::wireguard::TunnelParameters;
use talpid_wireguard::{
    home_carrier::HomeCarrierStatus,
    home_native::{HomeLink, HomeNative, HomeSystem, MullvadTunnel, NativeNames},
};
use tokio::{
    sync::{Notify, watch},
    task::JoinHandle,
};

/// Mullvad waits this long for its addresses to be free before it connects anyway.
const LONGEST_PREPARATION: Duration = Duration::from_secs(2);

/// The private paths of this machine. Dropping it leaves the ranges blocked, like a crash.
pub struct LinuxPaths {
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
    observers: [JoinHandle<()>; 2],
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
    engine_changed: Arc<Notify>,
    /// Held by the one that brings the system to the state. Two at a time would replace each
    /// other's work without end.
    settling: tokio::sync::Mutex<()>,
    status: watch::Sender<ImplementationStatus>,
}

/// One lock, so that an engine that was replaced can't open anything any more.
struct State {
    plan: Arc<Plan>,
    /// What the system was last told, or is being told.
    system: SystemPlan,
    mullvad: Mullvad,
    /// Of the engine that runs. Its packets may leave.
    link: Option<HomeLink>,
    engine: Engine,
    stopped: bool,
}

/// The engine for a generation of the tunnel, which is the only one that is not joined yet.
enum Engine {
    None,
    Running(u64, HomeNative),
    WithoutKeys(u64),
}

impl Engine {
    fn generation(&self) -> Option<u64> {
        match self {
            Self::None => None,
            Self::Running(generation, _) | Self::WithoutKeys(generation) => Some(*generation),
        }
    }

    fn state(&self) -> Option<HomeTunnelState> {
        match self {
            Self::None => None,
            Self::Running(_, engine) => Some(tunnel_state(engine.status())),
            Self::WithoutKeys(_) => Some(HomeTunnelState::CredentialsUnavailable),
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

    /// Returns whether the system has to do anything else than before.
    fn decide(&mut self) -> bool {
        let revision = self.system.revision + 1;
        let next = system_plan(revision, &self.plan, self.link.as_ref(), &self.mullvad);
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
        let shared = Arc::new(Shared {
            system,
            state: Mutex::new(State {
                plan,
                system: SystemPlan::off(first_revision()),
                mullvad: Mullvad::default(),
                link: None,
                engine: Engine::None,
                stopped: false,
            }),
            vault,
            hooks,
            router,
            mullvad: watch::Sender::default(),
            wanted: Notify::new(),
            engine_changed: Arc::default(),
            settling: tokio::sync::Mutex::default(),
            status: watch::Sender::default(),
        });
        Ok(Self {
            worker: Some(tokio::spawn(shared.clone().replace_engines())),
            observers: [
                tokio::spawn(shared.clone().follow_mullvad()),
                tokio::spawn(shared.clone().publish_changes()),
            ],
            shared,
        })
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
    }

    pub fn observe_phase(&self, phase: TunnelPhase) {
        let mut state = self.shared.lock();
        state.mullvad.observe(phase);
        self.shared.restrict_to_state(&mut state);
    }

    /// Stop the tunnel and wait until it is gone. Its ranges stay blocked.
    pub async fn close(&mut self) {
        {
            let mut state = self.shared.lock();
            state.stopped = true;
            self.shared.retire_engine(&mut state);
            self.shared.restrict_to_state(&mut state);
        }
        self.shared.wanted.notify_one();
        if let Some(worker) = self.worker.take()
            && let Err(error) = worker.await
        {
            log::error!("The owner of the WireGuard tunnel failed: {error}");
        }
        self.shared.settle_and_report().await;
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
    }
}

impl Shared {
    /// Take away what `plan` does not allow, before this returns.
    pub fn restrict(&self, plan: &Arc<Plan>) {
        let mut state = self.lock();
        if plan.revision < state.plan.revision {
            return;
        }
        state.plan = plan.clone();
        if let Some(running) = state.engine.generation()
            && !state.is_wanted(running)
        {
            self.retire_engine(&mut state);
        }
        self.restrict_to_state(&mut state);
    }

    pub fn current_status(&self) -> ImplementationStatus {
        let state = self.lock();
        let ranges = applied(&self.system.status().borrow(), state.system.revision);
        ImplementationStatus {
            applied: (ranges == Applied::Active || ranges == Applied::Idle)
                .then_some(state.plan.revision),
            ranges,
            dns: Applied::Unsupported,
            wireguard: state.engine.state(),
        }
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

    /// Returns whether anything changed.
    fn restrict_to_state(&self, state: &mut State) -> bool {
        if !state.decide() {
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
            let plan = self.lock().system.clone();
            let revision = plan.revision;
            match self.system.apply(plan).await {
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
            self.wanted.notified().await;
            let previous = {
                let mut state = self.lock();
                let running = state.engine.generation();
                if running.is_some_and(|running| state.is_wanted(running)) {
                    continue;
                }
                std::mem::replace(&mut state.engine, Engine::None)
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
            Ok::<_, krtek_private_paths::Unavailable>(into_runtime(credentials, profile))
        });
        let config = config.await;
        let mut state = self.lock();
        if !state.is_wanted(spec.generation) {
            // Whoever changed that has asked for the next one already.
            return;
        }
        state.engine = match config {
            Ok(Ok(config)) => {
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
            _ => {
                log::warn!("The keys of the WireGuard tunnel are unavailable");
                Engine::WithoutKeys(spec.generation)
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
            state.decide();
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

/// Revisions have to grow, also over a restart of the daemon. Microseconds since boot do: no
/// daemon makes a plan every microsecond.
fn first_revision() -> u64 {
    use nix::time::{ClockId, clock_gettime};
    let since_boot = clock_gettime(ClockId::CLOCK_BOOTTIME).map(Duration::from);
    let since_boot = since_boot.unwrap_or_default().as_micros();
    u64::try_from(since_boot).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_wanted_revision_is_active() {
        let applied_revision = |revision| Status::Applied {
            revision,
            tunnel_ready: true,
        };
        let not_applied = |reason: Option<&str>| Status::NotApplied {
            revision: 3,
            reason: reason.map(str::to_owned),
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
    fn revisions_grow_over_a_restart() {
        let before = first_revision();
        assert!(before > 1_000_000, "a second after boot at the least");
        std::thread::sleep(Duration::from_millis(1));
        assert!(first_revision() > before + 100);
    }
}
