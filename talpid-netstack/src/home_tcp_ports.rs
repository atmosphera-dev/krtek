//! TCP/53 wire ownership for the Home carrier. Unlike UDP, an idle app socket
//! can still be open after 30 seconds. Retain its mapping for the TCP idle
//! lifetime, independently of DNS selection and the current carrier.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use talpid_types::relay_flow::{RelayBufferAllocator, RelayBufferReservation, RelayFlowError};

use crate::home_udp_ports::{Inbound, Namespace};

const PRIVATE: std::ops::Range<u16> = 60000..60512;
const ALIASES: std::ops::Range<u16> = 60512..60768;
const TRACKED: usize = (ALIASES.end - PRIVATE.start) as usize;
const MAX_MAPPED: usize = 1024;
const MAX_DIRECT: usize = 1024;
// RFC 5382 established-connection idle minimum (2 hours and 4 minutes).
const IDLE: Duration = Duration::from_secs(7440);
const HOLD: Duration = Duration::from_secs(60);
const LOG_INTERVAL: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
struct Tuple(Namespace, u16);

enum Mapping {
    App { port: u16, until: Instant },
    Private { generation: u64 },
    Held { until: Instant },
}

struct Ledger {
    mapped: HashMap<Tuple, Mapping>,
    direct: HashMap<Tuple, Instant>,
    // When exact direct history fills, the entire wire port is ineligible
    // for allocation. Direct app packets can still pass without translation.
    overflow: Box<[Option<Instant>]>,
    generation: u64,
    last_full_log: Option<Instant>,
    _credit: Arc<dyn RelayBufferReservation>,
}

pub struct HomeTcpPorts(Mutex<Ledger>);

impl HomeTcpPorts {
    pub fn new(buffers: &dyn RelayBufferAllocator) -> Result<Arc<Self>, RelayFlowError> {
        let credit = buffers.try_reserve((MAX_MAPPED + MAX_DIRECT) * 192 + TRACKED * 32 + 4096)?;
        Ok(Arc::new(Self(Mutex::new(Ledger {
            mapped: HashMap::with_capacity(MAX_MAPPED),
            direct: HashMap::with_capacity(MAX_DIRECT),
            overflow: vec![None; TRACKED].into_boxed_slice(),
            generation: 0,
            last_full_log: None,
            _credit: credit,
        }))))
    }

    pub fn attempt(self: &Arc<Self>, resolver: Option<std::net::IpAddr>, now: Instant) -> TcpPorts {
        let mut ledger = self.0.lock().unwrap();
        ledger.generation = ledger
            .generation
            .checked_add(1)
            .expect("Home TCP generation");
        for owner in ledger.mapped.values_mut() {
            if matches!(owner, Mapping::Private { .. }) {
                *owner = Mapping::Held { until: now + HOLD };
            }
        }
        TcpPorts {
            ledger: self.clone(),
            generation: ledger.generation,
            resolver,
        }
    }
}

#[derive(Clone)]
pub struct TcpPorts {
    ledger: Arc<HomeTcpPorts>,
    generation: u64,
    resolver: Option<std::net::IpAddr>,
}

impl TcpPorts {
    pub fn reserve(&self, ns: Namespace, now: Instant) -> Option<TcpPort> {
        let mut ledger = self.ledger.0.lock().unwrap();
        if self.generation != ledger.generation || self.resolver != Some(ns.resolver) {
            return None;
        }
        ledger.reap(now);
        let tuple = ledger.allocate(ns, PRIVATE, now)?;
        ledger.mapped.insert(
            tuple,
            Mapping::Private {
                generation: self.generation,
            },
        );
        Some(TcpPort {
            attempt: self.clone(),
            tuple,
        })
    }

    pub(crate) fn ambiguous(
        &self,
        assigned: std::net::IpAddr,
        resolver: Option<std::net::IpAddr>,
        now: Instant,
    ) -> bool {
        let ledger = self.ledger.0.lock().unwrap();
        self.generation != ledger.generation
            || self.resolver.is_some_and(|addr| {
                addr.is_ipv4() == assigned.is_ipv4() && resolver.is_none_or(|peer| peer == addr)
            })
            || ledger.mapped.iter().any(|(wire, owner)| {
                wire.0.assigned == assigned
                    && resolver.is_none_or(|peer| wire.0.resolver == peer)
                    && owner.live(now)
            })
    }

