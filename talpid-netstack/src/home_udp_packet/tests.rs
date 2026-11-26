use super::*;
use crate::{buffer_budget::BufferBudget, home_udp_ports::HomeUdpPorts};

const PRIVATE: u16 = 61000;
const FIRST_ALIAS: u16 = 61016;

fn families() -> [Namespace; 2] {
    [
        ("192.0.2.10", "192.0.2.53"),
        ("2001:db8::10", "2001:db8::53"),
    ]
    .map(|(assigned, resolver)| Namespace {
        assigned: assigned.parse().unwrap(),
        resolver: resolver.parse().unwrap(),
    })
}

fn put(bytes: &mut [u8], at: usize, value: u16) {
    bytes[at..at + 2].copy_from_slice(&value.to_be_bytes());
}

fn checksum(bytes: &[u8]) -> u16 {
    let mut sum: u32 = bytes
        .chunks(2)
        .map(|pair| {
            u32::from(u16::from_be_bytes([
                pair[0],
                pair.get(1).copied().unwrap_or(0),
            ]))
        })
        .sum();
    while sum >> 16 != 0 {
        sum = (sum & 0xffff) + (sum >> 16);
    }
    !(sum as u16)
}

fn transport_checksum(ip: &Header, payload: &[u8]) -> u16 {
    let mut data = Vec::new();
    match (ip.source, ip.destination) {
        (std::net::IpAddr::V4(src), std::net::IpAddr::V4(dst)) => {
            data.extend(src.octets());
            data.extend(dst.octets());
            data.extend([0, ip.protocol]);
            data.extend((payload.len() as u16).to_be_bytes());
        }
        (std::net::IpAddr::V6(src), std::net::IpAddr::V6(dst)) => {
            data.extend(src.octets());
            data.extend(dst.octets());
            data.extend((payload.len() as u32).to_be_bytes());
            data.extend([0, 0, 0, ip.protocol]);
        }
        _ => unreachable!(),
    }
    data.extend(payload);
    checksum(&data)
}

fn packet(ns: Namespace, request: bool, protocol: u8, payload: &[u8]) -> Vec<u8> {
    let (src, dst) = if request {
        (ns.assigned, ns.resolver)
    } else {
        (ns.resolver, ns.assigned)
    };
    let mut bytes = match (src, dst) {
        (std::net::IpAddr::V4(src), std::net::IpAddr::V4(dst)) => {
            let mut ip = vec![0; 20];
            ip[0] = 0x45;
            put(&mut ip, 2, (20 + payload.len()) as u16);
            ip[8] = 64;
            ip[9] = protocol;
            ip[12..16].copy_from_slice(&src.octets());
            ip[16..20].copy_from_slice(&dst.octets());
            let sum = checksum(&ip);
            put(&mut ip, 10, sum);
            ip
        }
        (std::net::IpAddr::V6(src), std::net::IpAddr::V6(dst)) => {
            let mut ip = vec![0; 40];
            ip[0] = 0x60;
            put(&mut ip, 4, payload.len() as u16);
            ip[6] = protocol;
            ip[7] = 64;
            ip[8..24].copy_from_slice(&src.octets());
            ip[24..40].copy_from_slice(&dst.octets());
            ip
        }
        _ => unreachable!(),
    };
    bytes.extend(payload);
    bytes
}

fn datagram(ns: Namespace, request: bool, client: u16, service: u16) -> Vec<u8> {
    let (src, dst) = if request {
        (client, service)
    } else {
        (service, client)
    };
    let mut udp = [0; 13];
    put(&mut udp, 0, src);
    put(&mut udp, 2, dst);
    put(&mut udp, 4, 13);
    udp[8..].copy_from_slice(b"query");
    let mut bytes = packet(ns, request, UDP, &udp);
    let ip = Header::base(&bytes).unwrap();
    let sum = transport_checksum(&ip, &udp);
    put(
        &mut bytes,
        ip.transport + 6,
        if sum == 0 { u16::MAX } else { sum },
    );
    bytes
}

