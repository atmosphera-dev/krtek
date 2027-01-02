//! Pausing and resuming the tunnel by network, from what the kernel reports to the plan. The
//! cases are those of Android's policy, in `local_network/home/tests.rs`.

use super::{
    fixtures::{home_policy, network, networks},
    observation::observed,
    policy::Policy,
};
use krtek_native_paths::{Network, Transport};
use krtek_private_paths::{ImplementationStatus, IntentChange, Plan, WireGuard};
use mullvad_types::settings::local_network_access::{
    LocalNetworkAccess, SsidIdentity,
    home_tunnel::{
        HomeConditionMode, HomeConditions, HomePauseReason, HomeTunnelState, OldConditions,
    },
};
use std::sync::Arc;

const RANGE: &str = "192.168.50.0/24";
const ELSEWHERE: &str = "192.0.2.5/24";
const IN_RANGE: &str = "10.4.1.2/24";

const NOTHING: IntentChange = IntentChange {
    restart: false,
    status: false,
};
const STATUS_ONLY: IntentChange = IntentChange {
    restart: false,
    status: true,
};
const RESTART: IntentChange = IntentChange {
    restart: true,
    status: true,
};

fn wifi(name: Option<&str>, address: &str) -> Network {
    network(3, Transport::Wifi, address, name.map(str::as_bytes))
}

fn cable(address: &str) -> Network {
    network(4, Transport::Cable, address, None)
}

fn home_ssid() -> SsidIdentity {
    SsidIdentity::from_bytes(b"home".to_vec()).unwrap()
}

/// The reason of a group that is only the name "home", or only the range of [`conditional`].
fn matching(old: OldConditions) -> HomePauseReason {
    HomePauseReason::MatchingGroup(old.groups().remove(0))
}

fn by_name() -> HomePauseReason {
    matching(OldConditions {
        ssids: vec![home_ssid()],
        cidrs: vec![],
    })
}

fn by_range() -> HomePauseReason {
    matching(OldConditions {
        ssids: vec![],
        cidrs: vec!["10.4.0.0/16".parse().unwrap()],
    })
}

/// With the name "home", the range 10.4.0.0/16, or both.
fn conditional(mode: HomeConditionMode, by_name: bool, by_range: bool) -> LocalNetworkAccess {
    let mut policy = home_policy(&[RANGE]);
    policy.home_tunnels[0].conditions = HomeConditions {
        enabled: true,
        mode,
        groups: OldConditions {
            ssids: by_name.then(home_ssid).into_iter().collect(),
            cidrs: by_range
                .then(|| "10.4.0.0/16".parse().unwrap())
                .into_iter()
                .collect(),
        }
        .groups(),
    };
    assert!(policy.validate().is_ok());
    policy
}

/// Hands on what the kernel reported. The first network is the selected one. There is a new plan
/// each time, and it is restricted to at once.
fn see(policy: &Policy, list: &[Network]) -> IntentChange {
    let before = policy.plan();
    let mut restricted: Option<Arc<Plan>> = None;
    let observed = observed(Some(&networks(list)));
    let change = policy.observe_networks(observed, |plan| restricted = Some(plan.clone()));
    let after = policy.plan();
    assert_eq!(after.revision, before.revision + 1);
    assert_eq!(restricted.unwrap().revision, after.revision);
    assert!(before.wireguard != after.wireguard || !change.restart);
    change
}

fn is_running(policy: &Policy) -> bool {
    policy.plan().wireguard.spec().is_some()
}

