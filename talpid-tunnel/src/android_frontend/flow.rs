//! 5-tuple flow extraction and reactor-local bounded slab-LRU conntrack table.
//!
//! Lays the packet-classification seam shared by multi-tunnel CIDR routing,
//! source-IP routing, GeoIP range routing, per-app UID attribution, and
//! Little Snitch–style flow rules without allocating on the hot path.

use std::{
    collections::HashMap,
    net::IpAddr,
    time::{Duration, Instant},
};

use super::config::{CaptureDisposition, CaptureDropReason, FlowClassifier};

pub const MAX_CONNTRACK_FLOWS: usize = 4096;
pub const MAX_FRAGMENT_ENTRIES: usize = 64;

const TCP_PROTOCOL: u8 = 6;
const UDP_PROTOCOL: u8 = 17;
const TCP_FIN: u8 = 0x01;
const TCP_RST: u8 = 0x04;

const TCP_IDLE_TTL: Duration = Duration::from_secs(300);
const TCP_CLOSING_TTL: Duration = Duration::from_secs(5);
const UDP_IDLE_TTL: Duration = Duration::from_secs(60);
const OTHER_IDLE_TTL: Duration = Duration::from_secs(15);
const FRAGMENT_TTL: Duration = Duration::from_secs(10);

const NONE_SLOT: u16 = u16::MAX;

/// Canonical 5-tuple key for flow tracking and policy caching.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct FlowKey {
    pub source: IpAddr,
    pub destination: IpAddr,
    pub protocol: u8,
    pub source_port: u16,
    pub destination_port: u16,
}

/// Rich packet metadata supplied to [`FlowClassifier::classify`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FlowContext {
    pub key: FlowKey,
    pub tcp_flags: Option<u8>,
    pub is_non_initial_fragment: bool,
    pub fragment_id: Option<u32>,
    /// Populated on conntrack miss when per-app UID attribution is enabled.
    pub uid: Option<u32>,
    /// Populated on conntrack miss when DNS/SNI domain attribution is enabled.
    pub domain_id: Option<u64>,
}

impl FlowContext {
    pub fn l3_only(source: IpAddr, destination: IpAddr) -> Self {
        Self {
            key: FlowKey {
                source,
                destination,
                protocol: 0,
                source_port: 0,
                destination_port: 0,
            },
            tcp_flags: None,
            is_non_initial_fragment: false,
            fragment_id: None,
            uid: None,
            domain_id: None,
        }
    }

    fn is_tcp_closing(&self) -> bool {
        self.key.protocol == TCP_PROTOCOL
            && self
                .tcp_flags
                .is_some_and(|flags| (flags & (TCP_FIN | TCP_RST)) != 0)
    }
}

/// Zero-allocation extraction of L3/L4 5-tuple metadata from a raw IPv4 or IPv6 packet.
/// Never rejects ICMP, ESP, GRE, or fragments and never recomputes checksums.
pub fn extract_flow_context(bytes: &[u8], source: IpAddr, destination: IpAddr) -> FlowContext {
    let mut ctx = FlowContext::l3_only(source, destination);
    let Some(version) = bytes.first().map(|byte| byte >> 4) else {
        return ctx;
    };
    match version {
        4 => {
            if bytes.len() < 20 {
                return ctx;
            }
            let ihl = usize::from(bytes[0] & 0x0f) * 4;
            if ihl < 20 || bytes.len() < ihl {
                return ctx;
            }
            let protocol = bytes[9];
            let frag = u16::from_be_bytes([bytes[6], bytes[7]]);
            let frag_offset = frag & 0x1fff;
            let more_frags = (frag & 0x2000) != 0;
            ctx.key.protocol = protocol;
            ctx.is_non_initial_fragment = frag_offset != 0;
            if more_frags || frag_offset != 0 {
                ctx.fragment_id = Some(u32::from(u16::from_be_bytes([bytes[4], bytes[5]])));
            }
            if !ctx.is_non_initial_fragment {
                extract_ports(&bytes[ihl..], protocol, &mut ctx);
            }
        }
        6 => {
            if bytes.len() < 40 {
                return ctx;
            }
            let mut next = bytes[6];
            let mut offset = 40usize;
            // Bounded walk over IPv6 extension headers (Hop-by-Hop, Routing, Fragment, Destination).
            for _ in 0..8 {
                match next {
                    0 | 43 | 60 => {
                        let Some(header) = bytes.get(offset..offset + 2) else {
                            return ctx;
                        };
                        let ext_len = (usize::from(header[1]) + 1) * 8;
                        if offset.checked_add(ext_len).is_none_or(|end| end > bytes.len()) {
                            return ctx;
                        }
                        next = header[0];
                        offset += ext_len;
                    }
                    44 => {
                        let Some(header) = bytes.get(offset..offset + 8) else {
                            return ctx;
                        };
                        let frag_field = u16::from_be_bytes([header[2], header[3]]);
                        let frag_offset = frag_field & 0xfff8;
                        let more_frags = (header[3] & 0x01) != 0;
                        let id = u32::from_be_bytes([header[4], header[5], header[6], header[7]]);
                        next = header[0];
                        offset += 8;
                        if more_frags || frag_offset != 0 {
                            ctx.fragment_id = Some(id);
                            ctx.is_non_initial_fragment = frag_offset != 0;
                        }
                    }
                    _ => break,
                }
            }
            ctx.key.protocol = next;
            if !ctx.is_non_initial_fragment && offset <= bytes.len() {
                extract_ports(&bytes[offset..], next, &mut ctx);
            }
        }
        _ => {}
    }
    ctx
}

