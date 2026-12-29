use mullvad_types::settings::local_network_access::{
    LocalNetworkAccess, PolicyError,
    home_tunnel::{self, HomeTunnel},
    split_dns::{SplitDnsPolicy, SplitDnsPolicyError, TunnelDnsAssociation},
};
use uuid::Uuid;

/// Replace the whole policy, optionally only if it is still the expected one.
pub fn replace_policy(
    current: &LocalNetworkAccess,
    mut next: LocalNetworkAccess,
    expected: Option<&LocalNetworkAccess>,
) -> Result<LocalNetworkAccess, PolicyError> {
    if expected.is_some_and(|expected| expected != current) {
        return Err(PolicyError::Conflict);
    }
    next.normalize_replacement(current)?;
    if !allows_policy_update(
        &current.home_tunnels,
        &next.home_tunnels,
        expected.is_some(),
    ) {
        return Err(home_tunnel::PolicyError::CredentialOwnerRequired.into());
    }
    Ok(next)
}

/// Did the user switch something on? Unlike other edits, that is a request to
/// have the ranges, even if another app is the VPN.
pub fn switched_on(current: &LocalNetworkAccess, next: &LocalNetworkAccess) -> bool {
    let rule = |id| {
        next.rules
            .iter()
            .any(|rule| rule.id == id && rule.enabled && next.enabled)
    };
    let tunnel = |id| {
        next.home_tunnels
            .iter()
            .any(|tunnel| tunnel.id == id && tunnel.enabled)
    };
    (next.enabled && !current.enabled)
        || (next.split_dns.enabled && !current.split_dns.enabled)
        || current.rules.iter().any(|r| !r.enabled && rule(r.id))
        || current
            .home_tunnels
            .iter()
            .any(|t| !t.enabled && tunnel(t.id))
}

/// A current CAS holder can edit the switch, routes and conditions, not replace an import.
fn allows_policy_update(current: &[HomeTunnel], next: &[HomeTunnel], compared: bool) -> bool {
    if current == next {
        return true;
    }
    match (current, next) {
        ([current], [next]) if compared => {
            let mut editable = current.clone();
            editable.enabled = next.enabled;
            editable.route_through_mullvad = next.route_through_mullvad;
            editable.routed_prefixes.clone_from(&next.routed_prefixes);
            editable.conditions.clone_from(&next.conditions);
            editable == *next
        }
        _ => false,
    }
}

/// Whether an import would replace something that has changed since the user reviewed it. Turning the
/// tunnel on or off is no such change, and other settings are not touched by an import.
pub fn import_replaces_a_change(
    reviewed: &LocalNetworkAccess,
    current: &LocalNetworkAccess,
    replaces_split_dns: bool,
) -> bool {
    let tunnels = |policy: &LocalNetworkAccess| -> Vec<HomeTunnel> {
        let off = |tunnel: &HomeTunnel| HomeTunnel {
            enabled: false,
            ..tunnel.clone()
        };
        policy.home_tunnels.iter().map(off).collect()
    };
    tunnels(reviewed) != tunnels(current)
        || (replaces_split_dns && reviewed.split_dns != current.split_dns)
}

/// The policy after importing a tunnel, and turning on split DNS through it if
/// asked to.
pub fn import_candidate(
    current: &LocalNetworkAccess,
    expected: &LocalNetworkAccess,
    mut profile: HomeTunnel,
    split_dns: Option<SplitDnsPolicy>,
) -> Result<LocalNetworkAccess, PolicyError> {
    if expected != current {
        return Err(PolicyError::Conflict);
    }
    // Replacing the one profile must not orphan policy references to its ID.
    if let Some(existing) = current.home_tunnels.first() {
        profile.id = existing.id;
    }
    let mut next = current.clone();
    if let Some(mut dns) = split_dns {
        dns.enabled = true;
        dns.home_tunnel = Some(TunnelDnsAssociation {
            profile_id: Some(profile.id),
        });
        dns.normalize_suffixes()
            .map_err(|_| SplitDnsPolicyError::InvalidDomain)?;
        next.split_dns = dns;
    }
    next.home_tunnels = vec![profile];
    next.validate_replacement(current)?;
    Ok(next)
}

