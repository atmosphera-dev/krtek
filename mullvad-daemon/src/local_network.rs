//! Single actor-owned authority, frontend lifecycle and semantic status publisher.
use crate::local_delivery::{
    self, Delivery, DeliveryAuthority, DeliveryBuffers, DeliveryConfig, FrontendFactory,
    PlatformFactory, SocketPreparer,
};
use crate::local_network_common::publish_status;
pub use crate::local_network_common::{ConnectContinuation, TunnelPhase};
use krtek_private_paths::{
    OtherDns,
    holding::{Cause, Holding, Interface, still_waiting},
    needs_policy_observation, other_dns, private_capture_routes, switched_on,
};
use mullvad_types::settings::local_network_access::{
    LocalNetworkAccess, eligibility::NetworkObservation, status::LocalNetworkStatus,
};
use mullvad_types::states::TargetState;
use observation::network_observation;
use std::{sync::Arc, time::Instant};
use talpid_tunnel::packet_attachment::{AttachmentBroker, AttachmentMode, BrokerSnapshot};
use talpid_types::{
    capture_network::SetUpChanges,
    local_network::{LocalNetworkFeed, LocalNetworkFeedState},
};
use tokio::sync::watch;

#[cfg(any(target_os = "android", all(test, target_os = "linux")))]
pub(crate) mod home;
pub(crate) mod observation;
#[cfg(any(target_os = "android", test))]
pub(crate) mod tools;

#[cfg(any(target_os = "android", test))]
fn ensure_home_worker(
    worker: &mut Option<tokio::task::JoinHandle<std::io::Result<()>>>,
    start: impl FnOnce() -> tokio::task::JoinHandle<std::io::Result<()>>,
) {
    use futures::FutureExt;

    if let Some(running) = worker {
        let Some(joined) = running.now_or_never() else {
            return;
        };
        if let Err(error) = joined.map_err(std::io::Error::other).flatten() {
            log::warn!("Home policy worker exited: {error}");
        }
    }
    *worker = Some(start());
}

pub struct LocalNetworkRuntime<F: FrontendFactory = PlatformFactory> {
    feed: Option<Arc<LocalNetworkFeed>>,
    receiver: Option<watch::Receiver<LocalNetworkFeedState>>,
    status: LocalNetworkStatus,
    observation: Option<NetworkObservation>,
    delivery: Delivery<F>,
    shutting_down: bool,
    _buffers: DeliveryBuffers,
    broker: AttachmentBroker,
    broker_updates: watch::Receiver<BrokerSnapshot>,
    release_updates: watch::Receiver<u64>,
    platform_updates: Option<watch::Receiver<bool>>,
    set_up_updates: Option<watch::Receiver<SetUpChanges>>,
    holding: Holding,
    last_policy: Option<LocalNetworkAccess>,
    waiting: bool,
    suspended: bool,
    phase: Option<TunnelPhase>,
    target_config: Option<talpid_tunnel::packet_attachment::PendingCaptureRequest>,
    blocking_config: Option<BlockingConfiguration>,
    excluded_packages: Option<Vec<String>>,
    #[cfg(target_os = "android")]
    home_policy: Arc<home::HomePolicy>,
    #[cfg(target_os = "android")]
    home_worker: Option<tokio::task::JoinHandle<std::io::Result<()>>>,
    #[cfg(target_os = "android")]
    home_platform: Option<Arc<talpid_tunnel::tun_provider::local_network::LocalNetworkPlatform>>,
}

/// Keep Error's prepared safe base separate from its current Local projection.
/// The original operation remains the intent until the effective Local union
/// changes; a failed request is never replaced just because an input woke us.
struct BlockingConfiguration {
    base: talpid_tunnel::tun_provider::TunConfig,
    projection: DeliveryConfig,
}

impl BlockingConfiguration {
    fn reproject(&mut self, routes: Vec<ipnetwork::IpNetwork>) -> DeliveryConfig {
        let projected = talpid_tunnel::tun_provider::transport::router_config(&self.base, routes);
        if !self
            .projection
            .router_config()
            .is_some_and(|current| current.same_android_config(&projected))
        {
            self.projection = DeliveryConfig::Router(projected);
        }
        self.projection.clone()
    }
}

impl LocalNetworkRuntime {
    pub fn new(
        policy: &LocalNetworkAccess,
        feed: Option<Arc<LocalNetworkFeed>>,
        #[cfg(target_os = "android")] platform: Arc<
            talpid_tunnel::tun_provider::local_network::LocalNetworkPlatform,
        >,
    ) -> Self {
        #[cfg(target_os = "android")]
        let home = Arc::<home::HomePolicy>::default();
        #[cfg(target_os = "android")]
        let (factory, preparer) = (
            PlatformFactory(platform.clone(), home.clone()),
            local_delivery::preparer(platform.clone()),
        );
        #[cfg(not(target_os = "android"))]
        let (factory, preparer) = (PlatformFactory, local_delivery::preparer());
        let runtime = Self::with_factory(
            policy,
            feed,
            factory,
            preparer,
            #[cfg(target_os = "android")]
            home.clone(),
        );
        #[cfg(target_os = "android")]
        let runtime = {
            let mut runtime = runtime;
            let observer = Arc::downgrade(&home);
            platform.observe_home_network(Arc::new(move |selected| {
                if let Some(home) = observer.upgrade() {
                    home.observe_selected(selected);
                }
            }));
            runtime.home_platform = Some(platform);
            runtime
        };
        runtime
    }
}