fn extract_ports(payload: &[u8], protocol: u8, ctx: &mut FlowContext) {
    if matches!(protocol, TCP_PROTOCOL | UDP_PROTOCOL) && payload.len() >= 4 {
        ctx.key.source_port = u16::from_be_bytes([payload[0], payload[1]]);
        ctx.key.destination_port = u16::from_be_bytes([payload[2], payload[3]]);
        if protocol == TCP_PROTOCOL && payload.len() >= 14 {
            ctx.tcp_flags = Some(payload[13]);
        }
    }
}

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
struct FragmentKey {
    source: IpAddr,
    destination: IpAddr,
    protocol: u8,
    id: u32,
}

#[derive(Clone, Copy)]
struct FragmentEntry {
    disposition: CaptureDisposition,
    policy_revision: u64,
    expires: Instant,
}

struct FlowSlot {
    key: FlowKey,
    disposition: CaptureDisposition,
    policy_revision: u64,
    last_seen: Instant,
    closing: bool,
    prev: u16,
    next: u16,
}

/// Bounded reactor-local conntrack cache with O(1) intrusive LRU eviction and
/// fragment correlation. Only caches classifications from versioned classifiers
/// (`policy_revision() == Some(rev)`).
pub struct FlowTable {
    capacity: usize,
    slots: Vec<FlowSlot>,
    index: HashMap<FlowKey, u16>,
    head: u16,
    tail: u16,
    fragments: HashMap<FragmentKey, FragmentEntry>,
}

impl Default for FlowTable {
    fn default() -> Self {
        Self::with_capacity(MAX_CONNTRACK_FLOWS)
    }
}

impl FlowTable {
    pub fn with_capacity(capacity: usize) -> Self {
        let capacity = capacity.clamp(1, usize::from(u16::MAX) - 1);
        Self {
            capacity,
            slots: Vec::with_capacity(capacity),
            index: HashMap::with_capacity(capacity),
            head: NONE_SLOT,
            tail: NONE_SLOT,
            fragments: HashMap::with_capacity(MAX_FRAGMENT_ENTRIES),
        }
    }

