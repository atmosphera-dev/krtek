//! Daemon-owned delivery decisions and joined frontend reconciliation.
use crate::local_network::observation::network_observation;
pub use krtek_private_paths::{OwnerState, availability};
use mullvad_types::settings::local_network_access::{
    LocalNetworkAccess,
    eligibility::{NetworkLease, NetworkObservation, evaluate, evaluate_associated},
    split_dns::SuffixMatcher,
};
#[cfg(test)]
use mullvad_types::{
    settings::local_network_access::status::ForwardingAvailability, states::TargetState,
};
#[cfg(any(target_os = "android", all(test, target_os = "linux")))]
use std::collections::HashMap;
use std::{
    collections::BTreeMap,
    future::Future,
    io,
    net::{IpAddr, SocketAddr},
    sync::{
        Arc, Mutex, RwLock,
        atomic::{AtomicU64, Ordering},
    },
};
use talpid_lan_forwarder::{
    Disposition, Flow, LocalAuthority, ReceiveScope, Refused,
    authority::{MAX_RECEIVE_SCOPES, WeakReceiveScope},
};
use talpid_netstack::buffer_budget::BufferBudget;
#[cfg(test)]
use talpid_tunnel::packet_attachment::AttachmentMode;
use talpid_tunnel::packet_attachment::{AttachmentBroker, PendingCaptureRequest};
use talpid_tunnel::tun_provider::transport::{ROUTER_IPV4, ROUTER_IPV6};
#[cfg(any(target_os = "android", all(test, target_os = "linux")))]
use talpid_types::relay_flow::RelayTargetId;
use talpid_types::relay_flow::{RelayBufferAllocator, RelayBufferReservation};
use tokio::sync::watch;
#[cfg(any(target_os = "android", all(test, target_os = "linux")))]
use uuid::Uuid;

/// One root per runtime, retained across frontend replacements. Other regions
/// remain protected until managed relay/control/capture consumers are installed.
pub struct DeliveryBuffers {
    pub local: Arc<dyn RelayBufferAllocator>,
    pub _application: Arc<dyn RelayBufferAllocator>,
    pub _control: Arc<dyn RelayBufferAllocator>,
    pub _capture: Arc<dyn RelayBufferAllocator>,
    _root: BufferBudget,
    _metadata: Arc<dyn RelayBufferReservation>,
}
impl DeliveryBuffers {
    pub fn new() -> Self {
        let root = BufferBudget::new(64 * 1024 * 1024);
        let region = |mib: usize| {
            root.reserve(mib * 1024 * 1024)
                .expect("fixed root partition")
                .region()
                .expect("region metadata")
        };
        Self {
            local: Arc::new(region(30)),
            _application: Arc::new(region(22)),
            _control: Arc::new(region(8)),
            // 3 MiB covers MAX_TARGETS = 9 bridges plus roaming overlap (~2.39 MiB)
            // while keeping 1 MiB inside the 64 MiB root for metadata & conntrack.
            _capture: Arc::new(region(3)),
            _metadata: root.try_reserve(512).expect("root metadata"),
            _root: root,
        }
    }
}

#[cfg(test)]
pub fn frontend_wanted(
    rules_on: bool,
    has_routes: bool,
    target: TargetState,
    tunnel_disconnected: bool,
) -> bool {
    rules_on && has_routes && target == TargetState::Unsecured && tunnel_disconnected
}

pub type SocketPreparer =
    dyn Fn(&socket2::Socket, &NetworkLease) -> Result<(), Refused> + Send + Sync;

struct Inputs {
    policy: LocalNetworkAccess,
    #[cfg(any(target_os = "android", all(test, target_os = "linux")))]
    tunnel_targets: HashMap<Uuid, RelayTargetId>,
    observation: Option<NetworkObservation>,
    observation_confirmed: bool,
    capture: Option<CaptureAuthority>,
    endpoint: bool,
    receive: BTreeMap<ReceiveKey, ReceiveRecord>,
    dns_revision: u64,
    dns_mullvad: bool,
    dns_system: bool,
    dns_matcher: Option<Arc<SuffixMatcher>>,
    dns_inputs: BTreeMap<DnsInputKey, DnsInputScope>,
    retired_dns_inputs: Arc<Mutex<Vec<RetiredDnsInput>>>,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum ReceivePurpose {
    Local,
    HomeDns,
}

impl ReceivePurpose {
    fn is_home(self) -> bool {
        self == Self::HomeDns
    }
}

type ReceiveKey = (IpAddr, IpAddr, ReceivePurpose);

// Home query capabilities and non-authorizing capture input scopes share the
// existing authority owner, including pre-coalescing policy revocation.
#[cfg(any(target_os = "android", test))]
pub(crate) mod home_dns;

type DnsInputKey = (IpAddr, IpAddr);
type RetiredDnsInput = (DnsInputKey, u64, Arc<dyn RelayBufferReservation>);

#[derive(Clone, Copy, PartialEq, Eq)]
struct DnsInputIdentity {
    revision: u64,
    capture: u64,
    generation: Option<u64>,
}

struct DnsInputScope {
    id: u64,
    scope: WeakReceiveScope,
    identity: DnsInputIdentity,
    _charge: Arc<dyn RelayBufferReservation>,
}

impl DnsInputScope {
    fn revalidate(&self, identity: Option<DnsInputIdentity>) -> Option<ReceiveScope> {
        let scope = self.scope.upgrade()?;
        if identity != Some(self.identity) {
            scope.revoke();
        }
        scope.current().then_some(scope)
    }
}

/// Fixed non-transport facts, deliberately without NetworkLease's rule-ID Vec.
/// Re-evaluation permits unrelated rule edits but cannot migrate a datagram to a
/// replacement network, logical session or app source.
struct ReceiveIdentity {
    capture: u64,
    generation: Option<u64>,
    source: IpAddr,
    destination: IpAddr,
    network_handle: i64,
    interface_index: i32,
    scope_id: u32,
    purpose: ReceivePurpose,
    dns_revision: u64,
}

impl ReceiveIdentity {
    fn from_grant(grant: &DeliveryGrant) -> Self {
        Self {
            capture: grant.capture,
            generation: grant.generation,
            source: grant.source,
            destination: grant.physical.destination,
            network_handle: grant.physical.network_handle,
            interface_index: grant.physical.interface_index,
            scope_id: grant.physical.scope_id,
            purpose: grant.purpose,
            dns_revision: grant.dns_revision,
        }
    }

    fn matches(&self, grant: &DeliveryGrant) -> bool {
        self.capture == grant.capture
            && self.generation == grant.generation
            && self.source == grant.source
            && self.destination == grant.physical.destination
            && self.network_handle == grant.physical.network_handle
            && self.interface_index == grant.physical.interface_index
            && self.scope_id == grant.physical.scope_id
            && self.purpose == grant.purpose
            && self.dns_revision == grant.dns_revision
    }
}

struct ReceiveRecord {
    id: u64,
    scope: WeakReceiveScope,
    identity: ReceiveIdentity,
    transport_incarnation: u64,
    _charge: Arc<dyn RelayBufferReservation>,
}

type RetiredReceive = (ReceiveKey, u64, Arc<dyn RelayBufferReservation>);

impl Inputs {
    fn reserved(&self, destination: IpAddr) -> bool {
        self.capture.as_ref().is_some_and(|capture| {
            capture
                .reserved
                .iter()
                .any(|prefix| prefix.contains(destination))
        })
    }

    fn selects_local(&self, destination: IpAddr) -> bool {
        self.policy.enabled
            && self.policy.validate_local_rules().is_ok()
            && !self.reserved(destination)
            && !destination.is_unspecified()
            && !destination.is_loopback()
            && !destination.is_multicast()
            && !matches!(destination, IpAddr::V4(ip) if ip.is_broadcast())
            && self.policy.matching_rules(destination).next().is_some()
    }