impl<F: FrontendFactory> LocalNetworkRuntime<F> {
    pub(super) fn with_factory(
        policy: &LocalNetworkAccess,
        feed: Option<Arc<LocalNetworkFeed>>,
        factory: F,
        preparer: Arc<SocketPreparer>,
        #[cfg(target_os = "android")] home_policy: Arc<home::HomePolicy>,
    ) -> Self {
        let receiver = feed.as_ref().and_then(|feed| feed.take_receiver());
        let buffers = DeliveryBuffers::new();
        let broker = AttachmentBroker::new(
            buffers._application.clone(),
            buffers._capture.clone(),
            buffers._control.clone(),
        )
        .expect("fixed runtime broker storage");
        // Select managed ownership and route input before the TSM can open its
        // first target. Descriptor establishment still belongs to that request.
        if factory.supported() || cfg!(target_os = "android") {
            broker
                .set_mode(AttachmentMode::ManagedRequired)
                .expect("fresh runtime broker");
            broker
                .set_local_routes(private_capture_routes(policy))
                .expect("initial private routes");
        }
        let broker_updates = broker.changes();
        let release_updates = broker.capture_release_changes();
        let platform_updates = factory.platform_changes();
        let set_up_updates = factory.set_up_changes();
        let mut runtime = Self {
            feed: feed.filter(|_| receiver.is_some()),
            receiver,
            status: LocalNetworkStatus::from_observation(policy, None),
            observation: None,
            delivery: Delivery::new(
                factory,
                Arc::new(DeliveryAuthority::new(policy, preparer)),
                buffers.local.clone(),
                broker.clone(),
            ),
            shutting_down: false,
            _buffers: buffers,
            broker,
            broker_updates,
            release_updates,
            platform_updates,
            set_up_updates,
            holding: Holding::default(),
            last_policy: None,
            waiting: false,
            suspended: false,
            phase: None,
            target_config: None,
            blocking_config: None,
            excluded_packages: None,
            #[cfg(target_os = "android")]
            home_policy,
            #[cfg(target_os = "android")]
            home_worker: None,
            #[cfg(target_os = "android")]
            home_platform: None,
        };
        runtime.observation = runtime.observation();
        if let Some(feed) = &runtime.feed {
            let authority = Arc::downgrade(&runtime.delivery.authority);
            #[cfg(target_os = "android")]
            let home = Arc::downgrade(&runtime.home_policy);
            feed.observe_authority(Arc::new(move |event| {
                #[cfg(target_os = "android")]
                if let Some(home) = home.upgrade() {
                    home.observe_local(&event);
                }
                if let Some(authority) = authority.upgrade() {
                    authority.observe(event);
                }
            }));
            feed.set_policy_demand(needs_policy_observation(policy));
        }
        // Startup reconciles before exposing real delivery availability. Do not
        // project a failed/not-yet-started owner from the constructor.
        runtime.status = LocalNetworkStatus::from_observation(policy, runtime.observation.as_ref());
        // The initial status is an observable sample even on unsupported platforms.
        runtime.status.revision = 1;
        runtime
    }

    pub fn notifications(
        &mut self,
    ) -> (
        impl Future<Output = ()> + Send + '_,
        impl Future<Output = ()> + Send + '_,
        impl Future<Output = ()> + Send + '_,
    ) {
        let next_attempt = reached(self.holding.next());
        (
            feed_changed(&mut self.receiver),
            self.delivery.changed(),
            async {
                tokio::select! {
                    _ = self.broker_updates.changed() => {},
                    _ = self.release_updates.changed() => {},
                    _ = feed_changed(&mut self.platform_updates) => {},
                    _ = feed_changed(&mut self.set_up_updates) => {},
                    _ = next_attempt => {},
                }
            },
        )
    }

    pub fn status(&self) -> &LocalNetworkStatus {
        &self.status
    }

    pub fn home_status_notifier(&self) -> Option<Arc<tokio::sync::Notify>> {
        #[cfg(target_os = "android")]
        return Some(self.home_policy.status_changed.clone());
        #[cfg(not(target_os = "android"))]
        None
    }

    #[cfg(target_os = "android")]
    pub fn sample_home_status(
        &self,
    ) -> (
        mullvad_types::settings::local_network_access::home_tunnel::HomeTunnelStatus,
        bool,
    ) {
        self.home_policy.sample_status(&self.broker)
    }

    /// Register before asynchronous settings listeners. The persister already
    /// serializes every committed write/reset, not just the Local policy RPC.
    pub fn observe_settings(&self, settings: &mut crate::settings::SettingsPersister) {
        let authority = Arc::downgrade(&self.delivery.authority);
        #[cfg(target_os = "android")]
        let home = Arc::downgrade(&self.home_policy);
        settings.register_change_listener(move |settings| {
            let publish = || {
                if let Some(authority) = authority.upgrade() {
                    authority.update_policy(&settings.local_network_access);
                }
            };
            #[cfg(target_os = "android")]
            if let Some(home) = home.upgrade() {
                home.commit(&settings.local_network_access, publish);
                return;
            }
            publish();
        });
    }

    #[cfg(target_os = "android")]
    pub fn refresh_home(
        &mut self,
        policy: &LocalNetworkAccess,
        vault: &Arc<dyn crate::settings::home_tunnel::Vault>,
    ) {
        if !self.shutting_down
            && let Some(platform) = &self.home_platform
        {
            // The committed-policy observer, not coalesced updates here, owns
            // all subsequent revisions (including OFF followed by ON).
            ensure_home_worker(&mut self.home_worker, || {
                self.home_policy.commit(policy, || {});
                self.home_policy.start(
                    vault.clone(),
                    home::RoamingRuntime::new(self.broker.clone(), (**platform).clone()),
                )
            });
        }
    }

    #[cfg(any(target_os = "android", test))]
    pub fn set_excluded_packages(&mut self, packages: Vec<String>) {
        self.excluded_packages = Some(packages);
    }

    fn observation(&self) -> Option<NetworkObservation> {
        self.feed.as_ref().and_then(|feed| {
            let state = feed.latest();
            (!state.closed)
                .then(|| state.latest.as_deref().map(network_observation))
                .flatten()
        })
    }

    pub async fn update(
        &mut self,
        policy: &LocalNetworkAccess,
        target: TargetState,
        phase: TunnelPhase,
    ) -> Option<LocalNetworkStatus> {
        self.reconcile(policy, target, phase, true).await;
        self.publish(policy, target, phase)
    }

    pub async fn internal_update(
        &mut self,
        policy: &LocalNetworkAccess,
        target: TargetState,
        phase: TunnelPhase,
    ) -> Option<LocalNetworkStatus> {
        self.reconcile(policy, target, phase, false).await;
        self.publish(policy, target, phase)
    }