    pub fn clear(&mut self) {
        self.slots.clear();
        self.index.clear();
        self.head = NONE_SLOT;
        self.tail = NONE_SLOT;
        self.fragments.clear();
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.index.len()
    }

    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.index.is_empty()
    }

    pub fn classify(
        &mut self,
        flow: &FlowContext,
        classifier: &dyn FlowClassifier,
        now: Instant,
    ) -> CaptureDisposition {
        let Some(revision) = classifier.policy_revision() else {
            return classifier.classify(flow);
        };
        if flow.is_non_initial_fragment
            && let Some(frag_id) = flow.fragment_id
        {
            let frag_key = FragmentKey {
                source: flow.key.source,
                destination: flow.key.destination,
                protocol: flow.key.protocol,
                id: frag_id,
            };
            if let Some(entry) = self.fragments.get(&frag_key).copied()
                && entry.policy_revision == revision
                && now < entry.expires
            {
                return entry.disposition;
            }
            return classifier.classify(flow);
        }

        if let Some(&slot_idx) = self.index.get(&flow.key) {
            let slot = &mut self.slots[usize::from(slot_idx)];
            let ttl = entry_ttl(slot.key.protocol, slot.closing);
            if slot.policy_revision == revision && now.saturating_duration_since(slot.last_seen) < ttl
            {
                slot.last_seen = now;
                if flow.is_tcp_closing() {
                    slot.closing = true;
                }
                let disposition = slot.disposition;
                self.touch(slot_idx);
                self.record_initial_fragment(flow, disposition, revision, now);
                return disposition;
            }
            let disposition = classifier.classify(flow);
            if matches!(
                disposition,
                CaptureDisposition::Drop(CaptureDropReason::NoTarget)
            ) {
                // Never latch transient carrier unavailability; re-probe on the next packet.
                self.slots[usize::from(slot_idx)].policy_revision = 0;
                return disposition;
            }
            let slot = &mut self.slots[usize::from(slot_idx)];
            slot.disposition = disposition;
            slot.policy_revision = revision;
            slot.last_seen = now;
            slot.closing = flow.is_tcp_closing();
            self.touch(slot_idx);
            self.record_initial_fragment(flow, disposition, revision, now);
            return disposition;
        }

        let disposition = classifier.classify(flow);
        if !matches!(
            disposition,
            CaptureDisposition::Drop(CaptureDropReason::NoTarget)
        ) {
            self.insert(flow, disposition, revision, now);
            self.record_initial_fragment(flow, disposition, revision, now);
        }
        disposition
    }

    fn record_initial_fragment(
        &mut self,
        flow: &FlowContext,
        disposition: CaptureDisposition,
        policy_revision: u64,
        now: Instant,
    ) {
        if flow.is_non_initial_fragment {
            return;
        }
        let Some(frag_id) = flow.fragment_id else {
            return;
        };
        if self.fragments.len() >= MAX_FRAGMENT_ENTRIES {
            self.fragments.retain(|_, entry| now < entry.expires);
            if self.fragments.len() >= MAX_FRAGMENT_ENTRIES
                && let Some(oldest) = self
                    .fragments
                    .iter()
                    .min_by_key(|(_, entry)| entry.expires)
                    .map(|(key, _)| *key)
            {
                self.fragments.remove(&oldest);
            }
        }
        self.fragments.insert(
            FragmentKey {
                source: flow.key.source,
                destination: flow.key.destination,
                protocol: flow.key.protocol,
                id: frag_id,
            },
            FragmentEntry {
                disposition,
                policy_revision,
                expires: now + FRAGMENT_TTL,
            },
        );
    }

    fn insert(
        &mut self,
        flow: &FlowContext,
        disposition: CaptureDisposition,
        policy_revision: u64,
        now: Instant,
    ) {
        let slot_idx = if self.slots.len() < self.capacity {
            let idx = self.slots.len() as u16;
            self.slots.push(FlowSlot {
                key: flow.key,
                disposition,
                policy_revision,
                last_seen: now,
                closing: flow.is_tcp_closing(),
                prev: NONE_SLOT,
                next: NONE_SLOT,
            });
            idx
        } else {
            let victim = self.tail;
            self.unlink(victim);
            let old_key = self.slots[usize::from(victim)].key;
            self.index.remove(&old_key);
            let slot = &mut self.slots[usize::from(victim)];
            slot.key = flow.key;
            slot.disposition = disposition;
            slot.policy_revision = policy_revision;
            slot.last_seen = now;
            slot.closing = flow.is_tcp_closing();
            slot.prev = NONE_SLOT;
            slot.next = NONE_SLOT;
            victim
        };
        self.index.insert(flow.key, slot_idx);
        self.push_front(slot_idx);
    }

    fn touch(&mut self, slot_idx: u16) {
        if self.head == slot_idx {
            return;
        }
        self.unlink(slot_idx);
        self.push_front(slot_idx);
    }

    fn unlink(&mut self, slot_idx: u16) {
        let prev = self.slots[usize::from(slot_idx)].prev;
        let next = self.slots[usize::from(slot_idx)].next;
        if prev != NONE_SLOT {
            self.slots[usize::from(prev)].next = next;
        } else {
            self.head = next;
        }
        if next != NONE_SLOT {
            self.slots[usize::from(next)].prev = prev;
        } else {
            self.tail = prev;
        }
        self.slots[usize::from(slot_idx)].prev = NONE_SLOT;
        self.slots[usize::from(slot_idx)].next = NONE_SLOT;
    }

    fn push_front(&mut self, slot_idx: u16) {
        let old_head = self.head;
        self.slots[usize::from(slot_idx)].prev = NONE_SLOT;
        self.slots[usize::from(slot_idx)].next = old_head;
        if old_head != NONE_SLOT {
            self.slots[usize::from(old_head)].prev = slot_idx;
        } else {
            self.tail = slot_idx;
        }
        self.head = slot_idx;
    }
}

