//! Reconcile committed custom-tunnel policy with up to `MAX_HOME_TUNNELS`
//! independent, joined carriers.
use super::{
    home_decision_after_observation,
    observation::{network_observation, selected_network},
};
use crate::settings::home_tunnel::{Credentials, Vault};
use mullvad_types::settings::local_network_access::{
    LocalNetworkAccess,
    eligibility::NetworkObservation,
    home_tunnel::{
        HomeConditionDecision, HomeConditionMode, HomeConditionNetwork, HomeConditionTransport,
        HomeTunnel, HomeTunnelState, HomeTunnelStatus, MAX_HOME_TUNNELS, evaluate_home_conditions,
    },
    split_dns::TunnelDnsAssociation,
};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    future::Future,
    io,
    net::IpAddr,
    pin::Pin,
    sync::{Arc, Mutex},
    task::Poll,
};
use talpid_tunnel::packet_attachment::{AttachmentBroker, MullvadCarrierAdmission};
use talpid_types::{
    home_network::HomeNetworkObservation,
    local_network::AuthorityObservation,
    relay_flow::{RelayCapture, RelayTargetId},
};
use tokio::{sync::Notify, task::JoinHandle};
use uuid::Uuid;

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
    type Runtime: Clone + Send + Sync + 'static;
    /// Profile and key material for one carrier.
    type Config: Send + 'static;
    /// Permission to send DNS through exactly this carrier.
    type DnsLease;

    fn configure(credentials: Credentials, profile: HomeTunnel) -> Self::Config;
    fn spawn(
        runtime: &Self::Runtime,
        target: RelayTargetId,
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

struct TunnelEntry<C> {
    target: RelayTargetId,
    profile: Option<HomeTunnel>,
    decision: HomeConditionDecision,
    resolver: Option<IpAddr>,
    revision: u64,
    carrier: Option<C>,
    credentials_unavailable: bool,
    removed: bool,
    worker_active: bool,
    changed: Arc<Notify>,
    status: Option<HomeTunnelStatus>,
}

impl<C: HomeCarrier> TunnelEntry<C> {
    fn new(target: RelayTargetId) -> Self {
        Self {
            target,
            profile: None,
            decision: HomeConditionDecision::default(),
            resolver: None,
            revision: 0,
            carrier: None,
            credentials_unavailable: false,
            removed: false,
            worker_active: false,
            changed: Arc::new(Notify::new()),
            status: None,
        }
    }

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
        self.changed.notify_one();
    }

    fn confirmed_decision(
        &self,
        observation: &NetworkObservation,
        local_witness_pending: bool,
        decision: HomeConditionDecision,
    ) -> HomeConditionDecision {
        // The selected handle can update between the Local witness and its
        // complete sample. Do not restart on the temporarily redacted SSID.
        let wifi_identity_pending = local_witness_pending
            && self.profile.as_ref().is_some_and(|profile| {
                profile.conditions.enabled
                    && profile.conditions.mode == HomeConditionMode::PauseOnMatch
                    && !profile.conditions.ssids.is_empty()
            })
            && observation
                .selected_home
                .as_ref()
                .is_some_and(|selected| selected.transport == HomeConditionTransport::Wifi);
        home_decision_after_observation(&self.decision, decision, wifi_identity_pending)
    }

    fn state(&self, stopped: bool, broker: &AttachmentBroker) -> HomeTunnelState {
        if stopped || self.profile.is_none() {
            HomeTunnelState::Inactive
        } else if let HomeConditionDecision::Pause(reason) = &self.decision {
            HomeTunnelState::PausedByCondition {
                reason: reason.clone(),
            }
        } else if self.decision == HomeConditionDecision::WaitForNetwork {
            HomeTunnelState::WaitingForNetwork
        } else if self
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
        } else if self.credentials_unavailable {
            HomeTunnelState::CredentialsUnavailable
        } else {
            self.carrier
                .as_ref()
                .map_or(HomeTunnelState::Connecting, C::state)
        }
    }
}

struct Intent<C> {
    order: Vec<Uuid>,
    tunnels: BTreeMap<Uuid, TunnelEntry<C>>,
    observation: NetworkObservation,
    local_witness_pending: bool,
    revision: u64,
    stopped: bool,
    status: Option<HomeTunnelStatus>,
}

impl<C> Default for Intent<C> {
    fn default() -> Self {
        Self {
            order: Vec::new(),
            tunnels: BTreeMap::new(),
            observation: NetworkObservation::default(),
            local_witness_pending: false,
            revision: 0,
            stopped: false,
            status: None,
        }
    }
}

