//! Port translation at the Home wire boundary. The carrier still owns the
//! exact attempt/admission fence. Do not run this on the Ordinary path.
use std::time::Instant;

use crate::{
    address_translation::{Header, ParseContext, adjusted, is_icmp_error, word},
    home_tcp_ports::TcpPorts,
    home_udp_ports::{Inbound, Namespace, PortAttempt},
    icmp_quotation::quote_range,
};

const TCP: u8 = 6;
const UDP: u8 = 17;
const DNS: u16 = 53;

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum HomeUdpInput {
    App,
    Private,
    Drop,
}

/// Run after app source-address translation, just before sending on Home.
/// False denies the packet; an unchanged packet may still record direct history.
pub fn rewrite_app_outbound(ports: &PortAttempt, bytes: &mut [u8], now: Instant) -> bool {
    rewrite_dns_app_outbound(ports, None, bytes, now)
}

pub fn rewrite_dns_app_outbound(
    ports: &PortAttempt,
    tcp: Option<&TcpPorts>,
    bytes: &mut [u8],
    now: Instant,
) -> bool {
    let Ok(ip) = header(bytes, ParseContext::Received) else {
        return false;
    };
    let namespace = namespace(&ip, true);
    match transport(&ip, bytes, true, tcp.is_some()) {
        Transport::Other => true,
        Transport::Ambiguous => !ambiguous(
            ports,
            tcp,
            &ip,
            namespace.assigned,
            Some(namespace.resolver),
            now,
        ),
        Transport::Dns(port) => {
            // With no applicable owner this is a direct request. Record even
            // a first fragment's tuple so reconfiguration cannot claim it.
            if ip.partial()
                && ambiguous(
                    ports,
                    tcp,
                    &ip,
                    namespace.assigned,
                    Some(namespace.resolver),
                    now,
                )
            {
                return false;
            }
            let original = word(bytes, port);
            let wire = match tcp.filter(|_| ip.protocol == TCP) {
                Some(tcp) => tcp.outbound(namespace, original, now),
                None => ports.outbound(namespace, original, now),
            };
            let Some(wire) = wire else {
                return false;
            };
            rewrite_port(bytes, &ip, 0, port, wire, None);
            true
        }
    }
}

/// Only exact, whole DNS datagrams from the private stack may go out on Home.
pub fn allow_private_outbound(ports: &PortAttempt, bytes: &[u8], now: Instant) -> bool {
    allow_private_dns_outbound(ports, None, bytes, now)
}

/// TCP, when supplied, must have an exact live TCP wire owner too.
pub fn allow_private_dns_outbound(
    ports: &PortAttempt,
    tcp: Option<&TcpPorts>,
    bytes: &[u8],
    now: Instant,
) -> bool {
    let Ok(ip) = header(bytes, ParseContext::Received) else {
        return false;
    };
    let Transport::Dns(port) = transport(&ip, bytes, true, tcp.is_some()) else {
        return false;
    };
    let ns = namespace(&ip, true);
    let port = word(bytes, port);
    whole_transport(&ip, bytes)
        && match tcp.filter(|_| ip.protocol == TCP) {
            Some(tcp) => tcp.owns_private(ns, port),
            None => ports.inbound(ns, port, now) == Inbound::Private,
        }
}

/// Classify before app destination-address translation. App bytes may have
/// their port restored. Private input is a complete reply, never a quotation.
pub fn rewrite_inbound(ports: &PortAttempt, bytes: &mut [u8], now: Instant) -> HomeUdpInput {
    rewrite_dns_inbound(ports, None, bytes, now)
}

