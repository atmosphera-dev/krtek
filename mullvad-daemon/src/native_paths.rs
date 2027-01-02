//! Krtek's private paths on Linux: the home WireGuard tunnel, and its ranges that never go
//! anywhere else, the local networks that Local rules permit, and split DNS over both. The tunnel
//! pauses and resumes with the network.

use crate::{local_network_common::ConnectContinuation, local_network_inert};
use krtek_native_paths::{AppGroup, Networks, watch_networks};
use krtek_private_paths::{Applied, ImplementationStatus, Plan, PrivatePaths, TunnelPhase, Vault};
use mullvad_types::{
    settings::local_network_access::{
        LocalNetworkAccess,
        home_tunnel::HomeTunnelStatus,
        status::{
            ForwardingAvailability, LocalGuard, LocalNetworkStatus, MullvadTableProblem,
            UnprotectedReason,
        },
    },
    states::TargetState,
};
use observation::observed;
use policy::{Policy, cause};
use std::{future::Pending, io, sync::Arc, time::Duration};
use system::{LinuxPaths, Shared};
use talpid_core::{
    private_paths::Hooks, split_tunnel::PidManager, tunnel_state_machine::TunnelCommand,
};
use talpid_error::ErrorExt;
use talpid_routing::RouteManagerHandle;
use talpid_types::net::wireguard::TunnelParameters;
use tokio::sync::{Notify, watch};

#[cfg(test)]
mod auto_switch_tests;
#[cfg(test)]
mod fixtures;
mod observation;
mod policy;
mod resolved_gate;
mod split_dns;
mod system;
mod system_plan;
mod tools;

const REMOVAL_ATTEMPTS: u32 = 5;
const REMOVAL_PAUSE: Duration = Duration::from_millis(500);
/// Before the networks are watched again after that has failed.
const WATCH_PAUSE: Duration = Duration::from_secs(10);

pub struct LocalNetworkRuntime {
    /// The last status of the Local rules, and the bookkeeping of Mullvad's commands.
    local: local_network_inert::LocalNetworkRuntime,
    policy: Arc<Policy>,
    paths: LinuxPaths,
    status_changed: Arc<Notify>,
    /// Another plan was made because of the network, and has to be applied. Or split DNS or a local
    /// network has another state, and somebody has to be told.
    network_changed: Arc<Notify>,
    /// This machine is on another network than before.
    other_network: Arc<Notify>,
    /// The daemon will be back soon, or the machine is about to stop.
    keeps_blocks: bool,
    /// Told by the owner of that table.
    mullvad_table: Option<MullvadTableProblem>,
}

/// Lets Mullvad's addresses out of the private ranges before it connects.
#[derive(Clone)]
pub struct MullvadAddresses(Arc<Shared>);

impl MullvadAddresses {
    pub async fn prepare(&self, parameters: &TunnelParameters) {
        self.0.prepare_mullvad(parameters).await;
    }
}

impl LocalNetworkRuntime {
    pub fn new(
        policy: &LocalNetworkAccess,
        vault: Arc<dyn Vault>,
    ) -> Result<Self, krtek_native_paths::Error> {
        let local = local_network_inert::LocalNetworkRuntime::new(policy);
        let policy = Arc::new(Policy::new(policy));
        let paths = LinuxPaths::new(policy.plan(), vault)?;
        let status_changed = Arc::<Notify>::default();
        let mut changes = paths.status();
        let network_changed = Arc::<Notify>::default();
        let notify = (status_changed.clone(), network_changed.clone());
        // Ends with the paths.
        tokio::spawn(async move {
            let of_local = |status: &ImplementationStatus| {
                let ranges = (status.ranges.clone(), status.is_unprotected);
                (
                    status.dns.clone(),
                    ranges,
                    status.local,
                    status.ranges_direct,
                )
            };
            let mut last = of_local(&changes.borrow());
            while changes.changed().await.is_ok() {
                notify.0.notify_one();
                let latest = of_local(&changes.borrow_and_update());
                if last != latest {
                    last = latest;
                    notify.1.notify_one();
                }
            }
        });
        Ok(Self {
            local,
            policy,
            paths,
            status_changed,
            network_changed,
            other_network: Arc::default(),
            keeps_blocks: false,
            mullvad_table: None,
        })
    }

    /// Follow the networks of this machine from now on. Until then, and if they can't be read, a
    /// tunnel with conditions waits.
    pub fn observe_networks(&mut self) {
        let observer = NetworkObserver {
            policy: self.policy.clone(),
            paths: self.paths.shared(),
            status_changed: self.status_changed.clone(),
            network_changed: self.network_changed.clone(),
            other_network: self.other_network.clone(),
        };
        self.paths.end_with_paths(tokio::spawn(observer.run()));
    }

