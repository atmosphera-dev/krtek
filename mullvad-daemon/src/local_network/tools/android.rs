use super::{
    BlockReason, DnsLane, Kind, PingLane, ToolRouteInfo, bounded_dns_exchange, classify_dns_route,
    classify_ping_route, dns_question,
};
use crate::{
    android_dns::AndroidDnsResolver,
    local_delivery::{DeliveryAuthority, DeliveryConfig},
    local_network::LocalNetworkRuntime,
    split_dns::{
        platform::home_path::{HomeDnsPath, HomeDnsQuery},
        transport::{ExchangeError, Protocol, validate_reply},
    },
};
use hickory_proto::{
    op::{DnsResponse, Message},
    rr::{Name, RData},
};
use mullvad_management_interface::types::{
    DnsCheckAnswer, DnsCheckResponse, dns_check_answer::Outcome,
};
use mullvad_types::{
    settings::local_network_access::{
        LocalNetworkAccess, eligibility::NetworkObservation, home_tunnel::HomeTunnelState,
    },
    states::{TargetState, TunnelState},
};
use std::{
    future::Future,
    io,
    net::{IpAddr, SocketAddr},
    sync::Arc,
    time::Duration,
};
use talpid_tunnel::{
    android_frontend::{CaptureDisposition, SystemDnsSnapshot},
    packet_attachment::{AttachmentBroker, MullvadCarrierAdmission},
};
use talpid_types::relay_flow::{RelayCapture, RelayTargetId};

const PROBE_TIMEOUT: Duration = Duration::from_secs(2);

impl LocalNetworkRuntime {
    pub(crate) fn inspect_ping_route(
        &self,
        destination: IpAddr,
        policy: &LocalNetworkAccess,
        target: TargetState,
        state: &TunnelState,
        resolver: &AndroidDnsResolver,
    ) -> ToolRouteInfo {
        let carrier = self.broker.snapshot();
        let applied = self.delivery.applied_config();
        let physical = probe_physical(resolver);
        let mut route = self.ping_capture_lane(destination, applied.as_ref(), resolver, policy);
        let home_range = policy
            .selected_home_routes()
            .filter(|range| range.contains(destination))
            .max_by_key(|range| range.prefix());
        if let Some(range) = home_range
            && route == PingLane::Unknown
            && !carrier.capture_ready
        {
            route = PingLane::Blocked(home_block_reason(
                policy,
                self.home_policy.sample_status(&self.broker).0.state,
            ));
            let mut info = classify_ping_route(route);
            info.range = Some(range.to_string());
            return info;
        }
        if route == PingLane::Unknown && home_range.is_none() {
            route = match ordinary_lane(target, state, resolver) {
                DnsLane::Blocked(reason) => PingLane::Blocked(reason),
                DnsLane::Direct
                    if !destination.is_loopback()
                        && physical.as_ref().is_some_and(|snapshot| {
                            resolver.probe_default_interface(false)
                                == Some((snapshot.network_handle, snapshot.interface_index as u32))
                        })
                        && applied
                            .as_ref()
                            .is_none_or(|config| !captures_destination(config, destination)) =>
                {
                    PingLane::Direct
                }
                _ => PingLane::Unknown,
            };
        }
        let mut result = classify_ping_route(route);
        result.capture_epoch = carrier.capture_generation.unwrap_or_default();
        if let Some(snapshot) = &physical {
            observe_physical(&mut result, snapshot, self.observation.as_ref());
        }
        if route == PingLane::WireGuard
            || matches!(
                route,
                PingLane::Blocked(
                    BlockReason::WireguardOff
                        | BlockReason::WaitingForMullvad
                        | BlockReason::WireguardUnavailable
                )
            )
        {
            result.range = home_range.map(|range| range.to_string());
        }
        if route == PingLane::Local {
            let mut rules = policy.matching_rules(destination);
            result.rule = rules
                .next()
                .filter(|_| rules.next().is_none())
                .map(|rule| rule.name.clone());
        }
        if route == PingLane::Mullvad || route == PingLane::WireGuard && nested_home(policy) {
            result.relay = relay_label(state);
        }
        result
    }