    // Configuration/admission can run before the daemon's notification pass.
    // It must not consume a semantic status revision: only the publication
    // boundaries return changed samples for delivery to management clients.
    async fn reconcile(
        &mut self,
        policy: &LocalNetworkAccess,
        target: TargetState,
        phase: TunnelPhase,
        external: bool,
    ) {
        let unlisted = other_dns(target, phase);
        self.delivery
            .authority
            .set_dns_phase(unlisted == OtherDns::System, unlisted == OtherDns::Mullvad);
        self.observation = self.observation();
        if self.feed.as_ref().is_some_and(|feed| feed.latest().closed) {
            // Witness conversion failure closes Rust authority synchronously,
            // but defers any JNI demand callback out of the watcher event lock.
            self.feed.as_ref().unwrap().set_policy_demand(false);
            self.receiver = None;
            self.feed = None;
        }
        self.delivery.authority.update_policy(policy);
        if let Some(feed) = &self.feed {
            feed.set_policy_demand(!self.shutting_down && needs_policy_observation(policy));
        }
        // The platform may synchronously withdraw its observation on the last
        // demand. Do not publish an old physical identity after that withdrawal.
        let observed = self.observation();
        if observed != self.observation {
            self.observation = observed;
        }
        let routes = private_capture_routes(policy);
        if routes != self.broker.local_routes()
            && self.broker.set_local_routes(routes.clone()).is_err()
        {
            self.delivery.fail();
        }
        if target == TargetState::Unsecured && phase == TunnelPhase::Disconnected {
            self.blocking_config = None;
        }
        let managed_home_dns = self.delivery.supports_managed_home_dns()
            && wants_managed_home_dns(policy, &home_reservations(policy, &routes));
        let partial = || {
            let dns_servers = if policy.split_dns.enabled || managed_home_dns {
                self.delivery.partial_dns()
            } else {
                vec![]
            };
            // Partial already exposes both fixed interface families. Route coverage
            // for Android's platform lookup is separate from Local permission.
            let routes = if (!dns_servers.is_empty() || managed_home_dns)
                && self.delivery.partial_lockdown()
            {
                vec!["0.0.0.0/0".into(), "::/0".into()]
            } else {
                partial_routes(&routes, &dns_servers, policy.split_dns.enabled)
            };
            (!routes.is_empty()).then_some(DeliveryConfig::Partial(
                talpid_tunnel::tun_provider::PartialConfig {
                    routes,
                    dns_servers,
                    excluded_packages: if policy.skip_local_rules_for_excluded_apps {
                        self.excluded_packages.clone().unwrap_or_default()
                    } else {
                        vec![]
                    },
                },
            ))
        };
        let config = if self.shutting_down {
            None
        } else if target == TargetState::Unsecured && phase == TunnelPhase::Disconnected {
            partial()
        } else if self.broker.snapshot().mode == AttachmentMode::ManagedRequired {
            if let Some(request) = self.broker.pending_request() {
                let config = DeliveryConfig::Secured {
                    broker: self.broker.clone(),
                    request: request.clone(),
                };
                if request.purpose() == talpid_tunnel::tun_provider::ConfigurationPurpose::Blocking
                {
                    self.blocking_config = Some(BlockingConfiguration {
                        base: request.target_config().clone(),
                        projection: config.clone(),
                    });
                } else {
                    self.target_config = Some(request);
                    self.blocking_config = None;
                }
                Some(config)
            } else if self.blocking_config.is_some() || phase == TunnelPhase::Error {
                // Reproject only Error's current safe base, never cached target
                // DNS/LAN. Router handover changes private coverage without issuing
                // another receipt for the original TSM blocking operation. The
                // operation also owns the interval before public Error arrives.
                match self.blocking_config.as_mut() {
                    Some(config) => Some(config.reproject(routes.clone())),
                    None => self.delivery.pending_or_applied_config(),
                }
            } else if phase != TunnelPhase::Error
                && !self
                    .delivery
                    .pending_or_applied_config()
                    .is_some_and(|config| config.router_config().is_some())
            {
                // No pre-Connect blocking capture. Keep Partial (or no capture)
                // until target parameters create a managed configuration request.
                partial()
            } else {
                let mut config = match &self.target_config {
                    Some(target) => talpid_tunnel::tun_provider::transport::router_config(
                        target.target_config(),
                        routes.clone(),
                    ),
                    None => talpid_tunnel::tun_provider::transport::router_blocking_config(
                        routes.clone(),
                    ),
                };
                // A live target request owns full-capture app coverage. Its TSM
                // update can precede the settings acknowledgement; projecting
                // those old settings here would hand the new capture back.
                // Startup/Error still need the actor's current settings when no
                // new target configuration operation supplies their coverage.
                if (phase == TunnelPhase::Error || self.target_config.is_none())
                    && let Some(packages) = &self.excluded_packages
                {
                    config.excluded_packages.clone_from(packages);
                }
                let applied = self.delivery.pending_or_applied_config();
                Some(match applied {
                    Some(applied)
                        if applied
                            .router_config()
                            .is_some_and(|current| current.same_android_config(&config)) =>
                    {
                        applied
                    }
                    _ => DeliveryConfig::Router(config),
                })
            }
        } else {
            None
        };
        let config = config.map(|config| {
            let was_managed = matches!(config, DeliveryConfig::ManagedHome { .. });
            let mut base = config.without_managed_home_dns();
            // A completed request is historical when a policy-only DNS
            // change needs a new epoch. It cannot be acknowledged again.
            if was_managed != managed_home_dns
                && self.broker.pending_request().is_none()
                && let DeliveryConfig::Secured { request, .. } = &base
            {
                base = DeliveryConfig::Router(request.config().clone());
            }
            if managed_home_dns {
                let mut reserved = home_reservations(policy, &routes);
                if let Some(router) = base.router_config() {
                    reserved.extend(
                        router
                            .gateways()
                            .into_iter()
                            .map(ipnetwork::IpNetwork::from),
                    );
                }
                reserved.push(talpid_tunnel::tun_provider::SOCKS_PROXIES);
                if policy.split_dns.enabled {
                    reserved.extend(
                        policy
                            .split_dns
                            .home_resolver
                            .map(ipnetwork::IpNetwork::from),
                    );
                }
                // The router projection substitutes fixed interface addresses
                // and coalesces routes. Reserve ownership from the actual target
                // only when this is a target-backed, rather than safe, capture.
                let target = match &base {
                    DeliveryConfig::Secured { request, .. }
                        if request.purpose()
                            == talpid_tunnel::tun_provider::ConfigurationPurpose::Target =>
                    {
                        Some(request)
                    }
                    DeliveryConfig::Router(_)
                        if self.blocking_config.is_none() && phase != TunnelPhase::Error =>
                    {
                        self.target_config.as_ref()
                    }
                    _ => None,
                };
                if let Some(target) = target.map(|request| request.target_config()) {
                    reserved.extend(
                        target
                            .addresses
                            .iter()
                            .copied()
                            .map(ipnetwork::IpNetwork::from),
                    );
                    reserved.extend(
                        target
                            .routes
                            .iter()
                            .copied()
                            .filter(|route| route.prefix() != 0),
                    );
                }
                DeliveryConfig::ManagedHome {
                    base: Box::new(base),
                    reserved,
                }
            } else {
                base
            }
        });
        self.delivery.state_machine_request_joins_transport();
        let successor = self.broker.pending_request().is_some() && self.delivery.release_ready();
        // While Mullvad is off the interface is Krtek's own, so its loss is too.
        let mullvad = target != TargetState::Unsecured || phase != TunnelPhase::Disconnected;
        let own = config
            .clone()
            .filter(|_| !mullvad && self.delivery.supported());
        let requested = self
            .last_policy
            .replace(policy.clone())
            .is_some_and(|last| switched_on(&last, policy));
        let cause = if requested {
            Cause::SwitchedOn
        } else if external {
            Cause::External
        } else {
            Cause::Internal
        };
        if let Some(external) = self.admit(own.as_ref(), cause)
            && !self.shutting_down
            && (external || !self.delivery.failed() || successor)
        {
            if external {
                self.delivery.maintain_config(config).await;
            } else {
                self.delivery.reconcile_config(config).await;
            }
        }
        let shared = mullvad && self.uses_managed_transport() && self.delivery.supported();
        match &own {
            Some(own) => self.holding.observe(self.delivery.interface(own), now()),
            None if shared && !self.shutting_down => {
                self.holding.leave_to_mullvad(self.delivery.ready(), now());
            }
            None => self.holding.release(),
        }
        self.set_endpoint(target, phase);
    }

