//! Authority scoped to a verified Mullvad connection, separate from Ordinary.
use super::*;
use std::{hash::Hash, net::IpAddr};
use talpid_lan_forwarder::{ReceiveScope, authority::WeakReceiveScope};

/// The exact carrier from the managed WireGuard Up event. Only the state
/// machine can accept it after its firewall and DNS setup have succeeded.
#[derive(Clone, Debug)]
pub struct MullvadCarrierCandidate {
    inner: Weak<Inner>,
    attempt: Weak<Attempt>,
}

impl PartialEq for MullvadCarrierCandidate {
    fn eq(&self, other: &Self) -> bool {
        Weak::ptr_eq(&self.attempt, &other.attempt)
    }
}

impl Eq for MullvadCarrierCandidate {}

impl Hash for MullvadCarrierCandidate {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.attempt.as_ptr().hash(state);
    }
}

/// Generic aliases for multi-carrier nesting (`MullvadCarrier*` names retained for compatibility).
pub type CarrierCandidate = MullvadCarrierCandidate;
pub type CarrierConnected = MullvadConnected;
pub type CarrierAdmission = MullvadCarrierAdmission;

impl AttemptControl {
    /// An identity witness, not an admission grant or a reference keeping the
    /// carrier alive. Safe to obtain while queueing Up under the attempt fence.
    pub fn mullvad_candidate(&self) -> MullvadCarrierCandidate {
        self.carrier_candidate()
    }

    pub fn carrier_candidate(&self) -> CarrierCandidate {
        MullvadCarrierCandidate {
            inner: self.inner.clone(),
            attempt: Arc::downgrade(&self.attempt),
        }
    }
}

impl MullvadCarrierCandidate {
    pub fn connected(&self, dns_servers: Vec<IpAddr>) -> Option<MullvadConnected> {
        let inner = self.inner.upgrade()?;
        let attempt = self.attempt.upgrade()?;
        let state = inner.state.lock().expect("attachment state");
        if (attempt.target == RelayTargetId::MULLVAD && state.paused)
            || !state
                .attempt(attempt.target)
                .is_some_and(|current| Arc::ptr_eq(current, &attempt))
            || *attempt.cancelled.borrow()
        {
            return None;
        }
        // Up accepts this transport attempt. A capture handover can temporarily
        // withhold its socket context, but cannot erase Connected acceptance.
        {
            let mut dns = attempt.connected_dns.lock().expect("connected DNS");
            if dns.is_some() {
                return None;
            }
            *dns = Some(dns_servers.into());
        }
        inner.publish(&state);
        Some(MullvadConnected(self.clone()))
    }
}

/// Held by `ConnectedState` for exactly the lifetime of the accepted Up event.
pub struct MullvadConnected(MullvadCarrierCandidate);

impl Drop for MullvadConnected {
    fn drop(&mut self) {
        let Some(inner) = self.0.inner.upgrade() else {
            return;
        };
        let Some(attempt) = self.0.attempt.upgrade() else {
            return;
        };
        let state = inner.state.lock().expect("attachment state");
        attempt.connected_dns.lock().expect("connected DNS").take();
        inner.publish(&state);
    }
}

/// A pinned view of one connected Mullvad carrier and one checked capture
/// sink. Recovery can publish a fresh view but cannot revive an old one.
#[derive(Clone)]
pub struct MullvadCarrierAdmission {
    inner: Weak<Inner>,
    attempt_id: u64,
    pub context: RelaySocketContext,
    pub sources: RelaySources,
    pub mtu: u16,
    pub dns_servers: Arc<[IpAddr]>,
    uses: Arc<Mutex<Option<CarrierUses>>>,
}

#[derive(Default)]
struct CarrierUses {
    scopes: Vec<WeakReceiveScope>,
    children: Vec<Weak<Attempt>>,
}

impl MullvadCarrierAdmission {
    pub fn target(&self) -> RelayTargetId {
        self.context.target()
    }

    pub fn current(&self) -> bool {
        self.uses.lock().expect("Mullvad carrier uses").is_some() && self.context.current()
    }

    /// Fence an outbound datagram and any of its queued fragments to this
    /// connected admission, even if Ordinary remains ready after revocation.
    pub fn scope(&self, peer: IpAddr) -> io::Result<ReceiveScope> {
        let inner = self.inner.upgrade().ok_or(io::ErrorKind::BrokenPipe)?;
        let source = managed_udp::source(&self.context, self.sources, peer)?;
        let scope = ReceiveScope::new(source, peer, inner.application.as_ref())
            .map_err(|_| io::ErrorKind::OutOfMemory)?;
        let mut uses = self.uses.lock().expect("Mullvad carrier uses");
        let uses = uses.as_mut().ok_or(io::ErrorKind::BrokenPipe)?;
        uses.scopes.retain(|scope| scope.upgrade().is_some());
        uses.scopes.push(scope.downgrade());
        Ok(scope)
    }

    /// Bind the nested Home target before it can activate.
    pub fn bind_home(&self, control: &AttemptControl) -> bool {
        control.attempt.target == RelayTargetId::HOME && self.bind_child(control)
    }

