//! Raw application attachment. The broker owns no descriptor, policy or private
//! control traffic. Configuration requests, capture leases and transport attempts
//! have separate lifetimes; retiring a capture cannot cancel its successor request.
use crate::tun_provider::{ConfigurationError, ConfigurationPurpose, TunConfig};
use std::{
    collections::{HashMap, VecDeque},
    io,
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicU64, AtomicUsize, Ordering},
    },
};
use talpid_types::relay_flow::{
    MAX_TARGETS, RelayAttempt, RelayAttemptOwner, RelayBuffer, RelayBufferAllocator,
    RelayBufferReservation, RelayCapture, RelayCaptureGeneration, RelayCaptureOwner,
    RelayFlowError, RelayIngressOriginal, RelayPacket, RelaySink, RelaySocketContext, RelaySources,
    RelayTargetId, RelayWriteOutcome,
};
use tokio::sync::{Notify, watch};

mod managed_udp;
mod mullvad_carrier;

pub use managed_udp::{ManagedUdpSend, ManagedUdpSocket};
pub use mullvad_carrier::{
    CarrierAdmission, CarrierCandidate, CarrierConnected, MullvadCarrierAdmission,
    MullvadCarrierCandidate, MullvadConnected,
};

pub const PACKET_CAPACITY: usize = 256;
/// Maximum nested carrier-in-carrier depth (e.g. Mullvad -> Amnezia -> Custom WG).
pub const MAX_NESTING_DEPTH: usize = 3;
/// Per-target outbound byte soft caps inside the shared application buffer pool so
/// one stalled carrier cannot starve primary Mullvad or sibling tunnels.
const MAX_PRIMARY_QUEUED_BYTES: usize = 4 * 1024 * 1024;
const MAX_AUXILIARY_QUEUED_BYTES: usize = 2 * 1024 * 1024;
// Both queue allocations, their insertion peaks, notifications, watch state and
// half metadata. Withheld before allocating, retained by every queue/half/reply.
const CHANNEL_STORAGE: usize = 2 * PACKET_CAPACITY * 256 + 8192;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AttachmentMode {
    Native,
    ManagedRequired,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AttachmentError {
    Disabled,
    CaptureUnready,
    OrdinaryUnready,
    Stale,
    Full,
    Closed,
    Busy,
    Invalid,
}

impl std::fmt::Display for AttachmentError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Managed packet attachment: {self:?}")
    }
}

impl std::error::Error for AttachmentError {}

