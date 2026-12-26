//! Authority scoped to a verified Mullvad connection, separate from Ordinary.
use super::*;
use std::{hash::Hash, net::IpAddr};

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

impl AttemptControl {
    /// An identity witness, not an admission grant or a reference keeping the
    /// carrier alive. Safe to obtain while queueing Up under the attempt fence.
    pub fn mullvad_candidate(&self) -> MullvadCarrierCandidate {
        MullvadCarrierCandidate {
            inner: self.inner.clone(),
            attempt: Arc::downgrade(&self.attempt),
        }
    }

    /// Let this live Home attempt's retirement revoke the scope of its nested
    /// socket, including datagrams already queued for Mullvad. The broker lock
    /// orders this against retirement. An attempt has at most one such socket.
    pub(super) fn bind_nested_send(&self, scope: &ReceiveScope) -> bool {
        self.attempt.target == RelayTargetId::HOME
            && self
                .with_live(|| self.attempt.nested_send.set(scope.downgrade()).is_ok())
                .unwrap_or(false)
    }
}

impl MullvadCarrierCandidate {
    pub fn connected(&self, dns_servers: Vec<IpAddr>) -> Option<MullvadConnected> {
        let inner = self.inner.upgrade()?;
        let attempt = self.attempt.upgrade()?;
        let state = inner.state.lock().expect("attachment state");
        if state.paused
            || !state
                .attempt(RelayTargetId::MULLVAD)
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
    home: Option<Weak<Attempt>>,
}

impl MullvadCarrierAdmission {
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

    /// Bind the nested target before it can activate. Revocation retires it
    /// synchronously with the parent; the roaming owner subsequently joins it.
    pub fn bind_home(&self, control: &AttemptControl) -> bool {
        if control.attempt.target != RelayTargetId::HOME
            || !Weak::ptr_eq(&self.inner, &control.inner)
        {
            return false;
        }
        let mut uses = self.uses.lock().expect("Mullvad carrier uses");
        let Some(uses) = uses.as_mut() else {
            return false;
        };
        if !control.live()
            || uses
                .home
                .as_ref()
                .and_then(Weak::upgrade)
                .is_some_and(|home| !*home.cancelled.borrow())
        {
            return false;
        }
        uses.home = Some(Arc::downgrade(&control.attempt));
        true
    }

    fn retire(&self) {
        let uses = self.uses.lock().expect("Mullvad carrier uses").take();
        if let Some(uses) = uses {
            for scope in uses.scopes.iter().filter_map(WeakReceiveScope::upgrade) {
                scope.revoke();
            }
            if let Some(home) = uses.home.and_then(|home| home.upgrade()) {
                home.retire();
            }
        }
    }
}

impl AttachmentBroker {
    /// Watch checked connected authority, not readiness of the Ordinary lane.
    pub fn mullvad_carrier_changes(&self) -> watch::Receiver<Option<MullvadCarrierAdmission>> {
        self.inner.mullvad_changes.subscribe()
    }
}

impl Inner {
    pub(super) fn publish_mullvad_carrier(self: &Arc<Self>, state: &State) {
        self.mullvad_changes.send_if_modified(|published| {
            let next = state
                .attempt(RelayTargetId::MULLVAD)
                .filter(|attempt| !state.paused && !*attempt.cancelled.borrow())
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
}