/// Apply the same before-translation split to private DNS TCP segments.
pub fn rewrite_dns_inbound(
    ports: &PortAttempt,
    tcp: Option<&TcpPorts>,
    bytes: &mut [u8],
    now: Instant,
) -> HomeUdpInput {
    let mut start = 0;
    let mut end = bytes.len();
    let mut enclosing = None;
    let mut request = false;
    loop {
        let view = &bytes[start..end];
        let context = if enclosing.is_some() {
            ParseContext::Quotation
        } else {
            ParseContext::Received
        };
        let Ok(ip) = header(view, context) else {
            return HomeUdpInput::Drop;
        };
        let namespace = namespace(&ip, request);
        match transport(&ip, view, request, tcp.is_some()) {
            Transport::Dns(port) => {
                if ip.partial() {
                    return if ambiguous(
                        ports,
                        tcp,
                        &ip,
                        namespace.assigned,
                        Some(namespace.resolver),
                        now,
                    ) {
                        HomeUdpInput::Drop
                    } else {
                        HomeUdpInput::App
                    };
                }
                let wire = word(view, port);
                let owner = match tcp.filter(|_| ip.protocol == TCP) {
                    Some(tcp) => tcp.inbound(namespace, wire, now),
                    None => ports.inbound(namespace, wire, now),
                };
                return match owner {
                    Inbound::App(original) => {
                        rewrite_port(
                            &mut bytes[..end],
                            &ip,
                            start,
                            start + port,
                            original,
                            enclosing,
                        );
                        HomeUdpInput::App
                    }
                    Inbound::Private if enclosing.is_none() && whole_transport(&ip, view) => {
                        HomeUdpInput::Private
                    }
                    Inbound::Private | Inbound::Drop => HomeUdpInput::Drop,
                };
            }
            Transport::Ambiguous => {
                let known_peer = (!could_hide_icmp(&ip)).then_some(namespace.resolver);
                return if ambiguous(ports, tcp, &ip, namespace.assigned, known_peer, now) {
                    HomeUdpInput::Drop
                } else {
                    HomeUdpInput::App
                };
            }
            Transport::Other => (),
        }
        if !could_hide_icmp(&ip) {
            return HomeUdpInput::App;
        }
        if ip.non_initial || ip.transport >= view.len().min(ip.declared) {
            return ambiguous_quote(ports, tcp, namespace, now);
        }
        if !is_icmp_error(view, &ip) {
            return HomeUdpInput::App;
        }
        // No assembly in this layer: a fragmented error can conceal a quoted
        // port or part of a UDP checksum. A later fragment cannot be classified.
        if ip.partial() {
            return ambiguous_quote(ports, tcp, namespace, now);
        }
        let Some(quote) = quote_range(&view[..view.len().min(ip.declared)], &ip) else {
            return ambiguous_quote(ports, tcp, namespace, now);
        };
        if !matches!(
            view.get(quote.clone())
                .and_then(|data| data.first())
                .map(|byte| byte >> 4),
            Some(4 | 6)
        ) {
            return ambiguous_quote(ports, tcp, namespace, now);
        }
        if quote.len() < if view[quote.start] >> 4 == 4 { 20 } else { 40 } {
            return ambiguous_quote(ports, tcp, namespace, now);
        }
        enclosing = Some(start + ip.transport + 2);
        end = start + quote.end;
        start += quote.start;
        request = !request;
    }
}

fn header(
    bytes: &[u8],
    context: ParseContext,
) -> Result<Header, crate::address_translation::TranslationError> {
    Header::base(bytes)?.locate(bytes, context)
}

fn namespace(ip: &Header, request: bool) -> Namespace {
    let (assigned, resolver) = if request {
        (ip.source, ip.destination)
    } else {
        (ip.destination, ip.source)
    };
    Namespace { assigned, resolver }
}

fn could_hide_icmp(ip: &Header) -> bool {
    ip.protocol == if ip.ipv4 { 1 } else { 58 } || could_hide_next_header(ip)
}

// A later IPv6 fragment (or short quotation) may stop the extension walk
// before the actual transport can be identified.
fn could_hide_next_header(ip: &Header) -> bool {
    !ip.ipv4 && (!ip.transport_known || (ip.non_initial && matches!(ip.protocol, 0 | 43 | 44 | 60)))
}