    fn compile_dns(policy: &LocalNetworkAccess) -> Option<Arc<SuffixMatcher>> {
        if !policy.split_dns.enabled || policy.split_dns.suffixes.is_empty() {
            return None;
        }
        SuffixMatcher::compile(policy.split_dns.suffixes.iter().map(String::as_str))
            .ok()
            .map(Arc::new)
    }

    fn dns_capture(
        &self,
        resolver: IpAddr,
    ) -> Result<(&CaptureAuthority, DnsInputIdentity), Refused> {
        let capture = self.capture.as_ref().ok_or(Refused::Denied)?;
        let managed_without_split =
            !self.policy.split_dns.enabled && capture.managed_home_alias == Some(resolver);
        if !self.endpoint || (self.dns_matcher.is_none() && !managed_without_split) {
            return Err(Refused::Denied);
        }
        let identity = DnsInputIdentity {
            revision: self.dns_revision,
            capture: capture.identity,
            generation: capture.generation()?,
        };
        Ok((capture, identity))
    }

    fn reclaim_dns_inputs(&mut self) {
        // Drop notifications can run under the authority lock. Drain only
        // reported retirements and never remove a replacement for the same key.
        let retired = std::mem::take(&mut *self.retired_dns_inputs.lock().unwrap());
        for (key, id, _charge) in retired {
            if self
                .dns_inputs
                .get(&key)
                .is_some_and(|record| record.id == id)
            {
                self.dns_inputs.remove(&key);
            }
        }
    }

    fn grant_for(
        &self,
        source: IpAddr,
        destination: IpAddr,
        purpose: ReceivePurpose,
    ) -> Result<DeliveryGrant, Refused> {
        let capture = self.capture.as_ref().ok_or(Refused::Denied)?;
        if !self.endpoint
            || !capture.sources.contains(&source)
            || capture
                .reserved
                .iter()
                .any(|prefix| prefix.contains(destination))
        {
            return Err(Refused::Denied);
        }
        let generation = capture.generation()?;
        let observation = self.observation.as_ref().ok_or(Refused::Denied)?;
        let physical = if purpose.is_home() {
            let dns = &self.policy.split_dns;
            if !dns.enabled
                || dns.home_resolver != Some(destination)
                || dns
                    .validate(&self.policy.rules, &self.policy.home_tunnels)
                    .is_err()
            {
                return Err(Refused::Denied);
            }
            evaluate_associated(
                &self.policy,
                observation,
                destination,
                dns.local_association().ok_or(Refused::Denied)?,
            )
        } else {
            evaluate(&self.policy, observation, destination)
        }
        .map_err(|_| Refused::Denied)?;
        Ok(DeliveryGrant {
            physical,
            capture: capture.identity,
            generation,
            source,
            purpose,
            dns_revision: if purpose.is_home() {
                self.dns_revision
            } else {
                0
            },
            scope: None,
        })
    }

    /// Revalidate against every producer event, not just the snapshot a woken
    /// owner eventually sees. For changes to physical eligibility, compare
    /// with the immediately preceding inputs without retaining a rule list per
    /// receive record. Capture/endpoint changes already retire the scope itself.
    fn revalidate_receive(
        &mut self,
        previous_policy: Option<&LocalNetworkAccess>,
        previous_observation: Option<&NetworkObservation>,
    ) {
        let mut dns_inputs = std::mem::take(&mut self.dns_inputs);
        if !dns_inputs.is_empty() {
            dns_inputs.retain(|(source, resolver), record| {
                let identity = self
                    .dns_capture(*resolver)
                    .ok()
                    .filter(|(capture, _)| capture.sources.contains(source))
                    .map(|(_, identity)| identity);
                record.revalidate(identity).is_some()
            });
        }
        self.dns_inputs = dns_inputs;
        self.reclaim_dns_inputs();
        let mut records = std::mem::take(&mut self.receive);
        records.retain(|_, record| {
            let Some(scope) = record.scope.upgrade() else {
                return false;
            };
            let grant = match self.grant_for(
                scope.source(),
                scope.destination(),
                record.identity.purpose,
            ) {
                Ok(grant) if record.identity.matches(&grant) => grant,
                _ => {
                    scope.revoke();
                    return false;
                }
            };
            if !record.identity.purpose.is_home()
                && (previous_policy.is_some() || previous_observation.is_some())
                && !grant.physical.is_current(
                    previous_policy.unwrap_or(&self.policy),
                    previous_observation
                        .or(self.observation.as_ref())
                        .expect("live observation"),
                )
            {
                record.transport_incarnation = record
                    .transport_incarnation
                    .checked_add(1)
                    .expect("transport incarnation exhausted");
            }
            scope.current()
        });
        self.receive = records;
    }
}

/// Logical capture ownership, independent of descriptor/observation epochs.
/// Physical network identity alone cannot authorize a reply into a new session.
#[derive(Clone)]
struct CaptureAuthority {
    identity: u64,
    sources: Vec<IpAddr>,
    broker: Option<AttachmentBroker>,
    reserved: Vec<ipnetwork::IpNetwork>,
    managed_home_alias: Option<IpAddr>,
}

impl CaptureAuthority {
    fn new(
        mut sources: Vec<IpAddr>,
        broker: Option<AttachmentBroker>,
        reserved: Vec<ipnetwork::IpNetwork>,
    ) -> Self {
        sources.sort();
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let mut identity = NEXT.load(Ordering::Relaxed);
        loop {
            let next = identity
                .checked_add(1)
                .expect("capture authority identity exhausted");
            match NEXT.compare_exchange_weak(identity, next, Ordering::Relaxed, Ordering::Relaxed) {
                Ok(_) => break,
                Err(actual) => identity = actual,
            }
        }
        Self {
            identity,
            sources,
            broker,
            reserved,
            managed_home_alias: None,
        }
    }

    fn partial() -> Self {
        Self::new(vec![ROUTER_IPV4.into(), ROUTER_IPV6.into()], None, vec![])
    }