#[test]
fn the_tunnel_restarts_only_when_it_may_run_or_no_longer() {
    use HomePauseReason::NoMatch;
    use WireGuard::{Paused, WaitingForNetwork};
    let pause_on_match = [
        (vec![wifi(Some("cafe"), ELSEWHERE)], None),
        (vec![wifi(Some("home"), ELSEWHERE)], Some(Paused(by_name()))),
        (vec![cable(IN_RANGE)], Some(Paused(by_range()))),
        (vec![cable(ELSEWHERE)], None),
        (vec![], Some(WaitingForNetwork)),
    ];
    let connect_on_match = [
        (vec![wifi(Some("home"), ELSEWHERE)], None),
        (vec![wifi(Some("cafe"), ELSEWHERE)], Some(Paused(NoMatch))),
        (vec![cable(IN_RANGE)], None),
        (vec![cable(ELSEWHERE)], Some(Paused(NoMatch))),
        (vec![], Some(WaitingForNetwork)),
    ];
    for (mode, samples) in [
        (HomeConditionMode::PauseOnMatch, pause_on_match),
        (HomeConditionMode::ConnectOnlyOnMatch, connect_on_match),
    ] {
        for (from, before) in &samples {
            for (to, after) in &samples {
                let policy = Policy::new(&conditional(mode, true, true));
                let expect = |reason: &Option<WireGuard>| {
                    let plan = policy.plan();
                    // Whatever the tunnel does, its ranges stay private.
                    assert_eq!(plan.ranges.coverage(), [RANGE.parse().unwrap()]);
                    match reason {
                        None => assert!(is_running(&policy), "{mode:?}: {to:?}"),
                        Some(reason) => assert_eq!(plan.wireguard, *reason),
                    }
                };
                let _ = see(&policy, from);
                expect(before);
                let change = see(&policy, to);
                let crosses = before.is_none() != after.is_none();
                let expected = if crosses { RESTART } else { STATUS_ONLY };
                assert_eq!(change, expected, "{mode:?}: {from:?} -> {to:?}");
                expect(after);
            }
        }
    }
}

#[test]
fn only_the_selected_network_counts() {
    let policy = Policy::new(&conditional(HomeConditionMode::PauseOnMatch, true, true));
    let home = || wifi(Some("home"), IN_RANGE);
    assert_eq!(see(&policy, &[cable(ELSEWHERE), home()]), RESTART);
    assert!(is_running(&policy));
    assert_eq!(see(&policy, &[home(), cable(ELSEWHERE)]), RESTART);
    assert!(!is_running(&policy));
}

#[test]
fn networks_seen_before_there_is_a_tunnel_still_decide() {
    let policy = Policy::new(&LocalNetworkAccess::default());
    assert_eq!(see(&policy, &[wifi(Some("home"), ELSEWHERE)]), NOTHING);
    let saved = conditional(HomeConditionMode::PauseOnMatch, true, false);
    assert!(policy.commit(&saved, |_| ()));
    let paused = WireGuard::Paused(by_name());
    assert_eq!(policy.plan().wireguard, paused);
}

#[test]
fn a_tunnel_without_conditions_runs_on_every_network() {
    let policy = Policy::new(&home_policy(&[RANGE]));
    for list in [vec![], vec![wifi(None, ELSEWHERE)], vec![cable(IN_RANGE)]] {
        assert_eq!(see(&policy, &list), STATUS_ONLY);
        assert!(is_running(&policy));
    }
    let running = policy.plan().wireguard.clone();
    let change = policy.observe_networks(observed(None), |plan| {
        assert_eq!(plan.wireguard, running, "it is not replaced");
    });
    assert_eq!(change, STATUS_ONLY);
    assert!(is_running(&policy));
}