impl From<RelayFlowError> for AttachmentError {
    fn from(error: RelayFlowError) -> Self {
        match error {
            RelayFlowError::Invalid => Self::Invalid,
            RelayFlowError::Full => Self::Full,
            RelayFlowError::Stale => Self::Stale,
            RelayFlowError::Closed => Self::Closed,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BrokerSnapshot {
    pub mode: AttachmentMode,
    pub closed: bool,
    pub request: Option<u64>,
    pub capture_generation: Option<u64>,
    pub session_generation: Option<u64>,
    pub capture_ready: bool,
    pub attachment: Option<u64>,
    pub ordinary_ready: bool,
    pub ready_targets_mask: u16,
}

struct Configuration {
    id: u64,
    purpose: ConfigurationPurpose,
    config: TunConfig,
    target_config: TunConfig,
    status: watch::Sender<RequestStatus>,
    release: watch::Sender<CaptureRelease>,
    release_changes: watch::Sender<u64>,
    bridge: Arc<Bridge>,
    _storage: Arc<dyn RelayBufferReservation>,
}

#[derive(Clone, Copy, Eq, PartialEq)]
struct CaptureRelease {
    transport_joined: bool,
    handover_joined: bool,
}

impl Configuration {
    fn update_release(&self, change: impl FnOnce(&mut CaptureRelease)) {
        if self.release.send_if_modified(|state| {
            let before = *state;
            change(state);
            before != *state
        }) {
            self.release_changes.send_modify(|revision| {
                *revision = revision.checked_add(1).expect("capture release revision");
            });
        }
    }
    fn release_ready(&self) -> bool {
        let state = *self.release.borrow();
        state.transport_joined && state.handover_joined
    }
    fn epoch_release_ready(&self) -> bool {
        self.release.borrow().handover_joined
    }
}

#[derive(Clone)]
enum RequestStatus {
    Pending,
    Ready(ConfigurationOutcome),
    Cancelled,
    Failed(ConfigurationError),
}

#[derive(Clone)]
pub struct ConfigurationOutcome {
    pub receipt: CaptureReceipt,
    pub applied: TunConfig,
    pub cause: Option<ConfigurationError>,
}

/// Sole cancellation owner, retained across cancellation of `configured()`.
pub struct ConfigurationRequest {
    inner: Weak<Inner>,
    request: Arc<Configuration>,
    status: watch::Receiver<RequestStatus>,
}

/// Provider cleanup borrows one exact request. It cannot cancel a later request
/// or choose whichever target happens to be current when cleanup finally runs.
pub struct TransportCleanup {
    inner: Weak<Inner>,
    request: Weak<Configuration>,
}

/// Actor-side request capability. An old acknowledgement cannot satisfy a new
/// request, even when configurations compare equal.
#[derive(Clone)]
pub struct PendingCaptureRequest(Arc<Configuration>);

struct Capture {
    generation: u64,
    epoch: u64,
    home_epoch: u64,
    predecessor: Option<u64>,
    config: Option<Arc<Configuration>>,
    profile: Option<TunConfig>,
    owner: Option<RelayCaptureOwner>,
}

enum OutboundPacket {
    Ordinary(RelayBuffer),
    Original(RelayIngressOriginal),
    Pinned(RelayPacket),
}

impl OutboundPacket {
    fn len(&self) -> usize {
        match self {
            Self::Ordinary(bytes) => bytes.len(),
            Self::Original(original) => original.bytes().len(),
            Self::Pinned(packet) => packet.view().bytes().len(),
        }
    }

    fn bytes(&self) -> &[u8] {
        match self {
            Self::Ordinary(bytes) => bytes,
            Self::Original(original) => original.bytes(),
            Self::Pinned(_) => unreachable!("Pinned ingress never requests PMTU feedback"),
        }
    }

    fn feedback(
        self,
        attempt: &RelayAttempt,
        sink: &RelaySink,
        buffers: &dyn RelayBufferAllocator,
    ) -> Result<Option<RelayPacket>, AttachmentError> {
        let Some(reply) = talpid_netstack::address_translation::home_tunnel_mtu_feedback(
            self.bytes(),
            attempt,
            sink,
            buffers,
        )?
        else {
            return Ok(None);
        };
        let packet = match self {
            Self::Ordinary(_) => attempt.packet(reply),
            Self::Original(original) => attempt.original_packet(original.with_bytes(reply)),
            Self::Pinned(_) => return Err(AttachmentError::Invalid),
        }?;
        Ok(Some(packet.pin_writer_to_sink(sink)?))
    }
}

struct Queues {
    outbound: VecDeque<OutboundPacket>,
    outbound_bytes: usize,
    inbound: VecDeque<RelayPacket>,
    generation: u64,
    retired: bool,
}

impl Queues {
    fn push_outbound(&mut self, packet: OutboundPacket) {
        self.outbound_bytes = self.outbound_bytes.saturating_add(packet.len());
        self.outbound.push_back(packet);
    }

    fn pop_outbound(&mut self) -> Option<OutboundPacket> {
        let packet = self.outbound.pop_front()?;
        self.outbound_bytes = self.outbound_bytes.saturating_sub(packet.len());
        Some(packet)
    }

    fn clear_outbound(&mut self) {
        self.outbound.clear();
        self.outbound_bytes = 0;
    }
}

struct Bridge {
    queues: Mutex<Queues>,
    outbound: Notify,
    changed: watch::Sender<u64>,
    _storage: Arc<dyn RelayBufferReservation>,
    #[cfg(test)]
    wait_hook: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}

impl Bridge {
    fn new(buffers: &dyn RelayBufferAllocator) -> Result<Arc<Self>, AttachmentError> {
        let storage = buffers.try_reserve(CHANNEL_STORAGE)?;
        Ok(Arc::new(Self {
            queues: Mutex::new(Queues {
                outbound: VecDeque::with_capacity(PACKET_CAPACITY),
                outbound_bytes: 0,
                inbound: VecDeque::with_capacity(PACKET_CAPACITY),
                generation: 0,
                retired: false,
            }),
            outbound: Notify::new(),
            changed: watch::channel(0).0,
            _storage: storage,
            #[cfg(test)]
            wait_hook: Mutex::new(None),
        }))
    }
    fn wake(&self) {
        self.changed
            .send_modify(|revision| *revision = revision.checked_add(1).expect("bridge revision"));
    }
    #[cfg(test)]
    fn before_wait(&self) {
        let hook = self.wait_hook.lock().expect("capacity hook").take();
        if let Some(hook) = hook {
            hook();
        }
    }
    fn retire(&self) {
        let mut queues = self.queues.lock().expect("attachment queues");
        queues.retired = true;
        queues.generation = queues.generation.checked_add(1).expect("bridge generation");
        queues.clear_outbound();
        queues.inbound.clear();
        self.wake();
        self.outbound.notify_one();
    }
}

struct Attempt {
    id: u64,
    target: RelayTargetId,
    configuration: Option<Arc<Configuration>>,
    owner: RelayAttemptOwner,
    bridge: Arc<Bridge>,
    cancelled: watch::Sender<bool>,
    connected_dns: Mutex<Option<Arc<[std::net::IpAddr]>>>,
    parent_target: Mutex<Option<RelayTargetId>>,
    managed_udp_count: AtomicUsize,
    _storage: Arc<dyn RelayBufferReservation>,
}

impl Attempt {
    fn retire(&self) {
        self.owner.retire();
        self.cancelled.send_replace(true);
        self.bridge.retire();
    }
}

struct State {
    mode: AttachmentMode,
    closed: bool,
    next_request: u64,
    next_attempt: u64,
    request: Option<Arc<Configuration>>,
    // Borrow the latest exact cleanup identity even after fd/network loss. The
    // retained frontend release record, not this weak reference, owns cleanup.
    last_configuration: Weak<Configuration>,
    capture: Option<Capture>,
    attempts: [Option<Arc<Attempt>>; MAX_TARGETS],
    local_routes: Vec<ipnetwork::IpNetwork>,
    route_storage: Option<Arc<dyn RelayBufferReservation>>,
    paused: bool,
    next_reply: usize,
}

impl State {
    fn home_capture(&self) -> Option<&Capture> {
        if self.closed || self.mode != AttachmentMode::ManagedRequired {
            return None;
        }
        self.capture.as_ref().filter(|capture| {
            capture
                .owner
                .as_ref()
                .is_some_and(|owner| owner.capability().sink().is_some())
        })
    }

    fn attempt(&self, target: RelayTargetId) -> Option<&Arc<Attempt>> {
        self.attempts.iter().flatten().find(|a| a.target == target)
    }
    /// A superseded pre-carrier queue has no future consumer. An already
    /// attached target instead keeps its independent attempt across handover.
    fn retire_unattached_bridge(&self, configuration: &Configuration) {
        if !self
            .attempts
            .iter()
            .flatten()
            .any(|attempt| Arc::ptr_eq(&attempt.bridge, &configuration.bridge))
        {
            configuration.bridge.retire();
        }
    }
    fn detach_target(&mut self, target: RelayTargetId) {
        if let Some(slot) = self
            .attempts
            .iter_mut()
            .find(|a| a.as_ref().is_some_and(|a| a.target == target))
        {
            slot.take().expect("matched target").retire();
        }
    }
    fn detach(&mut self) {
        for slot in &mut self.attempts {
            if let Some(attempt) = slot.take() {
                attempt.retire();
            }
        }
    }
    fn retire_capture(&mut self) {
        // Revoke before dropping queues or acknowledging cleanup. Do not touch
        // request: it may be the successor that caused this capture's teardown.
        if let Some(capture) = self.capture.take() {
            if let Some(owner) = capture.owner {
                owner.retire();
            }
            if let Some(config) = capture.config {
                config.bridge.retire();
                config.status.send_if_modified(|status| {
                    if matches!(
                        status,
                        RequestStatus::Pending
                            | RequestStatus::Ready(ConfigurationOutcome { cause: None, .. })
                    ) {
                        *status = RequestStatus::Failed(AttachmentError::CaptureUnready.into());
                        true
                    } else {
                        false
                    }
                });
                if self
                    .request
                    .as_ref()
                    .is_some_and(|r| Arc::ptr_eq(r, &config))
                {
                    self.request.take();
                }
            }
        }
        self.detach();
    }
    fn snapshot(&self) -> BrokerSnapshot {
        BrokerSnapshot {
            mode: self.mode,
            closed: self.closed,
            request: self.request.as_ref().map(|r| r.id),
            capture_generation: self.capture.as_ref().map(|c| c.epoch),
            session_generation: self
                .capture
                .as_ref()
                .filter(|c| c.owner.is_some())
                .map(|c| c.generation),
            capture_ready: self
                .capture
                .as_ref()
                .and_then(|c| c.owner.as_ref())
                .is_some_and(|owner| owner.capability().sink().is_some()),
            attachment: self.attempt(RelayTargetId::MULLVAD).map(|a| a.id),
            ordinary_ready: self
                .attempt(RelayTargetId::MULLVAD)
                .is_some_and(|a| a.owner.capability().current()),
            ready_targets_mask: self
                .attempts
                .iter()
                .flatten()
                .filter(|a| a.owner.capability().current())
                .fold(0u16, |mask, a| {
                    let shift = u32::try_from(a.target.get()).unwrap_or(16);
                    mask | 1u16.checked_shl(shift).unwrap_or(0)
                }),
        }
    }
}

struct Inner {
    state: Mutex<State>,
    changes: watch::Sender<BrokerSnapshot>,
    home_changes: watch::Sender<Option<HomeCaptureAdmission>>,
    carrier_changes: Mutex<HashMap<RelayTargetId, watch::Sender<Option<CarrierAdmission>>>>,
    release_changes: watch::Sender<u64>,
    replies: Notify,
    application: Arc<dyn RelayBufferAllocator>,
    capture: Arc<dyn RelayBufferAllocator>,
    control: Arc<dyn RelayBufferAllocator>,
    admission_refusals: AtomicU64,
    managed_udp: Mutex<managed_udp::Replies>,
    _storage: Arc<dyn RelayBufferReservation>,
}

impl Inner {
    fn publish(self: &Arc<Self>, state: &State) {
        self.publish_carriers(state);
        // Capacity and selector loss share the same exact bridge wake. Waiters
        // subscribe before rechecking, and never hold these locks while asleep.
        for attempt in state.attempts.iter().flatten() {
            attempt.bridge.wake();
            attempt.bridge.outbound.notify_one();
        }
        if let Some(config) = state
            .capture
            .as_ref()
            .and_then(|capture| capture.config.as_ref())
        {
            config.bridge.wake();
        }
        let home_epoch = state.home_capture().map(|capture| capture.home_epoch);
        self.home_changes.send_if_modified(|admission| {
            if admission.as_ref().map(|a| a.epoch) == home_epoch {
                return false;
            }
            *admission = home_epoch.map(|epoch| HomeCaptureAdmission {
                inner: Arc::downgrade(self),
                epoch,
            });
            true
        });
        self.changes.send_if_modified(|snapshot| {
            let next = state.snapshot();
            if *snapshot == next {
                false
            } else {
                #[cfg(target_os = "android")]
                {
                    let mut time = nix::libc::timespec {
                        tv_sec: 0,
                        tv_nsec: 0,
                    };
                    // CLOCK_BOOTTIME matches Android elapsedRealtimeNanos. Log
                    // actual broker authority, independently of UI tunnel state.
                    // SAFETY: time is an initialized, writable timespec and the
                    // kernel retains no pointer after this synchronous call.
                    if unsafe { nix::libc::clock_gettime(nix::libc::CLOCK_BOOTTIME, &raw mut time) }
                        == 0
                    {
                        log::info!(
                            "router-authority boottime_ns={} previous={:?} current={:?}",
                            time.tv_sec as u64 * 1_000_000_000 + time.tv_nsec as u64,
                            snapshot,
                            next
                        );
                    }
                }
                *snapshot = next;
                true
            }
        });
    }
}

#[derive(Clone)]
pub struct AttachmentBroker {
    inner: Arc<Inner>,
}

/// Sole capture lifecycle capability, allocated before platform open.
pub struct CaptureLease {
    inner: Arc<Inner>,
    generation: u64,
    unbound: Mutex<Option<RelayCaptureGeneration>>,
}

/// Retained transaction within one logical capture lease. Binding a fresh sink
/// does not discharge predecessor cleanup. Drop before explicit completion is
/// capture failure, never an implicit rollback or a new session.
pub struct CaptureEpochChange {
    inner: Arc<Inner>,
    session: u64,
    generation: u64,
    predecessor: RelaySink,
    previous_config: Option<Arc<Configuration>>,
    previous_profile: Option<TunConfig>,
    sources: RelaySources,
    mtu: u16,
    unbound: Mutex<Option<RelayCaptureGeneration>>,
    completed: bool,
}

/// Only the capture owner can issue this after actual identity observation.
#[derive(Clone)]
pub struct CaptureReceipt {
    inner: Weak<Inner>,
    generation: u64,
    configuration: Weak<Configuration>,
}

/// One Home attachment opportunity on the currently observed capture. It
/// carries no Mullvad configuration or Ordinary authority.
#[derive(Clone)]
pub struct HomeCaptureAdmission {
    inner: Weak<Inner>,
    epoch: u64,
}

pub struct AttemptControl {
    inner: Weak<Inner>,
    attempt: Arc<Attempt>,
}
pub struct TransportReceive {
    control: AttemptControl,
}
pub struct TransportSend {
    control: AttemptControl,
}
pub struct TransportPair {
    pub control: AttemptControl,
    pub receive: TransportReceive,
    pub send: TransportSend,
}

/// A blocked write retains unchanged bytes, exact authority and channel credit.
pub struct AttachmentReply {
    inner: Weak<Inner>,
    attempt: Arc<Attempt>,
    packet: RelayPacket,
}

/// One already-read packet, selected for an exact request, bridge generation and
/// descriptor epoch. Waiting for capacity never reselects a successor.
pub struct PendingIngress {
    inner: Weak<Inner>,
    request: Option<Arc<Configuration>>,
    target: RelayTargetId,
    pmtu_feedback: bool,
    blocking_backpressure: bool,
    bridge: Arc<Bridge>,
    generation: u64,
    sink: RelaySink,
    packet: Option<OutboundPacket>,
}

impl PendingIngress {
    pub fn blocks_reader(&self) -> bool {
        self.blocking_backpressure
    }
}

impl AttachmentBroker {
    pub fn same_broker(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.inner, &other.inner)
    }
    pub fn new(
        application: Arc<dyn RelayBufferAllocator>,
        capture: Arc<dyn RelayBufferAllocator>,
        control: Arc<dyn RelayBufferAllocator>,
    ) -> Result<Self, AttachmentError> {
        let storage = capture.try_reserve(8192)?;
        let state = State {
            mode: AttachmentMode::Native,
            closed: false,
            next_request: 0,
            next_attempt: 0,
            request: None,
            last_configuration: Weak::new(),
            capture: None,
            attempts: std::array::from_fn(|_| None),
            local_routes: Vec::new(),
            route_storage: None,
            paused: false,
            next_reply: 0,
        };
        let changes = watch::channel(state.snapshot()).0;
        let mut carrier_changes = HashMap::new();
        carrier_changes.insert(RelayTargetId::MULLVAD, watch::channel(None).0);
        Ok(Self {
            inner: Arc::new(Inner {
                state: Mutex::new(state),
                changes,
                home_changes: watch::channel(None).0,
                carrier_changes: Mutex::new(carrier_changes),
                release_changes: watch::channel(0).0,
                replies: Notify::new(),
                application,
                capture,
                control,
                admission_refusals: AtomicU64::new(0),
                managed_udp: Mutex::default(),
                _storage: storage,
            }),
        })
    }

    pub fn snapshot(&self) -> BrokerSnapshot {
        self.inner
            .state
            .lock()
            .expect("attachment state")
            .snapshot()
    }

    /// Keep `open_capture` from reserving a generation during one idle operation.
    /// The caller must also hold the VPN service monitor and confirm its idle
    /// epoch: a retired native sink can still have Android cleanup pending.
    /// Do not await or re-enter the broker from `action`.
    #[cfg(any(target_os = "android", target_os = "linux"))]
    pub fn with_capture_idle<T>(&self, action: impl FnOnce() -> T) -> Option<T> {
        let state = self.inner.state.lock().expect("attachment state");
        (!state.closed && state.capture.is_none()).then(action)
    }

    pub fn changes(&self) -> watch::Receiver<BrokerSnapshot> {
        self.inner.changes.subscribe()
    }

    /// Retained runtime regions, never fresh per-attempt roots.
    pub fn control_buffers(&self) -> Arc<dyn RelayBufferAllocator> {
        self.inner.control.clone()
    }
    pub fn application_buffers(&self) -> Arc<dyn RelayBufferAllocator> {
        self.inner.application.clone()
    }
    pub fn capture_buffers(&self) -> Arc<dyn RelayBufferAllocator> {
        self.inner.capture.clone()
    }
    pub fn admission_refusals(&self) -> u64 {
        self.inner.admission_refusals.load(Ordering::Relaxed)
    }

    /// Latest route input for future target requests. Existing requests stay
    /// immutable; the daemon hands live capture changes to its retained owner.
    /// Despite the existing name, this is the Local and selected Home union.
    /// Updating private routes never resumes a paused target.
    pub fn set_local_routes(
        &self,
        routes: Vec<ipnetwork::IpNetwork>,
    ) -> Result<(), AttachmentError> {
        let storage = self.inner.capture.try_reserve(
            routes
                .capacity()
                .checked_mul(std::mem::size_of::<ipnetwork::IpNetwork>())
                .and_then(|n| n.checked_add(512))
                .ok_or(AttachmentError::Full)?,
        )?;
        let mut state = self.inner.state.lock().expect("attachment state");
        if state.closed {
            return Err(AttachmentError::Closed);
        }
        state.local_routes = routes;
        state.route_storage = Some(storage);
        Ok(())
    }

    /// Current private-route union (Local and selected Home).
    pub fn local_routes(&self) -> Vec<ipnetwork::IpNetwork> {
        self.inner
            .state
            .lock()
            .expect("attachment state")
            .local_routes
            .clone()
    }

    pub fn capture_release_changes(&self) -> watch::Receiver<u64> {
        self.inner.release_changes.subscribe()
    }

    pub fn set_mode(&self, mode: AttachmentMode) -> Result<(), AttachmentError> {
        let mut state = self.inner.state.lock().expect("attachment state");
        if state.closed {
            return Err(AttachmentError::Closed);
        }
        if state.mode != mode {
            // A Partial reader can be promoted before the first target exists.
            // Every other mode change retains the historical explicit revoke.
            if !(state.mode == AttachmentMode::Native
                && mode == AttachmentMode::ManagedRequired
                && state.request.is_none()
                && state.attempts.iter().all(Option::is_none))
            {
                state.retire_capture();
                if let Some(request) = state.request.take() {
                    request.status.send_replace(RequestStatus::Cancelled);
                }
            }
            state.mode = mode;
            self.inner.publish(&state);
            self.inner.replies.notify_one();
        }
        Ok(())
    }

    /// Synchronous provider call. No JNI, descriptor acquisition or await.
    pub fn request_capture(
        &self,
        config: TunConfig,
    ) -> Result<ConfigurationRequest, AttachmentError> {
        self.request_target_capture(config.clone(), config)
    }

    /// Assigned target configuration and the actor's app-facing projection are
    /// immutable, distinct inputs. The receipt attests only the latter.
    pub fn request_target_capture(
        &self,
        target_config: TunConfig,
        config: TunConfig,
    ) -> Result<ConfigurationRequest, AttachmentError> {
        self.request_configuration(target_config, config, ConfigurationPurpose::Target)
    }

    pub fn request_configuration(
        &self,
        target_config: TunConfig,
        config: TunConfig,
        purpose: ConfigurationPurpose,
    ) -> Result<ConfigurationRequest, AttachmentError> {
        let storage = self.inner.capture.try_reserve(1024)?;
        let bridge = Bridge::new(self.inner.capture.as_ref())?;
        let mut state = self.inner.state.lock().expect("attachment state");
        if state.closed {
            return Err(AttachmentError::Closed);
        }
        if state.mode != AttachmentMode::ManagedRequired {
            return Err(AttachmentError::Disabled);
        }
        if state.paused && purpose != ConfigurationPurpose::Blocking {
            return Err(AttachmentError::Closed);
        }
        if state.request.is_some() {
            return Err(AttachmentError::Busy);
        }
        let id = state
            .next_request
            .checked_add(1)
            .ok_or(AttachmentError::Full)?;
        let (status_tx, status) = watch::channel(RequestStatus::Pending);
        let request = Arc::new(Configuration {
            id,
            purpose,
            config,
            target_config,
            status: status_tx,
            release: watch::channel(CaptureRelease {
                transport_joined: true,
                handover_joined: true,
            })
            .0,
            release_changes: self.inner.release_changes.clone(),
            bridge,
            _storage: storage,
        });
        state.next_request = id;
        state.last_configuration = Arc::downgrade(&request);
        state.request = Some(request.clone());
        self.inner.publish(&state);
        Ok(ConfigurationRequest {
            inner: Arc::downgrade(&self.inner),
            request,
            status,
        })
    }

    pub fn pending_request(&self) -> Option<PendingCaptureRequest> {
        self.inner
            .state
            .lock()
            .expect("attachment state")
            .request
            .clone()
            .map(PendingCaptureRequest)
    }

    pub fn open_capture(
        &self,
        request: Option<&PendingCaptureRequest>,
    ) -> Result<CaptureLease, AttachmentError> {
        let generation = RelayCaptureGeneration::fresh()?;
        let mut state = self.inner.state.lock().expect("attachment state");
        if state.closed {
            return Err(AttachmentError::Closed);
        }
        if state.capture.is_some() {
            return Err(AttachmentError::Busy);
        }
        if let Some(request) = request
            && (state.mode != AttachmentMode::ManagedRequired
                || !state
                    .request
                    .as_ref()
                    .is_some_and(|r| Arc::ptr_eq(r, &request.0)))
        {
            return Err(AttachmentError::Stale);
        }
        state.capture = Some(Capture {
            generation: generation.get(),
            epoch: generation.get(),
            home_epoch: generation.get(),
            predecessor: None,
            config: request.map(|r| r.0.clone()),
            profile: request.map(|r| r.0.config.clone()),
            owner: None,
        });
        self.inner.publish(&state);
        Ok(CaptureLease {
            inner: self.inner.clone(),
            generation: generation.get(),
            unbound: Mutex::new(Some(generation)),
        })
    }

    /// Native capture adapter only, after fd-bound exact VPN observation.
    fn observed_capture(
        &self,
        lease: &CaptureLease,
        interface: &str,
        network_handle: Option<u64>,
        logical_sources: RelaySources,
        sources: RelaySources,
        mtu: u16,
    ) -> Result<CaptureReceipt, AttachmentError> {
        if !Arc::ptr_eq(&self.inner, &lease.inner) {
            return Err(AttachmentError::Stale);
        }
        let mut state = self.inner.state.lock().expect("attachment state");
        let capture = state
            .capture
            .as_mut()
            .filter(|c| c.generation == lease.generation)
            .ok_or(AttachmentError::Stale)?;
        if capture.owner.is_some() {
            return Err(AttachmentError::Busy);
        }
        if let Some(profile) = &capture.profile
            && (profile.mtu != mtu
                || profile.addresses.iter().any(|ip| !sources.contains(*ip))
                || profile.addresses.len()
                    != usize::from(sources.ipv4.is_some()) + usize::from(sources.ipv6.is_some()))
        {
            return Err(AttachmentError::Invalid);
        }
        if capture.config.is_some() && network_handle.is_none() {
            return Err(AttachmentError::Invalid);
        }
        let generation = lease
            .unbound
            .lock()
            .expect("capture generation")
            .take()
            .ok_or(AttachmentError::Stale)?;
        let owner = RelayCaptureOwner::with_sink_identity(
            generation,
            interface,
            network_handle,
            logical_sources,
            sources,
            mtu,
            self.inner.capture.as_ref(),
        )?;
        capture.owner = Some(owner);
        let receipt = CaptureReceipt {
            inner: Arc::downgrade(&self.inner),
            generation: lease.generation,
            configuration: capture
                .config
                .as_ref()
                .map(Arc::downgrade)
                .unwrap_or_default(),
        };
        self.inner.publish(&state);
        Ok(receipt)
    }

    pub fn acknowledge(
        &self,
        request: &PendingCaptureRequest,
        receipt: &CaptureReceipt,
    ) -> Result<(), AttachmentError> {
        self.acknowledge_projection(request, receipt, None)
    }

    /// Capture observation belongs to the frontend, not to a target's request.
    /// Superseding/cancelling a target can leave a fully checked sink useful to
    /// Local. Never grant readiness to that obsolete target in that case.
    pub(crate) fn complete_capture_request(
        &self,
        request: &PendingCaptureRequest,
        receipt: &CaptureReceipt,
        cause: Option<ConfigurationError>,
    ) -> Result<bool, AttachmentError> {
        let mut state = self.inner.state.lock().expect("attachment state");
        if !receipt.matches_capture(&self.inner, &state) {
            return Err(AttachmentError::CaptureUnready);
        }
        if !state
            .request
            .as_ref()
            .is_some_and(|r| Arc::ptr_eq(r, &request.0))
        {
            return Ok(false);
        }
        let capture = state.capture.as_ref().expect("checked capture");
        if !capture
            .config
            .as_ref()
            .is_some_and(|r| Arc::ptr_eq(r, &request.0))
        {
            return Err(AttachmentError::Stale);
        }
        let outcome = ConfigurationOutcome {
            receipt: CaptureReceipt {
                inner: receipt.inner.clone(),
                generation: receipt.generation,
                configuration: Arc::downgrade(&request.0),
            },
            applied: capture.profile.clone().ok_or(AttachmentError::Invalid)?,
            cause,
        };
        request.0.status.send_replace(RequestStatus::Ready(outcome));
        state.request.take();
        self.inner.publish(&state);
        Ok(true)
    }

    pub fn fail_configuration(&self, request: &PendingCaptureRequest, cause: ConfigurationError) {
        let mut state = self.inner.state.lock().expect("attachment state");
        if state
            .request
            .as_ref()
            .is_some_and(|r| Arc::ptr_eq(r, &request.0))
        {
            request.0.status.send_replace(RequestStatus::Failed(cause));
            state.request.take();
            self.inner.publish(&state);
        }
    }

    fn acknowledge_projection(
        &self,
        request: &PendingCaptureRequest,
        receipt: &CaptureReceipt,
        projections: Option<(&TunConfig, &TunConfig)>,
    ) -> Result<(), AttachmentError> {
        self.acknowledge_projection_inner(request, receipt, projections, false)
            .map(|_| ())
    }

    fn acknowledge_projection_inner(
        &self,
        request: &PendingCaptureRequest,
        receipt: &CaptureReceipt,
        projections: Option<(&TunConfig, &TunConfig)>,
        allow_superseded: bool,
    ) -> Result<bool, AttachmentError> {
        let mut state = self.inner.state.lock().expect("attachment state");
        if !receipt.matches_capture(&self.inner, &state)
            || (projections.is_none() && !receipt.matches(&self.inner, &state))
        {
            return Err(AttachmentError::CaptureUnready);
        }
        if !state
            .request
            .as_ref()
            .is_some_and(|r| Arc::ptr_eq(r, &request.0))
        {
            return if allow_superseded {
                Ok(false)
            } else {
                Err(AttachmentError::Stale)
            };
        }
        let capture = state.capture.as_ref().expect("matching receipt");
        let matches = match projections {
            Some((observed, intended)) => {
                capture
                    .owner
                    .as_ref()
                    .and_then(|owner| owner.capability().sink())
                    .is_some_and(|sink| sink.identity().network_handle.is_some())
                    && capture
                        .profile
                        .as_ref()
                        .is_some_and(|profile| profile.same_android_config(observed))
                    && observed.same_android_config(intended)
            }
            None => {
                capture
                    .config
                    .as_ref()
                    .is_some_and(|r| r.config.same_android_config(&request.0.config))
                    && capture
                        .profile
                        .as_ref()
                        .is_none_or(|profile| profile.same_android_config(&request.0.config))
            }
        };
        if !matches {
            return Err(AttachmentError::Stale);
        }
        let receipt = CaptureReceipt {
            inner: receipt.inner.clone(),
            generation: receipt.generation,
            configuration: Arc::downgrade(&request.0),
        };
        let applied = capture
            .profile
            .clone()
            .unwrap_or_else(|| request.0.config.clone());
        request
            .0
            .status
            .send_replace(RequestStatus::Ready(ConfigurationOutcome {
                receipt,
                applied: applied.clone(),
                cause: None,
            }));
        let previous = state
            .capture
            .as_mut()
            .expect("matching receipt")
            .config
            .replace(request.0.clone());
        state.capture.as_mut().expect("matching receipt").profile = Some(applied);
        if let Some(previous) = previous
            && !Arc::ptr_eq(&previous, &request.0)
        {
            state.retire_unattached_bridge(&previous);
        }
        state.request.take();
        self.inner.publish(&state);
        Ok(true)
    }

    pub fn acquire(&self, receipt: &CaptureReceipt) -> Result<TransportPair, AttachmentError> {
        let request = receipt.target_configuration()?;
        let config = &request.target_config;
        let sources = RelaySources {
            ipv4: config.addresses.iter().find_map(|ip| {
                if let std::net::IpAddr::V4(ip) = ip {
                    Some(*ip)
                } else {
                    None
                }
            }),
            ipv6: config.addresses.iter().find_map(|ip| {
                if let std::net::IpAddr::V6(ip) = ip {
                    Some(*ip)
                } else {
                    None
                }
            }),
        };
        self.acquire_target(receipt, RelayTargetId::MULLVAD, sources, config.mtu)
    }

    /// Attach an independently owned target to this session. Source/MTU belong
    /// to the target, not to the app-facing capture identity.
    pub fn acquire_target(
        &self,
        receipt: &CaptureReceipt,
        target: RelayTargetId,
        sources: RelaySources,
        mtu: u16,
    ) -> Result<TransportPair, AttachmentError> {
        receipt.target_configuration()?;
        let bridge = if target == RelayTargetId::MULLVAD {
            receipt.target_configuration()?.bridge.clone()
        } else {
            Bridge::new(self.inner.capture.as_ref())?
        };
        let mut state = self.inner.state.lock().expect("attachment state");
        if state.paused && target == RelayTargetId::MULLVAD {
            return Err(AttachmentError::OrdinaryUnready);
        }
        if !receipt.matches(&self.inner, &state) {
            return Err(AttachmentError::CaptureUnready);
        }
        let request = state
            .capture
            .as_ref()
            .and_then(|c| c.config.as_ref())
            .filter(|r| {
                receipt
                    .configuration
                    .upgrade()
                    .is_some_and(|expected| Arc::ptr_eq(r, &expected))
                    && matches!(&*r.status.borrow(), RequestStatus::Ready(outcome) if outcome.cause.is_none())
            })
            .cloned()
            .ok_or(AttachmentError::CaptureUnready)?;
        self.attach(&mut state, target, sources, mtu, bridge, Some(request))
    }

    /// Borrow the exact bound sink independently of any configuration request.
    /// The daemon still owns policy and must select this Home profile before
    /// acquiring a carrier. An unbound or suspended capture cannot admit one.
    pub fn home_admission(&self) -> Option<HomeCaptureAdmission> {
        self.inner.home_changes.borrow().clone()
    }

    /// Borrow the existing observed capture for a diagnostic DNS query.
    /// The DNS path must still admit the query against the live sink.
    #[cfg(target_os = "android")]
    pub fn diagnostic_capture(&self) -> Option<talpid_types::relay_flow::RelayCapture> {
        let state = self.inner.state.lock().expect("attachment state");
        Some(state.home_capture()?.owner.as_ref()?.capability())
    }

    /// Classifier probe only; the packet lease independently checks exact admission.
    pub fn home_ready(&self) -> bool {
        self.target_ready(RelayTargetId::HOME)
    }

    /// Classifier probe for any target slot; the packet lease independently checks exact admission.
    pub fn target_ready(&self, target: RelayTargetId) -> bool {
        self.inner
            .state
            .lock()
            .expect("attachment state")
            .attempt(target)
            .is_some_and(|attempt| attempt.owner.capability().current())
    }

    /// Watch exact Home sink epochs, not Ordinary readiness. A rollback
    /// publishes a new admission even when the same descriptor is restored.
    pub fn home_admission_changes(&self) -> watch::Receiver<Option<HomeCaptureAdmission>> {
        self.inner.home_changes.subscribe()
    }

    /// Attach Home without borrowing or delaying any Mullvad request.
    pub fn acquire_home(
        &self,
        admission: HomeCaptureAdmission,
        sources: RelaySources,
        mtu: u16,
    ) -> Result<TransportPair, AttachmentError> {
        self.acquire_independent(admission, RelayTargetId::HOME, sources, mtu)
    }

    /// Attach any independent auxiliary target without borrowing or delaying a Mullvad request.
    pub fn acquire_independent(
        &self,
        admission: HomeCaptureAdmission,
        target: RelayTargetId,
        sources: RelaySources,
        mtu: u16,
    ) -> Result<TransportPair, AttachmentError> {
        if target == RelayTargetId::MULLVAD {
            return Err(AttachmentError::Invalid);
        }
        let bridge = Bridge::new(self.inner.capture.as_ref())?;
        let mut state = self.inner.state.lock().expect("attachment state");
        if !Weak::ptr_eq(&admission.inner, &Arc::downgrade(&self.inner))
            || !state
                .home_capture()
                .is_some_and(|capture| capture.home_epoch == admission.epoch)
        {
            return Err(AttachmentError::CaptureUnready);
        }
        self.attach(&mut state, target, sources, mtu, bridge, None)
    }

    fn attach(
        &self,
        state: &mut State,
        target: RelayTargetId,
        sources: RelaySources,
        mtu: u16,
        bridge: Arc<Bridge>,
        configuration: Option<Arc<Configuration>>,
    ) -> Result<TransportPair, AttachmentError> {
        if state.attempt(target).is_some() {
            return Err(AttachmentError::Busy);
        }
        let slot = state
            .attempts
            .iter()
            .position(Option::is_none)
            .ok_or(AttachmentError::Full)?;
        let id = state
            .next_attempt
            .checked_add(1)
            .ok_or(AttachmentError::Full)?;
        let owner = state
            .capture
            .as_ref()
            .and_then(|c| c.owner.as_ref())
            .ok_or(AttachmentError::CaptureUnready)?
            .open_target(target, sources, mtu, self.inner.capture.as_ref())?;
        if let Some(configuration) = &configuration {
            configuration.update_release(|release| release.transport_joined = false);
        }
        let attempt = Arc::new(Attempt {
            id,
            target,
            configuration,
            owner,
            bridge: bridge.clone(),
            cancelled: watch::channel(false).0,
            connected_dns: Mutex::new(None),
            parent_target: Mutex::new(None),
            managed_udp_count: AtomicUsize::new(0),
            _storage: bridge._storage.clone(),
        });
        bridge.queues.lock().expect("attachment queues").retired = false;
        let control = || AttemptControl {
            inner: Arc::downgrade(&self.inner),
            attempt: attempt.clone(),
        };
        let pair = TransportPair {
            control: control(),
            receive: TransportReceive { control: control() },
            send: TransportSend { control: control() },
        };
        state.next_attempt = id;
        state.attempts[slot] = Some(attempt);
        log::debug!("router-target attempt={id} target={target:?} sources={sources:?} mtu={mtu}");
        self.inner.publish(state);
        Ok(pair)
    }

    pub fn close(&self) {
        let mut state = self.inner.state.lock().expect("attachment state");
        state.closed = true;
        state.retire_capture();
        if let Some(request) = state.request.take() {
            request.status.send_replace(RequestStatus::Cancelled);
        }
        self.inner.publish(&state);
        self.inner.replies.notify_one();
    }

    /// Capture the provider's cleanup authority before dispatching its operation.
    /// An empty selection stays empty even if a later request opens a target.
    pub fn transport_cleanup(&self) -> TransportCleanup {
        let state = self.inner.state.lock().expect("attachment state");
        let request = state.request.as_ref().or_else(|| {
            state
                .capture
                .as_ref()
                .and_then(|capture| capture.config.as_ref())
        });
        TransportCleanup {
            inner: Arc::downgrade(&self.inner),
            request: request
                .map(Arc::downgrade)
                .unwrap_or_else(|| state.last_configuration.clone()),
        }
    }

    /// Revoke ordinary output before requesting TSM teardown. Capture/platform
    /// release remains owned by the retained frontend and its joined stop.
    pub fn pause_transport(&self) {
        let mut state = self.inner.state.lock().expect("attachment state");
        state.paused = true;
        if let Some(config) = state
            .capture
            .as_ref()
            .and_then(|capture| capture.config.as_ref())
        {
            config.update_release(|release| release.handover_joined = false);
            state.retire_unattached_bridge(config);
        }
        if let Some(request) = state.request.take() {
            request.update_release(|release| release.handover_joined = false);
            request.status.send_replace(RequestStatus::Cancelled);
            state.retire_unattached_bridge(&request);
        }
        state.detach_target(RelayTargetId::MULLVAD);
        self.inner.publish(&state);
        self.inner.replies.notify_one();
    }

    /// A reused sink can still hold an exact request even when its current
    /// platform profile is request-independent. Teardown can defer its release.
    pub fn capture_holds_request(&self, request: &PendingCaptureRequest) -> bool {
        self.inner
            .state
            .lock()
            .expect("attachment state")
            .capture
            .as_ref()
            .and_then(|capture| capture.config.as_ref())
            .is_some_and(|bound| Arc::ptr_eq(bound, &request.0))
    }

    /// Release an explicit admission stop for a new Connect. The TSM owns old
    /// target cleanup; this does not revive any retired attempt or await capture.
    pub fn resume_transport(&self) -> Result<(), AttachmentError> {
        let mut state = self.inner.state.lock().expect("attachment state");
        if state.closed {
            return Err(AttachmentError::Closed);
        }
        state.paused = false;
        Ok(())
    }
}

impl CaptureReceipt {
    // Every target shares the same successful configuration admission contract;
    // a blocking or fallback-error receipt is Local-only regardless of target ID.
    fn target_configuration(&self) -> Result<Arc<Configuration>, AttachmentError> {
        let request = self
            .configuration
            .upgrade()
            .ok_or(AttachmentError::CaptureUnready)?;
        if request.purpose != ConfigurationPurpose::Target
            || !matches!(&*request.status.borrow(), RequestStatus::Ready(outcome) if outcome.cause.is_none())
        {
            return Err(AttachmentError::CaptureUnready);
        }
        Ok(request)
    }
    fn matches(&self, inner: &Arc<Inner>, state: &State) -> bool {
        self.matches_capture(inner, state)
            && state
                .capture
                .as_ref()
                .is_some_and(|capture| capture.config.is_some())
    }
    fn matches_capture(&self, inner: &Arc<Inner>, state: &State) -> bool {
        Weak::ptr_eq(&self.inner, &Arc::downgrade(inner))
            && !state.closed
            && state.mode == AttachmentMode::ManagedRequired
            && state.capture.as_ref().is_some_and(|c| {
                c.epoch == self.generation
                    && c.owner
                        .as_ref()
                        .is_some_and(|owner| owner.capability().sink().is_some())
            })
    }
    pub fn current(&self) -> bool {
        self.inner.upgrade().is_some_and(|inner| {
            self.matches(&inner, &inner.state.lock().expect("attachment state"))
        })
    }

    /// Borrow the existing fd epoch only when its full observed configuration
    /// matches the new request. A route/DNS/source change needs a fresh epoch.
    pub fn acknowledge(&self, request: &PendingCaptureRequest) -> Result<(), AttachmentError> {
        let inner = self.inner.upgrade().ok_or(AttachmentError::Closed)?;
        AttachmentBroker { inner }.acknowledge(request, self)
    }
    pub fn generation(&self) -> u64 {
        self.generation
    }
}

impl PendingCaptureRequest {
    /// True only after this exact request received a successful capture receipt.
    /// The receipt may since have become stale; this does not grant sink authority.
    pub fn was_acknowledged(&self) -> bool {
        matches!(&*self.0.status.borrow(), RequestStatus::Ready(outcome) if outcome.cause.is_none())
    }

    pub fn purpose(&self) -> ConfigurationPurpose {
        self.0.purpose
    }
    pub fn fail(&self, broker: &AttachmentBroker, cause: ConfigurationError) {
        broker.fail_configuration(self, cause);
    }
    pub fn id(&self) -> u64 {
        self.0.id
    }
    pub fn config(&self) -> &TunConfig {
        &self.0.config
    }
    pub fn target_config(&self) -> &TunConfig {
        &self.0.target_config
    }
    /// The daemon holds this stage before revoking an attempt for a normal TSM
    /// handover. A transport's own cleanup cannot bypass the actor's joined ack.
    pub fn defer_release(&self) {
        self.0
            .update_release(|release| release.handover_joined = false);
    }
    /// Called only at an observed joined TSM boundary, never at Disconnecting.
    pub fn handover_joined(&self) {
        self.0.update_release(|release| {
            release.transport_joined = true;
            release.handover_joined = true;
        });
    }
    pub fn release_ready(&self) -> bool {
        self.0.release_ready()
    }
    pub async fn wait_release(&self) {
        let mut changes = self.0.release.subscribe();
        while !self.0.release_ready() {
            let _ = changes.changed().await;
        }
    }

    /// Once a successor sink is ready, this epoch owns no transport resource.
    /// Explicit TSM teardown still withholds its platform release until joined.
    pub async fn wait_epoch_release(&self) {
        let mut updates = self.0.release.subscribe();
        while !updates.borrow_and_update().handover_joined {
            if updates.changed().await.is_err() {
                break;
            }
        }
    }
}

impl ConfigurationRequest {
    /// Opaque request identity for observations; it carries no authority.
    pub fn id(&self) -> u64 {
        self.request.id
    }
    /// Borrow this operation's cancellation identity, never a later selection.
    pub fn cleanup(&self) -> TransportCleanup {
        TransportCleanup {
            inner: self.inner.clone(),
            request: Arc::downgrade(&self.request),
        }
    }
    /// The transport owner calls this only after its device and private control
    /// tasks have joined. Cancellation/retirement alone never acknowledge it.
    pub fn transport_joined(&self) {
        self.request
            .update_release(|release| release.transport_joined = true);
    }
    pub async fn configured(&mut self) -> Result<CaptureReceipt, ConfigurationError> {
        let outcome = self.configured_result().await?;
        match outcome.cause {
            Some(error) => Err(error),
            None => Ok(outcome.receipt),
        }
    }
    pub async fn configured_result(&mut self) -> Result<ConfigurationOutcome, ConfigurationError> {
        loop {
            let status = self.status.borrow_and_update().clone();
            match status {
                RequestStatus::Pending => {}
                RequestStatus::Ready(outcome) => {
                    return if outcome.receipt.current() || outcome.cause.is_some() {
                        Ok(outcome)
                    } else {
                        Err(AttachmentError::CaptureUnready.into())
                    };
                }
                RequestStatus::Cancelled => return Err(AttachmentError::Closed.into()),
                RequestStatus::Failed(cause) => return Err(cause),
            }
            self.status
                .changed()
                .await
                .map_err(|_| AttachmentError::Closed)?;
        }
    }
    pub fn cancel(&self) {
        cancel_configuration(&self.inner, &self.request);
    }
}

impl TransportCleanup {
    /// TSM invokes this only after its previous tunnel monitor has joined (or
    /// in Error, where none exists). It is not a public state transition.
    pub fn tsm_joined(&self) {
        if let Some(request) = self.request.upgrade() {
            request.update_release(|release| {
                release.transport_joined = true;
                release.handover_joined = true;
            });
        }
    }
    pub fn cancel(&self) {
        if let Some(request) = self.request.upgrade() {
            cancel_configuration(&self.inner, &request);
        }
    }
}

fn cancel_configuration(inner: &Weak<Inner>, request: &Arc<Configuration>) {
    if let Some(inner) = inner.upgrade() {
        let mut state = inner.state.lock().expect("attachment state");
        if state
            .request
            .as_ref()
            .is_some_and(|r| Arc::ptr_eq(r, request))
        {
            state.request.take();
        }
        if state
            .attempt(RelayTargetId::MULLVAD)
            .and_then(|attempt| attempt.configuration.as_ref())
            .is_some_and(|configuration| Arc::ptr_eq(configuration, request))
        {
            state.detach_target(RelayTargetId::MULLVAD);
        }
        request.status.send_replace(RequestStatus::Cancelled);
        request.bridge.retire();
        inner.publish(&state);
        inner.replies.notify_one();
    }
}
impl Drop for ConfigurationRequest {
    fn drop(&mut self) {
        self.cancel();
    }
}

impl CaptureLease {
    /// The fd owner records the actual Builder profile before binding that exact
    /// epoch. Requested configuration stays immutable, including fallback cause.
    pub(crate) fn applied_profile(
        &self,
        epoch: u64,
        profile: TunConfig,
    ) -> Result<(), AttachmentError> {
        let mut state = self.inner.state.lock().expect("attachment state");
        let capture = state
            .capture
            .as_mut()
            .filter(|c| c.generation == self.generation && c.epoch == epoch)
            .ok_or(AttachmentError::Stale)?;
        capture.profile = Some(profile);
        Ok(())
    }
    pub(crate) fn changes(&self) -> watch::Receiver<BrokerSnapshot> {
        self.inner.changes.subscribe()
    }
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Allocate the successor epoch before platform work. Actual MTU and exposed
    /// sources belong to the sink, not the fixed logical Local session.
    pub fn begin_handover(
        &self,
        request: Option<&PendingCaptureRequest>,
        sources: RelaySources,
        mtu: u16,
    ) -> Result<CaptureEpochChange, AttachmentError> {
        let generation = RelayCaptureGeneration::fresh()?;
        let mut state = self.inner.state.lock().expect("attachment state");
        if state.closed {
            return Err(AttachmentError::Closed);
        }
        if let Some(request) = request
            && (state.mode != AttachmentMode::ManagedRequired
                || !state
                    .request
                    .as_ref()
                    .is_some_and(|r| Arc::ptr_eq(r, &request.0)))
        {
            return Err(AttachmentError::Stale);
        }
        let capture = state
            .capture
            .as_mut()
            .filter(|c| c.generation == self.generation)
            .ok_or(AttachmentError::Stale)?;
        if capture.predecessor.is_some() {
            return Err(AttachmentError::Busy);
        }
        let owner = capture
            .owner
            .as_ref()
            .ok_or(AttachmentError::CaptureUnready)?;
        if sources
            .ipv4
            .is_some_and(|ip| owner.identity().sources.ipv4 != Some(ip))
            || sources
                .ipv6
                .is_some_and(|ip| owner.identity().sources.ipv6 != Some(ip))
            || mtu == 0
            || (sources.ipv4.is_none() && sources.ipv6.is_none())
            || request.is_some_and(|request| {
                request.config().mtu != mtu
                    || request.config().addresses.len()
                        != usize::from(sources.ipv4.is_some()) + usize::from(sources.ipv6.is_some())
                    || request
                        .config()
                        .addresses
                        .iter()
                        .any(|source| !sources.contains(*source))
            })
        {
            return Err(AttachmentError::Invalid);
        }
        let predecessor = owner
            .capability()
            .sink()
            .ok_or(AttachmentError::CaptureUnready)?;
        owner.suspend_sink(&predecessor)?;
        let previous_config = capture.config.take();
        let previous_profile = capture.profile.take();
        capture.predecessor = Some(capture.epoch);
        capture.epoch = generation.get();
        // Unlike the scheduler's capture epoch, an old Home admission cannot
        // revive on rollback. Retire its queued traffic before releasing the lock.
        capture.home_epoch = generation.get();
        capture.config = request.map(|request| request.0.clone());
        capture.profile = request.map(|request| request.0.config.clone());
        let change = CaptureEpochChange {
            inner: self.inner.clone(),
            session: self.generation,
            generation: generation.get(),
            predecessor,
            previous_config,
            previous_profile,
            sources,
            mtu,
            unbound: Mutex::new(Some(generation)),
            completed: false,
        };
        for slot in &mut state.attempts {
            if slot
                .as_ref()
                .is_some_and(|attempt| attempt.configuration.is_none())
            {
                slot.take().expect("independent target").retire();
            }
        }
        self.inner.publish(&state);
        self.inner.replies.notify_one();
        Ok(change)
    }

    /// A new target request may borrow this already observed fd epoch only for
    /// an exactly equal configuration. Changes need the owner's handover path.
    pub fn acknowledge_request(
        &self,
        request: &PendingCaptureRequest,
    ) -> Result<(), AttachmentError> {
        self.acknowledge_router_request(request, None)
    }

    /// The retained native owner may lend an already observed request-independent
    /// router epoch only after comparing its exact platform projection. This is
    /// not exposed to providers or callers holding merely a target request.
    pub(crate) fn acknowledge_router_request(
        &self,
        request: &PendingCaptureRequest,
        projections: Option<(&TunConfig, &TunConfig)>,
    ) -> Result<(), AttachmentError> {
        let receipt = CaptureReceipt {
            inner: Arc::downgrade(&self.inner),
            generation: self
                .inner
                .state
                .lock()
                .expect("attachment state")
                .capture
                .as_ref()
                .filter(|c| c.generation == self.generation)
                .map(|c| c.epoch)
                .ok_or(AttachmentError::Stale)?,
            configuration: Weak::new(),
        };
        AttachmentBroker {
            inner: self.inner.clone(),
        }
        .acknowledge_projection(request, &receipt, projections)
    }
    /// A feed retains this weak revoker, never the capture owner itself.
    pub fn revoker(&self) -> impl Fn() + Send + Sync + 'static {
        epoch_revoker(&self.inner, self.generation, self.generation)
    }
    /// Capture-adapter entry after exact fd/network/config observation. This
    /// consumes the unrepeatable identity token; loss requires joined replacement.
    pub fn bind_observed_identity(
        &self,
        interface: &str,
        network_handle: u64,
        sources: RelaySources,
        mtu: u16,
    ) -> Result<CaptureReceipt, AttachmentError> {
        AttachmentBroker {
            inner: self.inner.clone(),
        }
        .observed_capture(self, interface, Some(network_handle), sources, sources, mtu)
    }
    /// Partial uses the same logical lease and checked sink without acquiring a
    /// NetworkCallback dependency. The fd name and plain-IP format are native.
    pub fn bind_partial_identity(
        &self,
        interface: &str,
        sources: RelaySources,
        mtu: u16,
    ) -> Result<CaptureReceipt, AttachmentError> {
        AttachmentBroker {
            inner: self.inner.clone(),
        }
        .observed_capture(self, interface, None, sources, sources, mtu)
    }

    /// The frontend owns the fixed logical pair independently of the families
    /// exposed by this actual descriptor. Generic broker clients retain their
    /// supplied logical identity instead.
    pub(crate) fn bind_frontend_identity(
        &self,
        interface: &str,
        network_handle: Option<u64>,
        sources: RelaySources,
        mtu: u16,
    ) -> Result<CaptureReceipt, AttachmentError> {
        AttachmentBroker {
            inner: self.inner.clone(),
        }
        .observed_capture(
            self,
            interface,
            network_handle,
            crate::tun_provider::transport::ROUTER_SOURCES,
            sources,
            mtu,
        )
    }
    pub fn retire(&self) {
        let mut state = self.inner.state.lock().expect("attachment state");
        if state
            .capture
            .as_ref()
            .is_some_and(|c| c.generation == self.generation)
        {
            state.retire_capture();
        }
        self.inner.publish(&state);
        self.inner.replies.notify_one();
    }
    pub fn try_send(&self, bytes: &[u8]) -> Result<(), AttachmentError> {
        self.try_send_to(RelayTargetId::MULLVAD, bytes)
    }

    pub fn try_send_to(&self, target: RelayTargetId, bytes: &[u8]) -> Result<(), AttachmentError> {
        self.ingress(target, bytes)?.try_send()
    }

    pub fn ingress(
        &self,
        target: RelayTargetId,
        bytes: &[u8],
    ) -> Result<PendingIngress, AttachmentError> {
        self.pending_ingress(target, None, None, |buffers| {
            RelayBuffer::copy_from(bytes, buffers).map(OutboundPacket::Ordinary)
        })
    }

    pub(crate) fn ingress_packet(
        &self,
        target: RelayTargetId,
        source: std::net::IpAddr,
        bytes: &[u8],
    ) -> Result<PendingIngress, AttachmentError> {
        self.pending_ingress(target, Some(source), None, |buffers| {
            RelayBuffer::copy_from(bytes, buffers).map(OutboundPacket::Ordinary)
        })
    }

    pub(crate) fn ingress_original(
        &self,
        source: std::net::IpAddr,
        original: RelayIngressOriginal,
    ) -> Result<PendingIngress, AttachmentError> {
        self.pending_ingress(RelayTargetId::MULLVAD, Some(source), None, |buffers| {
            original.copy_to(buffers).map(OutboundPacket::Original)
        })
    }

    /// Queue internally originated traffic on its exact already-active attempt.
    /// Unlike ordinary capture ingress, this may not borrow a pending target.
    pub fn ingress_pinned(
        &self,
        context: &RelaySocketContext,
        original: RelayIngressOriginal,
    ) -> Result<PendingIngress, AttachmentError> {
        pinned_ingress(&self.inner, self.generation, context, original)
    }

    fn pending_ingress(
        &self,
        target: RelayTargetId,
        source: Option<std::net::IpAddr>,
        pinned: Option<&RelaySocketContext>,
        copy: impl FnOnce(&dyn RelayBufferAllocator) -> Result<OutboundPacket, RelayFlowError>,
    ) -> Result<PendingIngress, AttachmentError> {
        select_pending_ingress(&self.inner, self.generation, target, source, pinned, copy)
    }
}

fn pinned_ingress(
    inner: &Arc<Inner>,
    generation: u64,
    context: &RelaySocketContext,
    original: RelayIngressOriginal,
) -> Result<PendingIngress, AttachmentError> {
    let source = talpid_netstack::raw_packet::inspect(original.bytes())
        .ok()
        .and_then(|packet| packet.source())
        .filter(|source| context.sink().identity().sources.contains(*source))
        .ok_or(AttachmentError::Invalid)?;
    select_pending_ingress(
        inner,
        generation,
        context.target(),
        Some(source),
        Some(context),
        |buffers| {
            context
                .ingress(original.copy_to(buffers)?)
                .map(OutboundPacket::Pinned)
        },
    )
}

fn select_pending_ingress(
    inner: &Arc<Inner>,
    generation: u64,
    target: RelayTargetId,
    source: Option<std::net::IpAddr>,
    pinned: Option<&RelaySocketContext>,
    copy: impl FnOnce(&dyn RelayBufferAllocator) -> Result<OutboundPacket, RelayFlowError>,
) -> Result<PendingIngress, AttachmentError> {
    let state = inner.state.lock().expect("attachment state");
    if !state
        .capture
        .as_ref()
        .is_some_and(|c| c.generation == generation)
    {
        return Err(AttachmentError::Stale);
    }
    let capture = state.capture.as_ref().expect("checked capture");
    let sink = capture
        .owner
        .as_ref()
        .and_then(|owner| owner.capability().sink())
        .ok_or(AttachmentError::OrdinaryUnready)?;
    let attempt = state.attempt(target);
    if pinned.is_some_and(|context| {
        !sink.same_sink(context.sink())
            || !attempt.is_some_and(|attempt| context.matches_attempt(&attempt.owner.capability()))
    }) {
        return Err(AttachmentError::Stale);
    }
    let (request, bridge) = if let Some(attempt) = attempt {
        (None, &attempt.bridge)
    } else if target == RelayTargetId::MULLVAD && !state.paused {
        let request = capture
            .config
            .as_ref()
            .ok_or(AttachmentError::OrdinaryUnready)?;
        (Some(request), &request.bridge)
    } else {
        return Err(AttachmentError::OrdinaryUnready);
    };
    if request.is_some_and(|request| {
            request.purpose != ConfigurationPurpose::Target
                || !matches!(&*request.status.borrow(), RequestStatus::Ready(outcome) if outcome.cause.is_none())
        })
        {
            return Err(AttachmentError::OrdinaryUnready);
        }
    // The fixed capture addresses may include a family added solely for
    // private routing. Check the exact Ordinary request before queueing.
    if target == RelayTargetId::MULLVAD
        && source.is_some_and(|source| {
            !attempt
                .and_then(|attempt| attempt.configuration.as_ref())
                .or(request)
                .is_some_and(|configuration| {
                    configuration
                        .target_config
                        .addresses
                        .iter()
                        .any(|assigned| assigned.is_ipv4() == source.is_ipv4())
                })
        })
    {
        return Err(AttachmentError::Invalid);
    }
    let queues = bridge.queues.lock().expect("attachment queues");
    if queues.retired {
        return Err(AttachmentError::Stale);
    }
    let packet = copy(inner.application.as_ref()).map_err(|error| {
        if error == RelayFlowError::Full {
            inner.admission_refusals.fetch_add(1, Ordering::Relaxed);
        }
        AttachmentError::from(error)
    })?;
    let pmtu_feedback = target != RelayTargetId::MULLVAD;
    let blocking_backpressure = target == RelayTargetId::MULLVAD || pinned.is_some();
    Ok(PendingIngress {
        inner: Arc::downgrade(inner),
        request: request.cloned(),
        target,
        pmtu_feedback,
        blocking_backpressure,
        bridge: bridge.clone(),
        generation: queues.generation,
        sink,
        packet: Some(packet),
    })
}

impl CaptureLease {
    /// Checked Local sink authority, independent of every target's readiness.
    pub fn capability(&self) -> Option<RelayCapture> {
        let state = self.inner.state.lock().expect("attachment state");
        if !state
            .capture
            .as_ref()
            .is_some_and(|c| c.generation == self.generation)
        {
            return None;
        }
        Some(state.capture.as_ref()?.owner.as_ref()?.capability())
    }
    /// Event-driven, cancellation-safe receive. An empty queue never polls on a
    /// timer; configuration, cancellation and new replies wake the capture owner.
    pub async fn reply(&self) -> Result<AttachmentReply, AttachmentError> {
        loop {
            let wake = self.inner.replies.notified();
            {
                let mut state = self.inner.state.lock().expect("attachment state");
                if !state
                    .capture
                    .as_ref()
                    .is_some_and(|c| c.generation == self.generation)
                {
                    return Err(AttachmentError::Stale);
                }
                for offset in 0..MAX_TARGETS {
                    let index = (state.next_reply + offset) % MAX_TARGETS;
                    let Some(attempt) = state.attempts[index].clone() else {
                        continue;
                    };
                    let packet = attempt
                        .bridge
                        .queues
                        .lock()
                        .expect("attachment queues")
                        .inbound
                        .pop_front();
                    if let Some(packet) = packet {
                        attempt.bridge.wake();
                        state.next_reply = (index + 1) % MAX_TARGETS;
                        return Ok(AttachmentReply {
                            inner: Arc::downgrade(&self.inner),
                            attempt: attempt.clone(),
                            packet,
                        });
                    }
                }
            }
            wake.await;
        }
    }
}

fn epoch_revoker(
    inner: &Arc<Inner>,
    session: u64,
    epoch: u64,
) -> impl Fn() + Send + Sync + 'static {
    let inner = Arc::downgrade(inner);
    move || {
        if let Some(inner) = inner.upgrade() {
            let mut state = inner.state.lock().expect("attachment state");
            if state
                .capture
                .as_ref()
                .is_some_and(|c| c.generation == session && c.epoch == epoch)
            {
                state.retire_capture();
            }
            inner.publish(&state);
            inner.replies.notify_one();
        }
    }
}