    fn generation(&self) -> Result<Option<u64>, Refused> {
        match &self.broker {
            None => Ok(None),
            Some(broker) => {
                let state = broker.snapshot();
                state.session_generation.map(Some).ok_or(Refused::Stale)
            }
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DeliveryGrant {
    pub physical: NetworkLease,
    capture: u64,
    generation: Option<u64>,
    source: IpAddr,
    purpose: ReceivePurpose,
    dns_revision: u64,
    scope: Option<GrantScope>,
}

/// Every issued transport grant retains its original irreversible scope. This
/// reaches per-I/O current checks even before the async flow owner revalidates.
#[derive(Clone)]
struct GrantScope {
    receive: ReceiveScope,
    transport_incarnation: u64,
}
impl std::fmt::Debug for GrantScope {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("GrantScope(redacted)")
    }
}
impl PartialEq for GrantScope {
    fn eq(&self, other: &Self) -> bool {
        self.receive.id() == other.receive.id()
            && self.transport_incarnation == other.transport_incarnation
    }
}
impl Eq for GrantScope {}

pub struct DeliveryAuthority {
    inputs: RwLock<Inputs>,
    preparer: Arc<SocketPreparer>,
    revalidate: watch::Sender<u64>,
    policy_revision: AtomicU64,
    retired_receive: Arc<Mutex<Vec<RetiredReceive>>>,
}

#[cfg(any(target_os = "android", all(test, target_os = "linux")))]
impl talpid_tunnel::android_frontend::FlowClassifier for DeliveryAuthority {
    fn policy_revision(&self) -> Option<u64> {
        Some(self.policy_revision.load(Ordering::Acquire))
    }

    fn classify(
        &self,
        flow: &talpid_tunnel::android_frontend::FlowContext,
    ) -> talpid_tunnel::android_frontend::CaptureDisposition {
        self.capture_destination(flow.key.source, flow.key.destination)
    }
}

impl DeliveryAuthority {
    #[cfg(any(target_os = "android", all(test, target_os = "linux")))]
    pub(crate) fn capture_destination(
        &self,
        source: IpAddr,
        destination: IpAddr,
    ) -> talpid_tunnel::android_frontend::CaptureDisposition {
        use talpid_tunnel::android_frontend::{CaptureDisposition, CaptureDropReason};

        let inputs = self.inputs.read().unwrap();
        if inputs.reserved(destination) {
            return CaptureDisposition::Tunnel(RelayTargetId::MULLVAD);
        }
        let target_for = |id: Uuid, index: usize| {
            inputs
                .tunnel_targets
                .get(&id)
                .copied()
                .or_else(|| RelayTargetId::auxiliary_slot(index))
        };
        let target_ready = |target: RelayTargetId| {
            inputs
                .capture
                .as_ref()
                .and_then(|capture| capture.broker.as_ref())
                .is_some_and(|broker| broker.target_ready(target))
        };
        let matched = inputs.policy.match_home_route(destination);
        if let Some((index, tunnel, route)) = matched
            && route.prefix() != 0
        {
            if inputs.observation_confirmed
                && inputs
                    .grant_for(source, destination, ReceivePurpose::Local)
                    .is_ok()
            {
                return CaptureDisposition::Local;
            }
            // Selected ranges stay private even while disabled or between carriers.
            return match target_for(tunnel.id, index) {
                Some(target) if tunnel.enabled && target_ready(target) => {
                    CaptureDisposition::Tunnel(target)
                }
                _ => CaptureDisposition::Drop(CaptureDropReason::NoTarget),
            };
        }
        if inputs.selects_local(destination) {
            return CaptureDisposition::Local;
        }
        if let Some((index, tunnel, route)) = matched
            && route.prefix() == 0
            && tunnel.enabled
        {
            // Enabled /0 default-route owner fails closed while connecting/paused;
            // disabling it falls through to Mullvad below.
            return match target_for(tunnel.id, index) {
                Some(target) if target_ready(target) => CaptureDisposition::Tunnel(target),
                _ => CaptureDisposition::Drop(CaptureDropReason::NoTarget),
            };
        }
        CaptureDisposition::Tunnel(RelayTargetId::MULLVAD)
    }

    pub fn new(policy: &LocalNetworkAccess, preparer: Arc<SocketPreparer>) -> Self {
        Self {
            inputs: RwLock::new(Inputs {
                policy: policy.clone(),
                #[cfg(any(target_os = "android", all(test, target_os = "linux")))]
                tunnel_targets: HashMap::new(),
                observation: None,
                observation_confirmed: false,
                capture: Some(CaptureAuthority::partial()),
                endpoint: true,
                receive: BTreeMap::new(),
                dns_revision: 1,
                dns_mullvad: false,
                dns_system: false,
                dns_matcher: Inputs::compile_dns(policy),
                dns_inputs: BTreeMap::new(),
                retired_dns_inputs: Arc::default(),
            }),
            preparer,
            revalidate: watch::channel(0).0,
            policy_revision: AtomicU64::new(1),
            retired_receive: Arc::default(),
        }
    }

    /// Publish the new authority before waking any owner. A missing record is not
    /// an empty/default observation and can never retain an old lease.
    #[cfg(test)]
    pub fn update(&self, policy: &LocalNetworkAccess, observation: Option<NetworkObservation>) {
        let mut inputs = self.inputs.write().unwrap();
        if inputs.policy != *policy {
            inputs.dns_matcher = Inputs::compile_dns(policy);
            inputs.dns_revision = inputs
                .dns_revision
                .checked_add(1)
                .expect("DNS policy revision exhausted");
        }
        let previous_policy = std::mem::replace(&mut inputs.policy, policy.clone());
        let previous_observation = std::mem::replace(&mut inputs.observation, observation);
        inputs.observation_confirmed = true;
        inputs.revalidate_receive(Some(&previous_policy), previous_observation.as_ref());
        self.reclaim_receive(&mut inputs);
        drop(inputs);
        self.wake();
    }

    /// The committed settings listener publishes every accepted policy before
    /// generic settings notifications can be handled against a later value.
    pub fn update_policy(&self, policy: &LocalNetworkAccess) {
        let mut inputs = self.inputs.write().unwrap();
        if inputs.policy != *policy {
            inputs.dns_matcher = Inputs::compile_dns(policy);
            inputs.dns_revision = inputs
                .dns_revision
                .checked_add(1)
                .expect("DNS policy revision exhausted");
            let previous = std::mem::replace(&mut inputs.policy, policy.clone());
            inputs.revalidate_receive(Some(&previous), None);
            self.reclaim_receive(&mut inputs);
            drop(inputs);
            self.wake();
        }
    }

    /// Atomically publish policy and custom-tunnel `RelayTargetId` assignments
    /// before any successor carrier worker can attach.
    #[cfg(any(target_os = "android", all(test, target_os = "linux")))]
    pub fn update_policy_with_targets(
        &self,
        policy: &LocalNetworkAccess,
        targets: HashMap<Uuid, RelayTargetId>,
    ) {
        let mut inputs = self.inputs.write().unwrap();
        let policy_changed = inputs.policy != *policy;
        let targets_changed = inputs.tunnel_targets != targets;
        if policy_changed || targets_changed {
            inputs.tunnel_targets = targets;
            if policy_changed {
                inputs.dns_matcher = Inputs::compile_dns(policy);
                inputs.dns_revision = inputs
                    .dns_revision
                    .checked_add(1)
                    .expect("DNS policy revision exhausted");
                let previous = std::mem::replace(&mut inputs.policy, policy.clone());
                inputs.revalidate_receive(Some(&previous), None);
                self.reclaim_receive(&mut inputs);
            }
            drop(inputs);
            self.wake();
        }
    }

    /// Revoke admitted DNS work on a Mullvad phase edge, even when the observed
    /// descriptor and Home data route are retained.
    pub(crate) fn set_dns_phase(&self, system: bool, mullvad: bool) {
        let mut inputs = self.inputs.write().unwrap();
        if (inputs.dns_system, inputs.dns_mullvad) == (system, mullvad) {
            return;
        }
        inputs.dns_system = system;
        inputs.dns_mullvad = mullvad;
        inputs.dns_revision = inputs
            .dns_revision
            .checked_add(1)
            .expect("DNS phase revision");
        inputs.revalidate_receive(None, None);
        self.reclaim_receive(&mut inputs);
        drop(inputs);
        self.wake();
    }

    /// Runs synchronously at the producer boundary. No platform call, new grant
    /// or feed reentry is permitted here: the Kotlin event lock may be held.
    pub fn observe(&self, event: talpid_types::local_network::AuthorityObservation) {
        use talpid_types::local_network::AuthorityObservation;
        let (snapshot, confirmed) = match event {
            AuthorityObservation::Published(snapshot) => (snapshot, true),
            AuthorityObservation::Revalidate(snapshot) => (Some(snapshot), false),
        };
        let observation = snapshot
            .as_deref()
            .filter(|s| s.observer_running)
            .map(network_observation);
        let mut inputs = self.inputs.write().unwrap();
        let previous = std::mem::replace(&mut inputs.observation, observation);
        inputs.observation_confirmed = confirmed;
        inputs.revalidate_receive(None, previous.as_ref());
        self.reclaim_receive(&mut inputs);
        drop(inputs);
        self.wake();
    }

    fn wake(&self) {
        self.policy_revision.fetch_add(1, Ordering::Release);
        self.revalidate.send_modify(|revision| {
            *revision = revision
                .checked_add(1)
                .expect("delivery revision exhausted");
        });
    }

    fn reclaim_receive(&self, inputs: &mut Inputs) {
        // Take the queue before dropping records/credits. A temporary guard can
        // retire during revalidation, without lock recursion or a full-map scan.
        let retired = std::mem::take(&mut *self.retired_receive.lock().unwrap());
        for (key, id, _charge) in retired {
            if inputs
                .receive
                .get(&key)
                .is_some_and(|record| record.id == id)
            {
                inputs.receive.remove(&key);
            }
        }
    }

    fn install(&self, capture: CaptureAuthority) {
        let mut inputs = self.inputs.write().unwrap();
        inputs.capture = Some(capture);
        inputs.revalidate_receive(None, None);
        self.reclaim_receive(&mut inputs);
        drop(inputs);
        self.wake();
    }

    /// Only the retained owner can reconcile an epoch without minting a new
    /// permission identity. During establish, protect both reserved sets.
    fn reconcile_capture(&self, capture: CaptureAuthority, establishing: bool) {
        let mut inputs = self.inputs.write().unwrap();
        if let Some(current) = inputs.capture.as_mut() {
            assert_eq!(current.sources, capture.sources);
            assert!(
                current
                    .broker
                    .as_ref()
                    .zip(capture.broker.as_ref())
                    .is_some_and(|(a, b)| a.same_broker(b))
            );
            if establishing {
                for prefix in capture.reserved {
                    if !current.reserved.contains(&prefix) {
                        current.reserved.push(prefix);
                    }
                }
            } else {
                current.reserved = capture.reserved;
            }
            if current.managed_home_alias != capture.managed_home_alias {
                current.managed_home_alias = capture.managed_home_alias;
                for record in inputs.dns_inputs.values() {
                    let _ = record.revalidate(None);
                }
            }
        }
        inputs.revalidate_receive(None, None);
        self.reclaim_receive(&mut inputs);
        drop(inputs);
        self.wake();
    }

    pub fn revoke(&self) {
        let mut inputs = self.inputs.write().unwrap();
        inputs.capture = None;
        inputs.revalidate_receive(None, None);
        self.reclaim_receive(&mut inputs);
        drop(inputs);
        self.wake();
    }

    pub fn endpoint(&self, ready: bool) {
        let mut inputs = self.inputs.write().unwrap();
        if inputs.endpoint != ready {
            inputs.endpoint = ready;
            inputs.revalidate_receive(None, None);
            self.reclaim_receive(&mut inputs);
            drop(inputs);
            self.wake();
        }
    }

    #[cfg(any(target_os = "android", test))]
    pub fn subscribe(&self) -> watch::Receiver<u64> {
        self.revalidate.subscribe()
    }

    // Pure policy probe for fixtures; shipping transport issuance always
    // requires a receive capability and a transport incarnation.
    #[cfg(test)]
    fn authorize(&self, flow: Flow) -> Result<DeliveryGrant, Refused> {
        let inputs = self.inputs.read().unwrap();
        if !inputs.observation_confirmed {
            return Err(Refused::Denied);
        }
        inputs.grant_for(
            flow.source.ip(),
            flow.destination.ip(),
            ReceivePurpose::Local,
        )
    }

    fn receive_for(
        &self,
        inputs: &mut Inputs,
        source: IpAddr,
        destination: IpAddr,
        purpose: ReceivePurpose,
        buffers: &dyn RelayBufferAllocator,
    ) -> Result<ReceiveScope, Refused> {
        self.reclaim_receive(inputs);
        let key = (source, destination, purpose);
        let grant = match inputs.grant_for(source, destination, purpose) {
            Ok(grant) => grant,
            Err(error) => {
                #[cfg(feature = "r06-diagnostics")]
                talpid_lan_forwarder::diagnostics::observe(
                    "receive-grant-refused",
                    format_args!("source={source} destination={destination} reason={error:?}"),
                );
                if let Some(record) = inputs.receive.remove(&key)
                    && let Some(scope) = record.scope.upgrade()
                {
                    scope.revoke();
                }
                return Err(error);
            }
        };
        if let Some(record) = inputs.receive.get(&key)
            && let Some(scope) = record.scope.upgrade()
        {
            if scope.current() && record.identity.matches(&grant) {
                #[cfg(feature = "r06-diagnostics")]
                talpid_lan_forwarder::diagnostics::observe(
                    "receive-scope-reused",
                    format_args!(
                        "source={source} destination={destination} scope={} generation={:?} network={} observation={}",
                        scope.id(),
                        grant.generation,
                        grant.physical.network_handle,
                        grant.physical.sequence
                    ),
                );
                return Ok(scope);
            }
            scope.revoke();
        }
        inputs.receive.remove(&key);
        // A benign witness retains existing receive/fragment/flow continuity,
        // but cannot mint a new scope or transport before complete confirmation.
        if !inputs.observation_confirmed {
            return Err(Refused::Stale);
        }
        if !purpose.is_home() && inputs.receive.len() >= MAX_RECEIVE_SCOPES {
            inputs
                .receive
                .retain(|_, record| record.scope.upgrade().is_some_and(|scope| scope.current()));
            // The two fixed app source families can each have one Home scope.
            // They never consume the native Local receiver's 4098 scope slots.
            if inputs.receive.keys().filter(|key| !key.2.is_home()).count() == MAX_RECEIVE_SCOPES {
                return Err(Refused::Full);
            }
        }
        let retired = self.retired_receive.clone();
        let retired: talpid_lan_forwarder::authority::ReceiveRetirement =
            Box::new(move |id, charge| {
                retired.lock().unwrap().push((key, id, charge));
            });
        let scope = if purpose.is_home() {
            // Application and Home upstream are separate IP legs. Their
            // non-authorizing context must not require equal address families.
            ReceiveScope::new_context_notifying(source, destination, buffers, Some(retired))?
        } else {
            ReceiveScope::new_notifying(source, destination, buffers, Some(retired))?
        };
        inputs.receive.insert(
            key,
            ReceiveRecord {
                id: scope.id(),
                scope: scope.downgrade(),
                identity: ReceiveIdentity::from_grant(&grant),
                transport_incarnation: 0,
                _charge: scope.registration_credit(),
            },
        );
        #[cfg(feature = "r06-diagnostics")]
        talpid_lan_forwarder::diagnostics::observe(
            "receive-scope-created",
            format_args!(
                "source={source} destination={destination} scope={} generation={:?} network={} observation={}",
                scope.id(),
                grant.generation,
                grant.physical.network_handle,
                grant.physical.sequence
            ),
        );
        Ok(scope)
    }

    fn authorize_received_for(
        inputs: &Inputs,
        flow: Flow,
        scope: &ReceiveScope,
        purpose: ReceivePurpose,
    ) -> Result<DeliveryGrant, Refused> {
        if !scope.current()
            || scope.source() != flow.source.ip()
            || scope.destination() != flow.destination.ip()
        {
            return Err(Refused::Stale);
        }
        let record = inputs
            .receive
            .get(&(scope.source(), scope.destination(), purpose))
            .ok_or(Refused::Stale)?;
        if !record
            .scope
            .upgrade()
            .is_some_and(|registered| registered.id() == scope.id())
        {
            return Err(Refused::Stale);
        }
        let mut grant = inputs.grant_for(flow.source.ip(), flow.destination.ip(), purpose)?;
        if !record.identity.matches(&grant) {
            scope.revoke();
            return Err(Refused::Stale);
        }
        if !inputs.observation_confirmed {
            return Err(if purpose.is_home() {
                Refused::Stale
            } else {
                Refused::AwaitingConfirmation
            });
        }
        grant.scope = Some(GrantScope {
            receive: scope.clone(),
            transport_incarnation: record.transport_incarnation,
        });
        #[cfg(feature = "r06-diagnostics")]
        talpid_lan_forwarder::diagnostics::observe(
            "complete-flow-authorized",
            format_args!(
                "flow={flow:?} scope={} generation={:?} network={} observation={}",
                scope.id(),
                grant.generation,
                grant.physical.network_handle,
                grant.physical.sequence
            ),
        );
        Ok(grant)
    }
}

impl LocalAuthority for DeliveryAuthority {
    type Grant = DeliveryGrant;

    fn disposition(&self, destination: IpAddr) -> Disposition {
        let inputs = self.inputs.read().unwrap();
        if inputs.selects_local(destination) {
            Disposition::Local
        } else {
            Disposition::Drop
        }
    }

    fn receive(
        &self,
        source: IpAddr,
        destination: IpAddr,
        buffers: &dyn RelayBufferAllocator,
    ) -> Result<ReceiveScope, Refused> {
        self.receive_for(
            &mut self.inputs.write().unwrap(),
            source,
            destination,
            ReceivePurpose::Local,
            buffers,
        )
    }

    fn authorize_received(
        &self,
        flow: Flow,
        scope: &ReceiveScope,
    ) -> Result<DeliveryGrant, Refused> {
        Self::authorize_received_for(
            &self.inputs.read().unwrap(),
            flow,
            scope,
            ReceivePurpose::Local,
        )
    }

    fn prepare(&self, socket: &socket2::Socket, grant: &DeliveryGrant) -> Result<(), Refused> {
        if !self.current(grant) {
            return Err(Refused::Stale);
        }
        let prepared = (self.preparer)(socket, &grant.physical);
        #[cfg(feature = "r06-diagnostics")]
        talpid_lan_forwarder::diagnostics::observe(
            "protect-bind-result",
            format_args!(
                "generation={:?} network={} observation={} result={prepared:?}",
                grant.generation, grant.physical.network_handle, grant.physical.sequence
            ),
        );
        prepared?;
        if self.current(grant) {
            Ok(())
        } else {
            Err(Refused::Stale)
        }
    }

    fn current(&self, grant: &DeliveryGrant) -> bool {
        let inputs = self.inputs.read().unwrap();
        inputs.endpoint
            && grant.scope.as_ref().is_none_or(|scope| {
                scope.receive.current()
                    && inputs
                        .receive
                        .get(&(grant.source, grant.physical.destination, grant.purpose))
                        .is_some_and(|record| {
                            record.id == scope.receive.id()
                                && record.transport_incarnation == scope.transport_incarnation
                        })
            })
            && inputs.capture.as_ref().is_some_and(|capture| {
                capture.identity == grant.capture
                    && capture.sources.contains(&grant.source)
                    && capture.generation() == Ok(grant.generation)
                    && !capture
                        .reserved
                        .iter()
                        .any(|prefix| prefix.contains(grant.physical.destination))
            })
            && inputs.observation.as_ref().is_some_and(|observation| {
                if grant.purpose.is_home() {
                    inputs.dns_revision == grant.dns_revision
                        && inputs.policy.split_dns.enabled
                        && inputs.policy.split_dns.home_resolver == Some(grant.physical.destination)
                        && inputs
                            .policy
                            .split_dns
                            .local_association()
                            .is_some_and(|id| {
                                grant.physical.is_current_associated(
                                    &inputs.policy,
                                    observation,
                                    id,
                                )
                            })
                } else {
                    grant.physical.is_current(&inputs.policy, observation)
                }
            })
    }

    fn physical_destination(&self, grant: &DeliveryGrant, flow: Flow) -> SocketAddr {
        let mut destination = flow.destination;
        if let SocketAddr::V6(address) = &mut destination {
            address.set_scope_id(grant.physical.scope_id);
        }
        destination
    }
}

// The lifecycle is host-compiled over the same ownership protocol as the native
// owner. Fakes implement this boundary only in tests; there is no runtime hook.
pub trait DeliveryOwner {
    fn ready(&mut self) -> impl Future<Output = io::Result<()>> + Send;
    fn handover(&mut self, config: DeliveryConfig) -> io::Result<()>;
    fn retry_handover_release(&mut self) -> io::Result<()>;
    fn stop(&mut self) -> impl Future<Output = io::Result<()>> + Send;
    fn retry_release(&mut self) -> io::Result<()>;
    fn state(&self) -> OwnerState;
    fn release_failed(&self) -> bool;
    fn changed(&mut self) -> impl Future<Output = ()> + Send;
    #[cfg(target_os = "android")]
    fn home_dns_path(&self) -> Arc<dyn crate::split_dns::platform::home_path::HomeDnsPath>;
}

pub trait FrontendFactory: Send + Sync {
    type Owner: DeliveryOwner + Send;
    fn supported(&self) -> bool;
    fn set_capture_service_lifetime(&self, _wanted: bool) -> io::Result<()> {
        Ok(())
    }
    fn partial_dns(&self) -> Vec<IpAddr> {
        vec![]
    }
    fn partial_lockdown(&self) -> bool {
        true
    }
    fn supports_managed_home_dns(&self) -> bool {
        false
    }
    fn platform_changes(&self) -> Option<watch::Receiver<bool>> {
        None
    }
    fn start(
        &self,
        config: DeliveryConfig,
        authority: Arc<DeliveryAuthority>,
        buffers: Arc<dyn RelayBufferAllocator>,
        broker: AttachmentBroker,
    ) -> io::Result<Self::Owner>;
}

#[derive(Clone)]
pub enum DeliveryConfig {
    Partial(talpid_tunnel::tun_provider::PartialConfig),
    Router(talpid_tunnel::tun_provider::TunConfig),
    Secured {
        broker: AttachmentBroker,
        request: PendingCaptureRequest,
    },
    ManagedHome {
        base: Box<DeliveryConfig>,
        reserved: Vec<ipnetwork::IpNetwork>,
    },
}

impl DeliveryConfig {
    pub(super) fn without_managed_home_dns(self) -> Self {
        match self {
            Self::ManagedHome { base, .. } => *base,
            other => other,
        }
    }

    fn operation(&self) -> Option<(&AttachmentBroker, &PendingCaptureRequest)> {
        match self {
            Self::Secured { broker, request } => Some((broker, request)),
            Self::ManagedHome { base, .. } => base.operation(),
            _ => None,
        }
    }

    fn request(&self) -> Option<&PendingCaptureRequest> {
        self.operation().map(|(_, request)| request)
    }

    /// The applied request still belongs to release bookkeeping, not to a
    /// later policy handover. Send only its projection to the capture owner.
    fn for_retained_handover(self, applied_request: Option<&PendingCaptureRequest>) -> Self {
        match self {
            Self::Secured { ref request, .. }
                if applied_request.is_some_and(|applied| applied.id() == request.id())
                    && request.was_acknowledged() =>
            {
                Self::Router(request.config().clone())
            }
            Self::ManagedHome { base, reserved } => Self::ManagedHome {
                base: Box::new(base.for_retained_handover(applied_request)),
                reserved,
            },
            other => other,
        }
    }

    fn same_capture(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Partial(a), Self::Partial(b)) => a.same_android_config(b),
            (Self::Router(a), Self::Router(b)) => a.same_android_config(b),
            (Self::Secured { request: a, .. }, Self::Secured { request: b, .. }) => {
                a.id() == b.id()
            }
            (
                Self::ManagedHome {
                    base: a,
                    reserved: ar,
                },
                Self::ManagedHome {
                    base: b,
                    reserved: br,
                },
            ) => ar == br && a.same_capture(b),
            _ => false,
        }
    }

