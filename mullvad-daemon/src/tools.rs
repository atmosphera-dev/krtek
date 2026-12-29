//! Diagnostic classification. Decisions do not install routes or grant
//! forwarding authority; each DNS exchange also needs a live path lease.

use hickory_proto::{
    op::{DnsResponse, Message, Query},
    rr::{Name, RData, RecordType},
};
use krtek_dns::transport::ExchangeError;
use krtek_private_paths::tools::{BlockReason as Reason, PingLane};
#[cfg(target_os = "linux")]
use mullvad_management_interface::types::DnsCheckResponse;
use mullvad_management_interface::types::{
    DnsCheckAnswer, ToolRouteInfo,
    dns_check_answer::Outcome,
    tool_route_info::{BlockReason, Kind},
};
use mullvad_types::{
    settings::local_network_access::split_dns::{DomainError, DomainSuffix},
    states::TunnelState,
};
use std::{
    future::{Future, poll_fn},
    io,
    net::SocketAddr,
    task::Poll,
    time::Duration,
};

pub(crate) const PROBE_TIMEOUT: Duration = Duration::from_secs(2);

/// It can take a few seconds until the next network can answer.
#[cfg(target_os = "linux")]
const PAUSE_AFTER_CHANGE: Duration = Duration::from_secs(1);
#[cfg(target_os = "linux")]
const LONGEST_AFTER_CHANGE: Duration = Duration::from_secs(5);

fn block_reason(reason: Reason) -> BlockReason {
    match reason {
        Reason::KillSwitch => BlockReason::KillSwitch,
        Reason::MullvadConnecting => BlockReason::MullvadConnecting,
        Reason::MullvadBlocked => BlockReason::MullvadBlocked,
        Reason::WireGuardOff => BlockReason::WireguardOff,
        Reason::WaitingForMullvad => BlockReason::WaitingForMullvad,
        Reason::WireGuardUnavailable => BlockReason::WireguardUnavailable,
        Reason::NotInAllowedIps => BlockReason::NotInAllowedIps,
        Reason::SplitDnsUnavailable => BlockReason::SplitDnsUnavailable,
        Reason::PrivateDns => BlockReason::PrivateDns,
    }
}

pub(crate) fn classify_ping_route(lane: PingLane) -> ToolRouteInfo {
    let (kind, block_reason) = match lane {
        PingLane::WireGuard => (Kind::WireguardTunnel, BlockReason::Unspecified),
        PingLane::Local => (Kind::Blocked, BlockReason::LocalIcmpUnsupported),
        PingLane::Mullvad => (Kind::MullvadVpn, BlockReason::Unspecified),
        PingLane::Direct => (Kind::DirectNoVpn, BlockReason::Unspecified),
        PingLane::Blocked(reason) => (Kind::Blocked, block_reason(reason)),
        PingLane::Unknown => (Kind::RouteUnknown, BlockReason::Unspecified),
    };
    ToolRouteInfo {
        kind: kind as i32,
        block_reason: block_reason as i32,
        ..Default::default()
    }
}

pub(crate) fn dns_probe_name(domain: &str) -> Result<Name, DomainError> {
    if domain.trim().starts_with('.') {
        return Err(DomainError);
    }
    let canonical = DomainSuffix::parse(domain)?.canonical();
    Name::from_ascii(canonical).map_err(|_| DomainError)
}

pub(crate) fn dns_question(name: Name, ipv6: bool) -> Message {
    let mut message = Message::query();
    message.metadata.recursion_desired = true;
    let record_type = if ipv6 {
        RecordType::AAAA
    } else {
        RecordType::A
    };
    message.add_query(Query::query(name, record_type));
    message
}

pub(crate) async fn bounded_dns_exchange<T>(
    timeout: Duration,
    allowed: impl Fn() -> bool,
    exchange: impl Future<Output = Result<T, ExchangeError>>,
) -> Result<T, ExchangeError> {
    let mut exchange = std::pin::pin!(exchange);
    tokio::time::timeout(
        timeout,
        poll_fn(|cx| {
            if allowed() {
                exchange.as_mut().poll(cx)
            } else {
                Poll::Ready(Err(ExchangeError::Closed))
            }
        }),
    )
    .await
    .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))?
}

pub(crate) fn relay_label(state: &TunnelState) -> Option<String> {
    let location = state.get_location()?;
    Some(match &location.city {
        Some(city) => format!("{city}, {}", location.country),
        None => location.country.clone(),
    })
}