impl CaptureEpochChange {
    pub(crate) fn predecessor_request(&self) -> Option<PendingCaptureRequest> {
        self.previous_config.clone().map(PendingCaptureRequest)
    }
    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub async fn wait_predecessor_release(&self) {
        if let Some(config) = &self.previous_config {
            PendingCaptureRequest(config.clone())
                .wait_epoch_release()
                .await;
        }
    }

    pub fn revoker(&self) -> impl Fn() + Send + Sync + 'static {
        epoch_revoker(&self.inner, self.session, self.generation)
    }

    pub fn bind_identity(
        &self,
        interface: &str,
        network_handle: Option<u64>,
        sources: RelaySources,
        mtu: u16,
    ) -> Result<CaptureReceipt, AttachmentError> {
        let mut state = self.inner.state.lock().expect("attachment state");
        let capture = state
            .capture
            .as_mut()
            .filter(|c| c.generation == self.session && c.epoch == self.generation)
            .ok_or(AttachmentError::Stale)?;
        let owner = capture
            .owner
            .as_ref()
            .ok_or(AttachmentError::CaptureUnready)?;
        // Validate before consuming the one-shot token so an invalid observation
        // cannot be mistaken for an already adopted descriptor.
        if capture
            .profile
            .as_ref()
            .map_or(sources != self.sources || mtu != self.mtu, |profile| {
                profile.mtu != mtu
                    || profile.addresses.len()
                        != usize::from(sources.ipv4.is_some()) + usize::from(sources.ipv6.is_some())
                    || profile.addresses.iter().any(|ip| !sources.contains(*ip))
            })
            || (capture.config.is_some() && network_handle.is_none())
        {
            return Err(AttachmentError::Invalid);
        }
        let token = self
            .unbound
            .lock()
            .expect("capture epoch")
            .take()
            .ok_or(AttachmentError::Stale)?;
        owner.bind_sink(
            token,
            interface,
            network_handle,
            sources,
            mtu,
            self.inner.capture.as_ref(),
        )?;
        let receipt = CaptureReceipt {
            inner: Arc::downgrade(&self.inner),
            generation: self.generation,
            configuration: capture
                .config
                .as_ref()
                .map(Arc::downgrade)
                .unwrap_or_default(),
        };
        // Binding makes rollback impossible. Only now retire an unattached
        // predecessor queue; a positive pre-establish rollback keeps it intact.
        if let Some(previous) = &self.previous_config {
            state.retire_unattached_bridge(previous);
        }
        self.inner.publish(&state);
        self.inner.replies.notify_one();
        Ok(receipt)
    }

    /// Called after the old reactor/fd are dropped and its exact platform finish
    /// succeeds. Failed finish retains this transaction and blocks a third epoch.
    pub fn finish(&mut self) -> Result<(), AttachmentError> {
        if self
            .previous_config
            .as_ref()
            .is_some_and(|config| !config.epoch_release_ready())
        {
            return Err(AttachmentError::Busy);
        }
        let mut state = self.inner.state.lock().expect("attachment state");
        let capture = state
            .capture
            .as_mut()
            .filter(|c| c.generation == self.session && c.epoch == self.generation)
            .ok_or(AttachmentError::Stale)?;
        if capture
            .owner
            .as_ref()
            .and_then(|owner| owner.capability().sink())
            .is_none()
        {
            return Err(AttachmentError::CaptureUnready);
        }
        capture.predecessor = None;
        self.completed = true;
        self.inner.publish(&state);
        Ok(())
    }

    /// Requires positive pre-establish platform evidence and revalidated old
    /// observation. This never succeeds after binding a successor or retirement.
    pub fn rollback(&mut self) -> Result<(), AttachmentError> {
        let mut state = self.inner.state.lock().expect("attachment state");
        let capture = state
            .capture
            .as_mut()
            .filter(|c| c.generation == self.session && c.epoch == self.generation)
            .ok_or(AttachmentError::Stale)?;
        capture
            .owner
            .as_ref()
            .ok_or(AttachmentError::CaptureUnready)?
            .resume_sink(&self.predecessor)?;
        capture.epoch = capture.predecessor.take().ok_or(AttachmentError::Stale)?;
        capture.config = self.previous_config.take();
        capture.profile = self.previous_profile.take();
        self.completed = true;
        self.inner.publish(&state);
        self.inner.replies.notify_one();
        Ok(())
    }
}

