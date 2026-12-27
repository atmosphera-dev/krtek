use crate::TunnelPhase;
use ipnetwork::IpNetwork;
use mullvad_types::{
    settings::local_network_access::{LocalNetworkAccess, home_tunnel::HomeTunnelState},
    states::TargetState,
};
use std::net::IpAddr;

/// Why a tool can't reach its destination.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BlockReason {
    KillSwitch,
    MullvadConnecting,
    MullvadBlocked,
    WireGuardOff,
    WaitingForMullvad,
    WireGuardUnavailable,
    /// In a routed range, but the tunnel can't carry it: the server's AllowedIPs leave it out.
    NotInAllowedIps,
    /// A listed name has no path.
    SplitDnsUnavailable,
    /// Android Private DNS is on.
    PrivateDns,
}

/// Where a ping goes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PingLane {
    WireGuard,
    Local,
    Mullvad,
    Direct,
    Blocked(BlockReason),
    Unknown,
}

/// Where a DNS question goes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum QuestionLane {
    Split,
    Mullvad,
    Direct,
    Blocked(BlockReason),
}

/// Where a ping goes, and what to show with it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PingVerdict {
    pub lane: PingLane,
    /// Decided without a working capture, so no live detail belongs to it.
    pub before_capture: bool,
    /// Show the WireGuard range.
    pub shows_range: bool,
    /// Show the Local rule.
    pub shows_rule: bool,
    /// Show the Mullvad server.
    pub shows_relay: bool,
}

/// What a tool shows for a ping. `captured` is where the live capture sends it.
///
/// The other facts are asked for only if the capture has no answer: why
/// WireGuard is blocked, where ordinary traffic goes, and whether a direct
/// packet would really leave past the VPN.
pub fn ping_verdict(
    captured: PingLane,
    policy: &LocalNetworkAccess,
    destination: IpAddr,
    capture_ready: bool,
    wireguard_blocked: impl FnOnce() -> BlockReason,
    ordinary: impl FnOnce() -> QuestionLane,
    leaves_directly: impl FnOnce() -> bool,
) -> PingVerdict {
    let in_wireguard_range = wireguard_range(policy, destination).is_some();
    let unanswered = captured == PingLane::Unknown;
    let before_capture = unanswered && in_wireguard_range && !capture_ready;
    let lane = if before_capture {
        PingLane::Blocked(wireguard_blocked())
    } else if unanswered && !in_wireguard_range {
        match ordinary() {
            QuestionLane::Blocked(reason) => PingLane::Blocked(reason),
            QuestionLane::Direct if leaves_directly() => PingLane::Direct,
            _ => PingLane::Unknown,
        }
    } else {
        captured
    };
    let lane = match lane {
        // The engine drops it, whatever state the tunnel is in.
        PingLane::WireGuard
        | PingLane::Blocked(
            BlockReason::WireGuardOff
            | BlockReason::WaitingForMullvad
            | BlockReason::WireGuardUnavailable,
        ) if in_wireguard_range && !tunnel_carries(policy, destination) => {
            PingLane::Blocked(BlockReason::NotInAllowedIps)
        }
        lane => lane,
    };
    PingVerdict {
        lane,
        before_capture,
        shows_range: matches!(
            lane,
            PingLane::WireGuard
                | PingLane::Blocked(
                    BlockReason::WireGuardOff
                        | BlockReason::WaitingForMullvad
                        | BlockReason::WireGuardUnavailable
                        | BlockReason::NotInAllowedIps
                )
        ),
        shows_rule: lane == PingLane::Local,
        shows_relay: lane == PingLane::Mullvad
            || lane == PingLane::WireGuard && through_mullvad(policy),
    }
}

/// Does a packet that no private path takes leave past the VPN?
///
/// Android gives an app its VPN as the active network even for what the VPN has
/// no route for. Another app's VPN says nothing about the way.
pub fn passes_vpn(
    physical_is_active: bool,
    own_vpn_is_active: impl FnOnce() -> bool,
    captured: bool,
) -> bool {
    !captured && (physical_is_active || own_vpn_is_active())
}

