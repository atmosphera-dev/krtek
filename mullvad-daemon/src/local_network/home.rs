//! Reconcile committed Home policy with one joined carrier at a time.
use super::observation::{network_observation, selected_network};
use crate::settings::home_tunnel::{Credentials, Vault};
use krtek_private_paths::{IntentChange, WireGuardIntent};
use mullvad_types::settings::local_network_access::{
    LocalNetworkAccess,
    home_tunnel::{
        HomeConditionDecision, HomeConditionNetwork, HomeTunnel, HomeTunnelState, HomeTunnelStatus,
    },
    split_dns::TunnelDnsAssociation,
};
use std::{
    io,
    net::IpAddr,
    sync::{Arc, Mutex},
};
use talpid_tunnel::packet_attachment::{AttachmentBroker, MullvadCarrierAdmission};
use talpid_types::{
    home_network::HomeNetworkObservation, local_network::AuthorityObservation,
    relay_flow::RelayCapture,
};
use tokio::{sync::Notify, task::JoinHandle};

#[cfg(target_os = "android")]
mod roaming;
#[cfg(target_os = "android")]
pub(super) use roaming::RoamingRuntime;

#[cfg(target_os = "android")]
pub(crate) type HomePolicy = HomePolicyOwner<talpid_wireguard::home_tunnel::HomeRoaming>;

/// One running tunnel, as far as the policy needs it. Production uses
/// `HomeRoaming`, which the daemon can only build for Android.
pub(crate) trait HomeCarrier: Send + Sized + 'static {
    /// What every carrier of one policy owner shares.
    type Runtime: Send + 'static;
    /// Profile and key material for one carrier.
    type Config: Send + 'static;
    /// Permission to send DNS through exactly this carrier.
    type DnsLease;

    fn configure(credentials: Credentials, profile: HomeTunnel) -> Self::Config;
    fn spawn(
        runtime: &Self::Runtime,
        config: Self::Config,
        resolver: Option<IpAddr>,
        status_changed: Arc<Notify>,
    ) -> Self;
    /// Retire now, without waiting.
    fn revoke(&self);
    /// Retire and join everything the carrier owns.
    fn stop(self) -> impl Future<Output = io::Result<()>> + Send;
    fn state(&self) -> HomeTunnelState;
    fn pin_dns(&self, capture: &RelayCapture, resolver: IpAddr) -> Option<Self::DnsLease>;
}

/// What should run, next to what does run. One lock covers both.
struct Intent<C> {
    wanted: WireGuardIntent,
    carrier: Option<C>,
    status: Option<HomeTunnelStatus>,
}

impl<C> Default for Intent<C> {
    fn default() -> Self {
        Self {
            wanted: WireGuardIntent::default(),
            carrier: None,
            status: None,
        }
    }
}

pub(crate) struct HomePolicyOwner<C> {
    intent: Mutex<Intent<C>>,
    changed: Notify,
    pub(super) status_changed: Arc<Notify>,
}

impl<C> Default for HomePolicyOwner<C> {
    fn default() -> Self {
        Self {
            intent: Mutex::default(),
            changed: Notify::default(),
            status_changed: Arc::default(),
        }
    }
}

impl<C: HomeCarrier> HomePolicyOwner<C> {
    pub(super) fn sample_status(&self, broker: &AttachmentBroker) -> (HomeTunnelStatus, bool) {
        let mut intent = self.intent.lock().unwrap();
        let state = if intent.wanted.stopped || intent.wanted.profile.is_none() {
            HomeTunnelState::Inactive
        } else if let HomeConditionDecision::Pause(reason) = &intent.wanted.decision {
            HomeTunnelState::PausedByCondition {
                reason: reason.clone(),
            }
        } else if intent.wanted.decision == HomeConditionDecision::WaitForNetwork {
            HomeTunnelState::WaitingForNetwork
        } else if intent
            .wanted
            .profile
            .as_ref()
            .is_some_and(|profile| profile.route_through_mullvad)
            && !broker
                .mullvad_carrier_changes()
                .borrow()
                .as_ref()
                .is_some_and(MullvadCarrierAdmission::current)
        {
            // The committed policy is visible while its new worker is still
            // loading credentials or joining the previous carrier.
            HomeTunnelState::WaitingForMullvad
        } else if intent.wanted.credentials_unavailable {
            HomeTunnelState::CredentialsUnavailable
        } else {
            intent
                .carrier
                .as_ref()
                .map_or(HomeTunnelState::Connecting, C::state)
        };
        let network = intent
            .wanted
            .has_profile
            .then(|| HomeConditionNetwork::from_observation(&intent.wanted.observation))
            .flatten();
        if let Some(previous) = &intent.status
            && previous.state == state
            && previous.network == network
        {
            return (previous.clone(), false);
        }
        let status = HomeTunnelStatus {
            revision: intent.status.as_ref().map_or(1, |previous| {
                previous
                    .revision
                    .checked_add(1)
                    .expect("Home status revision")
            }),
            state,
            network,
        };
        intent.status = Some(status.clone());
        (status, true)
    }