impl Drop for CaptureEpochChange {
    fn drop(&mut self) {
        if !self.completed {
            (epoch_revoker(&self.inner, self.session, self.generation))();
            // The failed transaction also owns an unattached predecessor's
            // pending data. It is no longer reachable through current capture.
            if let Some(previous) = &self.previous_config {
                previous.bridge.retire();
            }
        }
    }
}

impl Drop for CaptureLease {
    fn drop(&mut self) {
        self.retire();
    }
}

impl PendingIngress {
    pub fn try_send(&mut self) -> Result<(), AttachmentError> {
        let inner = self.inner.upgrade().ok_or(AttachmentError::Closed)?;
        let state = inner.state.lock().expect("attachment state");
        if state.closed {
            return Err(AttachmentError::Closed);
        }
        let current = state
            .capture
            .as_ref()
            .and_then(|capture| capture.owner.as_ref())
            .and_then(|owner| owner.capability().sink());
        let attached = state
            .attempt(self.target)
            .filter(|attempt| Arc::ptr_eq(&attempt.bridge, &self.bridge));
        if !current.is_some_and(|sink| sink.same_sink(&self.sink))
            || (attached.is_none()
                && self.request.as_ref().is_none_or(|request| {
                    matches!(
                        &*request.status.borrow(),
                        RequestStatus::Cancelled | RequestStatus::Failed(_)
                    )
                }))
        {
            return Err(AttachmentError::Stale);
        }
        let mut queues = self.bridge.queues.lock().expect("attachment queues");
        if queues.retired || queues.generation != self.generation {
            return Err(AttachmentError::Stale);
        }
        let packet = self.packet.as_ref().ok_or(AttachmentError::Closed)?;
        if self.pmtu_feedback && !matches!(packet, OutboundPacket::Pinned(_)) {
            let attempt = attached.ok_or(AttachmentError::Stale)?.owner.capability();
            if !attempt.current() {
                return Err(AttachmentError::OrdinaryUnready);
            }
            if packet.bytes().len() > usize::from(attempt.mtu()) {
                let packet = self.packet.take().expect("owned ingress");
                // Same attempt's bounded reply lane, never a wait on the sole reader.
                // Full, unquotable or unfunded feedback still discards the ingress.
                if queues.inbound.len() == PACKET_CAPACITY {
                    return Err(AttachmentError::Full);
                }
                if let Some(reply) =
                    packet.feedback(&attempt, &self.sink, inner.application.as_ref())?
                {
                    queues.inbound.push_back(reply);
                    inner.replies.notify_one();
                }
                return Ok(());
            }
        }
        let max_bytes = if self.target == RelayTargetId::MULLVAD {
            MAX_PRIMARY_QUEUED_BYTES
        } else {
            MAX_AUXILIARY_QUEUED_BYTES
        };
        if queues.outbound.len() == PACKET_CAPACITY
            || queues.outbound_bytes.saturating_add(packet.len()) > max_bytes
        {
            return Err(AttachmentError::Full);
        }
        queues.push_outbound(self.packet.take().ok_or(AttachmentError::Closed)?);
        self.bridge.outbound.notify_one();
        Ok(())
    }
    pub async fn send(&mut self) -> Result<(), AttachmentError> {
        if !self.blocking_backpressure {
            return self.try_send();
        }
        let mut changed = self.bridge.changed.subscribe();
        loop {
            match self.try_send() {
                Err(AttachmentError::Full) => {}
                result => return result,
            }
            #[cfg(test)]
            self.bridge.before_wait();
            changed
                .changed()
                .await
                .map_err(|_| AttachmentError::Closed)?;
        }
    }
}

