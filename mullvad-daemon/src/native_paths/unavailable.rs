//! What Linux keeps in the settings but does not carry out yet: Local rules, split DNS, the
//! conditions of the tunnel, and whether excluded apps skip all that.

use mullvad_types::settings::local_network_access::LocalNetworkAccess;

/// Whether `next` asks for something that would be saved and then not done.
///
/// What is on already, from another version, can stay as it is and be turned off.
pub fn asks_for_unavailable(current: &LocalNetworkAccess, next: &LocalNetworkAccess) -> bool {
    let mut rules = next.rules.iter().filter(|rule| rule.enabled);
    let rules =
        next.enabled && (!current.enabled || rules.any(|rule| !current.rules.contains(rule)));
    let split_dns = next.split_dns.enabled && next.split_dns != current.split_dns;
    let conditions = next.home_tunnels.iter().any(|tunnel| {
        let is_kept = |old: &_| tunnel.conditions == *old;
        let mut old = current.home_tunnels.iter().map(|tunnel| &tunnel.conditions);
        tunnel.conditions.enabled && !old.any(is_kept)
    });
    let excluded_apps =
        next.skip_local_rules_for_excluded_apps != current.skip_local_rules_for_excluded_apps;
    rules || split_dns || conditions || excluded_apps
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native_paths::fixtures::home_policy;
    use mullvad_types::settings::local_network_access::{
        LocalBypassRule, home_tunnel::HomeConditions, split_dns::SplitDnsPolicy,
    };
    use uuid::Uuid;

    fn rule(enabled: bool) -> LocalBypassRule {
        LocalBypassRule {
            id: Uuid::from_u128(3),
            name: "Printer".into(),
            enabled,
            cidrs: vec!["192.168.1.0/24".parse().unwrap()],
            ssid_ids: vec![],
        }
    }

    type Change = fn(&mut LocalNetworkAccess);

    const UNAVAILABLE: [Change; 4] = [
        |policy| policy.enabled = true,
        |policy| {
            policy.split_dns = SplitDnsPolicy {
                enabled: true,
                suffixes: vec!["home.".into()],
                ..Default::default()
            };
        },
        |policy| {
            policy.home_tunnels[0].conditions = HomeConditions {
                enabled: true,
                cidrs: vec!["192.168.8.0/24".parse().unwrap()],
                ..Default::default()
            };
        },
        |policy| policy.skip_local_rules_for_excluded_apps = false,
    ];

    /// `current` with `change`.
    fn with(current: &LocalNetworkAccess, change: Change) -> LocalNetworkAccess {
        let mut next = current.clone();
        change(&mut next);
        next
    }

    #[test]
    fn nothing_can_be_turned_on_that_is_not_carried_out() {
        let current = home_policy(&["192.168.50.0/24"]);
        for change in UNAVAILABLE {
            assert!(asks_for_unavailable(&current, &with(&current, change)));
        }
    }

    #[test]
    fn what_works_can_be_changed_also_beside_settings_from_another_version() {
        let mut current = home_policy(&["192.168.50.0/24"]);
        current.rules = vec![rule(true)];
        for change in UNAVAILABLE {
            change(&mut current);
        }
        let works: [Change; 5] = [
            |_| (),
            |policy| policy.home_tunnels[0].enabled = false,
            |policy| policy.home_tunnels[0].route_through_mullvad = true,
            |policy| policy.home_tunnels[0].routed_prefixes.clear(),
            |policy| policy.home_tunnels.clear(),
        ];
        let turns_off: [Change; 5] = [
            |policy| policy.enabled = false,
            |policy| policy.rules[0].enabled = false,
            |policy| policy.rules.clear(),
            |policy| policy.split_dns.enabled = false,
            |policy| policy.home_tunnels[0].conditions.enabled = false,
        ];
        for change in works.into_iter().chain(turns_off) {
            assert!(!asks_for_unavailable(&current, &with(&current, change)));
        }
    }

    #[test]
    fn rules_can_be_prepared_while_they_are_off() {
        let mut current = home_policy(&["192.168.50.0/24"]);
        let prepares: Change = |policy| policy.rules.push(rule(true));
        assert!(!asks_for_unavailable(&current, &with(&current, prepares)));
        current.enabled = true;
        assert!(asks_for_unavailable(&current, &with(&current, prepares)));
        let prepares: Change = |policy| policy.rules.push(rule(false));
        assert!(!asks_for_unavailable(&current, &with(&current, prepares)));
    }
}