    /// Whether this pass may touch the interface, and whether it is a new attempt.
    fn admit(&mut self, own: Option<&DeliveryConfig>, cause: Cause) -> Option<bool> {
        let now = now();
        // Also while Mullvad has the interface: a hint must not look new later.
        if let Some(updates) = &self.set_up_updates {
            self.holding.outside(*updates.borrow(), now);
        }
        let Some(own) = own else {
            return Some(cause != Cause::Internal);
        };
        let interface = self.delivery.interface(own);
        self.holding.observe(interface, now);
        let block = || self.delivery.set_up_block();
        self.holding.admit(interface, cause, block, now)
    }

    pub fn owner_changed(
        &mut self,
        policy: &LocalNetworkAccess,
        target: TargetState,
        phase: TunnelPhase,
    ) -> Option<LocalNetworkStatus> {
        self.delivery.owner_changed();
        // Only Krtek's own interface is its loss. The next pass looks closer.
        if target == TargetState::Unsecured
            && phase == TunnelPhase::Disconnected
            && !private_capture_routes(policy).is_empty()
            && self.delivery.owner_state() == Some(local_delivery::OwnerState::Failed)
        {
            self.holding.observe(Interface::Gone, now());
        }
        self.set_endpoint(target, phase);
        self.publish(policy, target, phase)
    }

    fn publish(
        &mut self,
        policy: &LocalNetworkAccess,
        target: TargetState,
        phase: TunnelPhase,
    ) -> Option<LocalNetworkStatus> {
        let unprotected = self
            .holding
            .unprotected()
            .filter(|_| !private_capture_routes(policy).is_empty());
        let own = target == TargetState::Unsecured && phase == TunnelPhase::Disconnected;
        self.report_waiting(still_waiting(
            self.waiting,
            own && unprotected.is_some(),
            own || self.delivery.ready(),
        ));
        let sample = LocalNetworkStatus::from_observation(policy, self.observation.as_ref())
            .with_forwarding(self.availability(policy, target, phase))
            .with_unprotected(unprotected);
        publish_status(&mut self.status, sample)
    }

    fn report_waiting(&mut self, waiting: bool) {
        if std::mem::replace(&mut self.waiting, waiting) != waiting {
            self.delivery.set_ranges_waiting(waiting);
        }
    }

    #[cfg(test)]
    pub fn has_owner(&self) -> bool {
        self.delivery.has_owner()
    }

    #[cfg(test)]
    pub(super) fn capture_configuration_ready(&self) -> bool {
        self.delivery.configuration_ready() && self.broker.snapshot().capture_ready
    }

    fn set_endpoint(&mut self, _target: TargetState, _phase: TunnelPhase) {
        // A handover suspends the sink, not the logical Local grant. Queued
        // replies retain their physical sockets and wait for the current sink.
        let ready = !self.shutting_down
            && self.delivery.ready()
            && self.broker.snapshot().session_generation.is_some();
        if ready {
            self.suspended = false;
        }
        self.delivery.authority.endpoint(ready && !self.suspended);
    }

    fn availability(
        &self,
        policy: &LocalNetworkAccess,
        _target: TargetState,
        _phase: TunnelPhase,
    ) -> mullvad_types::settings::local_network_access::status::ForwardingAvailability {
        let endpoint =
            !self.shutting_down && self.delivery.ready() && self.broker.snapshot().capture_ready;
        let expected_teardown = self.suspended && !self.delivery.release_failed();
        local_delivery::availability(
            self.delivery.supported(),
            !private_capture_routes(policy).is_empty(),
            policy.enabled,
            !policy.announced_routes().is_empty(),
            endpoint && !self.suspended,
            if expected_teardown {
                None
            } else {
                self.delivery.owner_state()
            },
            self.delivery.failed() && !expected_teardown,
        )
    }

    pub fn uses_managed_transport(&self) -> bool {
        self.broker.snapshot().mode == AttachmentMode::ManagedRequired
    }

    #[cfg(any(target_os = "android", test))]
    pub fn broker(&self) -> AttachmentBroker {
        self.broker.clone()
    }

    /// Successful TSM spawn supplies a current state, not an initial transition.
    pub fn initialize_transport(&mut self, phase: TunnelPhase) -> ConnectContinuation {
        let mut continuation = ConnectContinuation::default();
        self.observe_transport(&mut continuation, phase);
        continuation
    }