/// Private DNS hides every question, and a listed name never takes the
/// ordinary way.
pub fn question_lane(
    plaintext_allowed: bool,
    listed: bool,
    ordinary: QuestionLane,
) -> QuestionLane {
    if !plaintext_allowed {
        QuestionLane::Blocked(BlockReason::PrivateDns)
    } else if listed {
        QuestionLane::Split
    } else {
        ordinary
    }
}

/// Where traffic goes that no private path takes. `lockdown` is asked for only
/// with Mullvad off; not knowing it counts as on.
pub fn ordinary_lane(
    target: TargetState,
    phase: TunnelPhase,
    lockdown: impl FnOnce() -> Option<bool>,
) -> QuestionLane {
    match (phase, target) {
        (TunnelPhase::Connected, TargetState::Secured) => QuestionLane::Mullvad,
        (TunnelPhase::Disconnected, TargetState::Unsecured) => {
            if lockdown() == Some(false) {
                QuestionLane::Direct
            } else {
                QuestionLane::Blocked(BlockReason::KillSwitch)
            }
        }
        (TunnelPhase::Connecting | TunnelPhase::Disconnected, _) => {
            QuestionLane::Blocked(BlockReason::MullvadConnecting)
        }
        (TunnelPhase::Connected | TunnelPhase::Disconnecting | TunnelPhase::Error, _) => {
            QuestionLane::Blocked(BlockReason::MullvadBlocked)
        }
    }
}

/// Why nothing gets through to a WireGuard range.
pub fn wireguard_block_reason(policy: &LocalNetworkAccess, state: &HomeTunnelState) -> BlockReason {
    if !policy.home_tunnels.first().is_some_and(|home| home.enabled) {
        BlockReason::WireGuardOff
    } else if *state == HomeTunnelState::WaitingForMullvad {
        BlockReason::WaitingForMullvad
    } else {
        BlockReason::WireGuardUnavailable
    }
}

pub fn through_mullvad(policy: &LocalNetworkAccess) -> bool {
    policy
        .home_tunnels
        .first()
        .is_some_and(|home| home.route_through_mullvad)
}

/// The most specific WireGuard range with this destination.
pub fn wireguard_range(policy: &LocalNetworkAccess, destination: IpAddr) -> Option<IpNetwork> {
    policy
        .selected_home_routes()
        .filter(|range| range.contains(destination))
        .max_by_key(|range| range.prefix())
}

/// Whether the server's AllowedIPs have this destination.
fn tunnel_carries(policy: &LocalNetworkAccess, destination: IpAddr) -> bool {
    policy
        .home_tunnels
        .iter()
        .flat_map(|home| &home.peer_allowed_ips)
        .any(|range| range.contains(destination))
}

