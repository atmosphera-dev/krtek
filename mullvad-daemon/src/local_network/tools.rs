//! Diagnostic classification. Decisions do not install routes or grant
//! forwarding authority; each DNS exchange also needs a live path lease.

use hickory_proto::{
    op::{Message, Query},
    rr::{Name, RecordType},
};
use mullvad_management_interface::types::{
    ToolRouteInfo,
    tool_route_info::{BlockReason, Kind},
};
use mullvad_types::settings::local_network_access::split_dns::{DomainError, DomainSuffix};
use std::{
    future::{Future, poll_fn},
    io,
    task::Poll,
    time::Duration,
};

use crate::split_dns::transport::ExchangeError;

#[cfg(target_os = "android")]
mod android;
#[cfg(any(target_os = "android", all(test, target_os = "linux")))]
mod physical;

#[derive(Clone, Copy, PartialEq, Eq)]
enum PingLane {
    WireGuard,
    Local,
    Mullvad,
    Direct,
    Blocked(BlockReason),
    Unknown,
}

fn classify_ping_route(lane: PingLane) -> ToolRouteInfo {
    let (kind, block_reason) = match lane {
        PingLane::WireGuard => (Kind::WireguardTunnel, BlockReason::Unspecified),
        PingLane::Local => (Kind::Blocked, BlockReason::LocalIcmpUnsupported),
        PingLane::Mullvad => (Kind::MullvadVpn, BlockReason::Unspecified),
        PingLane::Direct => (Kind::DirectNoVpn, BlockReason::Unspecified),
        PingLane::Blocked(reason) => (Kind::Blocked, reason),
        PingLane::Unknown => (Kind::RouteUnknown, BlockReason::Unspecified),
    };
    ToolRouteInfo {
        kind: kind as i32,
        block_reason: block_reason as i32,
        ..Default::default()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DnsLane {
    Split,
    Mullvad,
    Direct,
    Blocked(BlockReason),
}

fn classify_dns_route(plaintext_allowed: bool, suffix: bool, ordinary: DnsLane) -> DnsLane {
    if !plaintext_allowed {
        DnsLane::Blocked(BlockReason::PrivateDns)
    } else if suffix {
        DnsLane::Split
    } else {
        ordinary
    }
}

pub(crate) fn dns_probe_name(domain: &str) -> Result<Name, DomainError> {
    if domain.trim().starts_with('.') {
        return Err(DomainError);
    }
    let canonical = DomainSuffix::parse(domain)?.canonical();
    Name::from_ascii(canonical).map_err(|_| DomainError)
}

fn dns_question(name: Name, ipv6: bool) -> Message {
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

async fn bounded_dns_exchange<T>(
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

#[cfg(test)]
mod tests {
    use super::*;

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
                PingLane::Blocked(BlockReason::KillSwitch),
                Kind::Blocked,
                BlockReason::KillSwitch,
            ),
            (
                PingLane::Blocked(BlockReason::WaitingForMullvad),
                Kind::Blocked,
                BlockReason::WaitingForMullvad,
            ),
            (
                PingLane::Blocked(BlockReason::WireguardOff),
                Kind::Blocked,
                BlockReason::WireguardOff,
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
    fn dns_classification_keeps_private_queries_off_ordinary_lanes() {
        for ordinary in [DnsLane::Direct, DnsLane::Mullvad] {
            assert!(classify_dns_route(true, false, ordinary) == ordinary);
            assert!(classify_dns_route(true, true, ordinary) == DnsLane::Split);
            for suffix in [false, true] {
                assert!(
                    classify_dns_route(false, suffix, ordinary)
                        == DnsLane::Blocked(BlockReason::PrivateDns)
                );
            }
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