pub(crate) fn unanswered(ipv6: bool, outcome: Outcome) -> DnsCheckAnswer {
    DnsCheckAnswer {
        ipv6,
        outcome: outcome as i32,
        route: Some(ToolRouteInfo::default()),
        ..Default::default()
    }
}

/// The network changed while it was asked, or there is no server to ask.
#[cfg(target_os = "linux")]
fn is_unavailable(response: &DnsCheckResponse) -> bool {
    let mut answers = response.answers.iter();
    answers.any(|answer| answer.outcome() == Outcome::Unavailable)
}

/// If the network changed during the check, the answers say nothing about the one that comes next. So
/// it is asked again for a while.
#[cfg(target_os = "linux")]
pub(crate) async fn ask_after_change<E, F: Future<Output = Result<DnsCheckResponse, E>>>(
    mut answers: DnsCheckResponse,
    ask: impl Fn() -> F,
) -> Result<DnsCheckResponse, E> {
    let ends = tokio::time::Instant::now() + LONGEST_AFTER_CHANGE;
    while is_unavailable(&answers) {
        let next = async {
            tokio::time::sleep(PAUSE_AFTER_CHANGE).await;
            ask().await
        };
        match tokio::time::timeout_at(ends, next).await {
            Ok(next) => answers = next?,
            Err(_) => break,
        }
    }
    Ok(answers)
}

/// Nothing was asked.
pub(crate) fn blocked(ipv6: bool, reason: Reason, suffix: Option<String>) -> DnsCheckAnswer {
    let mut route = classify_ping_route(PingLane::Blocked(reason));
    route.suffix = suffix;
    DnsCheckAnswer {
        ipv6,
        outcome: Outcome::Blocked as i32,
        response_code: (reason == Reason::SplitDnsUnavailable).then_some(2),
        route: Some(route),
        ..Default::default()
    }
}