fn quote(ns: Namespace, request: bool, quoted: &[u8], words: u8) -> Vec<u8> {
    let v4 = ns.assigned.is_ipv4();
    let mut icmp = vec![0; 8];
    icmp[0] = if v4 { 3 } else { 1 };
    icmp[if v4 { 5 } else { 4 }] = words;
    icmp.extend(quoted);
    let mut bytes = packet(ns, request, if v4 { 1 } else { 58 }, &icmp);
    let ip = Header::base(&bytes).unwrap();
    let sum = if v4 {
        checksum(&icmp)
    } else {
        transport_checksum(&ip, &icmp)
    };
    put(&mut bytes, ip.transport + 2, sum);
    bytes
}

fn segment(ns: Namespace, request: bool, client: u16, service: u16) -> Vec<u8> {
    let (source, destination) = if request {
        (client, service)
    } else {
        (service, client)
    };
    let mut tcp = [0; 20];
    put(&mut tcp, 0, source);
    put(&mut tcp, 2, destination);
    tcp[12] = 5 << 4;
    tcp[13] = if request { 0x02 } else { 0x12 };
    let mut bytes = packet(ns, request, TCP, &tcp);
    let ip = Header::base(&bytes).unwrap();
    put(&mut bytes, ip.transport + 16, transport_checksum(&ip, &tcp));
    bytes
}

#[test]
fn home_dns_tcp_packet_separates_private_and_app_segments() {
    use crate::home_tcp_ports::HomeTcpPorts;

    let budget = BufferBudget::new(1024 * 1024);
    let udp = HomeUdpPorts::new(&budget).unwrap();
    let tcp = HomeTcpPorts::new(&budget).unwrap();
    for ns in families() {
        let now = Instant::now();
        let udp = udp.attempt(Some(ns.resolver), now);
        let first = tcp.attempt(Some(ns.resolver), now);
        let port = first.reserve(ns, now).unwrap();
        let client = port.source_port();
        let request = segment(ns, true, client, DNS);
        assert!(allow_private_dns_outbound(
            &udp,
            Some(&first),
            &request,
            now
        ));
        assert!(!allow_private_dns_outbound(
            &udp,
            Some(&first),
            &segment(ns, true, client, 54),
            now
        ));
        let mut app = request.clone();
        assert!(rewrite_dns_app_outbound(&udp, Some(&first), &mut app, now));
        let ip = Header::base(&app).unwrap();
        let alias = word(&app, ip.transport);
        assert_ne!(client, alias);
        assert_eq!(transport_checksum(&ip, &app[ip.transport..]), 0);
        assert!(!allow_private_dns_outbound(&udp, Some(&first), &app, now));

        let private = segment(ns, false, client, DNS);
        assert_eq!(
            rewrite_dns_inbound(&udp, Some(&first), &mut private.clone(), now),
            HomeUdpInput::Private
        );
        let mut reply = segment(ns, false, alias, DNS);
        assert_eq!(
            rewrite_dns_inbound(&udp, Some(&first), &mut reply, now),
            HomeUdpInput::App
        );
        assert_eq!(reply, private);

        let mut quoted_private = quote(ns, false, &request, 0);
        assert_eq!(
            rewrite_dns_inbound(&udp, Some(&first), &mut quoted_private, now),
            HomeUdpInput::Drop
        );
        let next = tcp.attempt(None, now);
        assert!(!allow_private_dns_outbound(
            &udp,
            Some(&first),
            &request,
            now
        ));
        assert_eq!(
            rewrite_dns_inbound(&udp, Some(&next), &mut private.clone(), now),
            HomeUdpInput::Drop
        );
        assert_eq!(
            rewrite_dns_inbound(&udp, Some(&next), &mut segment(ns, false, alias, DNS), now),
            HomeUdpInput::App
        );
    }
}