#[test]
fn a_wifi_network_without_a_name_can_not_end_a_pause() {
    let policy = Policy::new(&conditional(HomeConditionMode::PauseOnMatch, true, false));
    let _ = see(&policy, &[wifi(Some("home"), ELSEWHERE)]);
    assert!(!is_running(&policy));
    assert_eq!(see(&policy, &[wifi(None, ELSEWHERE)]), STATUS_ONLY);
    assert!(!is_running(&policy), "it may be home again");
    assert_eq!(see(&policy, &[wifi(Some("cafe"), ELSEWHERE)]), RESTART);
    assert!(is_running(&policy));

    // With nothing to wait for, it resumes at once: another kind of network, or no name in the
    // conditions.
    let _ = see(&policy, &[wifi(Some("home"), ELSEWHERE)]);
    assert_eq!(see(&policy, &[cable(ELSEWHERE)]), RESTART);
    assert!(is_running(&policy));
    let policy = Policy::new(&conditional(HomeConditionMode::PauseOnMatch, false, true));
    let _ = see(&policy, &[wifi(Some("home"), IN_RANGE)]);
    assert!(!is_running(&policy));
    assert_eq!(see(&policy, &[wifi(None, ELSEWHERE)]), RESTART);
    assert!(is_running(&policy));
}

#[test]
fn only_on_this_wifi_needs_the_name_or_the_range() {
    let policy = Policy::new(&conditional(
        HomeConditionMode::ConnectOnlyOnMatch,
        true,
        true,
    ));
    assert_eq!(see(&policy, &[wifi(None, ELSEWHERE)]), STATUS_ONLY);
    let unknown = WireGuard::Paused(HomePauseReason::Unknown);
    let status = policy.sample_status(false, &ImplementationStatus::default());
    let reason = HomePauseReason::Unknown;
    assert_eq!(
        status.0.state,
        HomeTunnelState::PausedByCondition { reason }
    );
    assert_eq!(see(&policy, &[wifi(None, IN_RANGE)]), RESTART);
    assert!(is_running(&policy), "the range is enough");
    assert_eq!(see(&policy, &[wifi(None, ELSEWHERE)]), RESTART);
    assert_eq!(policy.plan().wireguard, unknown);
    assert_eq!(see(&policy, &[wifi(Some("home"), ELSEWHERE)]), RESTART);
    assert!(is_running(&policy));
}

/// Unlike on Android, where "pause on this Wi-Fi" resumes when its observer goes away.
#[test]
fn networks_that_can_not_be_read_end_every_permission() {
    for mode in [
        HomeConditionMode::PauseOnMatch,
        HomeConditionMode::ConnectOnlyOnMatch,
    ] {
        let policy = Policy::new(&conditional(mode, true, true));
        for name in ["home", "cafe"] {
            let _ = see(&policy, &[wifi(Some(name), ELSEWHERE)]);
            let was_running = is_running(&policy);
            let change = policy.observe_networks(observed(None), |_| ());
            assert_eq!(change.restart, was_running);
            assert_eq!(policy.plan().wireguard, WireGuard::WaitingForNetwork);
        }
    }
}

#[test]
fn the_status_shows_the_network_while_a_tunnel_is_saved() {
    let mut saved = conditional(HomeConditionMode::PauseOnMatch, true, false);
    saved.home_tunnels[0].enabled = false;
    let policy = Policy::new(&saved);
    let status = || policy.sample_status(false, &ImplementationStatus::default());
    let _ = see(&policy, &[wifi(Some("home"), IN_RANGE)]);
    let (shown, is_new) = status();
    assert_eq!((shown.state, is_new), (HomeTunnelState::Inactive, true));
    let shown = shown.network.unwrap();
    assert_eq!(shown.ssid, Some(home_ssid()));
    assert_eq!(shown.addresses, [IN_RANGE.parse().unwrap()]);
    assert!(!status().1);

    let _ = see(&policy, &[wifi(None, IN_RANGE)]);
    let (shown, is_new) = status();
    assert_eq!((shown.network.unwrap().ssid, is_new), (None, true));

    policy.commit(&LocalNetworkAccess::default(), |_| ());
    assert_eq!(status().0.network, None);
}

#[test]
fn after_the_end_no_network_starts_anything() {
    let policy = Policy::new(&conditional(HomeConditionMode::PauseOnMatch, true, false));
    policy.stop(|_| ());
    assert_eq!(see(&policy, &[cable(ELSEWHERE)]), NOTHING);
    assert_eq!(policy.plan().wireguard, WireGuard::Off);
}