    fn authority(&self, broker: &AttachmentBroker) -> CaptureAuthority {
        match self {
            Self::Partial(_) => {
                let mut authority = CaptureAuthority::partial();
                authority.broker = Some(broker.clone());
                authority
            }
            Self::Secured { .. } | Self::Router(_) => {
                let config = self.router_config().expect("router projection");
                let reserved = config
                    .gateways()
                    .into_iter()
                    .map(ipnetwork::IpNetwork::from)
                    .chain([talpid_tunnel::tun_provider::SOCKS_PROXIES])
                    .collect();
                CaptureAuthority::new(
                    vec![ROUTER_IPV4.into(), ROUTER_IPV6.into()],
                    Some(broker.clone()),
                    reserved,
                )
            }
            Self::ManagedHome { base, reserved } => {
                use talpid_tunnel::tun_provider::managed_home_dns::ManagedHomeDnsProjection;

                let mut authority = base.authority(broker);
                let projection = match &**base {
                    Self::Partial(partial) => {
                        ManagedHomeDnsProjection::from_partial(partial, reserved)
                    }
                    full => ManagedHomeDnsProjection::from_full(
                        full.router_config().expect("full capture profile"),
                        reserved,
                    ),
                };
                if let Ok(projection) = projection {
                    authority.managed_home_alias = Some(projection.alias);
                    authority.reserved.push(projection.alias.into());
                }
                authority
            }
        }
    }