fn enqueue(
    inner: &Inner,
    attempt: &Attempt,
    bytes: &[u8],
    outbound: bool,
) -> Result<(), AttachmentError> {
    if !attempt.owner.capability().current() {
        return Err(AttachmentError::OrdinaryUnready);
    }
    let mut queues = attempt.bridge.queues.lock().expect("attachment queues");
    let length = if outbound {
        queues.outbound.len()
    } else {
        queues.inbound.len()
    };
    if length == PACKET_CAPACITY {
        return Err(AttachmentError::Full);
    }
    let bytes = RelayBuffer::copy_from(bytes, inner.application.as_ref())?;
    if outbound {
        queues.outbound.push_back(OutboundPacket::Ordinary(bytes));
        attempt.bridge.outbound.notify_one();
    } else {
        let packet = attempt.owner.capability().packet(bytes)?;
        queues.inbound.push_back(packet);
        inner.replies.notify_one();
    }
    Ok(())
}

impl AttemptControl {
    pub async fn ready(&self) -> Result<(), AttachmentError> {
        let mut changed = self.attempt.bridge.changed.subscribe();
        loop {
            if !self.live() {
                return Err(AttachmentError::Stale);
            }
            if self.current() {
                return Ok(());
            }
            changed
                .changed()
                .await
                .map_err(|_| AttachmentError::Closed)?;
        }
    }
    /// Private control may run while ordinary authority is still Pending.
    pub fn live(&self) -> bool {
        !*self.attempt.cancelled.borrow()
    }
    /// Hold the exact attempt through one nonblocking control I/O operation.
    /// This permits pending handshakes but excludes retired attempts. `f` must
    /// not call the platform, reenter the broker or wait for I/O readiness.
    pub fn with_live<T>(&self, f: impl FnOnce() -> T) -> Option<T> {
        let inner = self.inner.upgrade()?;
        let state = inner.state.lock().expect("attachment state");
        state
            .attempt(self.attempt.target)
            .is_some_and(|attempt| Arc::ptr_eq(attempt, &self.attempt) && self.live())
            .then(f)
    }
    pub fn capability(&self) -> RelayAttempt {
        self.attempt.owner.capability()
    }
    pub fn current(&self) -> bool {
        self.capability().current()
    }
    /// Called by the transport owner at actual carrier start, independently of
    /// connectivity/Up. Capture readiness is checked again here.
    pub fn activate(&self) -> Result<(), AttachmentError> {
        self.activate_checked(None)
    }
    /// Initial activation still requires the exact acquisition epoch. An
    /// already-active independent target follows the checked current sink after
    /// handover; its predecessor receipt deliberately remains stale. Validate
    /// both under the broker lock, ordered against epoch replacement/retirement.
    pub fn activate_with_receipt(&self, receipt: &CaptureReceipt) -> Result<(), AttachmentError> {
        self.activate_checked(Some(receipt))
    }
    fn activate_checked(&self, receipt: Option<&CaptureReceipt>) -> Result<(), AttachmentError> {
        let inner = self.inner.upgrade().ok_or(AttachmentError::Closed)?;
        let state = inner.state.lock().expect("attachment state");
        if !state
            .attempt(self.attempt.target)
            .is_some_and(|a| Arc::ptr_eq(a, &self.attempt))
        {
            return Err(AttachmentError::Stale);
        }
        if receipt.is_some_and(|receipt| !self.current() && !receipt.matches(&inner, &state)) {
            return Err(AttachmentError::CaptureUnready);
        }
        self.attempt.owner.activate()?;
        self.attempt.bridge.outbound.notify_one();
        self.attempt.bridge.wake();
        inner.publish(&state);
        Ok(())
    }
    pub async fn cancelled(&self) {
        let mut cancelled = self.attempt.cancelled.subscribe();
        while !*cancelled.borrow_and_update() {
            if cancelled.changed().await.is_err() {
                break;
            }
        }
    }
    pub fn detach(&self) {
        if let Some(inner) = self.inner.upgrade() {
            let mut state = inner.state.lock().expect("attachment state");
            if state
                .attempt(self.attempt.target)
                .is_some_and(|a| Arc::ptr_eq(a, &self.attempt))
            {
                state.detach_target(self.attempt.target);
            }
            inner.publish(&state);
            inner.replies.notify_one();
        }
    }
}
impl Drop for AttemptControl {
    fn drop(&mut self) {
        self.detach();
    }
}