    pub(crate) fn outbound(&self, ns: Namespace, port: u16, now: Instant) -> Option<u16> {
        let mut ledger = self.ledger.0.lock().unwrap();
        if self.generation != ledger.generation {
            return None;
        }
        if !PRIVATE.contains(&port) && !ALIASES.contains(&port) {
            return Some(port);
        }
        ledger.reap(now);
        if let Some((wire, until)) =
            ledger
                .mapped
                .iter_mut()
                .find_map(|(wire, owner)| match owner {
                    Mapping::App {
                        port: original,
                        until,
                    } if wire.0 == ns && *original == port => Some((wire.1, until)),
                    _ => None,
                })
        {
            *until = now + IDLE;
            return Some(wire);
        }
        let tuple = Tuple(ns, port);
        if ledger.mapped.contains_key(&tuple) {
            let Some(wire) = ledger.allocate(ns, ALIASES, now) else {
                ledger.log_full(now);
                return None;
            };
            ledger.mapped.insert(
                wire,
                Mapping::App {
                    port,
                    until: now + IDLE,
                },
            );
            return Some(wire.1);
        }
        ledger.record_direct(tuple, now);
        Some(port)
    }

    pub(crate) fn inbound(&self, ns: Namespace, port: u16, now: Instant) -> Inbound {
        let mut ledger = self.ledger.0.lock().unwrap();
        if self.generation != ledger.generation {
            return Inbound::Drop;
        }
        if !PRIVATE.contains(&port) && !ALIASES.contains(&port) {
            return Inbound::App(port);
        }
        let tuple = Tuple(ns, port);
        if let Some(owner) = ledger
            .mapped
            .get_mut(&tuple)
            .filter(|owner| owner.live(now))
        {
            return match owner {
                Mapping::Private { .. } => Inbound::Private,
                Mapping::Held { .. } => Inbound::Drop,
                Mapping::App { port, until } => {
                    *until = now + IDLE;
                    Inbound::App(*port)
                }
            };
        }
        if ledger.direct_busy(tuple, now) {
            ledger.record_direct(tuple, now);
        } else if self.resolver == Some(ns.resolver) && PRIVATE.contains(&port) {
            return Inbound::Drop;
        }
        Inbound::App(port)
    }

    pub(crate) fn owns_private(&self, ns: Namespace, port: u16) -> bool {
        let ledger = self.ledger.0.lock().unwrap();
        self.generation == ledger.generation
            && matches!(ledger.mapped.get(&Tuple(ns, port)), Some(Mapping::Private { generation }) if *generation == self.generation)
    }
}

impl Mapping {
    fn live(&self, now: Instant) -> bool {
        match self {
            Self::App { until, .. } | Self::Held { until } => now < *until,
            Self::Private { .. } => true,
        }
    }
}

impl Ledger {
    fn reap(&mut self, now: Instant) {
        self.mapped.retain(|_, owner| owner.live(now));
        self.direct.retain(|_, until| now < *until);
    }

    fn allocate(&self, ns: Namespace, ports: std::ops::Range<u16>, now: Instant) -> Option<Tuple> {
        if self.mapped.len() >= MAX_MAPPED {
            return None;
        }
        ports
            .map(|port| Tuple(ns, port))
            .find(|tuple| !self.mapped.contains_key(tuple) && !self.direct_busy(*tuple, now))
    }

    fn direct_busy(&self, tuple: Tuple, now: Instant) -> bool {
        self.direct.get(&tuple).is_some_and(|until| now < *until)
            || self.overflow[usize::from(tuple.1 - PRIVATE.start)].is_some_and(|until| now < until)
    }

    fn record_direct(&mut self, tuple: Tuple, now: Instant) {
        if self.direct.len() < MAX_DIRECT || self.direct.contains_key(&tuple) {
            self.direct.insert(tuple, now + IDLE);
        } else {
            self.overflow[usize::from(tuple.1 - PRIVATE.start)] = Some(now + IDLE);
        }
    }