    /// Dispatch normal Connect directly. The TSM owns reconnect ordering and
    /// exact request cancellation; capture readiness belongs to its pending open.
    pub fn continue_connect(
        &mut self,
        continuation: &mut ConnectContinuation,
    ) -> Option<talpid_core::tunnel_state_machine::TunnelCommand> {
        use talpid_core::tunnel_state_machine::TunnelCommand;
        if self.is_shutting_down() || !continuation.take_connect() {
            return None;
        }
        // Only explicit Disconnect/shutdown pauses admission. A later explicit
        // Connect releases that stop, without reviving any retired attempt.
        if let Err(error) = self.broker.resume_transport() {
            // Still send the upstream command: its open must report the real
            // failure through the TSM, never strand admission outside it.
            log::error!("Target admission could not resume: {error:?}");
        }
        Some(TunnelCommand::Connect)
    }

    pub fn observe_transport(
        &mut self,
        continuation: &mut ConnectContinuation,
        phase: TunnelPhase,
    ) {
        if phase == TunnelPhase::Disconnected
            || (self.phase == Some(TunnelPhase::Disconnecting)
                && phase != TunnelPhase::Disconnecting)
        {
            // TSM emits the next state only after its tunnel-close future joins.
            // Acknowledge every exact request retained by this owner, including
            // an in-flight successor and a predecessor awaiting cleanup.
            self.delivery.transport_joined();
        } else if phase == TunnelPhase::Disconnecting {
            self.delivery.defer_release();
        }
        self.phase = Some(phase);
        continuation.observe(phase);
    }

    pub fn request_disconnect(
        &mut self,
        continuation: &mut ConnectContinuation,
    ) -> talpid_core::tunnel_state_machine::TunnelCommand {
        continuation.disconnect();
        self.suspend();
        talpid_core::tunnel_state_machine::TunnelCommand::Disconnect
    }

    #[cfg(all(test, any(target_os = "android", target_os = "linux")))]
    pub fn failed(&self) -> bool {
        self.delivery.failed()
    }
    pub fn is_shutting_down(&self) -> bool {
        self.shutting_down
    }

    pub fn suspend(&mut self) {
        self.delivery.defer_release();
        self.broker.pause_transport();
        if self.phase == Some(TunnelPhase::Disconnected) {
            self.delivery.transport_joined();
        }
    }

    pub fn begin_shutdown(&mut self) {
        if self.shutting_down {
            return;
        }
        self.shutting_down = true;
        self.holding.release();
        self.report_waiting(false);
        #[cfg(target_os = "android")]
        self.home_policy.revoke();
        self.suspended = true;
        self.delivery.defer_release();
        self.delivery.authority.revoke();
        if let Some(feed) = &self.feed {
            feed.set_policy_demand(false);
        }
        // Preserve provider selection through joined TSM close, including Native.
        self.broker.pause_transport();
    }

    #[cfg(test)]
    pub async fn stop(&mut self) -> std::io::Result<()> {
        self.delivery.stop().await
    }

    pub async fn shutdown(&mut self) -> std::io::Result<()> {
        self.begin_shutdown();
        #[cfg(target_os = "android")]
        self.join_home().await?;
        if !self.delivery.release_ready() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::WouldBlock,
                "Transport teardown is not joined",
            ));
        }
        self.broker.close();
        self.delivery.stop().await?;
        self.target_config = None;
        self.blocking_config = None;
        Ok(())
    }

    pub fn transport_shutdown_joined(&self) {
        // The TSM's own completion joined queued commands and monitor cleanup.
        // This acknowledges resource ownership, not a public Disconnected state.
        self.delivery.transport_joined();
    }

    pub async fn shutdown_with_transport(
        &mut self,
        joined: impl std::future::Future<Output = std::io::Result<()>>,
    ) -> std::io::Result<()> {
        self.begin_shutdown();
        self.broker.close();
        #[cfg(target_os = "android")]
        {
            let (transport, home) = tokio::join!(joined, self.join_home());
            transport?;
            home?;
        }
        #[cfg(not(target_os = "android"))]
        joined.await?;
        self.transport_shutdown_joined();
        self.shutdown().await
    }

    #[cfg(target_os = "android")]
    async fn join_home(&mut self) -> std::io::Result<()> {
        if let Some(worker) = &mut self.home_worker {
            let result = worker.await;
            self.home_worker = None;
            result.map_err(std::io::Error::other)??;
        }
        Ok(())
    }
}

#[cfg(target_os = "android")]
impl<F: FrontendFactory> Drop for LocalNetworkRuntime<F> {
    fn drop(&mut self) {
        self.home_policy.revoke();
    }
}

/// Tokio's clock, so that tests can move it.
fn now() -> Instant {
    tokio::time::Instant::now().into_std()
}

async fn reached(instant: Option<Instant>) {
    match instant {
        Some(instant) => tokio::time::sleep_until(instant.into()).await,
        None => std::future::pending().await,
    }
}

/// Only Split DNS takes questions to the network's own resolvers. Otherwise they stay reachable:
/// the resolver is often the router, with a page of its own.
fn partial_routes(
    ranges: &[ipnetwork::IpNetwork],
    resolvers: &[std::net::IpAddr],
    split_dns: bool,
) -> Vec<String> {
    let resolvers = resolvers.iter().filter(|_| split_dns);
    ranges
        .iter()
        .copied()
        .chain(resolvers.map(|ip| ipnetwork::IpNetwork::from(*ip)))
        .map(|route| route.to_string())
        .collect()
}

/// What the user's own settings keep from being Krtek's DNS address.
fn home_reservations(
    policy: &LocalNetworkAccess,
    routes: &[ipnetwork::IpNetwork],
) -> Vec<ipnetwork::IpNetwork> {
    let mut reserved = routes.to_vec();
    for home in &policy.home_tunnels {
        reserved.extend(
            home.addresses
                .iter()
                .map(|network| ipnetwork::IpNetwork::from(network.ip())),
        );
        reserved.extend(
            home.dns_servers
                .iter()
                .copied()
                .map(ipnetwork::IpNetwork::from),
        );
    }
    reserved
}

