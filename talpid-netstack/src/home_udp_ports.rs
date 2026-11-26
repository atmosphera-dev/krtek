//! Wire tuple ownership for UDP to the Home resolver, shared by successive
//! carriers. This is not a DNS authorization or a transport socket table.

use std::{
    collections::HashMap,
    net::IpAddr,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use talpid_types::relay_flow::{RelayBufferAllocator, RelayBufferReservation, RelayFlowError};

const PRIVATE: std::ops::Range<u16> = 61000..61016;
const ALIASES: std::ops::Range<u16> = 61016..61272;
const TRACKED_PORTS: usize = (ALIASES.end - PRIVATE.start) as usize;
const MAX_OWNERS: usize = 512;
const MAX_DIRECT: usize = 1024;
const HORIZON: Duration = Duration::from_secs(30);
const LOG_INTERVAL: Duration = Duration::from_secs(30);

/// The two addresses of a UDP/53 conversation, in Home wire representation.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct Namespace {
    pub assigned: IpAddr,
    pub resolver: IpAddr,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
struct WirePort(Namespace, u16);

struct Owner {
    attempt: u64,
    until: Instant,
    use_: Use,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Use {
    Private { live: bool },
    App(u16),
}

/// The treatment of a resolver UDP packet or a quotation of one.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Inbound {
    App(u16),
    Private,
    Drop,
}

struct Ledger {
    owners: HashMap<WirePort, Owner>,
    direct: HashMap<WirePort, Instant>,
    // If exact direct history fills, keep forwarding direct traffic and
    // conservatively mark its port busy for all namespaces. This never
    // evicts an owner or prevents allocation of a different free port.
    overflow: [Option<Instant>; TRACKED_PORTS],
    last_full_log: Option<Instant>,
    next_attempt: u64,
    _storage: Arc<dyn RelayBufferReservation>,
}

/// A bounded, credited ledger retained by the policy owner across reconnects.
pub struct HomeUdpPorts(Mutex<Ledger>);

impl HomeUdpPorts {
    pub fn new(buffers: &dyn RelayBufferAllocator) -> Result<Arc<Self>, RelayFlowError> {
        // Charge conservatively for both fixed maxima, including hash controls,
        // bucket load-factor slack, allocator rounding and bookkeeping.
        let storage = buffers.try_reserve((MAX_OWNERS + MAX_DIRECT) * 192 + 8192)?;
        Ok(Arc::new(Self(Mutex::new(Ledger {
            owners: HashMap::with_capacity(MAX_OWNERS),
            direct: HashMap::with_capacity(MAX_DIRECT),
            overflow: [None; TRACKED_PORTS],
            last_full_log: None,
            next_attempt: 0,
            _storage: storage,
        }))))
    }

    /// Start a generation. Private entries from older generations are tombstones,
    /// not live sockets. New generations cannot claim their wire tuples early.
    pub fn attempt(self: &Arc<Self>, resolver: Option<IpAddr>, now: Instant) -> PortAttempt {
        let mut ledger = self.0.lock().unwrap();
        for owner in ledger.owners.values_mut() {
            if owner.use_ == (Use::Private { live: true }) {
                owner.use_ = Use::Private { live: false };
                owner.until = now + HORIZON;
            }
        }
        ledger.next_attempt = ledger
            .next_attempt
            .checked_add(1)
            .expect("Home UDP generation");
        PortAttempt {
            ledger: self.clone(),
            generation: ledger.next_attempt,
            resolver,
        }
    }
}

/// One carrier's view of the shared namespace. The carrier must independently
/// verify exact capture/attempt authority when performing I/O.
#[derive(Clone)]
pub struct PortAttempt {
    ledger: Arc<HomeUdpPorts>,
    generation: u64,
    resolver: Option<IpAddr>,
}

impl PortAttempt {
    pub(super) fn ambiguous(
        &self,
        assigned: IpAddr,
        resolver: Option<IpAddr>,
        now: Instant,
    ) -> bool {
        let ledger = self.ledger.0.lock().unwrap();
        ledger.next_attempt != self.generation
            || self.resolver.is_some_and(|addr| {
                addr.is_ipv4() == assigned.is_ipv4() && resolver.is_none_or(|peer| peer == addr)
            })
            || ledger.owners.iter().any(|(wire, owner)| {
                wire.0.assigned == assigned
                    && resolver.is_none_or(|peer| wire.0.resolver == peer)
                    && ledger.held(owner, now)
            })
    }

    pub fn reserve(&self, namespace: Namespace, now: Instant) -> Option<PrivatePort> {
        let mut ledger = self.ledger.0.lock().unwrap();
        if ledger.next_attempt != self.generation || self.resolver != Some(namespace.resolver) {
            return None;
        }
        ledger.reap(now);
        let port = ledger.allocate(namespace, PRIVATE, now)?;
        ledger.owners.insert(
            WirePort(namespace, port),
            Owner {
                attempt: self.generation,
                until: now + HORIZON,
                use_: Use::Private { live: true },
            },
        );
        Some(PrivatePort {
            attempt: self.clone(),
            key: WirePort(namespace, port),
        })
    }

    /// Decide the source port before sending a UDP/53 app packet. No source
    /// port is rewritten merely because it lies in the candidate alias range.
    pub fn outbound(&self, namespace: Namespace, source: u16, now: Instant) -> Option<u16> {
        let mut ledger = self.ledger.0.lock().unwrap();
        if ledger.next_attempt != self.generation {
            return None;
        }
        if !PRIVATE.contains(&source) && !ALIASES.contains(&source) {
            return Some(source);
        }
        ledger.reap(now);
        if let Some((wire, owner)) = ledger.owners.iter_mut().find(|(wire, owner)| {
            wire.0 == namespace
                && owner.attempt == self.generation
                && owner.use_ == Use::App(source)
        }) {
            owner.until = now + HORIZON;
            return Some(wire.1);
        }
        let key = WirePort(namespace, source);
        if ledger.owners.contains_key(&key)
            || (self.resolver == Some(namespace.resolver) && PRIVATE.contains(&source))
        {
            let Some(port) = ledger.allocate(namespace, ALIASES, now) else {
                ledger.log_full(now);
                return None;
            };
            ledger.owners.insert(
                WirePort(namespace, port),
                Owner {
                    attempt: self.generation,
                    until: now + HORIZON,
                    use_: Use::App(source),
                },
            );
            return Some(port);
        }
        if ledger.direct.len() < MAX_DIRECT || ledger.direct.contains_key(&key) {
            ledger.direct.insert(key, now + HORIZON);
        } else {
            ledger.overflow[usize::from(source - PRIVATE.start)] = Some(now + HORIZON);
        }
        Some(source)
    }

    /// Return ownership is decided before either app translation or DNS parsing.
    pub fn inbound(&self, namespace: Namespace, wire: u16, now: Instant) -> Inbound {
        let ledger = self.ledger.0.lock().unwrap();
        if ledger.next_attempt != self.generation {
            return Inbound::Drop;
        }
        let key = WirePort(namespace, wire);
        if let Some(owner) = ledger
            .owners
            .get(&key)
            .filter(|owner| ledger.held(owner, now))
        {
            if owner.attempt != self.generation {
                return Inbound::Drop;
            }
            return match owner.use_ {
                Use::Private { live: true } => Inbound::Private,
                Use::Private { live: false } => Inbound::Drop,
                Use::App(source) => Inbound::App(source),
            };
        }
        if self.resolver == Some(namespace.resolver)
            && PRIVATE.contains(&wire)
            && !ledger.direct_busy(key, now)
        {
            return Inbound::Drop;
        }
        Inbound::App(wire)
    }
}

impl Ledger {
    fn held(&self, owner: &Owner, now: Instant) -> bool {
        now < owner.until
            || (owner.attempt == self.next_attempt && owner.use_ == Use::Private { live: true })
    }

    fn reap(&mut self, now: Instant) {
        let current = self.next_attempt;
        self.owners.retain(|_, owner| {
            now < owner.until
                || (owner.attempt == current && owner.use_ == Use::Private { live: true })
        });
        self.direct.retain(|_, until| now < *until);
    }

    fn allocate(
        &self,
        namespace: Namespace,
        mut ports: std::ops::Range<u16>,
        now: Instant,
    ) -> Option<u16> {
        if self.owners.len() >= MAX_OWNERS {
            return None;
        }
        ports.find(|&port| {
            let key = WirePort(namespace, port);
            !self.owners.contains_key(&key) && !self.direct_busy(key, now)
        })
    }

    fn direct_busy(&self, key: WirePort, now: Instant) -> bool {
        self.direct.get(&key).is_some_and(|until| now < *until)
            || self.overflow[usize::from(key.1 - PRIVATE.start)].is_some_and(|until| now < until)
    }

    fn log_full(&mut self, now: Instant) {
        if self
            .last_full_log
            .is_none_or(|last| now.saturating_duration_since(last) >= LOG_INTERVAL)
        {
            self.last_full_log = Some(now);
            log::warn!("Home UDP port ownership exhausted; dropping colliding app flow");
        }
    }
}

/// Reservation kept until socket cancellation or reply completion. Dropping it
/// quarantines its tuple instead of making the port immediately reusable.
pub struct PrivatePort {
    attempt: PortAttempt,
    key: WirePort,
}

impl PrivatePort {
    pub fn source_port(&self) -> u16 {
        self.key.1
    }
}

impl Drop for PrivatePort {
    fn drop(&mut self) {
        let mut ledger = self.attempt.ledger.0.lock().unwrap();
        if let Some(owner) = ledger.owners.get_mut(&self.key)
            && owner.attempt == self.attempt.generation
            && owner.use_ == (Use::Private { live: true })
        {
            owner.use_ = Use::Private { live: false };
            owner.until = owner.until.max(Instant::now() + HORIZON);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buffer_budget::BufferBudget;

    fn ports() -> Arc<HomeUdpPorts> {
        HomeUdpPorts::new(&BufferBudget::new(1024 * 1024)).unwrap()
    }

    fn namespaces() -> [Namespace; 2] {
        [
            Namespace {
                assigned: "192.0.2.10".parse().unwrap(),
                resolver: "192.0.2.53".parse().unwrap(),
            },
            Namespace {
                assigned: "2001:db8::10".parse().unwrap(),
                resolver: "2001:db8::53".parse().unwrap(),
            },
        ]
    }

    #[test]
    fn home_dns_udp_later_direct_collision_gets_its_own_alias() {
        for ns in namespaces() {
            let ports = ports();
            let now = Instant::now();
            let old = ports.attempt(None, now);
            assert_eq!(old.outbound(ns, ALIASES.start, now), Some(ALIASES.start));
            assert_eq!(old.outbound(ns, PRIVATE.start, now), Some(PRIVATE.start));

            let attempt = ports.attempt(Some(ns.resolver), now);
            let private = attempt.reserve(ns, now).unwrap();
            let private_port = private.source_port();
            assert_ne!(private_port, PRIVATE.start);
            let first_wire = attempt.outbound(ns, private_port, now).unwrap();
            assert_ne!(first_wire, ALIASES.start);
            let later_wire = attempt.outbound(ns, first_wire, now).unwrap();
            assert_ne!(first_wire, later_wire);
            assert_eq!(attempt.outbound(ns, private_port, now), Some(first_wire));
            assert_eq!(attempt.outbound(ns, first_wire, now), Some(later_wire));

            assert_eq!(attempt.inbound(ns, private_port, now), Inbound::Private);
            assert_eq!(
                attempt.inbound(ns, first_wire, now),
                Inbound::App(private_port)
            );
            assert_eq!(
                attempt.inbound(ns, later_wire, now),
                Inbound::App(first_wire)
            );
            assert_eq!(
                attempt.inbound(ns, ALIASES.start, now),
                Inbound::App(ALIASES.start)
            );
            assert_eq!(
                attempt.inbound(ns, PRIVATE.start, now),
                Inbound::App(PRIVATE.start)
            );
            let unrelated = Namespace {
                assigned: ns.assigned,
                resolver: ns.assigned,
            };
            assert_eq!(
                attempt.outbound(unrelated, private_port, now),
                Some(private_port)
            );
            assert_eq!(attempt.outbound(ns, 50000, now), Some(50000));
        }
    }

    #[test]
    fn home_dns_udp_quarantines_old_ports_across_reconfiguration() {
        let [ns, other] = namespaces();
        let ports = ports();
        let start = Instant::now();
        let first = ports.attempt(Some(ns.resolver), start);
        let private = first.reserve(ns, start).unwrap();
        let port = private.source_port();
        let alias = first.outbound(ns, port, start).unwrap();

        let now = start + Duration::from_secs(1);
        let next = ports.attempt(Some(other.resolver), now);
        drop(private);
        assert_eq!(first.inbound(ns, port, now), Inbound::Drop);
        assert_eq!(next.inbound(ns, port, now), Inbound::Drop);
        assert_eq!(next.inbound(ns, alias, now), Inbound::Drop);
        let replacement = next.outbound(ns, alias, now).unwrap();
        assert_ne!(replacement, alias);
        assert_eq!(next.inbound(ns, replacement, now), Inbound::App(alias));

        let same = ports.attempt(Some(ns.resolver), now);
        assert_ne!(same.reserve(ns, now).unwrap().source_port(), port);
        assert_eq!(same.reserve(ns, now + HORIZON).unwrap().source_port(), port);
    }

    #[test]
    fn home_dns_udp_full_alias_range_drops_only_new_collisions() {
        let [ns, _] = namespaces();
        let ports = ports();
        let now = Instant::now();
        let attempt = ports.attempt(Some(ns.resolver), now);
        // Each new app sends from the previous app's alias. It needs its
        // own free port; existing pairings must not be evicted for it.
        let last = ALIASES.clone().fold(PRIVATE.start, |source, expected| {
            let actual = attempt.outbound(ns, source, now).unwrap();
            assert_eq!(actual, expected);
            assert_eq!(attempt.inbound(ns, actual, now), Inbound::App(source));
            actual
        });
        assert_eq!(attempt.outbound(ns, last, now), None);
        assert_eq!(
            attempt.outbound(ns, PRIVATE.start, now),
            Some(ALIASES.start)
        );
        assert_eq!(attempt.outbound(ns, 50000, now), Some(50000));
        assert_eq!(ports.0.lock().unwrap().last_full_log, Some(now));
        assert_eq!(
            attempt.outbound(ns, last, now + Duration::from_secs(1)),
            None
        );
        assert_eq!(ports.0.lock().unwrap().last_full_log, Some(now));
    }
}
