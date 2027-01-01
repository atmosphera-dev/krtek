//! Status and native tunnel command bookkeeping on platforms without Local delivery.

use crate::local_network_common::publish_status;
pub use crate::local_network_common::{ConnectContinuation, TunnelPhase};
use mullvad_types::settings::local_network_access::{
    LocalNetworkAccess, status::LocalNetworkStatus,
};
#[cfg(any(not(target_os = "linux"), test))]
use mullvad_types::states::TargetState;
use std::{
    future::{Pending, Ready, pending, ready},
    io,
};
use talpid_core::tunnel_state_machine::TunnelCommand;

pub struct LocalNetworkRuntime {
    status: LocalNetworkStatus,
    shutting_down: bool,
}

impl LocalNetworkRuntime {
    pub fn new(policy: &LocalNetworkAccess) -> Self {
        let mut status = LocalNetworkStatus::from_observation(policy, None);
        status.revision = 1;
        Self {
            status,
            shutting_down: false,
        }
    }

    /// Returns the sample, with its revision, if it is a new one.
    #[cfg(target_os = "linux")]
    pub fn publish_sample(&mut self, sample: LocalNetworkStatus) -> Option<LocalNetworkStatus> {
        publish_status(&mut self.status, sample)
    }

    pub fn notifications(&mut self) -> (Pending<()>, Pending<()>, Pending<()>) {
        (pending(), pending(), pending())
    }

    #[cfg(any(not(target_os = "linux"), test))]
    pub fn home_status_notifier(&self) -> Option<std::sync::Arc<tokio::sync::Notify>> {
        None
    }

    pub fn status(&self) -> &LocalNetworkStatus {
        &self.status
    }

    #[cfg(any(not(target_os = "linux"), test))]
    pub fn update(
        &mut self,
        policy: &LocalNetworkAccess,
        _target: TargetState,
        _phase: TunnelPhase,
    ) -> Ready<Option<LocalNetworkStatus>> {
        ready(self.publish(policy))
    }

    #[cfg(any(not(target_os = "linux"), test))]
    pub fn internal_update(
        &mut self,
        policy: &LocalNetworkAccess,
        _target: TargetState,
        _phase: TunnelPhase,
    ) -> Ready<Option<LocalNetworkStatus>> {
        ready(self.publish(policy))
    }

    #[cfg(any(not(target_os = "linux"), test))]
    pub fn owner_changed(
        &mut self,
        policy: &LocalNetworkAccess,
        _target: TargetState,
        _phase: TunnelPhase,
    ) -> Option<LocalNetworkStatus> {
        self.publish(policy)
    }

    #[cfg(any(not(target_os = "linux"), test))]
    fn publish(&mut self, policy: &LocalNetworkAccess) -> Option<LocalNetworkStatus> {
        let sample = LocalNetworkStatus::from_observation(policy, None);
        publish_status(&mut self.status, sample)
    }

    pub fn initialize_transport(&mut self, phase: TunnelPhase) -> ConnectContinuation {
        let mut continuation = ConnectContinuation::default();
        self.observe_transport(&mut continuation, phase);
        continuation
    }

    pub fn observe_transport(
        &mut self,
        continuation: &mut ConnectContinuation,
        phase: TunnelPhase,
    ) {
        continuation.observe(phase);
    }

    pub fn continue_connect(
        &mut self,
        continuation: &mut ConnectContinuation,
    ) -> Option<TunnelCommand> {
        if self.shutting_down || !continuation.take_connect() {
            return None;
        }
        Some(TunnelCommand::Connect)
    }

    pub fn request_disconnect(&mut self, continuation: &mut ConnectContinuation) -> TunnelCommand {
        continuation.disconnect();
        TunnelCommand::Disconnect
    }

    pub fn uses_managed_transport(&self) -> bool {
        false
    }

    pub fn begin_shutdown(&mut self) {
        self.shutting_down = true;
    }

    pub fn shutdown(&mut self) -> Ready<io::Result<()>> {
        self.begin_shutdown();
        ready(Ok(()))
    }