    fn compatible(&self, other: &Self, broker: &AttachmentBroker) -> bool {
        let sources = |config: &Self| {
            let mut sources = config.authority(broker).sources;
            sources.sort();
            sources
        };
        let own_broker = |config: &Self| {
            config
                .operation()
                .is_none_or(|(selected, _)| broker.same_broker(selected))
        };
        own_broker(self) && own_broker(other) && sources(self) == sources(other)
    }

    #[cfg(test)]
    fn mtu(&self) -> u16 {
        self.router_config().map_or(
            talpid_tunnel::tun_provider::transport::LOCAL_ONLY_MTU,
            |config| config.mtu,
        )
    }

    pub fn router_config(&self) -> Option<&talpid_tunnel::tun_provider::TunConfig> {
        match self {
            Self::Partial(_) => None,
            Self::Router(config) => Some(config),
            Self::Secured { request, .. } => Some(request.config()),
            Self::ManagedHome { base, .. } => base.router_config(),
        }
    }

    #[cfg(any(target_os = "android", all(test, target_os = "linux")))]
    fn into_frontend(
        self,
        classifier: Arc<DeliveryAuthority>,
    ) -> io::Result<talpid_tunnel::android_frontend::CaptureConfig> {
        use talpid_tunnel::android_frontend::CaptureConfig;
        if let Self::ManagedHome { base, reserved } = self {
            return base
                .into_frontend(classifier)?
                .with_managed_home_dns(&reserved)
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error));
        }
        let disposition: talpid_tunnel::android_frontend::CaptureClassifier = classifier;
        Ok(match self {
            Self::Partial(routes) => CaptureConfig::Partial(routes, disposition),
            Self::Router(config) => CaptureConfig::Router {
                config,
                disposition,
            },
            Self::Secured { broker, request } => CaptureConfig::Secured {
                broker,
                request,
                disposition,
            },
            Self::ManagedHome { .. } => unreachable!(),
        })
    }
}