/// Whether the interface has Krtek's own DNS address. Also for a tunnel that is off: switching it
/// must not change the interface, because Android lets packets out while it replaces one. But a
/// tunnel that is off does without it if its ranges leave no address: holding them comes first.
fn wants_managed_home_dns(
    policy: &LocalNetworkAccess,
    reserved: &[ipnetwork::IpNetwork],
) -> bool {
    policy.home_tunnels.iter().any(|home| home.enabled)
        || !policy.home_tunnels.is_empty()
            && talpid_tunnel::tun_provider::managed_home_dns::managed_home_dns_available(reserved)
}

async fn feed_changed<T: Send + Sync>(receiver: &mut Option<watch::Receiver<T>>) {
    match receiver {
        Some(active) => {
            if active.changed().await.is_err() {
                *receiver = None;
            }
        }
        None => std::future::pending().await,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use mullvad_types::settings::local_network_access::{
        LocalBypassRule,
        status::{InactiveReason, RuleState},
    };
    use talpid_types::local_network::LocalNetworkSnapshot;

    #[tokio::test]
    async fn home_admission_replaces_a_finished_worker_but_not_a_live_worker() {
        let fail = tokio::spawn(async { Err(std::io::Error::other("failed Home worker")) });
        let original = fail.id();
        let mut worker = Some(fail);
        ensure_home_worker(&mut worker, || panic!("a live worker must not be replaced"));
        assert_eq!(worker.as_ref().unwrap().id(), original);
        while !worker.as_ref().unwrap().is_finished() {
            tokio::task::yield_now().await;
        }
        let (started, successor) = tokio::sync::oneshot::channel();
        ensure_home_worker(&mut worker, || {
            tokio::spawn(async move {
                started.send(()).unwrap();
                Ok(())
            })
        });
        assert_ne!(worker.as_ref().unwrap().id(), original);
        successor.await.unwrap();
        worker.unwrap().await.unwrap().unwrap();
    }

    fn policy() -> LocalNetworkAccess {
        LocalNetworkAccess {
            enabled: true,
            skip_local_rules_for_excluded_apps: true,
            split_dns: Default::default(),
            home_tunnels: vec![],
            rules: vec![LocalBypassRule {
                id: "00000000-0000-0000-0000-000000000000".parse().unwrap(),
                name: String::new(),
                enabled: true,
                cidrs: vec!["10.0.0.0/8".parse().unwrap()],
                ssid_ids: vec![],
            }],
        }
    }

    #[cfg(target_os = "linux")]
    pub(crate) async fn assert_settings_drive_feed_demand(mut valid: LocalNetworkAccess) {
        let feed = LocalNetworkFeed::new(7);
        let demands = Arc::new(std::sync::Mutex::new(Vec::new()));
        let recorded = demands.clone();
        let observed_feed = Arc::downgrade(&feed);
        feed.observe_policy_demand(Arc::new(move |sequence, wanted| {
            recorded.lock().unwrap().push((sequence, wanted));
            observed_feed.upgrade().unwrap().publish(
                7,
                LocalNetworkSnapshot {
                    sequence: sequence + 1,
                    observer_running: wanted,
                    ..Default::default()
                },
            );
        }));
        let mut runtime = LocalNetworkRuntime::new(&LocalNetworkAccess::default(), Some(feed));
        let phase = TunnelPhase::Disconnected;
        let target = TargetState::Unsecured;
        runtime.update(&valid, target, phase).await;
        assert!(runtime.status().observer_available);
        valid.enabled = false;
        runtime.update(&valid, target, phase).await;
        assert!(!runtime.status().observer_available);
        runtime
            .update(
                &LocalNetworkAccess {
                    enabled: true,
                    rules: vec![],
                    skip_local_rules_for_excluded_apps: false,
                    split_dns: Default::default(),
                    home_tunnels: vec![],
                },
                target,
                phase,
            )
            .await;
        valid.enabled = true;
        runtime.update(&valid, target, phase).await;
        runtime.begin_shutdown();
        assert_eq!(
            *demands.lock().unwrap(),
            vec![(0, false), (1, true), (2, false), (3, true), (4, false)]
        );
    }

    pub(crate) fn home_profile(
        enabled: bool,
    ) -> mullvad_types::settings::local_network_access::home_tunnel::HomeTunnel {
        mullvad_types::settings::local_network_access::home_tunnel::HomeTunnel {
            id: uuid::Uuid::from_u128(1),
            route_through_mullvad: false,
            conditions: Default::default(),
            enabled,
            routed_prefixes: vec!["fd00:1200::/48".parse().unwrap()],
            peer_allowed_ips: vec!["fd00::/8".parse().unwrap()],
            addresses: vec!["fd00:1200::2/128".parse().unwrap()],
            endpoint_host: "192.0.2.10".into(),
            endpoint_port: 51820,
            peer_public_key: [1; 32],
            persistent_keepalive: None,
            mtu: None,
            dns_servers: vec![],
            secret_ref: uuid::Uuid::from_u128(2),
            amnezia: None,
        }
    }

    /// Turning WireGuard off keeps its ranges blocked. Turning a Local rule off
    /// frees its ranges.
    #[cfg(target_os = "linux")]
    #[test]
    fn off_keeps_wireguard_ranges_covered_but_not_local_ranges() {
        use talpid_tunnel::android_frontend::{CaptureDisposition, CaptureDropReason};
        use talpid_types::relay_flow::RelayTargetId;
        const BLOCKED: CaptureDisposition = CaptureDisposition::Drop(CaptureDropReason::NoTarget);
        const MULLVAD: CaptureDisposition = CaptureDisposition::Tunnel(RelayTargetId::MULLVAD);
        type Change = fn(&mut LocalNetworkAccess);

        let mut on = policy();
        on.home_tunnels = vec![home_profile(true)];
        let steps: [(&str, Change, bool, bool); 6] = [
            ("both on", |_| {}, true, true),
            (
                "WireGuard off",
                |p| p.home_tunnels[0].enabled = false,
                true,
                true,
            ),
            ("WireGuard removed", |p| p.home_tunnels.clear(), true, false),
            ("rule off", |p| p.rules[0].enabled = false, false, true),
            ("all Local rules off", |p| p.enabled = false, false, true),
            (
                "Local rules invalid",
                |p| p.rules.push(p.rules[0].clone()),
                false,
                true,
            ),
        ];
        for (step, change, local_covered, wireguard_covered) in steps {
            let mut policy = on.clone();
            change(&mut policy);
            let expected = [
                (local_covered, "10.0.0.0/8"),
                (wireguard_covered, "fd00:1200::/48"),
            ]
            .into_iter()
            .filter(|(covered, _)| *covered)
            .map(|(_, range)| range.parse().unwrap())
            .collect::<Vec<ipnetwork::IpNetwork>>();
            assert_eq!(private_capture_routes(&policy), expected, "{step}");

            let authority = DeliveryAuthority::new(&policy, Arc::new(|_, _| Ok(())));
            let decide = |address: &str| {
                authority
                    .capture_destination("172.27.1.1".parse().unwrap(), address.parse().unwrap())
            };
            assert_eq!(
                decide("10.1.2.3"),
                if local_covered {
                    CaptureDisposition::Local
                } else {
                    MULLVAD
                },
                "{step}"
            );
            assert_eq!(
                decide("fd00:1200::9"),
                if wireguard_covered { BLOCKED } else { MULLVAD },
                "{step}"
            );
        }
    }

    #[test]
    fn home_admission_saved_home_expands_an_ipv4_only_capture_without_mutating_target() {
        use talpid_tunnel::tun_provider::{blocking_config, transport};
        let mut target = blocking_config(
            #[cfg(target_os = "windows")]
            std::path::PathBuf::new(),
        );
        target.addresses = vec!["10.64.1.2".parse().unwrap()];
        target.ipv6_gateway = None;
        target.routes = vec!["0.0.0.0/0".parse().unwrap()];
        target.dns_servers = Some(vec!["192.0.2.53".parse().unwrap()]);
        target.excluded_packages = vec!["test.excluded".into()];
        target.mtu = 1200;
        let mut policy = LocalNetworkAccess::default();
        let baseline = transport::router_config(&target, private_capture_routes(&policy));
        assert!(!baseline.routes.iter().any(ipnetwork::IpNetwork::is_ipv6));
        for enabled in [false, true] {
            policy.home_tunnels = vec![home_profile(enabled)];
            let capture = transport::router_config(&target, private_capture_routes(&policy));
            assert!(capture.routes.contains(&"::/0".parse().unwrap()));
            assert!(capture.addresses.contains(&transport::ROUTER_IPV6.into()));
            assert_eq!(capture.mtu, 1280);
            assert_eq!(capture.dns_servers, target.dns_servers);
            assert_eq!(capture.excluded_packages, target.excluded_packages);
        }
        assert_eq!(target.addresses.len(), 1);
        assert_eq!(target.mtu, 1200);
    }

    #[test]
    fn a_resolver_is_captured_only_for_split_dns() {
        let ranges = ["10.77.30.0/24".parse().unwrap()];
        let router = ["192.168.1.1".parse().unwrap()];
        assert_eq!(partial_routes(&ranges, &router, false), ["10.77.30.0/24"]);
        assert_eq!(
            partial_routes(&ranges, &router, true),
            ["10.77.30.0/24", "192.168.1.1/32"]
        );
    }

    #[test]
    fn a_tunnel_that_is_off_has_the_dns_address_unless_its_ranges_take_all() {
        let mut policy = LocalNetworkAccess::default();
        let wanted = |policy: &LocalNetworkAccess| {
            let routes = private_capture_routes(policy);
            wants_managed_home_dns(policy, &home_reservations(policy, &routes))
        };
        assert!(!wanted(&policy), "no tunnel");
        for enabled in [false, true] {
            policy.home_tunnels = vec![home_profile(enabled)];
            assert!(wanted(&policy));
            // This range holds every address that Krtek could use.
            policy.home_tunnels[0].routed_prefixes = vec!["198.18.0.0/15".parse().unwrap()];
            assert_eq!(wanted(&policy), enabled);
        }
    }

    #[test]
    fn normal_connect_dispatch_is_direct_and_explicit_disconnect_wins() {
        use talpid_core::tunnel_state_machine::TunnelCommand;
        let mut runtime = LocalNetworkRuntime::new(&policy(), None);
        let mut intent = ConnectContinuation::default();
        for phase in [
            TunnelPhase::Disconnected,
            TunnelPhase::Connecting,
            TunnelPhase::Connected,
            TunnelPhase::Disconnecting,
            TunnelPhase::Error,
        ] {
            intent.observe(phase);
            intent.connect();
            assert!(matches!(
                runtime.continue_connect(&mut intent),
                Some(TunnelCommand::Connect)
            ));
            assert!(!intent.joined());
            assert!(runtime.continue_connect(&mut intent).is_none());
            intent.connect();
            assert!(matches!(
                runtime.request_disconnect(&mut intent),
                TunnelCommand::Disconnect
            ));
            assert!(runtime.continue_connect(&mut intent).is_none());
        }
        runtime.begin_shutdown();
        intent.connect();
        assert!(runtime.continue_connect(&mut intent).is_none());
    }

    #[tokio::test]
    async fn shutdown_preserves_native_close_selection_until_tsm_join() {
        let mut runtime = LocalNetworkRuntime::new(&LocalNetworkAccess::default(), None);
        let broker = runtime.broker();
        runtime.begin_shutdown();
        assert_eq!(broker.snapshot().mode, AttachmentMode::Native);
        assert!(!broker.snapshot().closed);
        let closed = std::cell::Cell::new(false);
        talpid_tunnel::tun_provider::transport::TransportMode::selected(Some(&broker))
            .close(|| closed.set(true));
        assert!(
            closed.get(),
            "Native's close callback must not become managed detach"
        );
        runtime.shutdown().await.unwrap();
        assert!(broker.snapshot().closed);
    }

    #[test]
    fn shutdown_waits_for_join_after_connect_is_queued_on_cached_disconnected() {
        use mullvad_types::states::TunnelState;
        let cached = TunnelState::Disconnected {
            location: None,
            #[cfg(not(target_os = "android"))]
            locked_down: false,
        };
        let mut intent = ConnectContinuation::default();
        assert!(!intent.disconnected_and_joined(&cached));
        intent.observe(TunnelPhase::Disconnected);
        assert!(intent.disconnected_and_joined(&cached));
        intent.connect();
        assert!(intent.take_connect());
        intent.disconnect();
        // Ignored shutdown events do not update the cached tunnel state or join.
        for _ignored_event in 0..3 {
            assert!(!intent.disconnected_and_joined(&cached));
        }
        for phase in [TunnelPhase::Connecting, TunnelPhase::Disconnecting] {
            intent.observe(phase);
            assert!(!intent.disconnected_and_joined(&cached));
        }
        intent.observe(TunnelPhase::Disconnected);
        assert!(intent.disconnected_and_joined(&cached));
        let disconnecting =
            TunnelState::Disconnecting(talpid_types::tunnel::ActionAfterDisconnect::Nothing);
        assert!(!intent.disconnected_and_joined(&disconnecting));
    }

    #[tokio::test]
    async fn native_managed_startup_last_rule_routes_and_conditions_use_one_choke_point() {
        use talpid_core::tunnel_state_machine::TunnelCommand;
        for enabled in [false, true] {
            let mut configured = policy();
            configured.enabled = enabled;
            let mut runtime = LocalNetworkRuntime::new(&configured, None);
            let mut intent = runtime.initialize_transport(TunnelPhase::Disconnected);
            let mut conditions = configured.clone();
            conditions.rules[0].name = "renamed".into();
            conditions.rules[0].ssid_ids.push(
                mullvad_types::settings::local_network_access::SsidIdentity::from_bytes(
                    b"other".to_vec(),
                )
                .unwrap(),
            );
            runtime
                .update(&conditions, TargetState::Secured, TunnelPhase::Connected)
                .await;
            assert!(runtime.continue_connect(&mut intent).is_none());
            configured.enabled = !enabled;
            runtime
                .update(&configured, TargetState::Secured, TunnelPhase::Connected)
                .await;
            assert!(runtime.continue_connect(&mut intent).is_none());
            intent.connect();
            assert!(matches!(
                runtime.continue_connect(&mut intent),
                Some(TunnelCommand::Connect)
            ));
            intent.observe(TunnelPhase::Connected);
            configured.enabled = true;
            configured.rules.clear();
            runtime
                .update(&configured, TargetState::Secured, TunnelPhase::Connected)
                .await;
            assert!(runtime.continue_connect(&mut intent).is_none());
            assert!(runtime.broker.local_routes().is_empty());
        }
        let mut runtime = LocalNetworkRuntime::new(&policy(), None);
        let mut intent = runtime.initialize_transport(TunnelPhase::Connected);
        let mut routes = policy();
        routes.rules[0].cidrs = vec!["172.16.0.0/16".parse().unwrap()];
        runtime
            .update(&routes, TargetState::Secured, TunnelPhase::Connected)
            .await;
        assert!(runtime.continue_connect(&mut intent).is_none());
        assert_eq!(
            runtime.broker.local_routes(),
            vec!["172.16.0.0/16".parse().unwrap()]
        );
    }

    #[tokio::test]
    async fn feed_notifications_and_settings_share_one_semantic_revision_owner() {
        let feed = LocalNetworkFeed::new(1);
        let mut policy = policy();
        let mut runtime = LocalNetworkRuntime::new(&policy, Some(feed.clone()));
        assert!(!runtime.status().observer_available);
        assert_eq!(
            runtime.status().rules[0].state,
            RuleState::Inactive(InactiveReason::ObserverUnavailable)
        );
        let first = runtime.status().revision;
        feed.publish(
            1,
            LocalNetworkSnapshot {
                sequence: 1,
                observer_running: true,
                local_ready: true,
                ..Default::default()
            },
        );
        runtime.notifications().0.await;
        let changed = runtime
            .update(&policy, TargetState::Unsecured, TunnelPhase::Disconnected)
            .await
            .unwrap();
        assert_eq!(changed.revision, first + 1);
        assert_eq!(
            changed.rules[0].state,
            RuleState::Inactive(InactiveReason::NoEligibleNetwork)
        );
        feed.publish(
            1,
            LocalNetworkSnapshot {
                sequence: 2,
                observer_running: true,
                local_ready: true,
                ..Default::default()
            },
        );
        runtime.notifications().0.await;
        let fresh = runtime
            .update(&policy, TargetState::Unsecured, TunnelPhase::Disconnected)
            .await
            .unwrap();
        let mut expected = changed.clone();
        expected.observation_sequence = 2;
        expected.revision = first + 2;
        assert_eq!(
            fresh, expected,
            "Only fresh source identity and its publication revision change"
        );
        assert_eq!(runtime.status(), &fresh);
        policy.enabled = false;
        assert_eq!(
            runtime
                .update(&policy, TargetState::Unsecured, TunnelPhase::Disconnected)
                .await
                .unwrap()
                .revision,
            first + 3
        );
        assert!(
            runtime
                .update(&policy, TargetState::Unsecured, TunnelPhase::Disconnected)
                .await
                .is_none()
        );
    }

    #[tokio::test]
    async fn closed_feed_discards_observations_and_publishes_unavailable_once() {
        let feed = LocalNetworkFeed::new(1);
        let mut runtime = LocalNetworkRuntime::new(&policy(), Some(feed.clone()));
        feed.publish(
            1,
            LocalNetworkSnapshot {
                sequence: 1,
                observer_running: true,
                ..Default::default()
            },
        );
        runtime
            .update(&policy(), TargetState::Unsecured, TunnelPhase::Disconnected)
            .await;
        feed.close();
        runtime.notifications().0.await;
        let status = runtime
            .update(&policy(), TargetState::Unsecured, TunnelPhase::Disconnected)
            .await
            .unwrap();
        assert!(!status.observer_available);
        assert_eq!(
            status.rules[0].state,
            RuleState::Inactive(InactiveReason::ObserverUnavailable)
        );
        assert!(
            runtime
                .update(&policy(), TargetState::Unsecured, TunnelPhase::Disconnected)
                .await
                .is_none()
        );
        assert!(
            tokio::time::timeout(
                std::time::Duration::from_millis(30),
                runtime.notifications().0
            )
            .await
            .is_err()
        );
    }

    #[tokio::test]
    async fn unsupported_platform_returns_a_stable_unavailable_status() {
        let mut runtime = LocalNetworkRuntime::new(&policy(), None);
        assert_eq!(runtime.status().revision, 1);
        assert!(!runtime.status().observer_available);
        assert!(
            runtime
                .update(&policy(), TargetState::Unsecured, TunnelPhase::Disconnected)
                .await
                .is_none()
        );
    }
}