impl TransportReceive {
    pub async fn recv(&mut self) -> Result<RelayPacket, AttachmentError> {
        loop {
            let wake = self.control.attempt.bridge.outbound.notified();
            {
                let inner = self
                    .control
                    .inner
                    .upgrade()
                    .ok_or(AttachmentError::Closed)?;
                // Handover/retirement use this same owner lock. A temporary
                // sink suspension cannot split readiness, dequeue and creation
                // into a lost buffer or a fatal transport receive error.
                let state = inner.state.lock().expect("attachment state");
                if !state
                    .attempt(self.control.attempt.target)
                    .is_some_and(|attempt| Arc::ptr_eq(attempt, &self.control.attempt))
                    || *self.control.attempt.cancelled.borrow()
                {
                    return Err(AttachmentError::Stale);
                }
                if self.control.current() {
                    #[cfg(test)]
                    self.control.attempt.bridge.before_wait();
                    if let Some(packet) = self
                        .control
                        .attempt
                        .bridge
                        .queues
                        .lock()
                        .expect("attachment queues")
                        .pop_outbound()
                    {
                        self.control.attempt.bridge.wake();
                        let attempt = self.control.capability();
                        return match packet {
                            OutboundPacket::Ordinary(bytes) => attempt.packet(bytes),
                            OutboundPacket::Original(original) => attempt.original_packet(original),
                            OutboundPacket::Pinned(packet) => Ok(packet),
                        }
                        .map_err(Into::into);
                    }
                }
            }
            wake.await;
        }
    }
}