    pub fn shutdown_with_transport<F: Future<Output = io::Result<()>>>(&mut self, joined: F) -> F {
        self.begin_shutdown();
        joined
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::FutureExt;
    use mullvad_types::settings::local_network_access::{
        LocalBypassRule,
        status::{
            ConnectedWifi, ForwardingAvailability, InactiveReason, LocalRuleStatus, RuleState,
            WifiUnknownReason,
        },
    };

    #[tokio::test]
    async fn unavailable_status_tracks_only_semantic_policy_changes() {
        let id = uuid::Uuid::nil();
        let mut policy = LocalNetworkAccess {
            enabled: true,
            rules: vec![LocalBypassRule {
                id,
                enabled: true,
                name: "Local".into(),
                cidrs: vec!["192.168.1.0/24".parse().unwrap()],
                ssid_ids: vec![],
            }],
            ..Default::default()
        };
        let mut runtime = LocalNetworkRuntime::new(&policy);
        let mut expected = LocalNetworkStatus {
            revision: 1,
            observation_sequence: 0,
            observer_available: false,
            forwarding: ForwardingAvailability::NotAvailable,
            current_wifi: ConnectedWifi::Unknown(WifiUnknownReason::Pending),
            rules: vec![LocalRuleStatus {
                id,
                state: RuleState::Inactive(InactiveReason::ObserverUnavailable),
            }],
            unprotected: None,
            split_dns: Default::default(),
            local_guard: Default::default(),
            settings_source: Default::default(),
            blocked_dns: vec![],
            mullvad_table: None,
            ranges_direct: false,
            split_dns_answers: None,
        };
        assert_eq!(runtime.status(), &expected);

        let target = TargetState::Unsecured;
        let phase = TunnelPhase::Disconnected;
        assert!(runtime.update(&policy, target, phase).await.is_none());
        policy.enabled = false;
        expected.revision = 2;
        expected.rules[0].state = RuleState::Inactive(InactiveReason::PolicyOff);
        assert_eq!(
            runtime.update(&policy, target, phase).await.as_ref(),
            Some(&expected)
        );

        policy.rules[0].name = "Renamed".into();
        assert!(
            runtime
                .internal_update(&policy, TargetState::Secured, TunnelPhase::Connected)
                .await
                .is_none()
        );
        assert_eq!(runtime.status(), &expected);
        assert!(runtime.owner_changed(&policy, target, phase).is_none());
        assert!(runtime.home_status_notifier().is_none());
        let (feed, owner, broker) = runtime.notifications();
        assert!(feed.now_or_never().is_none());
        assert!(owner.now_or_never().is_none());
        assert!(broker.now_or_never().is_none());
    }

    #[tokio::test]
    async fn native_commands_preserve_join_order_and_shutdown_succeeds() {
        let mut runtime = LocalNetworkRuntime::new(&LocalNetworkAccess::default());
        assert!(!runtime.uses_managed_transport());
        let mut continuation = runtime.initialize_transport(TunnelPhase::Disconnected);
        assert!(continuation.joined());
        continuation.connect();
        assert!(matches!(
            runtime.continue_connect(&mut continuation),
            Some(TunnelCommand::Connect)
        ));
        assert!(!continuation.joined());
        continuation.connect();
        assert!(matches!(
            runtime.request_disconnect(&mut continuation),
            TunnelCommand::Disconnect
        ));
        assert!(runtime.continue_connect(&mut continuation).is_none());
        runtime.observe_transport(&mut continuation, TunnelPhase::Disconnecting);
        assert!(!continuation.joined());
        runtime.observe_transport(&mut continuation, TunnelPhase::Disconnected);
        assert!(continuation.joined());
        runtime.begin_shutdown();
        continuation.connect();
        assert!(runtime.continue_connect(&mut continuation).is_none());
        runtime.shutdown().await.unwrap();
        runtime
            .shutdown_with_transport(ready(Ok(())))
            .await
            .unwrap();
    }
}
