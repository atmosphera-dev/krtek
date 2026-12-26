//! Krtek's private paths on Linux: the home WireGuard tunnel, and its ranges that never go
//! anywhere else. Local rules, split DNS and conditions are kept but not carried out yet.

use crate::{local_network_common::ConnectContinuation, local_network_inert};
use krtek_private_paths::{Plan, PrivatePaths, TunnelPhase, Vault};
use mullvad_types::{
    settings::local_network_access::{
        LocalNetworkAccess, home_tunnel::HomeTunnelStatus, status::LocalNetworkStatus,
    },
    states::TargetState,
};
use policy::{Policy, cause};
use std::{future::Pending, io, sync::Arc, time::Duration};
use system::{LinuxPaths, Shared};
use talpid_core::{private_paths::Hooks, tunnel_state_machine::TunnelCommand};
use talpid_error::ErrorExt;
use talpid_routing::RouteManagerHandle;
use talpid_types::net::wireguard::TunnelParameters;
use tokio::sync::Notify;

#[cfg(test)]
mod fixtures;
mod policy;
mod system;
mod system_plan;
mod unavailable;

pub use unavailable::asks_for_unavailable;

const REMOVAL_ATTEMPTS: u32 = 5;
const REMOVAL_PAUSE: Duration = Duration::from_millis(500);

pub struct LocalNetworkRuntime {
    /// Status of the Local rules, and the bookkeeping of Mullvad's commands.
    local: local_network_inert::LocalNetworkRuntime,
    policy: Arc<Policy>,
    paths: LinuxPaths,
    status_changed: Arc<Notify>,
    /// The daemon will be back soon, or the machine is about to stop.
    keeps_blocks: bool,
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
        let notify = status_changed.clone();
        // Ends with the paths.
        tokio::spawn(async move {
            while changes.changed().await.is_ok() {
                notify.notify_one();
            }
        });
        Ok(Self {
            local,
            policy,
            paths,
            status_changed,
            keeps_blocks: false,
        })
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

    pub fn notifications(&mut self) -> (Pending<()>, Pending<()>, Pending<()>) {
        self.local.notifications()
    }

    pub fn home_status_notifier(&self) -> Option<Arc<Notify>> {
        Some(self.status_changed.clone())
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
        self.local.update(policy, target, phase).await
    }

    pub async fn internal_update(
        &mut self,
        policy: &LocalNetworkAccess,
        target: TargetState,
        phase: TunnelPhase,
    ) -> Option<LocalNetworkStatus> {
        self.apply(target, phase, false).await;
        self.local.internal_update(policy, target, phase).await
    }

    pub fn owner_changed(
        &mut self,
        policy: &LocalNetworkAccess,
        target: TargetState,
        phase: TunnelPhase,
    ) -> Option<LocalNetworkStatus> {
        self.local.owner_changed(policy, target, phase)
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
