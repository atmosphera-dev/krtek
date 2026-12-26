use hickory_proto::{
    op::{Message, MessageType, Query, ResponseCode},
    rr::{Name, RData, RecordType},
};
use std::{
    io,
    net::{IpAddr, SocketAddr},
    time::Duration,
};
use talpid_tunnel::tun_provider::transport::LOCAL_ONLY_MTU;
use talpid_types::relay_flow::RelaySources;

/// The largest packet a common Internet path carries.
const DIRECT_PATH_MTU: u16 = 1500;

/// Outer IP, UDP and WireGuard data headers around one Home packet.
fn overhead(endpoint_is_ipv6: bool) -> u16 {
    if endpoint_is_ipv6 { 80 } else { 60 }
}

/// Only AmneziaWG padding (`s4`) lowers the MTU of a direct connection. Plain WireGuard keeps
/// the configured value.
pub(super) fn effective_direct_mtu(
    endpoint_is_ipv6: bool,
    configured_mtu: Option<u16>,
    s4: Option<u16>,
) -> u16 {
    let wanted = configured_mtu.unwrap_or(LOCAL_ONLY_MTU);
    s4.map_or(wanted, |s4| {
        wanted.min((DIRECT_PATH_MTU - overhead(endpoint_is_ipv6)).saturating_sub(s4))
    })
}

pub(super) fn effective_nested_mtu(
    mullvad_mtu: u16,
    endpoint_is_ipv6: bool,
    configured_mtu: Option<u16>,
    s4: u16,
) -> u16 {
    let budget = mullvad_mtu
        .saturating_sub(overhead(endpoint_is_ipv6))
        .saturating_sub(s4);
    configured_mtu.map_or(budget, |configured| configured.min(budget))
}

pub(super) fn assigned_sources_for_mtu(mut assigned: RelaySources, mtu: u16) -> RelaySources {
    if mtu < 1280 {
        assigned.ipv6 = None;
    }
    if mtu < 576 {
        assigned.ipv4 = None;
    }
    assigned
}

fn select_nested_endpoint(candidates: &[IpAddr], mullvad_sources: RelaySources) -> Option<IpAddr> {
    candidates.iter().copied().find(|ip| {
        !ip.is_unspecified()
            && !ip.is_loopback()
            && !ip.is_multicast()
            && match ip {
                IpAddr::V4(ip) => {
                    mullvad_sources.ipv4.is_some() && !ip.is_link_local() && !ip.is_broadcast()
                }
                IpAddr::V6(ip) => {
                    mullvad_sources.ipv6.is_some()
                        && !ip.is_unicast_link_local()
                        && ip.to_ipv4_mapped().is_none()
                }
            }
    })
}

fn matching_answers(request: &Message, response: &Message) -> Vec<IpAddr> {
    let [query] = request.queries.as_slice() else {
        return Vec::new();
    };
    let mut name = &query.name;
    // Follow only the queried name's alias chain, bounded even if it loops.
    for _ in 0..=response.answers.len() {
        let mut addresses = Vec::new();
        let mut alias = None;
        for answer in &response.answers {
            if &answer.name != name || answer.dns_class != query.query_class {
                continue;
            }
            match (&answer.data, query.query_type) {
                (RData::A(ip), RecordType::A) => addresses.push(ip.0.into()),
                (RData::AAAA(ip), RecordType::AAAA) => addresses.push(ip.0.into()),
                (RData::CNAME(target), _) => alias = Some(&target.0),
                _ => (),
            }
        }
        if !addresses.is_empty() || alias.is_none() {
            return addresses;
        }
        name = alias.expect("checked DNS alias");
    }
    Vec::new()
}

/// Asks the DNS servers of one connected Mullvad tunnel, inside that tunnel only.
pub(in crate::gotatun) trait MullvadResolver: Sync {
    /// This device's addresses in the tunnel.
    fn sources(&self) -> RelaySources;
    fn dns_servers(&self) -> &[IpAddr];
    /// Whether it is still the connection that this lookup started on.
    fn current(&self) -> bool;
    /// Send one query. `None` is no answer, an error ends the whole lookup.
    fn exchange(
        &self,
        resolver: SocketAddr,
        query: Vec<u8>,
    ) -> impl Future<Output = io::Result<Option<Vec<u8>>>> + Send;
}

pub(in crate::gotatun) async fn resolve_endpoint(
    carrier: &impl MullvadResolver,
    host: &str,
) -> io::Result<IpAddr> {
    if let Ok(ip) = host.parse() {
        return select_nested_endpoint(&[ip], carrier.sources())
            .ok_or_else(|| io::ErrorKind::AddrNotAvailable.into());
    }
    let mut name = Name::from_ascii(host).map_err(|_| io::ErrorKind::InvalidInput)?;
    name.set_fqdn(true);
    // The roaming owner's input selection also covers the backoff and query,
    // so stop, capture replacement or carrier retirement cancels this work.
    for backoff in [
        Duration::ZERO,
        Duration::from_secs(1),
        Duration::from_secs(2),
    ] {
        if !backoff.is_zero() {
            tokio::time::sleep(backoff).await;
        }
        match lookup_endpoint(carrier, &name).await {
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => continue,
            result => return result,
        }
    }
    Err(io::ErrorKind::TimedOut.into())
}

