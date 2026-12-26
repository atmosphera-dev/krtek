use mullvad_types::settings::local_network_access::{
    LocalNetworkAccess, PolicyError,
    home_tunnel::{self, HomeTunnel},
    split_dns::{SplitDnsPolicy, SplitDnsPolicyError, TunnelDnsAssociation},
};
use std::collections::HashMap;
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
    next.normalize()?;
    if !allows_policy_update(
        &current.home_tunnels,
        &next.home_tunnels,
        expected.is_some(),
    ) {
        return Err(home_tunnel::PolicyError::CredentialOwnerRequired.into());
    }
    Ok(next)
}

/// A current CAS holder can edit the switch, routes and conditions on existing
/// tunnels, not add, remove or replace imported credentials.
fn allows_policy_update(current: &[HomeTunnel], next: &[HomeTunnel], compared: bool) -> bool {
    if current == next {
        return true;
    }
    if !compared || current.len() != next.len() {
        return false;
    }
    let current_by_id: HashMap<Uuid, &HomeTunnel> = current.iter().map(|t| (t.id, t)).collect();
    if current_by_id.len() != current.len() {
        return false;
    }
    next.iter().all(|next_tunnel| {
        let Some(&current_tunnel) = current_by_id.get(&next_tunnel.id) else {
            return false;
        };
        let mut editable = current_tunnel.clone();
        editable.enabled = next_tunnel.enabled;
        editable.route_through_mullvad = next_tunnel.route_through_mullvad;
        editable
            .routed_prefixes
            .clone_from(&next_tunnel.routed_prefixes);
        editable.conditions.clone_from(&next_tunnel.conditions);
        editable == *next_tunnel
    })
}

/// The policy after importing a tunnel (replacing `replace_id` in place, or
/// appending a new profile when `None`), and turning on split DNS through it if
/// asked to.
pub fn import_candidate_for(
    current: &LocalNetworkAccess,
    expected: &LocalNetworkAccess,
    mut profile: HomeTunnel,
    replace_id: Option<Uuid>,
    split_dns: Option<SplitDnsPolicy>,
) -> Result<LocalNetworkAccess, PolicyError> {
    if expected != current {
        return Err(PolicyError::Conflict);
    }
    let mut next = current.clone();
    if let Some(target_id) = replace_id {
        let Some(slot) = next
            .home_tunnels
            .iter_mut()
            .find(|existing| existing.id == target_id)
        else {
            return Err(PolicyError::Conflict);
        };
        // Replacing a profile must not orphan policy references to its ID.
        profile.id = target_id;
        *slot = profile.clone();
    } else {
        next.home_tunnels.push(profile.clone());
    }
    if let Some(mut dns) = split_dns {
        dns.enabled = true;
        dns.home_tunnel = Some(TunnelDnsAssociation {
            profile_id: Some(profile.id),
        });
        dns.normalize_suffixes()
            .map_err(|_| SplitDnsPolicyError::InvalidDomain)?;
        next.split_dns = dns;
    }
    next.validate()?;
    Ok(next)
}

/// The policy after importing a tunnel, replacing the first existing profile if
/// one is present, and turning on split DNS through it if asked to.
pub fn import_candidate(
    current: &LocalNetworkAccess,
    expected: &LocalNetworkAccess,
    profile: HomeTunnel,
    split_dns: Option<SplitDnsPolicy>,
) -> Result<LocalNetworkAccess, PolicyError> {
    let replace_id = current.home_tunnels.first().map(|existing| existing.id);
    import_candidate_for(current, expected, profile, replace_id, split_dns)
}

/// Why a tunnel cannot be deleted.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DeletionRefusal {
    /// The confirmation no longer describes the current policy.
    Conflict,
    /// Split DNS still uses the tunnel.
    SplitDnsInUse,
}

/// Whether `profile_id` can be deleted under the confirmed policy.
pub fn deletable_profile_by_id(
    current: &LocalNetworkAccess,
    expected: &LocalNetworkAccess,
    profile_id: Uuid,
) -> Result<Uuid, DeletionRefusal> {
    if current != expected
        || !current
            .home_tunnels
            .iter()
            .any(|profile| profile.id == profile_id)
    {
        return Err(DeletionRefusal::Conflict);
    }
    if current.split_dns.enabled
        && current.split_dns.home_tunnel.is_some_and(|association| {
            association.profile_id.is_none() || association.profile_id == Some(profile_id)
        })
    {
        return Err(DeletionRefusal::SplitDnsInUse);
    }
    Ok(profile_id)
}

/// The sole profile to delete, if the policy still allows it.
pub fn deletable_profile(
    current: &LocalNetworkAccess,
    expected: &LocalNetworkAccess,
) -> Result<Uuid, DeletionRefusal> {
    let [profile] = current.home_tunnels.as_slice() else {
        return Err(DeletionRefusal::Conflict);
    };
    deletable_profile_by_id(current, expected, profile.id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::home_profile;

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
    fn replacement_checks_the_expected_policy_before_the_new_one() {
        let current = with_tunnel();
        let mut on = current.clone();
        on.home_tunnels[0].enabled = true;
        let stale = LocalNetworkAccess::default();
        let mut invalid = on.clone();
        invalid.home_tunnels[0].routed_prefixes = vec!["fd00::1/64".parse().unwrap()];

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
    fn multi_tunnel_import_policy_update_and_targeted_deletion() {
        let first = with_tunnel();
        let first_id = first.home_tunnels[0].id;
        let mut second_profile = home_profile(false);
        second_profile.id = Uuid::from_u128(20);
        second_profile.secret_ref = Uuid::from_u128(21);
        second_profile.routed_prefixes = vec!["0.0.0.0/0".parse().unwrap()];

        let both =
            import_candidate_for(&first, &first, second_profile.clone(), None, Some(dns()))
                .unwrap();
        assert_eq!(both.home_tunnels.len(), 2);
        assert_eq!(both.home_tunnels[0].id, first_id);
        assert_eq!(both.home_tunnels[1].id, second_profile.id);

        // Editing controls on both tunnels passes with exact CAS token.
        let mut edited = both.clone();
        edited.home_tunnels[0].enabled = true;
        edited.home_tunnels[1].enabled = true;
        edited.home_tunnels[1].route_through_mullvad = true;
        assert_eq!(replace_policy(&both, edited.clone(), Some(&both)), Ok(edited.clone()));

        // Split DNS pins second_profile; deleting first_id is allowed while deleting second_profile is refused.
        assert_eq!(
            deletable_profile_by_id(&edited, &edited, second_profile.id),
            Err(DeletionRefusal::SplitDnsInUse)
        );
        assert_eq!(
            deletable_profile_by_id(&edited, &edited, first_id),
            Ok(first_id)
        );
    }
}