    /// Bind any nested child target before activation, rejecting self-loops,
    /// nesting cycles, and chains deeper than [`MAX_NESTING_DEPTH`].
    /// Revocation retires all bound children synchronously with the parent.
    pub fn bind_child(&self, control: &AttemptControl) -> bool {
        let child_target = control.attempt.target;
        let parent_target = self.target();
        if child_target == parent_target || !Weak::ptr_eq(&self.inner, &control.inner) {
            return false;
        }
        let Some(inner) = self.inner.upgrade() else {
            return false;
        };
        // Lock order is always `inner.state` -> `uses` to stay deadlock-free with `publish`.
        let state = inner.state.lock().expect("attachment state");
        let mut depth = 1usize;
        let mut ancestor = Some(parent_target);
        while let Some(id) = ancestor {
            if id == child_target || depth >= MAX_NESTING_DEPTH {
                return false;
            }
            ancestor = state
                .attempt(id)
                .and_then(|attempt| *attempt.parent_target.lock().expect("parent target"));
            depth += 1;
        }
        let mut uses = self.uses.lock().expect("Mullvad carrier uses");
        let Some(uses) = uses.as_mut() else {
            return false;
        };
        if !control.live() {
            return false;
        }
        uses.children.retain(|child| {
            child
                .upgrade()
                .is_some_and(|attempt| !*attempt.cancelled.borrow())
        });
        if uses.children.iter().any(|child| {
            child
                .upgrade()
                .is_some_and(|attempt| attempt.target == child_target)
        }) {
            return false;
        }
        *control.attempt.parent_target.lock().expect("parent target") = Some(parent_target);
        uses.children.push(Arc::downgrade(&control.attempt));
        true
    }

    fn retire(&self) {
        let uses = self.uses.lock().expect("Mullvad carrier uses").take();
        if let Some(uses) = uses {
            for scope in uses.scopes.iter().filter_map(WeakReceiveScope::upgrade) {
                scope.revoke();
            }
            for child in uses.children.iter().filter_map(Weak::upgrade) {
                child.retire();
            }
        }
    }
}

impl AttachmentBroker {
    /// Watch checked connected authority for Mullvad, not readiness of the Ordinary lane.
    pub fn mullvad_carrier_changes(&self) -> watch::Receiver<Option<MullvadCarrierAdmission>> {
        self.carrier_changes(RelayTargetId::MULLVAD)
    }

    /// Watch checked connected authority for any target slot.
    pub fn carrier_changes(
        &self,
        target: RelayTargetId,
    ) -> watch::Receiver<Option<CarrierAdmission>> {
        self.inner.carrier_subscribe(target)
    }
}

impl Inner {
    pub(super) fn carrier_subscribe(
        &self,
        target: RelayTargetId,
    ) -> watch::Receiver<Option<CarrierAdmission>> {
        self.carrier_changes
            .lock()
            .expect("carrier changes")
            .entry(target)
            .or_insert_with(|| watch::channel(None).0)
            .subscribe()
    }

    pub(super) fn carrier_admission(&self, target: RelayTargetId) -> Option<CarrierAdmission> {
        self.carrier_changes
            .lock()
            .expect("carrier changes")
            .get(&target)
            .and_then(|sender| sender.borrow().clone())
    }

    pub(super) fn publish_carriers(self: &Arc<Self>, state: &State) {
        // Bounded fixed-point pass cascades synchronous child retirements through nested chains.
        for _ in 0..=MAX_NESTING_DEPTH {
            if !self.publish_carriers_once(state) {
                break;
            }
        }
    }

    fn publish_carriers_once(self: &Arc<Self>, state: &State) -> bool {
        let mut carriers = self.carrier_changes.lock().expect("carrier changes");
        for attempt in state.attempts.iter().flatten() {
            carriers
                .entry(attempt.target)
                .or_insert_with(|| watch::channel(None).0);
        }
        let mut any_retired = false;
        for (&target, sender) in carriers.iter() {
            sender.send_if_modified(|published| {
                let next = state
                    .attempt(target)
                    .filter(|attempt| {
                        !(target == RelayTargetId::MULLVAD && state.paused)
                            && !*attempt.cancelled.borrow()
                    })
                    .and_then(|attempt| {
                        let dns = attempt
                            .connected_dns
                            .lock()
                            .expect("connected DNS")
                            .clone()?;
                        let capability = attempt.owner.capability();
                        Some((attempt.id, capability.socket_context()?, capability, dns))
                    });
                if match (&*published, &next) {
                    (None, None) => true,
                    (Some(old), Some((id, ..))) => old.attempt_id == *id && old.current(),
                    _ => false,
                } {
                    return false;
                }
                if let Some(old) = published.take() {
                    old.retire();
                    any_retired = true;
                }
                *published = next.map(|(attempt_id, context, capability, dns_servers)| {
                    MullvadCarrierAdmission {
                        inner: Arc::downgrade(self),
                        attempt_id,
                        context,
                        sources: capability.sources(),
                        mtu: capability.mtu(),
                        dns_servers,
                        uses: Arc::new(Mutex::new(Some(CarrierUses::default()))),
                    }
                });
                true
            });
        }
        any_retired
    }
}