    /// Block the private ranges, before anything else of the daemon starts.
    pub async fn block(&self) {
        self.paths.restrict(&self.policy.plan());
        self.paths.block().await;
    }

    pub fn hooks(&self) -> Hooks {
        self.paths.hooks()
    }

    pub fn mullvad_addresses(&self) -> MullvadAddresses {
        MullvadAddresses(self.paths.shared())
    }

    pub fn set_route_manager(&self, router: RouteManagerHandle) {
        self.paths.set_route_manager(router);
    }

    /// To be called before the first update.
    pub fn set_excluded_apps(&self, apps: &PidManager) {
        let cgroup = apps.excluded_cgroup();
        let cgroup = cgroup.map(|cgroup| AppGroup::Cgroup(cgroup.inode()));
        let class = apps.net_cls_classid().map(AppGroup::NetClass);
        self.paths.set_excluded_apps(cgroup.or(class));
    }

    /// Restrict with every saved change, before any other listener hears of it.
    pub fn observe_settings(&self, settings: &mut crate::settings::SettingsPersister) {
        let policy = self.policy.clone();
        let paths = self.paths.shared();
        let status_changed = self.status_changed.clone();
        settings.register_change_listener(move |settings| {
            let restrict = |plan: &Arc<Plan>| paths.restrict(plan);
            if policy.commit(&settings.local_network_access, restrict) {
                status_changed.notify_one();
            }
        });
    }

    /// The first one asks for an `internal_update`.
    pub fn notifications(&mut self) -> (impl Future<Output = ()>, Pending<()>, Pending<()>) {
        let (_, owner, broker) = self.local.notifications();
        (self.network_changed.notified(), owner, broker)
    }

    pub fn home_status_notifier(&self) -> Option<Arc<Notify>> {
        Some(self.status_changed.clone())
    }

    pub fn other_network_notifier(&self) -> Arc<Notify> {
        self.other_network.clone()
    }

    /// Returns whether it differs from the last sample.
    pub fn sample_home_status(&self) -> (HomeTunnelStatus, bool) {
        let shared = self.paths.shared();
        let status = shared.current_status();
        self.policy
            .sample_status(shared.is_mullvad_connected(), &status)
    }

    pub fn status(&self) -> &LocalNetworkStatus {
        self.local.status()
    }

    pub async fn update(
        &mut self,
        policy: &LocalNetworkAccess,
        target: TargetState,
        phase: TunnelPhase,
    ) -> Option<LocalNetworkStatus> {
        self.apply(target, phase, true).await;
        self.publish(policy)
    }

    pub async fn internal_update(
        &mut self,
        policy: &LocalNetworkAccess,
        target: TargetState,
        phase: TunnelPhase,
    ) -> Option<LocalNetworkStatus> {
        self.apply(target, phase, false).await;
        self.publish(policy)
    }

    pub fn owner_changed(
        &mut self,
        policy: &LocalNetworkAccess,
        _target: TargetState,
        _phase: TunnelPhase,
    ) -> Option<LocalNetworkStatus> {
        self.publish(policy)
    }

    /// Mullvad's tunnel state doesn't tell when nothing is blocked, so this status does.
    pub fn mullvad_table_changed(
        &mut self,
        policy: &LocalNetworkAccess,
        problem: Option<MullvadTableProblem>,
    ) -> Option<LocalNetworkStatus> {
        self.mullvad_table = problem;
        self.publish(policy)
    }

    fn publish(&mut self, policy: &LocalNetworkAccess) -> Option<LocalNetworkStatus> {
        let system = self.paths.shared().current_status();
        let mut sample = with_delivery(self.policy.local_status(), policy, &system);
        sample.split_dns = self.paths.split_dns_state();
        sample.blocked_dns = self.paths.blocked_dns_servers();
        sample.split_dns_answers = self.paths.split_dns_answers();
        sample.mullvad_table = self.mullvad_table;
        self.local.publish_sample(sample)
    }

    async fn apply(&mut self, target: TargetState, phase: TunnelPhase, external: bool) {
        self.policy.observe_mullvad(target, phase);
        self.paths.observe_phase(phase);
        self.paths.apply(self.policy.plan(), cause(external)).await;
    }

    pub fn initialize_transport(&mut self, phase: TunnelPhase) -> ConnectContinuation {
        self.local.initialize_transport(phase)
    }

    pub fn observe_transport(
        &mut self,
        continuation: &mut ConnectContinuation,
        phase: TunnelPhase,
    ) {
        self.local.observe_transport(continuation, phase);
    }

    pub fn continue_connect(
        &mut self,
        continuation: &mut ConnectContinuation,
    ) -> Option<TunnelCommand> {
        self.local.continue_connect(continuation)
    }

    pub fn request_disconnect(&mut self, continuation: &mut ConnectContinuation) -> TunnelCommand {
        self.local.request_disconnect(continuation)
    }

