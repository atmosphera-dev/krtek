//! Reconcile committed Home policy with one joined carrier at a time.
use super::{
    home_decision_after_observation,
    observation::{network_observation, selected_network},
};
use crate::settings::home_tunnel::{Credentials, Unavailable, Vault};
use mullvad_types::settings::local_network_access::{
    LocalNetworkAccess,
    eligibility::NetworkObservation,
    home_tunnel::{
        HomeConditionDecision, HomeConditionMode, HomeConditionNetwork, HomeConditionTransport,
        HomeTunnel, HomeTunnelState, HomeTunnelStatus, evaluate_home_conditions,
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

    fn configure(
        credentials: Credentials,
        profile: HomeTunnel,
    ) -> Result<Self::Config, Unavailable>;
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

struct Intent<C> {
    has_profile: bool,
    profile: Option<HomeTunnel>,
    observation: NetworkObservation,
    local_witness_pending: bool,
    decision: HomeConditionDecision,
    resolver: Option<IpAddr>,
    revision: u64,
    stopped: bool,
    carrier: Option<C>,
    credentials_unavailable: bool,
    status: Option<HomeTunnelStatus>,
}

impl<C> Default for Intent<C> {
    fn default() -> Self {
        Self {
            has_profile: false,
            profile: None,
            observation: NetworkObservation::default(),
            local_witness_pending: false,
            decision: HomeConditionDecision::default(),
            resolver: None,
            revision: 0,
            stopped: false,
            carrier: None,
            credentials_unavailable: false,
            status: None,
        }
    }
}

impl<C: HomeCarrier> Intent<C> {
    fn evaluate(&self, observation: &NetworkObservation) -> HomeConditionDecision {
        self.profile
            .as_ref()
            .map_or(HomeConditionDecision::Allow, |profile| {
                evaluate_home_conditions(&profile.conditions, Some(observation))
            })
    }

    fn invalidate_worker(&mut self) {
        if let Some(carrier) = &self.carrier {
            carrier.revoke();
        }
        self.credentials_unavailable = false;
        self.revision = self.revision.checked_add(1).expect("Home policy revision");
    }

    fn confirmed_decision(&self, decision: HomeConditionDecision) -> HomeConditionDecision {
        // The selected handle can update between the Local witness and its
        // complete sample. Do not restart on the temporarily redacted SSID.
        let wifi_identity_pending = self.local_witness_pending
            && self.profile.as_ref().is_some_and(|profile| {
                profile.conditions.enabled
                    && profile.conditions.mode == HomeConditionMode::PauseOnMatch
                    && !profile.conditions.ssids.is_empty()
            })
            && self
                .observation
                .selected_home
                .as_ref()
                .is_some_and(|selected| selected.transport == HomeConditionTransport::Wifi);
        home_decision_after_observation(&self.decision, decision, wifi_identity_pending)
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
        let state = if intent.stopped || intent.profile.is_none() {
            HomeTunnelState::Inactive
        } else if let HomeConditionDecision::Pause(reason) = &intent.decision {
            HomeTunnelState::PausedByCondition {
                reason: reason.clone(),
            }
        } else if intent.decision == HomeConditionDecision::WaitForNetwork {
            HomeTunnelState::WaitingForNetwork
        } else if intent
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
        } else if intent.credentials_unavailable {
            HomeTunnelState::CredentialsUnavailable
        } else {
            intent
                .carrier
                .as_ref()
                .map_or(HomeTunnelState::Connecting, C::state)
        };
        let network = intent
            .has_profile
            .then(|| HomeConditionNetwork::from_observation(&intent.observation))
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
        if state.stopped
            || state.decision != HomeConditionDecision::Allow
            || state.resolver != Some(resolver)
            || Some(state.profile.as_ref()?.id) != association.profile_id
        {
            return None;
        }
        state.carrier.as_ref()?.pin_dns(capture, resolver)
    }

    pub(super) fn commit(&self, policy: &LocalNetworkAccess, publish_routes: impl FnOnce()) {
        let mut state = self.intent.lock().unwrap();
        let enabled = policy
            .home_tunnels
            .first()
            .filter(|profile| profile.enabled && policy.validate().is_ok());
        let dns = &policy.split_dns;
        let resolver = enabled.and_then(|profile| {
            (dns.enabled
                && dns
                    .tunnel_association()
                    .is_some_and(|a| a.profile_id == Some(profile.id)))
            .then_some(dns.home_resolver)
            .flatten()
        });
        if !state.stopped {
            let has_profile = !policy.home_tunnels.is_empty();
            if has_profile != state.has_profile {
                state.has_profile = has_profile;
                self.status_changed.notify_one();
            }
            if state.profile.as_ref() != enabled || state.resolver != resolver {
                state.profile = enabled.cloned();
                state.resolver = resolver;
                state.decision = state.confirmed_decision(state.evaluate(&state.observation));
                state.invalidate_worker();
                self.changed.notify_one();
                self.status_changed.notify_one();
            }
        }
        // The successor cannot activate until routing policy is published.
        publish_routes();
    }

    pub(super) fn observe_selected(&self, selected: Option<&HomeNetworkObservation>) {
        let mut state = self.intent.lock().unwrap();
        state.observation.selected_home = selected.map(selected_network);
        let decision = state.evaluate(&state.observation);
        self.update_decision(&mut state, decision);
    }

    pub(super) fn observe_local(&self, event: &AuthorityObservation) {
        let mut state = self.intent.lock().unwrap();
        let (snapshot, confirmed) = match event {
            AuthorityObservation::Published(snapshot) => (snapshot.as_deref(), true),
            AuthorityObservation::Revalidate(snapshot) => (Some(snapshot.as_ref()), false),
        };
        let mut observation = snapshot
            .filter(|sample| sample.observer_running)
            .map(network_observation)
            .unwrap_or_default();
        observation.selected_home = state.observation.selected_home.take();
        let decision = state.evaluate(&observation);
        if !confirmed {
            // A witness can withdraw authority immediately, never admit a new
            // SSID. Only the next complete snapshot can resume on that identity.
            observation.permissions = None;
            observation.networks.clear();
        }
        state.observation = observation;
        state.local_witness_pending = !confirmed;
        if confirmed || decision != HomeConditionDecision::Allow {
            self.update_decision(&mut state, decision);
        }
    }

    fn update_decision(&self, state: &mut Intent<C>, decision: HomeConditionDecision) {
        if state.stopped {
            return;
        }
        let decision = state.confirmed_decision(decision);
        if (state.decision == HomeConditionDecision::Allow)
            != (decision == HomeConditionDecision::Allow)
        {
            state.invalidate_worker();
            self.changed.notify_one();
        }
        state.decision = decision;
        if state.has_profile {
            self.status_changed.notify_one();
        }
    }

    pub(super) fn revoke(&self) {
        let mut state = self.intent.lock().unwrap();
        state.stopped = true;
        if let Some(carrier) = &state.carrier {
            carrier.revoke();
        }
        self.changed.notify_one();
        self.status_changed.notify_one();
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
                let (revision, profile, resolver, previous) = {
                    let mut state = policy.intent.lock().unwrap();
                    if !state.stopped && processed == Some(state.revision) {
                        continue;
                    }
                    processed = Some(state.revision);
                    (
                        state.revision,
                        (state.decision == HomeConditionDecision::Allow)
                            .then(|| state.profile.clone())
                            .flatten(),
                        state.resolver,
                        state.carrier.take(),
                    )
                };
                if let Some(previous) = previous {
                    previous.stop().await?;
                }
                {
                    let state = policy.intent.lock().unwrap();
                    if state.stopped {
                        return Ok(());
                    }
                    if state.revision != revision {
                        continue;
                    }
                }
                let Some(profile) = profile else { continue };
                let vault = vault.clone();
                let config = tokio::task::spawn_blocking(move || {
                    vault
                        .read((&profile).into())
                        .and_then(|credentials| C::configure(credentials, profile))
                })
                .await
                .map_err(io::Error::other)?;
                let mut state = policy.intent.lock().unwrap();
                if !state.stopped && state.revision == revision {
                    match config {
                        Ok(config) => {
                            state.carrier = Some(C::spawn(
                                &runtime,
                                config,
                                resolver,
                                policy.status_changed.clone(),
                            ))
                        }
                        Err(_) => {
                            state.credentials_unavailable = true;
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