/// Why a tunnel cannot be deleted.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DeletionRefusal {
    /// The confirmation no longer describes the current policy.
    Conflict,
    /// Split DNS still uses the tunnel.
    SplitDnsInUse,
}

/// The profile to delete, if the policy still allows it.
pub fn deletable_profile(
    current: &LocalNetworkAccess,
    expected: &LocalNetworkAccess,
) -> Result<Uuid, DeletionRefusal> {
    let [profile] = current.home_tunnels.as_slice() else {
        return Err(DeletionRefusal::Conflict);
    };
    if current != expected {
        return Err(DeletionRefusal::Conflict);
    }
    if current.split_dns.enabled && current.split_dns.home_tunnel.is_some() {
        return Err(DeletionRefusal::SplitDnsInUse);
    }
    Ok(profile.id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::home_profile;
    use mullvad_types::settings::local_network_access::home_tunnel::HomeAmnezia;

    fn with_tunnel() -> LocalNetworkAccess {
        LocalNetworkAccess {
            home_tunnels: vec![home_profile(false)],
            ..Default::default()
        }
    }

    fn dns() -> SplitDnsPolicy {
        SplitDnsPolicy {
            suffixes: vec![".HOME.".into()],
            home_resolver: Some("fd00:1200::53".parse().unwrap()),
            ..Default::default()
        }
    }

    #[test]
    fn conditions_are_editable_only_with_the_whole_policy_comparison() {
        let current = home_profile(false);
        let mut changed = current.clone();
        changed.conditions.enabled = true;
        changed.conditions.cidrs = vec!["192.168.8.0/24".parse().unwrap()];
        assert!(!allows_policy_update(
            std::slice::from_ref(&current),
            std::slice::from_ref(&changed),
            false,
        ));
        assert!(allows_policy_update(
            std::slice::from_ref(&current),
            std::slice::from_ref(&changed),
            true,
        ));
        changed.secret_ref = Uuid::new_v4();
        assert!(!allows_policy_update(&[current], &[changed], true));
    }

    #[test]
    fn policy_edits_cannot_add_change_or_remove_amnezia_settings() {
        let with = |parameters: &str, header_protection| {
            let mut policy = with_tunnel();
            policy.home_tunnels[0].amnezia = Some(HomeAmnezia {
                parameters: parameters.into(),
                header_protection,
            });
            policy
        };
        let plain = with_tunnel();
        let saved = with("S1 = 12\nS2 = 12\nS3 = 12\nS4 = 12\n", false);
        let other = with("S1 = 13\nS2 = 12\nS3 = 12\nS4 = 12\n", false);
        let with_key = with("S1 = 12\nS2 = 12\nS3 = 12\nS4 = 12\n", true);
        for (current, next) in [
            (&plain, &saved),
            (&saved, &plain),
            (&saved, &other),
            (&saved, &with_key),
        ] {
            assert_eq!(
                replace_policy(current, next.clone(), Some(current)),
                Err(home_tunnel::PolicyError::CredentialOwnerRequired.into())
            );
        }

        let mut on = saved.clone();
        on.home_tunnels[0].enabled = true;
        let next = replace_policy(&saved, on.clone(), Some(&saved)).unwrap();
        assert_eq!(next, on);
        let imported = plain.home_tunnels[0].clone();
        let next = import_candidate(&saved, &saved, imported, None).unwrap();
        assert_eq!(next.home_tunnels[0].amnezia, None);
    }

    #[test]
    fn a_tunnel_with_unreadable_settings_can_only_be_left_or_turned_off() {
        let mut saved = with_tunnel();
        saved.home_tunnels[0].enabled = true;
        saved.home_tunnels[0].amnezia = Some(HomeAmnezia {
            parameters: "Later = 1".into(),
            header_protection: false,
        });
        let mut off = saved.clone();
        off.home_tunnels[0].enabled = false;
        assert_eq!(
            replace_policy(&saved, off.clone(), Some(&saved)),
            Ok(off.clone())
        );
        let mut rules_changed = off.clone();
        rules_changed.enabled = true;
        for expected in [Some(&off), None] {
            assert_eq!(
                replace_policy(&off, rules_changed.clone(), expected),
                Ok(rules_changed.clone())
            );
        }

        let mut on = saved.clone();
        on.enabled = true;
        // It doesn't run anyway, and doesn't lock the rest.
        assert_eq!(
            replace_policy(&saved, on.clone(), Some(&saved)),
            Ok(on.clone())
        );
        assert_eq!(
            replace_policy(&off, on, Some(&off)),
            Err(home_tunnel::PolicyError::InvalidAmnezia.into())
        );
        let mut other = off.clone();
        other.home_tunnels[0].amnezia.as_mut().unwrap().parameters = "Later = 2".into();
        assert_eq!(
            replace_policy(&off, other, Some(&off)),
            Err(home_tunnel::PolicyError::InvalidAmnezia.into())
        );
        let mut second_fault = off.clone();
        second_fault.home_tunnels[0].routed_prefixes = vec!["::/0".parse().unwrap()];
        assert_eq!(
            replace_policy(&off, second_fault, Some(&off)),
            Err(home_tunnel::PolicyError::InvalidRoute.into())
        );
    }

    #[test]
    fn replacement_checks_the_expected_policy_before_the_new_one() {
        let current = with_tunnel();
        let mut on = current.clone();
        on.home_tunnels[0].enabled = true;
        let stale = LocalNetworkAccess::default();
        let mut invalid = on.clone();
        invalid.home_tunnels[0].routed_prefixes = vec!["::/0".parse().unwrap()];

        assert_eq!(
            replace_policy(&current, on.clone(), Some(&current)),
            Ok(on.clone())
        );
        assert_eq!(
            replace_policy(&current, invalid.clone(), Some(&stale)),
            Err(PolicyError::Conflict)
        );
        assert_eq!(
            replace_policy(&current, invalid, None),
            Err(home_tunnel::PolicyError::InvalidRoute.into())
        );
        for next in [on, stale] {
            assert_eq!(
                replace_policy(&current, next, None),
                Err(home_tunnel::PolicyError::CredentialOwnerRequired.into())
            );
        }
    }

    #[test]
    fn import_keeps_the_profile_id_and_points_dns_at_it() {
        let current = with_tunnel();
        let id = current.home_tunnels[0].id;
        let mut imported = home_profile(false);
        imported.id = Uuid::from_u128(8);
        imported.secret_ref = Uuid::from_u128(9);

        let next = import_candidate(&current, &current, imported.clone(), Some(dns())).unwrap();
        assert_eq!(next.home_tunnels[0].id, id);
        assert_eq!(next.home_tunnels[0].secret_ref, imported.secret_ref);
        assert!(next.split_dns.enabled);
        assert_eq!(next.split_dns.suffixes, ["home."]);
        assert_eq!(
            next.split_dns.tunnel_association().unwrap().profile_id,
            Some(id)
        );

        let empty = LocalNetworkAccess::default();
        let next = import_candidate(&empty, &empty, imported.clone(), None).unwrap();
        assert_eq!(next.home_tunnels, [imported.clone()]);
        assert_eq!(next.split_dns, empty.split_dns);
        assert_eq!(
            import_candidate(&current, &empty, imported, None),
            Err(PolicyError::Conflict)
        );
    }

    #[test]
    fn a_damaged_rule_does_not_keep_a_tunnel_from_being_imported() {
        use mullvad_types::settings::local_network_access::LocalBypassRule;
        let current = LocalNetworkAccess {
            rules: vec![LocalBypassRule {
                id: Uuid::from_u128(7),
                name: "n".repeat(65),
                enabled: true,
                cidrs: vec!["10.7.0.0/16".parse().unwrap()],
                ssid_ids: vec![],
            }],
            ..Default::default()
        };
        assert!(current.validate().is_err());
        let next = import_candidate(&current, &current, home_profile(false), None).unwrap();
        assert_eq!(next.rules, current.rules);
        assert_eq!(next.home_tunnels.len(), 1);
    }

    #[test]
    fn an_import_only_minds_changes_of_what_it_replaces() {
        let reviewed = with_tunnel();
        let changed = |change: &dyn Fn(&mut LocalNetworkAccess), split_dns| {
            let mut current = reviewed.clone();
            change(&mut current);
            import_replaces_a_change(&reviewed, &current, split_dns)
        };
        for split_dns in [false, true] {
            assert!(!changed(&|_| (), split_dns));
            assert!(!changed(&|policy| policy.enabled = true, split_dns));
            let turn_on = |policy: &mut LocalNetworkAccess| policy.home_tunnels[0].enabled = true;
            assert!(!changed(&turn_on, split_dns));
            assert!(changed(&|policy| policy.home_tunnels.clear(), split_dns));
            let other_ranges = |policy: &mut LocalNetworkAccess| {
                policy.home_tunnels[0].routed_prefixes.clear();
            };
            assert!(changed(&other_ranges, split_dns));
            assert_eq!(
                changed(&|policy| policy.split_dns = dns(), split_dns),
                split_dns
            );
        }
        let nothing = LocalNetworkAccess::default();
        assert!(import_replaces_a_change(&nothing, &reviewed, false));
    }

    #[test]
    fn deletion_needs_the_shown_policy_and_no_dns_through_the_tunnel() {
        let current = with_tunnel();
        let empty = LocalNetworkAccess::default();
        assert_eq!(
            deletable_profile(&current, &current),
            Ok(current.home_tunnels[0].id)
        );
        assert_eq!(
            deletable_profile(&empty, &empty),
            Err(DeletionRefusal::Conflict)
        );
        assert_eq!(
            deletable_profile(&current, &empty),
            Err(DeletionRefusal::Conflict)
        );

        let mut using_dns =
            import_candidate(&current, &current, home_profile(false), Some(dns())).unwrap();
        assert_eq!(
            deletable_profile(&using_dns, &using_dns),
            Err(DeletionRefusal::SplitDnsInUse)
        );
        assert_eq!(
            deletable_profile(&using_dns, &current),
            Err(DeletionRefusal::Conflict)
        );
        using_dns.split_dns.enabled = false;
        assert!(deletable_profile(&using_dns, &using_dns).is_ok());
    }

    #[test]
    fn only_switching_something_on_is_a_request() {
        use mullvad_types::settings::local_network_access::LocalBypassRule;
        let off = LocalNetworkAccess {
            enabled: true,
            rules: vec![LocalBypassRule {
                id: uuid::Uuid::from_u128(7),
                name: String::new(),
                enabled: false,
                cidrs: vec!["10.0.0.0/8".parse().unwrap()],
                ssid_ids: vec![],
            }],
            home_tunnels: vec![home_profile(false)],
            ..Default::default()
        };
        let mut on = off.clone();
        on.rules[0].enabled = true;
        on.home_tunnels[0].enabled = true;
        on.split_dns.enabled = true;
        assert!(!switched_on(&off, &off));
        assert!(!switched_on(&on, &on));
        assert!(!switched_on(&on, &off), "switching off");
        type Change = fn(&mut LocalNetworkAccess);
        for (change, request) in [
            ((|p| p.rules[0].enabled = true) as Change, true),
            (|p| p.home_tunnels[0].enabled = true, true),
            (|p| p.split_dns.enabled = true, true),
            (|p| p.rules[0].cidrs.clear(), false),
            (|p| p.home_tunnels[0].routed_prefixes.clear(), false),
            (|p| p.rules.push(p.rules[0].clone()), false),
        ] {
            let mut next = off.clone();
            change(&mut next);
            assert_eq!(switched_on(&off, &next), request);
        }
        let all_off = LocalNetworkAccess {
            enabled: false,
            ..off.clone()
        };
        assert!(switched_on(&all_off, &off));
        let mut rule_only = all_off.clone();
        rule_only.rules[0].enabled = true;
        assert!(!switched_on(&all_off, &rule_only), "Local rules stay off");
    }
}