pub struct Delivery<F: FrontendFactory> {
    factory: F,
    pub authority: Arc<DeliveryAuthority>,
    owner: Option<F::Owner>,
    applied: Option<DeliveryConfig>,
    last_start_failed: bool,
    release_outstanding: bool,
    owner_ready: bool,
    pending: Option<Readiness>,
    desired: Option<DeliveryConfig>,
    service_held: bool,
    handover_failed: bool,
    // A failed establishment belongs to its exact configuration/request, not
    // whichever broker notification happens to reconcile it next.
    failed_establishment: Option<DeliveryConfig>,
    // A coalesced external retry belongs to the pending operation, not to an
    // internal readiness/state notification. Consume it only after that join.
    retry_requested: bool,
    // TSM release authority is not configuration/readiness authority. Keep both
    // exact requests through pending readiness and predecessor cleanup.
    releases: [Option<PendingCaptureRequest>; 2],
    buffers: Arc<dyn RelayBufferAllocator>,
    broker: AttachmentBroker,
}

enum Readiness {
    Initial,
    Handover {
        config: DeliveryConfig,
        predecessor: Option<u64>,
    },
    Release,
}

impl<F: FrontendFactory> Delivery<F> {
    #[cfg(target_os = "android")]
    pub(crate) fn home_dns_path(
        &self,
    ) -> Option<Arc<dyn crate::split_dns::platform::home_path::HomeDnsPath>> {
        let owner = self.owner.as_ref()?;
        (owner.state() == OwnerState::Running).then(|| owner.home_dns_path())
    }

    pub fn supports_managed_home_dns(&self) -> bool {
        self.factory.supports_managed_home_dns()
    }
    pub fn partial_dns(&self) -> Vec<IpAddr> {
        self.factory.partial_dns()
    }
    pub fn partial_lockdown(&self) -> bool {
        self.factory.partial_lockdown()
    }
    pub fn supported(&self) -> bool {
        self.factory.supported()
    }

    pub fn applied_config(&self) -> Option<DeliveryConfig> {
        self.applied.clone()
    }
    pub fn pending_or_applied_config(&self) -> Option<DeliveryConfig> {
        // An old target request may describe a live retained epoch, but cannot
        // authorize opening a replacement after actual capture/session loss.
        if !self
            .owner
            .as_ref()
            .is_some_and(|owner| owner.state() == OwnerState::Running)
            || self.broker.snapshot().session_generation.is_none()
        {
            return None;
        }
        match &self.pending {
            Some(Readiness::Handover { config, .. }) => Some(config.clone()),
            _ => self.applied_config(),
        }
    }
    pub fn release_ready(&self) -> bool {
        self.releases
            .iter()
            .flatten()
            .all(PendingCaptureRequest::release_ready)
    }
    pub fn defer_release(&self) {
        for request in self.releases.iter().flatten() {
            request.defer_release();
        }
    }
    pub fn transport_joined(&self) {
        for request in self.releases.iter().flatten() {
            request.handover_joined();
        }
    }

    fn retain_release(&mut self, config: &DeliveryConfig) -> io::Result<()> {
        let applied = self
            .applied
            .as_ref()
            .and_then(DeliveryConfig::request)
            .map(PendingCaptureRequest::id);
        // Only joined, unbound records are reclaimable. A reused sink can
        // still defer its exact request even after applying a request-free
        // projection. Keep the applied request before native binding as well.
        for slot in &mut self.releases {
            if slot.as_ref().is_some_and(|request| {
                Some(request.id()) != applied
                    && !self.broker.capture_holds_request(request)
                    && request.release_ready()
            }) {
                *slot = None;
            }
        }
        if let Some(request) = config.request() {
            if self
                .releases
                .iter()
                .flatten()
                .any(|held| held.id() == request.id())
            {
                return Ok(());
            }
            let slot = self
                .releases
                .iter_mut()
                .find(|slot| slot.is_none())
                .ok_or_else(|| io::Error::from(io::ErrorKind::WouldBlock))?;
            *slot = Some(request.clone());
        }
        Ok(())
    }
    pub fn new(
        factory: F,
        authority: Arc<DeliveryAuthority>,
        buffers: Arc<dyn RelayBufferAllocator>,
        broker: AttachmentBroker,
    ) -> Self {
        Self {
            factory,
            authority,
            owner: None,
            applied: None,
            last_start_failed: false,
            release_outstanding: false,
            owner_ready: false,
            pending: None,
            desired: None,
            service_held: false,
            handover_failed: false,
            failed_establishment: None,
            retry_requested: false,
            releases: [None, None],
            buffers,
            broker,
        }
    }

    pub fn has_owner(&self) -> bool {
        // Terminal and unreleased owners still exclude every replacement/Connect.
        self.owner.is_some()
    }

    #[cfg(test)]
    pub fn availability(
        &self,
        policy: &LocalNetworkAccess,
        target: TargetState,
        disconnected: bool,
    ) -> ForwardingAvailability {
        availability(
            self.factory.supported(),
            policy.enabled,
            !policy.announced_routes().is_empty(),
            self.ready()
                && frontend_wanted(
                    policy.enabled,
                    !policy.announced_routes().is_empty(),
                    target,
                    disconnected,
                ),
            self.owner.as_ref().map(DeliveryOwner::state),
            self.failed(),
        )
    }