impl<C: HomeCarrier> Intent<C> {
    fn allocate_target(&self) -> Option<RelayTargetId> {
        (0..MAX_HOME_TUNNELS).find_map(|slot| {
            let candidate = RelayTargetId::auxiliary_slot(slot)?;
            self.tunnels
                .values()
                .all(|entry| entry.target != candidate)
                .then_some(candidate)
        })
    }

    fn target_map(&self) -> HashMap<Uuid, RelayTargetId> {
        self.tunnels
            .iter()
            .filter(|(_, entry)| !entry.removed)
            .map(|(&id, entry)| (id, entry.target))
            .collect()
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
    /// Sample status for the first configured tunnel (legacy single-tunnel
    /// projection). Multi-tunnel callers may use [`Self::sample_status_for`] or
    /// [`Self::sample_statuses`].
    pub(super) fn sample_status(&self, broker: &AttachmentBroker) -> (HomeTunnelStatus, bool) {
        let mut intent = self.intent.lock().unwrap();
        let first_id = intent.order.first().copied();
        let state = if intent.stopped {
            HomeTunnelState::Inactive
        } else {
            first_id
                .and_then(|id| intent.tunnels.get(&id))
                .map_or(HomeTunnelState::Inactive, |entry| {
                    entry.state(intent.stopped, broker)
                })
        };
        let network = (!intent.order.is_empty())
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

    pub(super) fn sample_status_for(
        &self,
        id: Uuid,
        broker: &AttachmentBroker,
    ) -> Option<HomeTunnelStatus> {
        let mut intent = self.intent.lock().unwrap();
        let stopped = intent.stopped;
        let network = HomeConditionNetwork::from_observation(&intent.observation);
        let entry = intent.tunnels.get_mut(&id)?;
        if entry.removed {
            return None;
        }
        let state = entry.state(stopped, broker);
        if let Some(previous) = &entry.status
            && previous.state == state
            && previous.network == network
        {
            return Some(previous.clone());
        }
        let status = HomeTunnelStatus {
            revision: entry.status.as_ref().map_or(1, |previous| {
                previous
                    .revision
                    .checked_add(1)
                    .expect("Home status revision")
            }),
            state,
            network,
        };
        entry.status = Some(status.clone());
        Some(status)
    }

    #[cfg(test)]
    pub(super) fn sample_statuses(
        &self,
        broker: &AttachmentBroker,
    ) -> Vec<(Uuid, HomeTunnelStatus)> {
        let ids: Vec<Uuid> = self.intent.lock().unwrap().order.clone();
        ids.into_iter()
            .filter_map(|id| Some((id, self.sample_status_for(id, broker)?)))
            .collect()
    }

    pub(crate) fn pin_dns(
        &self,
        association: TunnelDnsAssociation,
        resolver: IpAddr,
        capture: &RelayCapture,
    ) -> Option<C::DnsLease> {
        let state = self.intent.lock().unwrap();
        if state.stopped {
            return None;
        }
        let id = association.profile_id?;
        let entry = state.tunnels.get(&id)?;
        if entry.removed
            || entry.profile.is_none()
            || entry.decision != HomeConditionDecision::Allow
            || entry.resolver != Some(resolver)
        {
            return None;
        }
        entry.carrier.as_ref()?.pin_dns(capture, resolver)
    }

    pub(super) fn commit(
        &self,
        policy: &LocalNetworkAccess,
        publish_routes: impl FnOnce(&HashMap<Uuid, RelayTargetId>),
    ) {
        let mut state = self.intent.lock().unwrap();
        if !state.stopped {
            let policy_valid = policy.validate().is_ok();
            let dns = &policy.split_dns;
            let next_order: Vec<Uuid> = policy.home_tunnels.iter().map(|t| t.id).collect();
            let had_profile = !state.order.is_empty();
            let has_profile = !next_order.is_empty();
            if has_profile != had_profile {
                self.status_changed.notify_one();
            }
            state.order = next_order;

            let present_ids: HashSet<Uuid> = policy.home_tunnels.iter().map(|t| t.id).collect();
            let mut remove_immediately = Vec::new();
            let mut restarts = 0u64;
            let mut wake_coordinator = false;
            let mut wake_status = false;

            for (&id, entry) in state.tunnels.iter_mut() {
                if present_ids.contains(&id) {
                    continue;
                }
                let had_enabled = entry.profile.is_some();
                entry.profile = None;
                entry.resolver = None;
                entry.decision = HomeConditionDecision::Allow;
                entry.removed = true;
                if had_enabled {
                    entry.invalidate_worker();
                    restarts += 1;
                    wake_coordinator = true;
                    wake_status = true;
                } else if entry.worker_active {
                    entry.changed.notify_one();
                }
                if !entry.worker_active && (!had_enabled || entry.carrier.is_none()) {
                    remove_immediately.push(id);
                }
            }
            for id in remove_immediately {
                state.tunnels.remove(&id);
            }

            let observation = state.observation.clone();
            let local_witness_pending = state.local_witness_pending;
            for tunnel in &policy.home_tunnels {
                let enabled = (tunnel.enabled && policy_valid).then_some(tunnel);
                let resolver = enabled.and_then(|profile| {
                    (dns.enabled
                        && dns
                            .tunnel_association()
                            .is_some_and(|a| a.profile_id == Some(profile.id)))
                    .then_some(dns.home_resolver)
                    .flatten()
                });
                if !state.tunnels.contains_key(&tunnel.id) {
                    let Some(target) = state.allocate_target() else {
                        continue;
                    };
                    state.tunnels.insert(tunnel.id, TunnelEntry::new(target));
                }
                let entry = state.tunnels.get_mut(&tunnel.id).expect("inserted entry");
                entry.removed = false;
                if entry.profile.as_ref() != enabled || entry.resolver != resolver {
                    entry.profile = enabled.cloned();
                    entry.resolver = resolver;
                    let evaluated = entry.evaluate(&observation);
                    entry.decision =
                        entry.confirmed_decision(&observation, local_witness_pending, evaluated);
                    entry.invalidate_worker();
                    restarts += 1;
                    wake_coordinator = true;
                    wake_status = true;
                }
            }

            state.revision = state
                .revision
                .checked_add(restarts)
                .expect("Home policy revision");
            if wake_coordinator {
                self.changed.notify_one();
            }
            if wake_status {
                self.status_changed.notify_one();
            }
        }
        let targets = state.target_map();
        // The successor cannot activate until routing policy and target IDs are published.
        publish_routes(&targets);
    }

    pub(super) fn observe_selected(&self, selected: Option<&HomeNetworkObservation>) {
        let mut state = self.intent.lock().unwrap();
        state.observation.selected_home = selected.map(selected_network);
        let observation = state.observation.clone();
        let decisions: Vec<(Uuid, HomeConditionDecision)> = state
            .tunnels
            .iter()
            .filter(|(_, entry)| !entry.removed)
            .map(|(&id, entry)| (id, entry.evaluate(&observation)))
            .collect();
        self.update_decisions(&mut state, decisions, true);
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
        let decisions: Vec<(Uuid, HomeConditionDecision)> = state
            .tunnels
            .iter()
            .filter(|(_, entry)| !entry.removed)
            .map(|(&id, entry)| (id, entry.evaluate(&observation)))
            .collect();
        if !confirmed {
            // A witness can withdraw authority immediately, never admit a new
            // SSID. Only the next complete snapshot can resume on that identity.
            observation.permissions = None;
            observation.networks.clear();
        }
        state.observation = observation;
        state.local_witness_pending = !confirmed;
        self.update_decisions(&mut state, decisions, confirmed);
    }

    fn update_decisions(
        &self,
        state: &mut Intent<C>,
        decisions: Vec<(Uuid, HomeConditionDecision)>,
        confirmed: bool,
    ) {
        if state.stopped {
            return;
        }
        let has_profile = !state.order.is_empty();
        let observation = state.observation.clone();
        let local_witness_pending = state.local_witness_pending;
        let mut restarts = 0u64;
        let mut any_status = false;
        for (id, decision) in decisions {
            if !confirmed && decision == HomeConditionDecision::Allow {
                continue;
            }
            let Some(entry) = state.tunnels.get_mut(&id) else {
                continue;
            };
            let decision = entry.confirmed_decision(&observation, local_witness_pending, decision);
            if (entry.decision == HomeConditionDecision::Allow)
                != (decision == HomeConditionDecision::Allow)
            {
                entry.invalidate_worker();
                restarts += 1;
            }
            entry.decision = decision;
            if has_profile {
                any_status = true;
            }
        }
        state.revision = state
            .revision
            .checked_add(restarts)
            .expect("Home policy revision");
        if restarts > 0 {
            self.changed.notify_one();
        }
        if any_status {
            self.status_changed.notify_one();
        }
    }

    pub(super) fn revoke(&self) {
        let mut state = self.intent.lock().unwrap();
        state.stopped = true;
        for entry in state.tunnels.values() {
            if let Some(carrier) = &entry.carrier {
                carrier.revoke();
            }
            entry.changed.notify_one();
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
            let mut workers: HashMap<Uuid, JoinHandle<io::Result<()>>> = HashMap::new();
            loop {
                let stopped = {
                    let mut state = policy.intent.lock().unwrap();
                    if !state.stopped {
                        for (&id, entry) in state.tunnels.iter_mut() {
                            if !entry.worker_active
                                && (entry.profile.is_some()
                                    || entry.carrier.is_some()
                                    || entry.removed)
                            {
                                entry.worker_active = true;
                                entry.changed.notify_one();
                                let handle = spawn_tunnel_worker(
                                    policy.clone(),
                                    id,
                                    entry.changed.clone(),
                                    vault.clone(),
                                    runtime.clone(),
                                );
                                workers.insert(id, handle);
                            }
                        }
                    }
                    state.stopped
                };
                if stopped {
                    for (_, handle) in workers.drain() {
                        handle.await.map_err(io::Error::other)??;
                    }
                    return Ok(());
                }
                if workers.is_empty() {
                    policy.changed.notified().await;
                    continue;
                }
                let finished = tokio::select! {
                    _ = policy.changed.notified() => None,
                    done = wait_any_finished(&mut workers) => Some(done),
                };
                if let Some((id, result)) = finished {
                    {
                        let mut state = policy.intent.lock().unwrap();
                        if let Some(entry) = state.tunnels.get_mut(&id) {
                            entry.worker_active = false;
                            if entry.removed && entry.carrier.is_none() {
                                state.tunnels.remove(&id);
                            }
                        }
                    }
                    result.map_err(io::Error::other)??;
                }
            }
        })
    }
}

fn spawn_tunnel_worker<C: HomeCarrier>(
    policy: Arc<HomePolicyOwner<C>>,
    id: Uuid,
    changed: Arc<Notify>,
    vault: Arc<dyn Vault>,
    runtime: C::Runtime,
) -> JoinHandle<io::Result<()>> {
    tokio::spawn(async move {
        let mut processed = None;
        loop {
            changed.notified().await;
            let (revision, target, profile, resolver, previous, done) = {
                let mut state = policy.intent.lock().unwrap();
                let stopped = state.stopped;
                let Some(entry) = state.tunnels.get_mut(&id) else {
                    return Ok(());
                };
                if !stopped && !entry.removed && processed == Some(entry.revision) {
                    continue;
                }
                processed = Some(entry.revision);
                (
                    entry.revision,
                    entry.target,
                    (!stopped && !entry.removed && entry.decision == HomeConditionDecision::Allow)
                        .then(|| entry.profile.clone())
                        .flatten(),
                    entry.resolver,
                    entry.carrier.take(),
                    stopped || entry.removed,
                )
            };
            if let Some(previous) = previous {
                previous.stop().await?;
            }
            {
                let mut state = policy.intent.lock().unwrap();
                if state.stopped {
                    return Ok(());
                }
                let Some(entry) = state.tunnels.get(&id) else {
                    return Ok(());
                };
                if entry.removed && entry.carrier.is_none() {
                    state.tunnels.remove(&id);
                    return Ok(());
                }
                if done && entry.revision == revision {
                    return Ok(());
                }
                if entry.revision != revision {
                    continue;
                }
            }
            let Some(profile) = profile else { continue };
            let vault = vault.clone();
            let config = tokio::task::spawn_blocking(move || {
                vault
                    .read((&profile).into())
                    .map(|credentials| C::configure(credentials, profile))
            })
            .await
            .map_err(io::Error::other)?;
            let mut state = policy.intent.lock().unwrap();
            if !state.stopped
                && let Some(entry) = state.tunnels.get_mut(&id)
                && !entry.removed
                && entry.revision == revision
            {
                match config {
                    Ok(config) => {
                        entry.carrier = Some(C::spawn(
                            &runtime,
                            target,
                            config,
                            resolver,
                            policy.status_changed.clone(),
                        ));
                    }
                    Err(_) => {
                        entry.credentials_unavailable = true;
                        policy.status_changed.notify_one();
                        log::warn!("Home tunnel credentials unavailable");
                    }
                }
            }
        }
    })
}

async fn wait_any_finished(
    workers: &mut HashMap<Uuid, JoinHandle<io::Result<()>>>,
) -> (Uuid, Result<io::Result<()>, tokio::task::JoinError>) {
    std::future::poll_fn(|cx| {
        let mut finished = None;
        for (&id, handle) in workers.iter_mut() {
            if let Poll::Ready(result) = Pin::new(handle).poll(cx) {
                finished = Some((id, result));
                break;
            }
        }
        if let Some((id, result)) = finished {
            workers.remove(&id);
            Poll::Ready((id, result))
        } else {
            Poll::Pending
        }
    })
    .await
}

#[cfg(all(test, target_os = "linux"))]
mod tests;