pub(crate) fn answer(
    ipv6: bool,
    route: ToolRouteInfo,
    peer: SocketAddr,
    elapsed: Duration,
    result: Result<DnsResponse, ExchangeError>,
) -> DnsCheckAnswer {
    let (outcome, response_code, addresses) = match result {
        Ok(reply) => {
            let addresses = reply
                .answers
                .iter()
                .filter_map(|record| match &record.data {
                    RData::A(ip) if !ipv6 => Some(ip.0.to_string()),
                    RData::AAAA(ip) if ipv6 => Some(ip.0.to_string()),
                    _ => None,
                })
                .collect();
            (
                Outcome::Response,
                Some(u32::from(u16::from(reply.metadata.response_code))),
                addresses,
            )
        }
        Err(ExchangeError::Io(error)) if error.kind() == io::ErrorKind::TimedOut => {
            (Outcome::Timeout, None, vec![])
        }
        Err(_) => return unanswered(ipv6, Outcome::Unavailable),
    };
    DnsCheckAnswer {
        ipv6,
        outcome: outcome as i32,
        response_code,
        addresses,
        latency_ms: elapsed.as_millis().try_into().unwrap_or(u64::MAX),
        server: Some(peer.ip().to_string()),
        route: Some(route),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[tokio::test(start_paused = true)]
    async fn it_is_asked_again_after_a_change_but_not_for_long() {
        let of = |outcome| DnsCheckResponse {
            answers: vec![unanswered(false, outcome)],
        };
        let last_after = async |seconds: u64, answered_at: Option<usize>| {
            let count = std::cell::Cell::new(0);
            let start = tokio::time::Instant::now();
            let ask = || async {
                tokio::time::sleep(Duration::from_secs(seconds)).await;
                count.set(count.get() + 1);
                let is_answered = answered_at == Some(count.get());
                Ok::<_, ()>(of(match is_answered {
                    true => Outcome::Response,
                    false => Outcome::Unavailable,
                }))
            };
            let last = ask_after_change(of(Outcome::Unavailable), ask)
                .await
                .unwrap();
            (
                is_unavailable(&last),
                count.get(),
                start.elapsed().as_secs(),
            )
        };
        assert_eq!(last_after(0, Some(3)).await, (false, 3, 3));
        // However long each of them takes.
        assert!(last_after(0, None).await.2 <= 5);
        assert_eq!(last_after(2, None).await, (true, 1, 5));

        let unasked = || async { Err("asked") };
        let answered = ask_after_change(of(Outcome::Response), unasked).await;
        assert!(answered == Ok(of(Outcome::Response)));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn only_a_change_or_a_missing_server_is_a_reason_to_ask_again() {
        let is_asked_again = |outcomes: [Outcome; 2]| {
            is_unavailable(&DnsCheckResponse {
                answers: outcomes.map(|outcome| unanswered(false, outcome)).to_vec(),
            })
        };
        assert!(is_asked_again([Outcome::Unavailable; 2]));
        assert!(is_asked_again([Outcome::Response, Outcome::Unavailable]));
        assert!(!is_asked_again([Outcome::Response, Outcome::Timeout]));
        assert!(!is_asked_again([Outcome::Blocked; 2]));
    }

    #[test]
    fn ping_classification_distinguishes_each_egress_and_refusal() {
        for (lane, kind, reason) in [
            (
                PingLane::WireGuard,
                Kind::WireguardTunnel,
                BlockReason::Unspecified,
            ),
            (
                PingLane::Local,
                Kind::Blocked,
                BlockReason::LocalIcmpUnsupported,
            ),
            (
                PingLane::Mullvad,
                Kind::MullvadVpn,
                BlockReason::Unspecified,
            ),
            (
                PingLane::Direct,
                Kind::DirectNoVpn,
                BlockReason::Unspecified,
            ),
            (
                PingLane::Blocked(Reason::KillSwitch),
                Kind::Blocked,
                BlockReason::KillSwitch,
            ),
            (
                PingLane::Blocked(Reason::WaitingForMullvad),
                Kind::Blocked,
                BlockReason::WaitingForMullvad,
            ),
            (
                PingLane::Blocked(Reason::WireGuardOff),
                Kind::Blocked,
                BlockReason::WireguardOff,
            ),
            (
                PingLane::Blocked(Reason::WireGuardUnavailable),
                Kind::Blocked,
                BlockReason::WireguardUnavailable,
            ),
            (
                PingLane::Blocked(Reason::MullvadConnecting),
                Kind::Blocked,
                BlockReason::MullvadConnecting,
            ),
            (
                PingLane::Blocked(Reason::MullvadBlocked),
                Kind::Blocked,
                BlockReason::MullvadBlocked,
            ),
            (
                PingLane::Blocked(Reason::SplitDnsUnavailable),
                Kind::Blocked,
                BlockReason::SplitDnsUnavailable,
            ),
            (
                PingLane::Blocked(Reason::NotInAllowedIps),
                Kind::Blocked,
                BlockReason::NotInAllowedIps,
            ),
            (
                PingLane::Blocked(Reason::PrivateDns),
                Kind::Blocked,
                BlockReason::PrivateDns,
            ),
            (
                PingLane::Unknown,
                Kind::RouteUnknown,
                BlockReason::Unspecified,
            ),
        ] {
            let route = classify_ping_route(lane);
            assert_eq!(route.kind, kind as i32);
            assert_eq!(route.block_reason, reason as i32);
        }
    }

    #[test]
    fn dns_probe_uses_one_absolute_question_per_address_family() {
        let name = dns_probe_name("Test.Home").unwrap();
        assert_eq!(name.to_ascii(), "test.home.");
        for invalid in ["", ".home", "1.2.3.4", "::1", "a/b", "https://example.com"] {
            assert!(dns_probe_name(invalid).is_err(), "{invalid}");
        }
        for (ipv6, record_type) in [(false, RecordType::A), (true, RecordType::AAAA)] {
            let message = dns_question(name.clone(), ipv6);
            assert_eq!(
                message.queries,
                vec![Query::query(name.clone(), record_type)]
            );
            assert!(message.metadata.recursion_desired);
        }
    }

    #[tokio::test]
    async fn dns_probe_does_not_poll_the_wire_exchange_without_permission() {
        let sends = std::cell::Cell::new(0);
        for verified_inactive in [Some(false), None, Some(true)] {
            let result = bounded_dns_exchange(
                Duration::from_secs(2),
                || verified_inactive == Some(false),
                async {
                    sends.set(sends.get() + 1);
                    Ok(())
                },
            )
            .await;
            assert_eq!(result.is_ok(), verified_inactive == Some(false));
        }
        assert_eq!(sends.get(), 1);
    }
}