fn ambiguous(
    udp: &PortAttempt,
    tcp: Option<&TcpPorts>,
    ip: &Header,
    assigned: std::net::IpAddr,
    peer: Option<std::net::IpAddr>,
    now: Instant,
) -> bool {
    let unknown = could_hide_next_header(ip);
    ((unknown || ip.protocol == UDP) && udp.ambiguous(assigned, peer, now))
        || ((unknown || ip.protocol == TCP)
            && tcp.is_some_and(|tcp| tcp.ambiguous(assigned, peer, now)))
}

fn ambiguous_quote(
    ports: &PortAttempt,
    tcp: Option<&TcpPorts>,
    namespace: Namespace,
    now: Instant,
) -> HomeUdpInput {
    if ports.ambiguous(namespace.assigned, None, now)
        || tcp.is_some_and(|tcp| tcp.ambiguous(namespace.assigned, None, now))
    {
        HomeUdpInput::Drop
    } else {
        HomeUdpInput::App
    }
}

enum Transport {
    Other,
    Ambiguous,
    Dns(usize),
}

fn transport(ip: &Header, bytes: &[u8], request: bool, tcp: bool) -> Transport {
    if could_hide_next_header(ip) {
        return Transport::Ambiguous;
    }
    if ip.protocol != UDP && !(tcp && ip.protocol == TCP) {
        return Transport::Other;
    }
    if !ip.transport_known || ip.non_initial || ip.transport + 4 > bytes.len().min(ip.declared) {
        return Transport::Ambiguous;
    }
    let (source, dest) = (ip.transport, ip.transport + 2);
    let (service, client) = if request {
        (dest, source)
    } else {
        (source, dest)
    };
    if word(bytes, service) != DNS {
        return Transport::Other;
    }
    Transport::Dns(client)
}

fn whole_transport(ip: &Header, bytes: &[u8]) -> bool {
    if ip.partial() || ip.declared > bytes.len() {
        return false;
    }
    let len = ip.declared - ip.transport;
    match ip.protocol {
        TCP => len >= 20 && (20..=len).contains(&(usize::from(bytes[ip.transport + 12] >> 4) * 4)),
        _ => len >= 8 && (8..=len).contains(&usize::from(word(bytes, ip.transport + 4))),
    }
}

fn rewrite_port(
    bytes: &mut [u8],
    ip: &Header,
    start: usize,
    port: usize,
    new: u16,
    enclosing: Option<usize>,
) {
    let old = word(bytes, port);
    if old == new {
        return;
    }
    let mut outer = enclosing.map(|offset| word(bytes, offset));
    let checksum = start + ip.transport + if ip.protocol == TCP { 16 } else { 6 };
    if checksum + 2 <= bytes.len().min(start + ip.declared) {
        let old_checksum = word(bytes, checksum);
        // Preserve omitted IPv4 UDP checksums as well as invalid IPv6 zeros.
        if ip.protocol == TCP || old_checksum != 0 {
            let checksum_adjusted = adjusted(old_checksum, &old.to_be_bytes(), &new.to_be_bytes());
            let checksum_adjusted = if ip.protocol == UDP && checksum_adjusted == 0 {
                u16::MAX
            } else {
                checksum_adjusted
            };
            outer = outer.map(|outer| {
                adjusted(
                    outer,
                    &old_checksum.to_be_bytes(),
                    &checksum_adjusted.to_be_bytes(),
                )
            });
            bytes[checksum..checksum + 2].copy_from_slice(&checksum_adjusted.to_be_bytes());
        }
    }
    bytes[port..port + 2].copy_from_slice(&new.to_be_bytes());
    if let Some((checksum, outer)) = enclosing.zip(outer) {
        // Updating the immediate parent's checksum cancels the changed words'
        // delta for all of its ancestors. IP and ICMP headers align to words.
        let outer = adjusted(outer, &old.to_be_bytes(), &new.to_be_bytes());
        bytes[checksum..checksum + 2].copy_from_slice(&outer.to_be_bytes());
    }
}

#[cfg(test)]
mod tests;