    pub fn uses_managed_transport(&self) -> bool {
        self.local.uses_managed_transport()
    }

    /// Leave the ranges blocked when the daemon stops, as Mullvad does for its own firewall.
    pub fn keep_blocks(&mut self) {
        self.keeps_blocks = true;
    }

    pub fn begin_shutdown(&mut self) {
        self.local.begin_shutdown();
        if self.keeps_blocks {
            self.paths.keep_names();
        }
        let paths = &self.paths;
        self.policy.stop(|plan| paths.restrict(plan));
    }

    /// Never fails, so that the rest of the daemon can end in order. What can't be removed is
    /// logged, and only blocks.
    pub async fn shutdown(&mut self) -> io::Result<()> {
        self.begin_shutdown();
        if self.keeps_blocks {
            self.paths.close().await;
        } else {
            self.remove().await;
        }
        self.local.shutdown().await
    }

    async fn remove(&mut self) {
        for attempt in 1..=REMOVAL_ATTEMPTS {
            match self.paths.shutdown().await {
                Ok(()) => return,
                Err(error) => {
                    let message = "The private paths were not removed, their ranges stay blocked";
                    log::error!("{}", error.display_chain_with_msg(message));
                }
            }
            if attempt < REMOVAL_ATTEMPTS {
                tokio::time::sleep(REMOVAL_PAUSE).await;
            }
        }
    }

    pub async fn shutdown_with_transport(
        &mut self,
        joined: impl Future<Output = io::Result<()>>,
    ) -> io::Result<()> {
        self.local.shutdown_with_transport(joined).await?;
        self.shutdown().await
    }
}

/// Adds what the system does with the Local rules. A rule whose network is there is not in use before
/// something is open.
fn with_delivery(
    status: LocalNetworkStatus,
    policy: &LocalNetworkAccess,
    system: &ImplementationStatus,
) -> LocalNetworkStatus {
    let availability = match &system.ranges {
        _ if policy.announced_routes().is_empty() => ForwardingAvailability::Off,
        Applied::Failed(_) => ForwardingAvailability::Failed,
        _ => ForwardingAvailability::Active,
    };
    let is_open = system.local != LocalGuard::Closed;
    let mut status = match is_open {
        true => status.with_forwarding(availability),
        false => status,
    };
    status.forwarding = availability;
    status.local_guard = system.local;
    status.ranges_direct = system.ranges_direct;
    let unprotected = system.is_unprotected;
    status.with_unprotected(unprotected.then_some(UnprotectedReason::Interrupted))
}

/// Lets the policy decide on every change of the networks.
struct NetworkObserver {
    policy: Arc<Policy>,
    paths: Arc<Shared>,
    status_changed: Arc<Notify>,
    network_changed: Arc<Notify>,
    other_network: Arc<Notify>,
}

impl NetworkObserver {
    async fn run(self) {
        let mut is_failing = false;
        loop {
            match watch_networks(&self.paths.guard()) {
                Ok(networks) => {
                    is_failing = false;
                    self.follow(networks).await;
                    log::error!("The networks of this machine are no longer watched");
                }
                Err(error) if !is_failing => {
                    is_failing = true;
                    let message = "The networks of this machine can't be watched";
                    log::error!("{}", error.display_chain_with_msg(message));
                }
                Err(_) => (),
            }
            self.observe(None);
            tokio::time::sleep(WATCH_PAUSE).await;
        }
    }

    /// Until they are no longer watched.
    async fn follow(&self, mut networks: watch::Receiver<Option<Networks>>) {
        let mut last = None;
        loop {
            // A copy, so that the next change can be reported meanwhile.
            let current = networks.borrow_and_update().clone();
            self.observe(current.as_ref());
            if let Some(current) = current {
                if last.as_ref().is_some_and(|last| is_another(last, &current)) {
                    self.other_network.notify_one();
                }
                last = Some(current);
            }
            if networks.changed().await.is_err() {
                return;
            }
        }
    }

    fn observe(&self, networks: Option<&Networks>) {
        let observed = observed(networks);
        // Without the networks, their DNS servers are not known either.
        let networks = networks.cloned().unwrap_or_default();
        let restrict = |plan: &Arc<Plan>| self.paths.restrict_on(plan, &networks);
        let change = self.policy.observe_networks(observed, restrict);
        // The new plan has to be applied, and the status of the rules may be another one.
        self.network_changed.notify_one();
        if change.restart {
            // Not which network: its name and addresses stay out of the log.
            log::info!(
                "WireGuard {} because of the network",
                match self.policy.plan().wireguard.spec() {
                    Some(_) => "starts",
                    None => "stops",
                }
            );
        }
        if change.status {
            self.status_changed.notify_one();
        }
    }
}