    fn ping_capture_lane(
        &self,
        destination: IpAddr,
        config: Option<&DeliveryConfig>,
        resolver: &AndroidDnsResolver,
        policy: &LocalNetworkAccess,
    ) -> PingLane {
        let Some(config) = config.filter(|config| captures_destination(config, destination)) else {
            return PingLane::Unknown;
        };
        let Some(capture) = self.broker.diagnostic_capture() else {
            return PingLane::Unknown;
        };
        let Some(sink) = capture.sink() else {
            return PingLane::Unknown;
        };
        let observed = resolver.probe_default_interface(true);
        if observed.is_none()
            || sink
                .identity()
                .network_handle
                .is_some_and(|handle| observed.is_none_or(|(active, _)| active as u64 != handle))
        {
            return PingLane::Unknown;
        }
        let sources = sink.identity().sources;
        let source = if destination.is_ipv4() {
            sources.ipv4.map(IpAddr::from)
        } else {
            sources.ipv6.map(IpAddr::from)
        };
        let Some(source) = source else {
            return PingLane::Unknown;
        };
        match self
            .delivery
            .authority
            .capture_destination(source, destination)
        {
            CaptureDisposition::Local => PingLane::Local,
            CaptureDisposition::Tunnel(RelayTargetId::HOME) => PingLane::WireGuard,
            CaptureDisposition::Tunnel(RelayTargetId::MULLVAD)
                if config.router_config().is_some()
                    && mullvad_admission(&self.broker).is_some() =>
            {
                PingLane::Mullvad
            }
            CaptureDisposition::Drop(_) => PingLane::Blocked(home_block_reason(
                policy,
                self.home_policy.sample_status(&self.broker).0.state,
            )),
            _ => PingLane::Unknown,
        }
    }

    pub(crate) fn dns_check(
        &self,
        domain: Name,
        policy: &LocalNetworkAccess,
        target: TargetState,
        state: &TunnelState,
        resolver: AndroidDnsResolver,
    ) -> DnsCheck {
        let (revision, suffix) = self.delivery.authority.dns_probe_policy(&domain);
        let lane = classify_dns_route(
            plaintext_allowed(&resolver, None),
            suffix.is_some(),
            ordinary_lane(target, state, &resolver),
        );
        let capture = self.broker.diagnostic_capture();
        let advertised = self
            .delivery
            .applied_config()
            .map(|config| match config.without_managed_home_dns() {
                DeliveryConfig::Partial(config) => config.dns_servers,
                config => config
                    .router_config()
                    .and_then(|config| config.dns_servers.clone())
                    .unwrap_or_default(),
            })
            .unwrap_or_default();
        DnsCheck {
            domain,
            revision,
            suffix,
            lane,
            resolver,
            capture,
            advertised,
            broker: self.broker.clone(),
            authority: self.delivery.authority.clone(),
            home: self.delivery.home_dns_path(),
            nested_home: nested_home(policy),
            relay: relay_label(state),
            observation: self.observation.clone(),
        }
    }
}

pub(crate) struct DnsCheck {
    domain: Name,
    revision: u64,
    suffix: Option<String>,
    lane: DnsLane,
    resolver: AndroidDnsResolver,
    capture: Option<RelayCapture>,
    advertised: Vec<IpAddr>,
    broker: AttachmentBroker,
    authority: Arc<DeliveryAuthority>,
    home: Option<Arc<dyn HomeDnsPath>>,
    nested_home: bool,
    relay: Option<String>,
    observation: Option<NetworkObservation>,
}

impl DnsCheck {
    pub(crate) async fn run(self) -> DnsCheckResponse {
        let (a, aaaa) = tokio::join!(self.query(false), self.query(true));
        DnsCheckResponse {
            answers: vec![a, aaaa],
        }
    }