/// The name of the Local rule for this destination, if there is only one.
pub fn only_rule_name(policy: &LocalNetworkAccess, destination: IpAddr) -> Option<String> {
    let mut rules = policy.matching_rules(destination);
    rules
        .next()
        .filter(|_| rules.next().is_none())
        .map(|rule| rule.name.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::home_profile;
    use mullvad_types::settings::local_network_access::LocalBypassRule;
    use uuid::Uuid;

    fn unasked<T>() -> T {
        panic!("this fact does not matter here")
    }

    fn ip(address: &str) -> IpAddr {
        address.parse().unwrap()
    }

    #[test]
    fn only_a_known_network_without_a_route_into_the_vpn_is_direct() {
        for (physical, own_vpn, captured, expected) in [
            (true, None, false, true),
            (false, Some(true), false, true),
            (false, Some(false), false, false),
            (true, None, true, false),
            (false, None, true, false),
        ] {
            let own_vpn = || own_vpn.unwrap_or_else(unasked);
            assert_eq!(passes_vpn(physical, own_vpn, captured), expected);
        }
    }

    fn policy() -> LocalNetworkAccess {
        let mut profile = home_profile(true);
        profile.routed_prefixes = vec![
            "10.0.0.0/8".parse().unwrap(),
            "10.0.2.0/24".parse().unwrap(),
        ];
        profile.peer_allowed_ips = vec!["10.0.0.0/16".parse().unwrap()];
        LocalNetworkAccess {
            home_tunnels: vec![profile],
            ..Default::default()
        }
    }

    #[test]
    fn a_working_capture_decides_where_a_ping_goes() {
        use BlockReason::*;
        let mut policy = policy();
        for through in [false, true] {
            policy.home_tunnels[0].route_through_mullvad = through;
            for (captured, range, rule, relay) in [
                (PingLane::WireGuard, true, false, through),
                (PingLane::Local, false, true, false),
                (PingLane::Mullvad, false, false, true),
                (PingLane::Blocked(WireGuardOff), true, false, false),
                (PingLane::Blocked(WaitingForMullvad), true, false, false),
                (PingLane::Blocked(WireGuardUnavailable), true, false, false),
            ] {
                assert_eq!(
                    ping_verdict(
                        captured,
                        &policy,
                        ip("10.0.2.2"),
                        true,
                        unasked,
                        unasked,
                        unasked
                    ),
                    PingVerdict {
                        lane: captured,
                        before_capture: false,
                        shows_range: range,
                        shows_rule: rule,
                        shows_relay: relay,
                    }
                );
            }
        }
    }

    #[test]
    fn what_the_tunnel_can_not_carry_is_blocked_in_every_state() {
        use BlockReason::*;
        let mut policy = policy();
        let ping = |policy: &LocalNetworkAccess, captured, address, ready| {
            let off = || WireGuardOff;
            ping_verdict(captured, policy, ip(address), ready, off, unasked, unasked)
        };
        let blocked = PingVerdict {
            lane: PingLane::Blocked(NotInAllowedIps),
            before_capture: false,
            shows_range: true,
            shows_rule: false,
            shows_relay: false,
        };
        for through in [false, true] {
            policy.home_tunnels[0].route_through_mullvad = through;
            for captured in [
                PingLane::WireGuard,
                PingLane::Blocked(WireGuardOff),
                PingLane::Blocked(WaitingForMullvad),
                PingLane::Blocked(WireGuardUnavailable),
            ] {
                assert_eq!(ping(&policy, captured, "10.1.0.1", true), blocked);
                assert_eq!(ping(&policy, captured, "10.0.2.2", true).lane, captured);
            }
        }
        assert_eq!(
            ping(&policy, PingLane::Unknown, "10.1.0.1", false),
            PingVerdict {
                before_capture: true,
                ..blocked
            }
        );
        // Other paths don't depend on the tunnel, and neither does an address outside of its ranges.
        assert_eq!(
            ping(&policy, PingLane::Local, "10.1.0.1", true).lane,
            PingLane::Local
        );
        let outside = PingLane::Blocked(WireGuardOff);
        assert_eq!(ping(&policy, outside, "192.0.2.1", true).lane, outside);
        // Everything, as in most configurations.
        policy.home_tunnels[0].peer_allowed_ips = vec!["0.0.0.0/0".parse().unwrap()];
        assert_eq!(
            ping(&policy, PingLane::WireGuard, "10.1.0.1", true).lane,
            PingLane::WireGuard
        );
    }

    #[test]
    fn without_an_answer_a_wireguard_range_is_never_shown_as_ordinary_traffic() {
        let ping = |address, ready, ordinary: Option<QuestionLane>, direct: Option<bool>| {
            ping_verdict(
                PingLane::Unknown,
                &policy(),
                ip(address),
                ready,
                || {
                    assert!(!ready);
                    BlockReason::WireGuardUnavailable
                },
                || ordinary.expect("ordinary traffic does not matter here"),
                || direct.expect("a direct way does not matter here"),
            )
        };
        let nothing = PingVerdict {
            lane: PingLane::Unknown,
            before_capture: false,
            shows_range: false,
            shows_rule: false,
            shows_relay: false,
        };
        assert_eq!(
            ping("10.0.2.2", false, None, None),
            PingVerdict {
                lane: PingLane::Blocked(BlockReason::WireGuardUnavailable),
                before_capture: true,
                shows_range: true,
                ..nothing
            }
        );
        assert_eq!(ping("10.0.2.2", true, None, None), nothing);

        let blocked = QuestionLane::Blocked(BlockReason::KillSwitch);
        for ready in [false, true] {
            for (ordinary, direct, lane) in [
                (blocked, None, PingLane::Blocked(BlockReason::KillSwitch)),
                (QuestionLane::Direct, Some(true), PingLane::Direct),
                (QuestionLane::Direct, Some(false), PingLane::Unknown),
                (QuestionLane::Mullvad, None, PingLane::Unknown),
            ] {
                assert_eq!(
                    ping("192.0.2.1", ready, Some(ordinary), direct),
                    PingVerdict { lane, ..nothing }
                );
            }
        }
    }

    #[test]
    fn dns_classification_keeps_private_queries_off_ordinary_lanes() {
        for ordinary in [QuestionLane::Direct, QuestionLane::Mullvad] {
            assert!(question_lane(true, false, ordinary) == ordinary);
            assert!(question_lane(true, true, ordinary) == QuestionLane::Split);
            for suffix in [false, true] {
                assert!(
                    question_lane(false, suffix, ordinary)
                        == QuestionLane::Blocked(BlockReason::PrivateDns)
                );
            }
        }
    }

    #[test]
    fn ordinary_traffic_by_target_and_phase() {
        use TargetState::{Secured, Unsecured};
        use TunnelPhase::*;
        let connecting = QuestionLane::Blocked(BlockReason::MullvadConnecting);
        let blocked = QuestionLane::Blocked(BlockReason::MullvadBlocked);
        for (phase, unsecured, secured) in [
            (Connecting, connecting, connecting),
            (Connected, blocked, QuestionLane::Mullvad),
            (Disconnecting, blocked, blocked),
            (Error, blocked, blocked),
        ] {
            assert_eq!(ordinary_lane(Unsecured, phase, unasked), unsecured);
            assert_eq!(ordinary_lane(Secured, phase, unasked), secured);
        }
        assert_eq!(ordinary_lane(Secured, Disconnected, unasked), connecting);
        let kill_switch = QuestionLane::Blocked(BlockReason::KillSwitch);
        for (lockdown, lane) in [
            (Some(false), QuestionLane::Direct),
            (Some(true), kill_switch),
            (None, kill_switch),
        ] {
            assert_eq!(ordinary_lane(Unsecured, Disconnected, || lockdown), lane);
        }
    }

    #[test]
    fn details_come_from_the_policy() {
        let mut policy = policy();
        let destination = ip("10.0.2.2");
        assert_eq!(
            wireguard_range(&policy, destination),
            Some("10.0.2.0/24".parse().unwrap())
        );
        assert_eq!(wireguard_range(&policy, ip("192.0.2.1")), None);

        let rule = |name: &str| LocalBypassRule {
            id: Uuid::new_v4(),
            name: name.into(),
            enabled: true,
            cidrs: vec!["10.0.2.0/25".parse().unwrap()],
            ssid_ids: vec![],
        };
        policy.enabled = true;
        assert_eq!(only_rule_name(&policy, destination), None);
        policy.rules = vec![rule("lab")];
        assert_eq!(only_rule_name(&policy, destination), Some("lab".into()));
        policy.rules.push(rule("other"));
        assert_eq!(only_rule_name(&policy, destination), None);

        for (state, reason) in [
            (
                HomeTunnelState::WaitingForMullvad,
                BlockReason::WaitingForMullvad,
            ),
            (
                HomeTunnelState::Connecting,
                BlockReason::WireGuardUnavailable,
            ),
        ] {
            policy.home_tunnels[0].enabled = true;
            assert_eq!(wireguard_block_reason(&policy, &state), reason);
            policy.home_tunnels[0].enabled = false;
            assert_eq!(
                wireguard_block_reason(&policy, &state),
                BlockReason::WireGuardOff
            );
        }
    }
}