    pub(crate) fn pin_dns(
        &self,
        association: TunnelDnsAssociation,
        resolver: IpAddr,
        capture: &RelayCapture,
    ) -> Option<C::DnsLease> {
        let state = self.intent.lock().unwrap();
        let wanted = &state.wanted;
        if wanted.stopped
            || wanted.decision != HomeConditionDecision::Allow
            || wanted.resolver != Some(resolver)
            || Some(wanted.profile.as_ref()?.id) != association.profile_id
        {
            return None;
        }
        state.carrier.as_ref()?.pin_dns(capture, resolver)
    }

    pub(super) fn commit(&self, policy: &LocalNetworkAccess, publish_routes: impl FnOnce()) {
        let mut state = self.intent.lock().unwrap();
        let change = state.wanted.commit(policy);
        self.carry_out(&state, change);
        // The successor cannot activate until routing policy is published.
        publish_routes();
    }

    pub(super) fn observe_selected(&self, selected: Option<&HomeNetworkObservation>) {
        let mut state = self.intent.lock().unwrap();
        let change = state
            .wanted
            .observe_selected(selected.map(selected_network));
        self.carry_out(&state, change);
    }

    pub(super) fn observe_local(&self, event: &AuthorityObservation) {
        let mut state = self.intent.lock().unwrap();
        let (snapshot, complete) = match event {
            AuthorityObservation::Published(snapshot) => (snapshot.as_deref(), true),
            AuthorityObservation::Revalidate(snapshot) => (Some(snapshot.as_ref()), false),
        };
        let observation = snapshot
            .filter(|sample| sample.observer_running)
            .map(network_observation)
            .unwrap_or_default();
        let change = state.wanted.observe_networks(observation, complete);
        self.carry_out(&state, change);
    }

    pub(super) fn revoke(&self) {
        let mut state = self.intent.lock().unwrap();
        let change = state.wanted.stop();
        self.carry_out(&state, change);
    }

    /// Needs the lock under which the change was decided, so a withdrawal is
    /// complete before anyone else sees the new intent.
    fn carry_out(&self, state: &Intent<C>, change: IntentChange) {
        if change.restart {
            if let Some(carrier) = &state.carrier {
                carrier.revoke();
            }
            self.changed.notify_one();
        }
        if change.status {
            self.status_changed.notify_one();
        }
    }

    pub(super) fn start(
        self: &Arc<Self>,
        vault: Arc<dyn Vault>,
        runtime: C::Runtime,
    ) -> JoinHandle<io::Result<()>> {
        let policy = self.clone();
        // Restart also needs the currently committed intent, which can be unchanged.
        self.changed.notify_one();
        tokio::spawn(async move {
            let mut processed = None;
            loop {
                policy.changed.notified().await;
                let (target, previous) = {
                    let mut state = policy.intent.lock().unwrap();
                    if processed.is_some_and(|revision| state.wanted.accepts(revision)) {
                        continue;
                    }
                    processed = Some(state.wanted.revision);
                    (state.wanted.target(), state.carrier.take())
                };
                if let Some(previous) = previous {
                    previous.stop().await?;
                }
                {
                    let state = policy.intent.lock().unwrap();
                    if state.wanted.stopped {
                        return Ok(());
                    }
                    if !state.wanted.accepts(target.revision) {
                        continue;
                    }
                }
                let Some(profile) = target.profile else {
                    continue;
                };
                let vault = vault.clone();
                let config = tokio::task::spawn_blocking(move || {
                    vault
                        .read((&profile).into())
                        .map(|credentials| C::configure(credentials, profile))
                })
                .await
                .map_err(io::Error::other)?;
                let mut state = policy.intent.lock().unwrap();
                if state.wanted.accepts(target.revision) {
                    match config {
                        Ok(config) => {
                            state.carrier = Some(C::spawn(
                                &runtime,
                                config,
                                target.resolver,
                                policy.status_changed.clone(),
                            ))
                        }
                        Err(_) => {
                            state.wanted.credentials_unavailable = true;
                            policy.status_changed.notify_one();
                            log::warn!("Home tunnel credentials unavailable");
                        }
                    }
                }
            }
        })
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests;