    async fn query(&self, ipv6: bool) -> DnsCheckAnswer {
        let request = dns_question(self.domain.clone(), ipv6);
        let started = tokio::time::Instant::now();
        let mut route = ToolRouteInfo::default();
        if !plaintext_allowed(&self.resolver, None) {
            return self.blocked(ipv6, BlockReason::PrivateDns);
        }
        let result = match self.lane {
            DnsLane::Blocked(reason) => return self.blocked(ipv6, reason),
            DnsLane::Split => {
                let Some((query, peer, mut admitted_route)) = self.pin_split() else {
                    return self.blocked(ipv6, BlockReason::SplitDnsUnavailable);
                };
                let physical = (admitted_route.kind() == Kind::LocalWifiDirect)
                    .then_some(admitted_route.network_handle);
                if !plaintext_allowed(&self.resolver, physical) {
                    return self.blocked(ipv6, BlockReason::PrivateDns);
                }
                let result = self.guard(physical, query.exchange(request)).await;
                if !query.current() {
                    return unanswered(ipv6, Outcome::Unavailable);
                }
                admitted_route.suffix.clone_from(&self.suffix);
                route = admitted_route;
                (peer, result)
            }
            DnsLane::Mullvad => {
                let Some(admission) = mullvad_admission(&self.broker) else {
                    return unanswered(ipv6, Outcome::Unavailable);
                };
                let Ok((peer, wire)) = prepare_mullvad(&admission, &request) else {
                    return unanswered(ipv6, Outcome::Unavailable);
                };
                let result = self
                    .guard(None, async {
                        let scope = admission.scope(peer.ip())?;
                        let bytes = self
                            .broker
                            .exchange_managed_dns_udp(&admission.context, scope, peer, wire)
                            .await?;
                        validate_reply(bytes, &request)
                    })
                    .await;
                if !admission.current() {
                    return unanswered(ipv6, Outcome::Unavailable);
                }
                route.kind = Kind::MullvadVpnDns as i32;
                route.relay = self.relay.clone();
                (peer, result)
            }
            DnsLane::Direct => {
                let Some(snapshot) = probe_physical(&self.resolver) else {
                    return unanswered(ipv6, Outcome::Unavailable);
                };
                if !snapshot.probe_plaintext_allowed {
                    return self.blocked(ipv6, BlockReason::PrivateDns);
                }
                let Some(server) = snapshot.dns_servers.first().copied() else {
                    return unanswered(ipv6, Outcome::Unavailable);
                };
                let peer = SocketAddr::new(server, 53);
                let result = self
                    .guard(
                        Some(snapshot.network_handle),
                        self.resolver.exchange_direct_probe(
                            &snapshot,
                            request,
                            peer,
                            Protocol::Udp,
                            PROBE_TIMEOUT,
                        ),
                    )
                    .await;
                route.kind = Kind::SystemDnsDirect as i32;
                observe_physical(&mut route, &snapshot, self.observation.as_ref());
                (peer, result)
            }
        };
        answer(ipv6, route, result.0, started.elapsed(), result.1)
    }

    fn pin_split(&self) -> Option<(Box<dyn HomeDnsQuery>, SocketAddr, ToolRouteInfo)> {
        let capture = self.capture.as_ref()?;
        let home = self.home.as_ref()?;
        let sink = capture.sink()?;
        let sources = sink.identity().sources;
        let source = sources
            .ipv4
            .map(IpAddr::from)
            .or_else(|| sources.ipv6.map(IpAddr::from))?;
        let input = self
            .authority
            .dns_probe_input(source, &self.advertised, &*self.broker.capture_buffers())
            .ok()?;
        let client = SocketAddr::new(source, 0);
        let query = home
            .pin_udp(&input, client, capture)
            .unwrap_or_else(|| home.authorize(&input, client, Protocol::Udp))
            .ok()?;
        let (peer, local) = query.probe_path()?;
        let mut route = split_route(local.is_some(), self.nested_home, self.relay.clone());
        if let Some(local) = local {
            route.network_handle = local.network_handle;
            route.interface_name = interface_name(local.interface_index);
            observe_local_network(&mut route, self.observation.as_ref());
        }
        Some((query, peer, route))
    }

    async fn guard<T>(
        &self,
        physical: Option<i64>,
        exchange: impl Future<Output = Result<T, ExchangeError>>,
    ) -> Result<T, ExchangeError> {
        bounded_dns_exchange(
            PROBE_TIMEOUT,
            || {
                self.authority.dns_probe_policy_current(self.revision)
                    && plaintext_allowed(&self.resolver, physical)
            },
            exchange,
        )
        .await
    }

    fn blocked(&self, ipv6: bool, reason: BlockReason) -> DnsCheckAnswer {
        let mut route = classify_ping_route(PingLane::Blocked(reason));
        route.suffix = self.suffix.clone();
        DnsCheckAnswer {
            ipv6,
            outcome: Outcome::Blocked as i32,
            response_code: (reason == BlockReason::SplitDnsUnavailable).then_some(2),
            route: Some(route),
            ..Default::default()
        }
    }
}

fn captures_destination(config: &DeliveryConfig, destination: IpAddr) -> bool {
    match config {
        DeliveryConfig::Partial(config) => config.routes.iter().any(|route| {
            route
                .parse::<ipnetwork::IpNetwork>()
                .is_ok_and(|range| range.contains(destination))
        }),
        DeliveryConfig::ManagedHome { base, .. } => captures_destination(base, destination),
        config => config.router_config().is_some_and(|config| {
            config
                .routes
                .iter()
                .any(|range| range.contains(destination))
        }),
    }
}