fn entry_ttl(protocol: u8, closing: bool) -> Duration {
    match protocol {
        TCP_PROTOCOL if closing => TCP_CLOSING_TTL,
        TCP_PROTOCOL => TCP_IDLE_TTL,
        UDP_PROTOCOL => UDP_IDLE_TTL,
        _ => OTHER_IDLE_TTL,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use talpid_types::relay_flow::RelayTargetId;

    struct CountingClassifier {
        revision: AtomicU64,
        calls: AtomicU64,
        target: AtomicU64,
    }

    impl CountingClassifier {
        fn new(revision: u64, target: RelayTargetId) -> Self {
            Self {
                revision: AtomicU64::new(revision),
                calls: AtomicU64::new(0),
                target: AtomicU64::new(target.get()),
            }
        }
    }

    impl FlowClassifier for CountingClassifier {
        fn policy_revision(&self) -> Option<u64> {
            Some(self.revision.load(Ordering::Acquire))
        }

        fn classify(&self, _flow: &FlowContext) -> CaptureDisposition {
            self.calls.fetch_add(1, Ordering::Relaxed);
            CaptureDisposition::Tunnel(
                RelayTargetId::new(self.target.load(Ordering::Acquire)).unwrap(),
            )
        }
    }

    fn ipv4_tcp(src: [u8; 4], dst: [u8; 4], sport: u16, dport: u16, flags: u8) -> Vec<u8> {
        let mut pkt = vec![0u8; 40];
        pkt[0] = 0x45;
        pkt[9] = TCP_PROTOCOL;
        pkt[12..16].copy_from_slice(&src);
        pkt[16..20].copy_from_slice(&dst);
        pkt[20..22].copy_from_slice(&sport.to_be_bytes());
        pkt[22..24].copy_from_slice(&dport.to_be_bytes());
        pkt[33] = flags;
        pkt
    }

    #[test]
    fn extracts_ipv4_tcp_udp_and_fragment_metadata() {
        let src: IpAddr = "172.27.1.1".parse().unwrap();
        let dst: IpAddr = "198.51.100.10".parse().unwrap();
        let mut pkt = ipv4_tcp([172, 27, 1, 1], [198, 51, 100, 10], 54321, 443, 0x02);
        let ctx = extract_flow_context(&pkt, src, dst);
        assert_eq!(ctx.key.protocol, TCP_PROTOCOL);
        assert_eq!(ctx.key.source_port, 54321);
        assert_eq!(ctx.key.destination_port, 443);
        assert_eq!(ctx.tcp_flags, Some(0x02));
        assert!(!ctx.is_non_initial_fragment);
        assert_eq!(ctx.fragment_id, None);

        // Non-initial fragment carries fragment_id but no transport ports.
        pkt[4..6].copy_from_slice(&0x1234u16.to_be_bytes());
        pkt[6..8].copy_from_slice(&0x0010u16.to_be_bytes());
        let non_initial = extract_flow_context(&pkt, src, dst);
        assert!(non_initial.is_non_initial_fragment);
        assert_eq!(non_initial.fragment_id, Some(0x1234));
        assert_eq!(non_initial.key.source_port, 0);
        assert_eq!(non_initial.key.destination_port, 0);
    }

    #[test]
    fn extracts_ipv6_fragment_and_udp_ports() {
        let src: IpAddr = "fd00::1".parse().unwrap();
        let dst: IpAddr = "2001:db8::9".parse().unwrap();
        let mut pkt = vec![0u8; 56];
        pkt[0] = 0x60;
        pkt[6] = 44; // Fragment extension header
        // Fragment header: next=UDP(17), reserved=0, offset=0 + M=1, id=0xabcdef01
        pkt[40] = UDP_PROTOCOL;
        pkt[43] = 0x01;
        pkt[44..48].copy_from_slice(&0xabcdef01u32.to_be_bytes());
        pkt[48..50].copy_from_slice(&12345u16.to_be_bytes());
        pkt[50..52].copy_from_slice(&5353u16.to_be_bytes());
        let ctx = extract_flow_context(&pkt, src, dst);
        assert_eq!(ctx.key.protocol, UDP_PROTOCOL);
        assert_eq!(ctx.key.source_port, 12345);
        assert_eq!(ctx.key.destination_port, 5353);
        assert!(!ctx.is_non_initial_fragment);
        assert_eq!(ctx.fragment_id, Some(0xabcdef01));
    }

    #[test]
    fn conntrack_caches_evicts_lru_expires_closing_and_invalidates_on_revision() {
        let mut table = FlowTable::with_capacity(2);
        let classifier = CountingClassifier::new(1, RelayTargetId::HOME);
        let t0 = Instant::now();
        let src: IpAddr = "172.27.1.1".parse().unwrap();
        let dst: IpAddr = "198.51.100.10".parse().unwrap();
        let make = |sport: u16, flags: Option<u8>| FlowContext {
            key: FlowKey {
                source: src,
                destination: dst,
                protocol: TCP_PROTOCOL,
                source_port: sport,
                destination_port: 443,
            },
            tcp_flags: flags,
            is_non_initial_fragment: false,
            fragment_id: None,
            uid: None,
            domain_id: None,
        };

        // First lookup misses, second hits.
        assert_eq!(
            table.classify(&make(1000, Some(0x02)), &classifier, t0),
            CaptureDisposition::Tunnel(RelayTargetId::HOME)
        );
        assert_eq!(
            table.classify(&make(1000, Some(0x10)), &classifier, t0 + Duration::from_secs(1)),
            CaptureDisposition::Tunnel(RelayTargetId::HOME)
        );
        assert_eq!(classifier.calls.load(Ordering::Relaxed), 1);

        // Fill capacity=2 and touch 1000 so 1001 is evicted when 1002 arrives.
        table.classify(&make(1001, Some(0x02)), &classifier, t0 + Duration::from_secs(2));
        table.classify(&make(1000, Some(0x10)), &classifier, t0 + Duration::from_secs(3));
        table.classify(&make(1002, Some(0x02)), &classifier, t0 + Duration::from_secs(4));
        assert_eq!(table.len(), 2);
        assert_eq!(classifier.calls.load(Ordering::Relaxed), 3);

        // 1000 is still cached; 1001 was evicted and misses.
        table.classify(&make(1000, Some(0x10)), &classifier, t0 + Duration::from_secs(5));
        assert_eq!(classifier.calls.load(Ordering::Relaxed), 3);
        table.classify(&make(1001, Some(0x10)), &classifier, t0 + Duration::from_secs(6));
        assert_eq!(classifier.calls.load(Ordering::Relaxed), 4);

        // TCP FIN drops TTL to 5s.
        table.classify(
            &make(1001, Some(TCP_FIN)),
            &classifier,
            t0 + Duration::from_secs(7),
        );
        assert_eq!(classifier.calls.load(Ordering::Relaxed), 4);
        table.classify(
            &make(1001, Some(0x02)),
            &classifier,
            t0 + Duration::from_secs(13),
        );
        assert_eq!(classifier.calls.load(Ordering::Relaxed), 5);

        // Bumping policy revision invalidates cached entry immediately.
        classifier.target.store(RelayTargetId::MULLVAD.get(), Ordering::Release);
        classifier.revision.store(2, Ordering::Release);
        assert_eq!(
            table.classify(
                &make(1001, Some(0x10)),
                &classifier,
                t0 + Duration::from_secs(14)
            ),
            CaptureDisposition::Tunnel(RelayTargetId::MULLVAD)
        );
        assert_eq!(classifier.calls.load(Ordering::Relaxed), 6);
    }

    #[test]
    fn initial_fragment_disposition_is_reused_by_non_initial_fragment() {
        let mut table = FlowTable::with_capacity(8);
        let classifier = CountingClassifier::new(1, RelayTargetId::auxiliary_slot(2).unwrap());
        let t0 = Instant::now();
        let src: IpAddr = "172.27.1.1".parse().unwrap();
        let dst: IpAddr = "198.51.100.20".parse().unwrap();
        let first = FlowContext {
            key: FlowKey {
                source: src,
                destination: dst,
                protocol: UDP_PROTOCOL,
                source_port: 5000,
                destination_port: 51820,
            },
            tcp_flags: None,
            is_non_initial_fragment: false,
            fragment_id: Some(77),
            uid: None,
            domain_id: None,
        };
        let second = FlowContext {
            key: FlowKey {
                source: src,
                destination: dst,
                protocol: UDP_PROTOCOL,
                source_port: 0,
                destination_port: 0,
            },
            tcp_flags: None,
            is_non_initial_fragment: true,
            fragment_id: Some(77),
            uid: None,
            domain_id: None,
        };
        let expected = CaptureDisposition::Tunnel(RelayTargetId::auxiliary_slot(2).unwrap());
        assert_eq!(table.classify(&first, &classifier, t0), expected);
        assert_eq!(table.classify(&second, &classifier, t0 + Duration::from_secs(1)), expected);
        assert_eq!(classifier.calls.load(Ordering::Relaxed), 1);
    }
}