impl TransportSend {
    /// Pause return translation while the shared capture has no checked sink.
    pub async fn ready(&self) -> Result<(), AttachmentError> {
        self.control.ready().await
    }

    /// Already-owned return bytes wait for capacity or exact retirement. A watch
    /// subscription precedes the locked recheck, so dequeue/close cannot be lost.
    pub async fn send_packet(&self, packet: RelayPacket) -> Result<(), AttachmentError> {
        // Only a private tuple registered before its first wire fragment can
        // take this carrier's return packet away from the ordinary descriptor.
        let mut output = self.managed_udp_return(packet)?;
        while let Some(packet) = output.pop_front() {
            self.send_ordinary_packet(packet).await?;
        }
        Ok(())
    }

    async fn send_ordinary_packet(&self, packet: RelayPacket) -> Result<(), AttachmentError> {
        let mut changed = self.control.attempt.bridge.changed.subscribe();
        let mut packet = Some(packet);
        loop {
            match self.enqueue_return_ref(&mut packet) {
                Err(AttachmentError::Full | AttachmentError::OrdinaryUnready) => {}
                result => return result,
            }
            #[cfg(test)]
            self.control.attempt.bridge.before_wait();
            changed
                .changed()
                .await
                .map_err(|_| AttachmentError::Closed)?;
        }
    }
    /// Move already-accounted output without copying it out of its attempt.
    /// The broker still checks the exact queue owner.
    pub fn try_send_packet(&self, packet: RelayPacket) -> Result<(), AttachmentError> {
        if !packet
            .view()
            .attempt()
            .same_attempt(&self.control.capability())
        {
            return Err(AttachmentError::Stale);
        }
        self.enqueue_return(packet)
    }
    fn enqueue_return(&self, packet: RelayPacket) -> Result<(), AttachmentError> {
        self.enqueue_return_ref(&mut Some(packet))
    }
    fn enqueue_return_ref(&self, packet: &mut Option<RelayPacket>) -> Result<(), AttachmentError> {
        let inner = self
            .control
            .inner
            .upgrade()
            .ok_or(AttachmentError::Closed)?;
        let state = inner.state.lock().expect("attachment state");
        if !state
            .attempt(self.control.attempt.target)
            .is_some_and(|a| Arc::ptr_eq(a, &self.control.attempt))
        {
            return Err(AttachmentError::Stale);
        }
        if !packet
            .as_ref()
            .ok_or(AttachmentError::Closed)?
            .view()
            .attempt()
            .same_attempt(&self.control.capability())
        {
            return Err(AttachmentError::Stale);
        }
        if !self.control.current() {
            return Err(AttachmentError::OrdinaryUnready);
        }
        let mut queues = self
            .control
            .attempt
            .bridge
            .queues
            .lock()
            .expect("attachment queues");
        if queues.inbound.len() == PACKET_CAPACITY {
            return Err(AttachmentError::Full);
        }
        queues
            .inbound
            .push_back(packet.take().expect("owned return"));
        inner.replies.notify_one();
        Ok(())
    }
    /// Only authenticated return traffic, after private-control demultiplexing.
    /// Bytes are opaque here; this capability supplies the exact attempt owner.
    pub fn try_send(&self, bytes: &[u8]) -> Result<(), AttachmentError> {
        let inner = self
            .control
            .inner
            .upgrade()
            .ok_or(AttachmentError::Closed)?;
        let state = inner.state.lock().expect("attachment state");
        if !state
            .attempt(self.control.attempt.target)
            .is_some_and(|a| Arc::ptr_eq(a, &self.control.attempt))
        {
            return Err(AttachmentError::Stale);
        }
        enqueue(&inner, &self.control.attempt, bytes, false)
    }
}

impl AttachmentReply {
    pub fn write_to(
        &mut self,
        sink: &RelaySink,
        operation: impl FnOnce(&[u8]) -> io::Result<usize>,
    ) -> RelayWriteOutcome {
        let outcome = self.packet.write_to(sink, operation);
        self.complete_write(outcome)
    }

    pub fn write(
        &mut self,
        operation: impl FnOnce(&[u8]) -> io::Result<usize>,
    ) -> RelayWriteOutcome {
        let outcome = self.packet.write(operation);
        self.complete_write(outcome)
    }

    fn complete_write(&self, outcome: RelayWriteOutcome) -> RelayWriteOutcome {
        if matches!(outcome, RelayWriteOutcome::Fatal(_)) {
            // packet.write has released all authority guards before broker entry.
            let control = AttemptControl {
                inner: self.inner.clone(),
                attempt: self.attempt.clone(),
            };
            control.detach();
        }
        outcome
    }
}

#[cfg(all(test, any(target_os = "android", target_os = "linux")))]
mod tests;