async fn lookup_endpoint(carrier: &impl MullvadResolver, name: &Name) -> io::Result<IpAddr> {
    let sources = carrier.sources();
    let mut transient = false;
    for (enabled, kind) in [
        (sources.ipv4.is_some(), RecordType::A),
        (sources.ipv6.is_some(), RecordType::AAAA),
    ] {
        if !enabled {
            continue;
        }
        let mut request = Message::query();
        request.add_query(Query::query(name.clone(), kind));
        request.metadata.recursion_desired = true;
        let bytes = request.to_vec().map_err(io::Error::other)?;
        for resolver in carrier.dns_servers().iter().copied() {
            if !carrier.current() {
                return Err(io::ErrorKind::BrokenPipe.into());
            }
            let Some(resolver) = select_nested_endpoint(&[resolver], sources) else {
                continue;
            };
            let exchange = carrier.exchange(SocketAddr::new(resolver, 53), bytes.clone());
            let reply = match tokio::time::timeout(Duration::from_secs(5), exchange).await {
                Ok(Ok(Some(reply))) => reply,
                Ok(Err(error)) => return Err(error),
                Ok(Ok(None)) | Err(_) => {
                    transient = true;
                    continue;
                }
            };
            let Ok(reply) = Message::from_vec(&reply) else {
                continue;
            };
            if reply.metadata.id != request.metadata.id
                || reply.metadata.message_type != MessageType::Response
                || reply.metadata.op_code != request.metadata.op_code
                || reply.metadata.truncation
                || reply.queries != request.queries
            {
                continue;
            }
            match reply.metadata.response_code {
                ResponseCode::ServFail => transient = true,
                ResponseCode::NoError => {
                    let addresses = matching_answers(&request, &reply);
                    if let Some(endpoint) = select_nested_endpoint(&addresses, sources) {
                        return Ok(endpoint);
                    }
                }
                _ => (),
            }
        }
    }
    if transient {
        Err(io::ErrorKind::WouldBlock.into())
    } else {
        Err(io::ErrorKind::AddrNotAvailable.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{Ipv4Addr, Ipv6Addr};

    fn dual_stack() -> RelaySources {
        RelaySources {
            ipv4: Some(Ipv4Addr::new(10, 0, 0, 2)),
            ipv6: Some("fd00::2".parse().unwrap()),
        }
    }

    #[test]
    fn home_nested_mtu_reserves_both_outer_header_sizes() {
        assert_eq!(effective_nested_mtu(1380, false, None, 0), 1320);
        assert_eq!(effective_nested_mtu(1380, true, None, 0), 1300);
        assert_eq!(effective_nested_mtu(1380, false, Some(1280), 0), 1280);
        assert_eq!(effective_nested_mtu(1380, false, Some(1420), 0), 1320);
        assert_eq!(effective_nested_mtu(1380, true, Some(1420), 0), 1300);
        assert_eq!(effective_nested_mtu(1350, true, None, 0), 1270);
        assert_eq!(effective_nested_mtu(40, true, None, 0), 0);
        assert_eq!(effective_nested_mtu(1380, true, None, 12), 1288);
        assert_eq!(effective_nested_mtu(1380, true, None, 1301), 0);
    }

    #[test]
    fn home_direct_mtu_reserves_s4_only_for_amnezia() {
        assert_eq!(effective_direct_mtu(false, Some(1420), None), 1420);
        assert_eq!(effective_direct_mtu(true, None, None), 1280);
        assert_eq!(effective_direct_mtu(false, Some(1420), Some(60)), 1380);
        assert_eq!(effective_direct_mtu(true, Some(1420), Some(60)), 1360);
        assert_eq!(effective_direct_mtu(false, None, Some(60)), 1280);
        assert_eq!(effective_direct_mtu(false, None, Some(844)), 596);
        assert_eq!(effective_direct_mtu(true, None, Some(844)), 576);
    }

    #[test]
    fn home_nested_sources_keep_only_families_the_mtu_supports() {
        let assigned = dual_stack();
        assert_eq!(assigned_sources_for_mtu(assigned, 1280), assigned);
        let only_v4 = assigned_sources_for_mtu(assigned, 1270);
        assert_eq!(only_v4.ipv4, assigned.ipv4);
        assert_eq!(only_v4.ipv6, None);
        let no_sources = assigned_sources_for_mtu(assigned, 575);
        assert_eq!((no_sources.ipv4, no_sources.ipv6), (None, None));
    }

    #[test]
    fn home_nested_endpoint_uses_only_usable_mullvad_families() {
        let ipv4: IpAddr = "192.0.2.20".parse().unwrap();
        let ipv6: IpAddr = "2001:db8::20".parse().unwrap();
        let sources = dual_stack();
        let ipv4_only = RelaySources {
            ipv6: None,
            ..sources
        };
        let ipv6_only = RelaySources {
            ipv4: None,
            ..sources
        };
        assert_eq!(select_nested_endpoint(&[ipv6, ipv4], ipv4_only), Some(ipv4));
        assert_eq!(select_nested_endpoint(&[ipv4, ipv6], ipv6_only), Some(ipv6));
        assert_eq!(
            select_nested_endpoint(
                &[
                    Ipv4Addr::LOCALHOST.into(),
                    Ipv6Addr::UNSPECIFIED.into(),
                    "224.0.0.1".parse().unwrap(),
                    "fe80::1".parse().unwrap(),
                    "169.254.0.1".parse().unwrap(),
                    "::ffff:192.0.2.20".parse().unwrap()
                ],
                sources
            ),
            None
        );
    }
}