#[test]
fn home_dns_udp_packet_separates_private_alias_and_direct() {
    let ledger = HomeUdpPorts::new(&BufferBudget::new(1024 * 1024)).unwrap();
    for ns in families() {
        let now = Instant::now();
        let attempt = ledger.attempt(Some(ns.resolver), now);
        let private = attempt.reserve(ns, now).unwrap();
        assert_eq!(private.source_port(), PRIVATE);
        let request = datagram(ns, true, PRIVATE, DNS);
        assert!(allow_private_outbound(&attempt, &request, now));
        assert!(!allow_private_outbound(
            &attempt,
            &request[..request.len() - 1],
            now
        ));
        let mut alias = request;
        assert!(rewrite_app_outbound(&attempt, &mut alias, now));
        assert_eq!(alias, datagram(ns, true, FIRST_ALIAS, DNS));
        assert!(!allow_private_outbound(&attempt, &alias, now));
        let mut second = datagram(ns, true, FIRST_ALIAS, DNS);
        assert!(rewrite_app_outbound(&attempt, &mut second, now));
        assert_eq!(second, datagram(ns, true, FIRST_ALIAS + 1, DNS));

        for (wire, original, destination) in [
            (PRIVATE, PRIVATE, HomeUdpInput::Private),
            (FIRST_ALIAS, PRIVATE, HomeUdpInput::App),
            (FIRST_ALIAS + 1, FIRST_ALIAS, HomeUdpInput::App),
            (48000, 48000, HomeUdpInput::App),
        ] {
            let mut reply = datagram(ns, false, wire, DNS);
            assert_eq!(rewrite_inbound(&attempt, &mut reply, now), destination);
            assert_eq!(reply, datagram(ns, false, original, DNS));
        }
        for (client, service) in [(48000, DNS), (PRIVATE, 55)] {
            let direct = datagram(ns, true, client, service);
            let mut out = direct.clone();
            assert!(rewrite_app_outbound(&attempt, &mut out, now));
            assert_eq!(out, direct);
            let direct = datagram(ns, false, client, service);
            let mut reply = direct.clone();
            assert_eq!(
                rewrite_inbound(&attempt, &mut reply, now),
                HomeUdpInput::App
            );
            assert_eq!(reply, direct);
        }
        let successor = ledger.attempt(None, now);
        assert!(!allow_private_outbound(
            &attempt,
            &datagram(ns, true, PRIVATE, DNS),
            now
        ));
        for wire in [PRIVATE, FIRST_ALIAS, FIRST_ALIAS + 1] {
            let mut reply = datagram(ns, false, wire, DNS);
            assert_eq!(
                rewrite_inbound(&successor, &mut reply, now),
                HomeUdpInput::Drop
            );
        }
    }
}

#[test]
fn home_dns_udp_packet_repairs_short_and_nested_icmp_quotes() {
    let ledger = HomeUdpPorts::new(&BufferBudget::new(1024 * 1024)).unwrap();
    for ns in families() {
        let now = Instant::now();
        let attempt = ledger.attempt(Some(ns.resolver), now);
        let _private = attempt.reserve(ns, now).unwrap();
        assert_eq!(attempt.outbound(ns, PRIVATE, now), Some(FIRST_ALIAS));
        let v4 = ns.assigned.is_ipv4();
        let header_len = if v4 { 20 } else { 40 };
        for omitted in [false, true].into_iter().filter(|omitted| v4 || !omitted) {
            let mut wire = datagram(ns, true, FIRST_ALIAS, DNS);
            let mut original = datagram(ns, true, PRIVATE, DNS);
            if omitted {
                put(&mut wire, header_len + 6, 0);
                put(&mut original, header_len + 6, 0);
            }
            for end in [header_len + 4, header_len + 8, wire.len()] {
                let mut received = quote(ns, false, &wire[..end], 0);
                received.extend([0xa5, 0x5a]); // Outside the declared IP length.
                let mut expected = quote(ns, false, &original[..end], 0);
                expected.extend([0xa5, 0x5a]);
                assert_eq!(
                    rewrite_inbound(&attempt, &mut received, now),
                    HomeUdpInput::App
                );
                assert_eq!(received, expected);
            }
            let nested = |quoted: &[u8]| {
                quote(
                    ns,
                    false,
                    &quote(ns, true, &quote(ns, false, quoted, 0), 0),
                    0,
                )
            };
            let mut received = nested(&wire);
            assert_eq!(
                rewrite_inbound(&attempt, &mut received, now),
                HomeUdpInput::App
            );
            assert_eq!(received, nested(&original));
        }
        let mut private_error = quote(ns, false, &datagram(ns, true, PRIVATE, DNS), 0);
        assert_eq!(
            rewrite_inbound(&attempt, &mut private_error, now),
            HomeUdpInput::Drop
        );

        // A multipart quote ending at the UDP header must not treat extension
        // bytes as the missing ports (both base headers align to these units).
        let wire = datagram(ns, true, FIRST_ALIAS, DNS);
        let unit = if v4 { 4 } else { 8 };
        let mut bounded = quote(ns, false, &wire, (header_len / unit) as u8);
        let before = bounded.clone();
        assert_eq!(
            rewrite_inbound(&attempt, &mut bounded, now),
            HomeUdpInput::Drop
        );
        assert_eq!(bounded, before);
    }
}