    pub async fn changed(&mut self) {
        let reconcile = match self.owner.as_mut() {
            Some(owner) if self.pending.is_some() => {
                let result = owner.ready().await;
                let success = result.is_ok();
                self.received_ready(result);
                success
            }
            Some(owner) => {
                owner.changed().await;
                true
            }
            None => std::future::pending().await,
        };
        // A settings event may supersede the in-flight request. Reconcile the
        // latest intent after its exact acknowledgement, without another event
        // or a closed-channel readiness loop. Failures wait for an external retry.
        if self.retry_requested || reconcile && !self.failed() {
            self.reconcile_config(self.desired.clone()).await;
        }
    }

    fn received_ready(&mut self, result: io::Result<()>) {
        match self.pending.take().expect("retained readiness owner") {
            Readiness::Initial => {
                self.owner_ready = result.is_ok();
                if result.is_err() {
                    self.failed_establishment = self.applied.clone();
                    self.last_start_failed = true;
                    self.authority.revoke();
                }
            }
            Readiness::Handover {
                config,
                predecessor,
            } => {
                if result.is_ok() {
                    self.authority
                        .reconcile_capture(config.authority(&self.broker), false);
                    self.applied = Some(config);
                } else {
                    self.handover_failed = !result
                        .as_ref()
                        .is_err_and(|error| error.kind() == io::ErrorKind::WouldBlock);
                    if self.handover_failed {
                        self.failed_establishment = Some(config);
                    }
                    let snapshot = self.broker.snapshot();
                    if snapshot.capture_ready && snapshot.capture_generation == predecessor {
                        self.authority.reconcile_capture(
                            self.applied.as_ref().unwrap().authority(&self.broker),
                            false,
                        );
                    } else {
                        self.last_start_failed = true;
                        self.authority.revoke();
                    }
                }
            }
            Readiness::Release => {
                self.handover_failed = result.is_err();
            }
        }
    }

    pub fn owner_changed(&mut self) {
        if self
            .owner
            .as_ref()
            .is_some_and(|owner| owner.state() == OwnerState::Failed)
        {
            self.last_start_failed = true;
            self.authority.revoke();
        }
        // No maintain/retry here: only an external event can grant another attempt.
    }

    #[cfg(test)]
    pub async fn maintain(
        &mut self,
        policy: &LocalNetworkAccess,
        target: TargetState,
        disconnected: bool,
    ) {
        let routes: Vec<_> = policy
            .announced_routes()
            .iter()
            .map(ToString::to_string)
            .collect();
        let wanted = self.factory.supported()
            && frontend_wanted(policy.enabled, !routes.is_empty(), target, disconnected);
        self.maintain_config(wanted.then_some(DeliveryConfig::Partial(routes.into())))
            .await;
    }

    pub async fn maintain_config(&mut self, wanted: Option<DeliveryConfig>) {
        self.maintain_config_inner(wanted, true).await;
    }

    pub async fn reconcile_config(&mut self, wanted: Option<DeliveryConfig>) {
        self.maintain_config_inner(wanted, false).await;
    }

    async fn maintain_config_inner(&mut self, wanted: Option<DeliveryConfig>, external: bool) {
        use futures::FutureExt;
        if wanted
            .as_ref()
            .and_then(DeliveryConfig::operation)
            .is_some_and(|(broker, _)| !self.broker.same_broker(broker))
        {
            self.handover_failed = true;
            return;
        }
        self.desired = wanted.clone();
        if self.pending.is_some() {
            self.retry_requested |= external;
            return;
        }
        let new_operation = wanted
            .as_ref()
            .and_then(DeliveryConfig::request)
            .is_some_and(|request| {
                self.failed_establishment
                    .as_ref()
                    .and_then(DeliveryConfig::request)
                    .is_none_or(|old| old.id() != request.id())
            });
        let external_retry = std::mem::take(&mut self.retry_requested) || external || new_operation;
        if !self.retry_permitted(wanted.as_ref(), external_retry) {
            return;
        }
        self.failed_establishment = None;
        self.handover_failed = false;
        let retry_allowed = external_retry && self.can_retry_release();
        let healthy = self
            .owner
            .as_ref()
            .is_some_and(|owner| owner.state() == OwnerState::Running);
        let same = wanted
            .as_ref()
            .zip(self.applied.as_ref())
            .is_some_and(|(a, b)| a.same_capture(b));
        if healthy && self.owner_ready {
            let compatible = wanted
                .as_ref()
                .zip(self.applied.as_ref())
                .is_some_and(|(a, b)| a.compatible(b, &self.broker));
            if compatible {
                if self.retain_release(wanted.as_ref().unwrap()).is_err() {
                    return;
                }
                if self.owner.as_ref().unwrap().release_failed() {
                    // Recheck at dispatch: the native owner may publish a
                    // failure after the earlier reconciliation admission.
                    if self.retry_permitted(wanted.as_ref(), external_retry)
                        && self
                            .owner
                            .as_mut()
                            .unwrap()
                            .retry_handover_release()
                            .is_ok()
                    {
                        self.pending = Some(Readiness::Release);
                    }
                } else if !same {
                    let config = wanted.as_ref().unwrap();
                    let owner_config = config.clone().for_retained_handover(
                        self.applied.as_ref().and_then(DeliveryConfig::request),
                    );
                    let predecessor = self.broker.snapshot().capture_generation;
                    // The owner can run on another runtime thread immediately
                    // after dispatch. Publish restrictive policy first, without
                    // retaining the authority lock over the command boundary.
                    self.authority
                        .reconcile_capture(config.authority(&self.broker), true);
                    if let Err(error) = self.owner.as_mut().unwrap().handover(owner_config.clone())
                    {
                        if error.kind() != io::ErrorKind::WouldBlock {
                            if let Some(request) = owner_config.request() {
                                request.fail(
                                    &self.broker,
                                    talpid_tunnel::tun_provider::ConfigurationError::from(error),
                                );
                            }
                            self.failed_establishment = Some(config.clone());
                            self.handover_failed = true;
                        }
                        self.authority.reconcile_capture(
                            self.applied.as_ref().unwrap().authority(&self.broker),
                            false,
                        );
                    } else {
                        self.pending = Some(Readiness::Handover {
                            config: config.clone(),
                            predecessor,
                        });
                    }
                } else {
                    // Equal Builder fields can still carry new relay metadata.
                    // Refresh reservations without establishing another sink.
                    self.authority
                        .reconcile_capture(wanted.as_ref().unwrap().authority(&self.broker), false);
                    self.applied = wanted.clone();
                }
                if self.pending.is_some()
                    && let Some(result) = self.owner.as_mut().unwrap().ready().now_or_never()
                {
                    self.received_ready(result);
                }
                return;
            }
        }
        if self.has_owner() && (!same || !healthy || retry_allowed) && !self.release_ready() {
            self.authority.revoke();
            return;
        }
        self.last_start_failed = false;
        if self.has_owner()
            && (!same || !healthy || retry_allowed)
            && self.stop_owner(retry_allowed).await.is_err()
        {
            self.last_start_failed = true;
            return;
        }
        if let Some(config) = wanted.filter(|_| self.factory.supported() && !self.has_owner()) {
            // Retain before dispatch: the native actor can establish/acknowledge
            // on another runtime thread before Delivery receives readiness.
            self.retain_release(&config)
                .expect("no owner retains a release");
            self.authority.install(config.authority(&self.broker));
            match self.capture_service_lifetime(true).and_then(|()| {
                self.factory.start(
                    config.clone(),
                    self.authority.clone(),
                    self.buffers.clone(),
                    self.broker.clone(),
                )
            }) {
                Ok(owner) => {
                    // Acquire the recovery handle before the first suspension.
                    self.owner = Some(owner);
                    self.owner_ready = false;
                    self.pending = Some(Readiness::Initial);
                    self.applied = Some(config);
                    // Never hold the daemon actor waiting for an Android callback
                    // or transport request. Retain pending readiness for select.
                    if let Some(result) = self.owner.as_mut().unwrap().ready().now_or_never() {
                        let failed = result.is_err();
                        self.received_ready(result);
                        if failed && self.release_ready() {
                            let _ = self.stop_owner(false).await;
                        }
                    }
                }
                Err(error) => {
                    if let Some(request) = config.request() {
                        request.fail(
                            &self.broker,
                            talpid_tunnel::tun_provider::ConfigurationError::from(error),
                        );
                    }
                    self.failed_establishment = Some(config);
                    self.releases = [None, None];
                    self.last_start_failed = true;
                    self.authority.revoke();
                }
            }
        } else if self.desired.is_none() && !self.has_owner() {
            self.release_idle_service();
        }
    }