fn ordinary_lane(
    target: TargetState,
    state: &TunnelState,
    resolver: &AndroidDnsResolver,
) -> DnsLane {
    match state {
        TunnelState::Connected { .. } if target == TargetState::Secured => DnsLane::Mullvad,
        TunnelState::Disconnected { .. } if target == TargetState::Unsecured => {
            if resolver.probe_platform().weather_lockdown().ok().flatten() == Some(false) {
                DnsLane::Direct
            } else {
                DnsLane::Blocked(BlockReason::KillSwitch)
            }
        }
        TunnelState::Connecting { .. } | TunnelState::Disconnected { .. } => {
            DnsLane::Blocked(BlockReason::MullvadConnecting)
        }
        _ => DnsLane::Blocked(BlockReason::MullvadBlocked),
    }
}

fn home_block_reason(policy: &LocalNetworkAccess, state: HomeTunnelState) -> BlockReason {
    if !policy.home_tunnels.first().is_some_and(|home| home.enabled) {
        BlockReason::WireguardOff
    } else if state == HomeTunnelState::WaitingForMullvad {
        BlockReason::WaitingForMullvad
    } else {
        BlockReason::WireguardUnavailable
    }
}

fn nested_home(policy: &LocalNetworkAccess) -> bool {
    policy
        .home_tunnels
        .first()
        .is_some_and(|home| home.route_through_mullvad)
}

fn relay_label(state: &TunnelState) -> Option<String> {
    let location = state.get_location()?;
    Some(match &location.city {
        Some(city) => format!("{city}, {}", location.country),
        None => location.country.clone(),
    })
}

fn plaintext_allowed(resolver: &AndroidDnsResolver, physical: Option<i64>) -> bool {
    resolver
        .probe_platform()
        .dns_probe_plaintext_allowed(physical.is_some(), physical.unwrap_or_default())
        .unwrap_or(false)
}

fn probe_physical(resolver: &AndroidDnsResolver) -> Option<SystemDnsSnapshot> {
    resolver
        .probe_platform()
        .dns_probe_system_snapshot()
        .ok()
        .flatten()
}

fn observe_physical(
    route: &mut ToolRouteInfo,
    snapshot: &SystemDnsSnapshot,
    observation: Option<&NetworkObservation>,
) {
    route.network_handle = snapshot.network_handle;
    route.transport.clone_from(&snapshot.transport);
    route.interface_name = interface_name(snapshot.interface_index);
    observe_local_network(route, observation);
}

fn interface_name(index: i32) -> Option<String> {
    nix::net::if_::if_indextoname(u32::try_from(index).ok()?)
        .ok()
        .and_then(|name| name.into_string().ok())
}

fn observe_local_network(route: &mut ToolRouteInfo, observation: Option<&NetworkObservation>) {
    use mullvad_types::settings::local_network_access::eligibility::PhysicalTransport;

    if let Some(network) = observation
        .and_then(|observation| {
            observation
                .networks
                .iter()
                .find(|network| network.handle == route.network_handle)
        })
        .filter(|network| network.capabilities_fresh && network.links_fresh)
    {
        route.wifi_name = network
            .ssid
            .as_ref()
            .and_then(|ssid| String::from_utf8(ssid.bytes().to_vec()).ok());
        route.transport = match network.transport {
            PhysicalTransport::Wifi => Some("wifi".into()),
            PhysicalTransport::Ethernet => Some("ethernet".into()),
            PhysicalTransport::Other => route.transport.take(),
        };
    }
}

fn split_route(physical: bool, nested: bool, relay: Option<String>) -> ToolRouteInfo {
    ToolRouteInfo {
        kind: if physical {
            Kind::LocalWifiDirect
        } else {
            Kind::WireguardTunnel
        } as i32,
        relay: (!physical && nested).then_some(relay).flatten(),
        ..Default::default()
    }
}

fn mullvad_admission(broker: &AttachmentBroker) -> Option<MullvadCarrierAdmission> {
    broker
        .mullvad_carrier_changes()
        .borrow()
        .clone()
        .filter(MullvadCarrierAdmission::current)
}

fn prepare_mullvad(
    admission: &MullvadCarrierAdmission,
    request: &Message,
) -> Result<(SocketAddr, Vec<u8>), ExchangeError> {
    let peer = admission
        .dns_servers
        .iter()
        .copied()
        .find(|server| {
            if server.is_ipv4() {
                admission.sources.ipv4.is_some()
            } else {
                admission.sources.ipv6.is_some()
            }
        })
        .ok_or(ExchangeError::Closed)?;
    let wire = request.to_vec().map_err(|_| ExchangeError::Malformed)?;
    Ok((SocketAddr::new(peer, 53), wire))
}

fn unanswered(ipv6: bool, outcome: Outcome) -> DnsCheckAnswer {
    DnsCheckAnswer {
        ipv6,
        outcome: outcome as i32,
        route: Some(ToolRouteInfo::default()),
        ..Default::default()
    }
}

fn answer(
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