#[test]
fn home_dns_udp_packet_records_first_fragments_and_rejects_ambiguous_tails() {
    let ledger = HomeUdpPorts::new(&BufferBudget::new(1024 * 1024)).unwrap();
    for ns in families() {
        let now = Instant::now();
        let off = ledger.attempt(None, now);
        let full = datagram(ns, true, PRIVATE, DNS);
        let ip = Header::base(&full).unwrap();
        let mut first = if ip.ipv4 {
            let mut fragment = packet(ns, true, UDP, &full[ip.transport..ip.transport + 8]);
            put(&mut fragment, 6, 0x2000);
            put(&mut fragment, 10, 0);
            let sum = checksum(&fragment[..20]);
            put(&mut fragment, 10, sum);
            fragment
        } else {
            let mut frag = vec![UDP, 0, 0, 1, 1, 2, 3, 4];
            frag.extend(&full[ip.transport..ip.transport + 8]);
            packet(ns, true, 44, &frag)
        };
        let before = first.clone();
        assert!(rewrite_app_outbound(&off, &mut first, now));
        assert_eq!(first, before);
        let on = ledger.attempt(Some(ns.resolver), now);
        let private = on.reserve(ns, now).unwrap();
        assert_ne!(private.source_port(), PRIVATE);
        assert!(!rewrite_app_outbound(&on, &mut first, now));

        let mut tail = if ip.ipv4 {
            let mut fragment = packet(ns, false, UDP, &[0; 8]);
            put(&mut fragment, 6, 1);
            put(&mut fragment, 10, 0);
            let sum = checksum(&fragment[..20]);
            put(&mut fragment, 10, sum);
            fragment
        } else {
            // A Destination Options header follows Fragment in the original
            // packet; this non-initial fragment doesn't contain that header.
            packet(
                ns,
                false,
                44,
                &[60, 0, 0, 8, 1, 2, 3, 4, 0, 0, 0, 0, 0, 0, 0, 0],
            )
        };
        let before = tail.clone();
        assert_eq!(rewrite_inbound(&on, &mut tail, now), HomeUdpInput::Drop);
        assert_eq!(tail, before);
        // A different resolver with no ownership is transparent, including
        // its fragmented UDP and IPv6 tails hiding the extension's protocol.
        let unrelated = Namespace {
            resolver: ns.assigned,
            assigned: ns.resolver,
        };
        let mut direct = if ip.ipv4 {
            packet(unrelated, false, UDP, &[0; 8])
        } else {
            packet(unrelated, false, 44, &tail[40..])
        };
        if ip.ipv4 {
            put(&mut direct, 6, 1);
            put(&mut direct, 10, 0);
            let sum = checksum(&direct[..20]);
            put(&mut direct, 10, sum);
        }
        let before = direct.clone();
        let disabled = ledger.attempt(None, now);
        assert_eq!(
            rewrite_inbound(&disabled, &mut direct, now),
            HomeUdpInput::App
        );
        assert_eq!(direct, before);
    }
}