    fn log_full(&mut self, now: Instant) {
        if self
            .last_full_log
            .is_none_or(|last| now.saturating_duration_since(last) >= LOG_INTERVAL)
        {
            self.last_full_log = Some(now);
            log::warn!("Home TCP port ownership exhausted; dropping colliding app flow");
        }
    }
}

/// Live while the private socket may emit. Drop quarantines the wire tuple.
pub struct TcpPort {
    attempt: TcpPorts,
    tuple: Tuple,
}

impl TcpPort {
    /// Exact local endpoint reserved for a private DNS TCP stream.
    pub(crate) fn source(&self) -> std::net::SocketAddr {
        std::net::SocketAddr::new(self.tuple.0.assigned, self.source_port())
    }

    /// Exact remote endpoint paired with this private reservation.
    pub(crate) fn peer(&self) -> std::net::SocketAddr {
        std::net::SocketAddr::new(self.tuple.0.resolver, 53)
    }

    pub fn source_port(&self) -> u16 {
        self.tuple.1
    }
}

impl Drop for TcpPort {
    fn drop(&mut self) {
        let mut ledger = self.attempt.ledger.0.lock().unwrap();
        if let Some(owner @ Mapping::Private { .. }) = ledger.mapped.get_mut(&self.tuple)
            && matches!(owner, Mapping::Private { generation } if *generation == self.attempt.generation)
        {
            *owner = Mapping::Held {
                until: Instant::now() + HOLD,
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buffer_budget::BufferBudget;

    fn namespace() -> Namespace {
        Namespace {
            assigned: "192.0.2.10".parse().unwrap(),
            resolver: "192.0.2.53".parse().unwrap(),
        }
    }

    #[test]
    fn home_dns_tcp_idle_app_tuples_survive_the_udp_expiry() {
        let ns = namespace();
        let ports = HomeTcpPorts::new(&BufferBudget::new(1024 * 1024)).unwrap();
        let start = Instant::now();
        let first = ports.attempt(None, start);
        assert_eq!(
            first.outbound(ns, PRIVATE.start, start),
            Some(PRIVATE.start)
        );
        let first = ports.attempt(Some(ns.resolver), start);
        let private = first.reserve(ns, start).unwrap();
        assert_ne!(private.source_port(), PRIVATE.start);
        let alias = first.outbound(ns, private.source_port(), start).unwrap();
        assert_ne!(alias, private.source_port());

        let later = start + Duration::from_secs(31);
        let next = ports.attempt(Some(ns.resolver), later);
        assert!(!first.owns_private(ns, private.source_port()));
        assert_eq!(
            next.inbound(ns, private.source_port(), later),
            Inbound::Drop
        );
        assert_eq!(
            next.inbound(ns, alias, later),
            Inbound::App(private.source_port())
        );
        assert_eq!(next.outbound(ns, private.source_port(), later), Some(alias));
        assert_eq!(next.outbound(ns, PRIVATE.start, later), Some(PRIVATE.start));
        assert_ne!(
            next.reserve(ns, later).unwrap().source_port(),
            PRIVATE.start
        );
        assert_ne!(next.outbound(ns, alias, later).unwrap(), alias);
    }

    #[test]
    fn home_dns_tcp_full_alias_range_preserves_existing_owners() {
        let ns = namespace();
        let ports = HomeTcpPorts::new(&BufferBudget::new(1024 * 1024)).unwrap();
        let now = Instant::now();
        let attempt = ports.attempt(Some(ns.resolver), now);
        let private = attempt.reserve(ns, now).unwrap();
        let last = ALIASES.fold(private.source_port(), |port, expected| {
            assert_eq!(attempt.outbound(ns, port, now), Some(expected));
            assert_eq!(attempt.inbound(ns, expected, now), Inbound::App(port));
            expected
        });
        assert_eq!(attempt.outbound(ns, last, now), None);
        assert_eq!(
            attempt.outbound(ns, last, now + Duration::from_secs(1)),
            None
        );
        assert_eq!(ports.0.lock().unwrap().last_full_log, Some(now));
        assert_eq!(
            attempt.outbound(ns, private.source_port(), now),
            Some(ALIASES.start)
        );
        assert_eq!(attempt.outbound(ns, 50000, now), Some(50000));
    }
}