/// Whether what Krtek or Mullvad could not do on `last` may work on `current`. What a tunnel changes
/// itself doesn't count, such as the DNS servers.
fn is_another(last: &Networks, current: &Networks) -> bool {
    let connections = |networks: &Networks| -> Vec<_> {
        let list = networks.list.iter();
        list.map(|network| {
            (
                network.interface,
                network.connection(),
                network.addresses.clone(),
            )
        })
        .collect()
    };
    last.selected != current.selected || connections(last) != connections(current)
}

#[cfg(test)]
mod tests {
    use super::*;
    use fixtures::{home_policy, local_rule, network, networks};
    use krtek_native_paths::{MacAddress, Transport};
    use mullvad_types::settings::local_network_access::status::RuleState;

    #[test]
    fn a_rule_is_in_use_only_while_its_network_is_open() {
        let mut saved = home_policy(&["192.168.50.0/24"]);
        saved.rules = vec![local_rule("Printer", "192.168.7.0/24")];
        let of = |saved: &LocalNetworkAccess, local, ranges| {
            let policy = Policy::new(saved);
            let mut cable = network(3, Transport::Cable, "192.168.7.5/24", None);
            cable.routes[0].destination = "192.168.7.0/24".parse().unwrap();
            let _ = policy.observe_networks(observed(Some(&networks(&[cable]))), |_| ());
            let system = ImplementationStatus {
                ranges,
                local,
                ..Default::default()
            };
            let status = with_delivery(policy.local_status(), saved, &system);
            assert_eq!(status.local_guard, local);
            assert!(status.observer_available && status.observation_sequence == 1);
            (status.forwarding, status.rules[0].state.clone())
        };
        use ForwardingAvailability::{Active, Failed, Off};
        let (forwarding, _) = of(&saved, LocalGuard::Closed, Applied::Active);
        assert_eq!(forwarding, Off, "they are turned off");
        saved.enabled = true;
        for (local, ranges, forwarding, state) in [
            (
                LocalGuard::System,
                Applied::Active,
                Active,
                RuleState::Forwarding,
            ),
            (
                LocalGuard::Closed,
                Applied::Working,
                Active,
                RuleState::ConditionsMet,
            ),
            (
                LocalGuard::Closed,
                Applied::Failed("on purpose".into()),
                Failed,
                RuleState::ConditionsMet,
            ),
        ] {
            assert_eq!(of(&saved, local, ranges), (forwarding, state));
        }
    }

    #[test]
    fn only_another_connection_or_address_is_another_network() {
        let wifi = network(3, Transport::Wifi, "192.168.7.5/24", Some(b"home"));
        let cable = network(4, Transport::Cable, "192.168.8.5/24", None);
        let at_home = networks(&[wifi.clone(), cable.clone()]);
        assert!(!is_another(&at_home, &at_home));

        let mut same = at_home.clone();
        same.list[0].dns_servers = vec!["192.168.7.1".parse().unwrap()];
        same.list[1].count = Some(7);
        same.unsettled = vec![same.list[0].interface];
        same.just_changed = same.unsettled.clone();
        same.with_old_servers = same.unsettled.clone();
        same.is_dns_outdated = true;
        assert!(!is_another(&at_home, &same));

        let mut other_address = at_home.clone();
        other_address.list[1].addresses = vec!["192.168.9.5/24".parse().unwrap()];
        let mut other_wifi = at_home.clone();
        other_wifi.list[0].wifi.as_mut().unwrap().access_point = MacAddress([3; 6]);
        let mut unplugged = at_home.clone();
        unplugged.list[1].carrier_losses = Some(1);
        let swapped = Networks {
            selected: Some(cable.interface),
            ..at_home.clone()
        };
        for other in [
            other_address,
            other_wifi,
            unplugged,
            swapped,
            networks(&[wifi]),
        ] {
            assert!(is_another(&at_home, &other), "{other:?}");
        }
    }

    /// WireGuard's ranges need no Local rule to be unprotected, and no tunnel that is on.
    #[test]
    fn ranges_that_are_not_blocked_are_reported_whatever_is_on() {
        let mut saved = home_policy(&["192.168.50.0/24"]);
        saved.home_tunnels[0].enabled = false;
        let policy = Policy::new(&saved);
        let of = |is_unprotected| {
            let system = ImplementationStatus {
                ranges: Applied::Failed("on purpose".into()),
                is_unprotected,
                ..Default::default()
            };
            let status = with_delivery(policy.local_status(), &saved, &system);
            (status.unprotected, status.forwarding)
        };
        assert_eq!(of(false), (None, ForwardingAvailability::Off));
        let unprotected = Some(UnprotectedReason::Interrupted);
        assert_eq!(of(true), (unprotected, ForwardingAvailability::Failed));
    }
}