    fn capture_service_lifetime(&mut self, wanted: bool) -> io::Result<()> {
        if self.service_held != wanted {
            self.factory.set_capture_service_lifetime(wanted)?;
            self.service_held = wanted;
        }
        Ok(())
    }

    fn release_idle_service(&mut self) {
        if let Err(error) = self.capture_service_lifetime(false) {
            log::warn!("Could not release Android capture service: {error}");
            self.last_start_failed = true;
        }
    }

    async fn stop_owner(&mut self, retry_allowed: bool) -> io::Result<()> {
        self.authority.revoke();
        if !self.release_ready() {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "Transport teardown is not joined",
            ));
        }
        let Some(owner) = self.owner.as_mut() else {
            return Ok(());
        };
        if let Err(error) = owner.stop().await {
            self.release_outstanding = true;
            if !retry_allowed {
                return Err(error);
            }
            owner.retry_release()?;
            owner.stop().await?;
        }
        self.owner = None;
        self.owner_ready = false;
        self.pending = None;
        self.applied = None;
        self.releases = [None, None];
        self.release_outstanding = false;
        Ok(())
    }

    pub async fn stop(&mut self) -> io::Result<()> {
        self.desired = None;
        self.retry_requested = false;
        let result = self
            .stop_owner(self.can_retry_release())
            .await
            .and_then(|()| self.capture_service_lifetime(false));
        if result.is_ok() {
            self.failed_establishment = None;
            self.handover_failed = false;
        }
        if !result
            .as_ref()
            .is_err_and(|error| error.kind() == io::ErrorKind::WouldBlock)
        {
            self.last_start_failed = result.is_err();
        }
        result
    }

    pub fn fail(&mut self) {
        self.last_start_failed = true;
        self.authority.revoke();
    }

    /// Internal reconciliation may advance a different establishment, never
    /// repeat a failed operation. A release still belongs to the retained owner
    /// even if the desired configuration changes; only external intent retries it.
    fn retry_permitted(&self, wanted: Option<&DeliveryConfig>, external: bool) -> bool {
        if matches!((self.failed_establishment.as_ref().and_then(DeliveryConfig::request), wanted.and_then(DeliveryConfig::request)),
            (Some(failed), Some(wanted))
                if failed.id() == wanted.id()
                    && self.broker.pending_request().is_none_or(|pending| pending.id() != wanted.id()))
        {
            // A completed request cannot be replayed. Pre-work owner failures
            // with a still-pending broker result retain explicit retry intent.
            return false;
        }
        external
            || (!self.can_retry_release()
                && !self
                    .failed_establishment
                    .as_ref()
                    .zip(wanted)
                    .is_some_and(|(failed, wanted)| failed.same_capture(wanted)))
    }

    fn can_retry_release(&self) -> bool {
        self.release_outstanding
            || self
                .owner
                .as_ref()
                .is_some_and(DeliveryOwner::release_failed)
    }

    pub fn failed(&self) -> bool {
        self.last_start_failed
            || self.handover_failed
            || self.release_failed()
            || self.release_outstanding
            || self
                .owner
                .as_ref()
                .is_some_and(|owner| owner.state() == OwnerState::Failed)
    }

    pub fn release_failed(&self) -> bool {
        self.release_outstanding
            || self
                .owner
                .as_ref()
                .is_some_and(DeliveryOwner::release_failed)
    }

    pub fn ready(&self) -> bool {
        self.owner_ready
            && !self.last_start_failed
            && !self.release_outstanding
            && self
                .owner
                .as_ref()
                .is_some_and(|owner| owner.state() == OwnerState::Running)
    }

    #[cfg(test)]
    pub fn configuration_ready(&self) -> bool {
        self.ready()
            && self.pending.is_none()
            && !self.failed()
            && self
                .applied
                .as_ref()
                .zip(self.desired.as_ref())
                .is_some_and(|(applied, desired)| applied.same_capture(desired))
    }

    pub fn owner_state(&self) -> Option<OwnerState> {
        self.owner.as_ref().map(DeliveryOwner::state)
    }
}

#[cfg(any(target_os = "android", all(test, target_os = "linux")))]
mod managed_platform;

#[cfg(target_os = "android")]
mod platform {
    pub use super::managed_platform::PlatformFactory;
    use super::*;
    use std::os::fd::AsRawFd;
    use talpid_tunnel::tun_provider::local_network::{LocalNetworkPlatform, PrepareError};

    pub fn preparer(platform: Arc<LocalNetworkPlatform>) -> Arc<SocketPreparer> {
        Arc::new(move |socket, lease| {
            let result = platform.prepare(
                socket.as_raw_fd(),
                lease.network_handle,
                lease.sequence,
                lease.needs_wifi_name,
            );
            #[cfg(feature = "r06-diagnostics")]
            talpid_lan_forwarder::diagnostics::observe(
                "platform-protect-bind-result",
                format_args!(
                    "fd={} network={} observation={} result={result:?}",
                    socket.as_raw_fd(),
                    lease.network_handle,
                    lease.sequence
                ),
            );
            result.map_err(|error| match error {
                PrepareError::Stale => Refused::Stale,
                _ => Refused::PreparationFailed,
            })
        })
    }
}

#[cfg(not(target_os = "android"))]
mod platform {
    use super::*;
    pub struct PlatformFactory;
    pub enum PlatformOwner {}
    pub fn preparer() -> Arc<SocketPreparer> {
        Arc::new(|_, _| Err(Refused::PreparationFailed))
    }
    impl FrontendFactory for PlatformFactory {
        type Owner = PlatformOwner;
        fn supported(&self) -> bool {
            false
        }
        fn start(
            &self,
            _: DeliveryConfig,
            _: Arc<DeliveryAuthority>,
            _: Arc<dyn RelayBufferAllocator>,
            _: AttachmentBroker,
        ) -> io::Result<PlatformOwner> {
            Err(io::ErrorKind::Unsupported.into())
        }
    }
    impl DeliveryOwner for PlatformOwner {
        fn handover(&mut self, _: DeliveryConfig) -> io::Result<()> {
            match *self {}
        }
        fn retry_handover_release(&mut self) -> io::Result<()> {
            match *self {}
        }
        async fn ready(&mut self) -> io::Result<()> {
            match *self {}
        }
        async fn stop(&mut self) -> io::Result<()> {
            match *self {}
        }
        fn retry_release(&mut self) -> io::Result<()> {
            match *self {}
        }
        fn state(&self) -> OwnerState {
            match *self {}
        }
        fn release_failed(&self) -> bool {
            match *self {}
        }
        async fn changed(&mut self) {
            match *self {}
        }
    }
}
pub use platform::{PlatformFactory, preparer};

#[cfg(test)]
pub(crate) mod tests;
