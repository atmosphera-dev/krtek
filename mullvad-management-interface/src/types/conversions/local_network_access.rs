use crate::types::{FromProtobufTypeError, proto};
use mullvad_types::settings::local_network_access::home_tunnel::{
    GroupNetwork, HomeAmnezia, HomeConditionGroup, HomeConditionMode, HomeConditions, HomeTunnel,
    MAX_CONDITION_GROUPS, OldConditions, PolicyError as TunnelError,
};
use mullvad_types::settings::local_network_access::{
    LocalBypassRule, LocalNetworkAccess, MAX_CIDRS_PER_RULE, MAX_RULE_NAME_CHARS, MAX_RULES,
    MAX_SSIDS_PER_RULE, PolicyError, SsidIdentity,
    split_dns::{SplitDnsPathMode, SplitDnsPolicy, TunnelDnsAssociation},
};

impl From<&LocalNetworkAccess> for proto::LocalNetworkAccess {
    fn from(policy: &LocalNetworkAccess) -> Self {
        Self {
            enabled: policy.enabled,
            skip_local_rules_for_excluded_apps: Some(policy.skip_local_rules_for_excluded_apps),
            split_dns: (policy.split_dns != SplitDnsPolicy::default())
                .then(|| (&policy.split_dns).into()),
            rules: policy
                .rules
                .iter()
                .map(proto::LocalBypassRule::from)
                .collect(),
            home_tunnels: policy
                .home_tunnels
                .iter()
                .map(proto::HomeTunnel::from)
                .collect(),
            supports_split_dns_path_modes: true,
        }
    }
}

impl From<&LocalBypassRule> for proto::LocalBypassRule {
    fn from(rule: &LocalBypassRule) -> Self {
        Self {
            id: rule.id.to_string(),
            name: rule.name.clone(),
            enabled: rule.enabled,
            cidrs: rule.cidrs.iter().map(ToString::to_string).collect(),
            ssid_ids: rule
                .ssid_ids
                .iter()
                .map(|ssid| ssid.bytes().to_vec())
                .collect(),
        }
    }
}

impl TryFrom<proto::LocalNetworkAccess> for LocalNetworkAccess {
    type Error = FromProtobufTypeError;

    fn try_from(policy: proto::LocalNetworkAccess) -> Result<Self, Self::Error> {
        let mut policy = local_policy_for_update(policy)?;
        policy.normalize().map_err(invalid_policy)?;
        Ok(policy)
    }
}

/// The new policy of an update, checked as a replacement of the policy it expects to be saved.
/// The daemon compares that one with the saved policy. Without it, nothing is excused.
pub fn local_policy_replacement(
    policy: proto::LocalNetworkAccess,
    expected: Option<&LocalNetworkAccess>,
) -> Result<LocalNetworkAccess, FromProtobufTypeError> {
    let Some(expected) = expected else {
        return policy.try_into();
    };
    // The expected policy has been read without limits, too. A saved rule can be over them, and then
    // the others still have to be editable.
    let mut policy = read_local_policy(policy)?;
    policy
        .normalize_replacement(expected)
        .map_err(invalid_policy)?;
    Ok(policy)
}

fn invalid_policy(error: PolicyError) -> FromProtobufTypeError {
    if error == TunnelError::LocalCollision.into() {
        return FromProtobufTypeError::RangeUsedTwice(error.to_string());
    }
    FromProtobufTypeError::invalid_argument(error.to_string())
}

/// Expected values are lossless compare tokens, including invalid stored policy.
pub fn local_policy_for_compare_set(
    policy: proto::LocalNetworkAccess,
) -> Result<LocalNetworkAccess, FromProtobufTypeError> {
    read_local_policy(policy)
}

/// Read a new policy within the input limits. The caller validates it.
fn local_policy_for_update(
    policy: proto::LocalNetworkAccess,
) -> Result<LocalNetworkAccess, FromProtobufTypeError> {
    // Refuse oversized repeated fields before allocating a second policy.
    if policy.rules.len() > MAX_RULES || policy.home_tunnels.len() > 1 {
        return Err(FromProtobufTypeError::invalid_argument(
            "too many Local or Home records",
        ));
    }
    let mut tunnels = policy.home_tunnels.iter();
    let has_too_many_groups = |tunnel: &proto::HomeTunnel| {
        let conditions = tunnel.conditions.as_ref();
        conditions.is_some_and(|conditions| {
            let old = conditions.ssid_hex.len() + conditions.cidrs.len();
            match conditions.groups.len() {
                0 => old > MAX_CONDITION_GROUPS,
                groups => groups > MAX_CONDITION_GROUPS,
            }
        })
    };
    if tunnels.any(has_too_many_groups) {
        return Err(FromProtobufTypeError::invalid_argument(
            "too many Home conditions",
        ));
    }
    Ok(LocalNetworkAccess {
        enabled: policy.enabled,
        skip_local_rules_for_excluded_apps: policy
            .skip_local_rules_for_excluded_apps
            .unwrap_or(true),
        split_dns: policy
            .split_dns
            .map(SplitDnsPolicy::try_from)
            .transpose()?
            .unwrap_or_default(),
        rules: policy
            .rules
            .into_iter()
            .map(LocalBypassRule::try_from)
            .collect::<Result<_, _>>()?,
        home_tunnels: policy
            .home_tunnels
            .into_iter()
            .map(HomeTunnel::try_from)
            .collect::<Result<_, _>>()?,
    })
}

pub(super) fn read_local_policy(
    policy: proto::LocalNetworkAccess,
) -> Result<LocalNetworkAccess, FromProtobufTypeError> {
    Ok(LocalNetworkAccess {
        enabled: policy.enabled,
        skip_local_rules_for_excluded_apps: policy
            .skip_local_rules_for_excluded_apps
            .unwrap_or(true),
        split_dns: policy
            .split_dns
            .map(SplitDnsPolicy::try_from)
            .transpose()?
            .unwrap_or_default(),
        rules: policy
            .rules
            .into_iter()
            .map(read_local_rule)
            .collect::<Result<_, _>>()?,
        home_tunnels: policy
            .home_tunnels
            .into_iter()
            .map(HomeTunnel::try_from)
            .collect::<Result<_, _>>()?,
    })
}

impl From<&HomeTunnel> for proto::HomeTunnel {
    fn from(tunnel: &HomeTunnel) -> Self {
        Self {
            id: tunnel.id.to_string(),
            enabled: tunnel.enabled,
            route_through_mullvad: tunnel.route_through_mullvad,
            conditions: (tunnel.conditions != HomeConditions::default())
                .then(|| (&tunnel.conditions).into()),
            routed_prefixes: tunnel
                .routed_prefixes
                .iter()
                .map(ToString::to_string)
                .collect(),
            peer_allowed_ips: tunnel
                .peer_allowed_ips
                .iter()
                .map(ToString::to_string)
                .collect(),
            addresses: tunnel.addresses.iter().map(ToString::to_string).collect(),
            endpoint_host: tunnel.endpoint_host.clone(),
            endpoint_port: tunnel.endpoint_port.into(),
            peer_public_key: tunnel.peer_public_key.to_vec(),
            persistent_keepalive: tunnel.persistent_keepalive.map(Into::into),
            mtu: tunnel.mtu.map(Into::into),
            dns_servers: tunnel.dns_servers.iter().map(ToString::to_string).collect(),
            secret_ref: tunnel.secret_ref.to_string(),
            amnezia: tunnel.amnezia.as_ref().map(proto::HomeAmnezia::from),
        }
    }
}

impl TryFrom<proto::HomeTunnel> for HomeTunnel {
    type Error = FromProtobufTypeError;

    fn try_from(tunnel: proto::HomeTunnel) -> Result<Self, Self::Error> {
        fn narrow(value: u32) -> Result<u16, FromProtobufTypeError> {
            value
                .try_into()
                .map_err(|_| FromProtobufTypeError::invalid_argument("invalid Home numeric field"))
        }
        fn prefixes(
            values: Vec<String>,
        ) -> Result<Vec<ipnetwork::IpNetwork>, FromProtobufTypeError> {
            values
                .iter()
                .map(|text| super::arg_from_str(text, "invalid Home prefix"))
                .collect()
        }
        Ok(Self {
            id: super::arg_from_str(&tunnel.id, "invalid Home identifier")?,
            enabled: tunnel.enabled,
            route_through_mullvad: tunnel.route_through_mullvad,
            conditions: tunnel
                .conditions
                .map(HomeConditions::try_from)
                .transpose()?
                .unwrap_or_default(),
            routed_prefixes: prefixes(tunnel.routed_prefixes)?,
            peer_allowed_ips: prefixes(tunnel.peer_allowed_ips)?,
            addresses: prefixes(tunnel.addresses)?,
            endpoint_host: tunnel.endpoint_host,
            endpoint_port: narrow(tunnel.endpoint_port)?,
            peer_public_key: tunnel.peer_public_key.try_into().map_err(|_| {
                FromProtobufTypeError::invalid_argument("invalid Home peer public key")
            })?,
            persistent_keepalive: tunnel.persistent_keepalive.map(narrow).transpose()?,
            mtu: tunnel.mtu.map(narrow).transpose()?,
            dns_servers: tunnel
                .dns_servers
                .iter()
                .map(|text| super::arg_from_str(text, "invalid Home DNS address"))
                .collect::<Result<_, _>>()?,
            secret_ref: super::arg_from_str(
                &tunnel.secret_ref,
                "invalid Home credential reference",
            )?,
            amnezia: tunnel.amnezia.map(HomeAmnezia::from),
        })
    }
}

impl From<&HomeAmnezia> for proto::HomeAmnezia {
    fn from(amnezia: &HomeAmnezia) -> Self {
        Self {
            parameters: amnezia.parameters.clone(),
            header_protection: amnezia.header_protection,
        }
    }
}

/// Exact, even if the parameters are unreadable: the policy is also a compare token.
impl From<proto::HomeAmnezia> for HomeAmnezia {
    fn from(amnezia: proto::HomeAmnezia) -> Self {
        Self {
            parameters: amnezia.parameters,
            header_protection: amnezia.header_protection,
        }
    }
}

impl From<&HomeConditions> for proto::HomeConditions {
    fn from(conditions: &HomeConditions) -> Self {
        let mode = match conditions.mode {
            HomeConditionMode::PauseOnMatch => proto::home_conditions::Mode::PauseOnMatch,
            HomeConditionMode::ConnectOnlyOnMatch => {
                proto::home_conditions::Mode::ConnectOnlyOnMatch
            }
        };
        let old = conditions.old_form();
        Self {
            enabled: conditions.enabled,
            mode: mode.into(),
            ssid_hex: old.ssids.iter().map(SsidIdentity::encoded_bytes).collect(),
            cidrs: old.cidrs.iter().map(ToString::to_string).collect(),
            groups: conditions.groups.iter().map(Into::into).collect(),
        }
    }
}

impl TryFrom<proto::HomeConditions> for HomeConditions {
    type Error = FromProtobufTypeError;

    fn try_from(conditions: proto::HomeConditions) -> Result<Self, Self::Error> {
        use proto::home_conditions::Mode;
        let invalid = || FromProtobufTypeError::invalid_argument("invalid Home condition");
        let mode = match Mode::try_from(conditions.mode).map_err(|_| invalid())? {
            Mode::PauseOnMatch => HomeConditionMode::PauseOnMatch,
            Mode::ConnectOnlyOnMatch => HomeConditionMode::ConnectOnlyOnMatch,
        };
        let groups = if conditions.groups.is_empty() {
            read_old_conditions(&conditions)?.groups()
        } else {
            let groups = conditions.groups.into_iter();
            groups
                .map(HomeConditionGroup::try_from)
                .collect::<Result<_, _>>()?
        };
        Ok(Self {
            enabled: conditions.enabled,
            mode,
            groups,
        })
    }
}

fn read_old_conditions(
    conditions: &proto::HomeConditions,
) -> Result<OldConditions, FromProtobufTypeError> {
    let cidrs = conditions.cidrs.iter();
    Ok(OldConditions {
        ssids: conditions
            .ssid_hex
            .iter()
            .map(|name| read_condition_name(name))
            .collect::<Result<_, _>>()?,
        cidrs: cidrs
            .map(|text| super::arg_from_str(text, "invalid Home condition prefix"))
            .collect::<Result<_, _>>()?,
    })
}

fn read_condition_name(name: &str) -> Result<SsidIdentity, FromProtobufTypeError> {
    SsidIdentity::from_encoded_bytes(name)
        .ok_or_else(|| FromProtobufTypeError::invalid_argument("invalid Home condition"))
}

impl From<&HomeConditionGroup> for proto::HomeConditionGroup {
    fn from(group: &HomeConditionGroup) -> Self {
        use proto::home_condition_group::Network;
        let (network, ssid) = match &group.network {
            GroupNetwork::Any => (Network::Any, None),
            GroupNetwork::AnyWifi => (Network::AnyWifi, None),
            GroupNetwork::Wifi(ssid) => (Network::Wifi, Some(ssid)),
            GroupNetwork::Ethernet => (Network::Ethernet, None),
        };
        Self {
            network: network.into(),
            ssid_hex: ssid.map(SsidIdentity::encoded_bytes),
            cidr: group.cidr.map(|cidr| cidr.to_string()),
        }
    }
}

impl TryFrom<proto::HomeConditionGroup> for HomeConditionGroup {
    type Error = FromProtobufTypeError;

    fn try_from(group: proto::HomeConditionGroup) -> Result<Self, Self::Error> {
        use proto::home_condition_group::Network;
        let invalid = || FromProtobufTypeError::invalid_argument("invalid Home condition");
        let network = Network::try_from(group.network).map_err(|_| invalid())?;
        let network = match (network, &group.ssid_hex) {
            (Network::Any, None) => GroupNetwork::Any,
            (Network::AnyWifi, None) => GroupNetwork::AnyWifi,
            (Network::Wifi, Some(name)) => GroupNetwork::Wifi(read_condition_name(name)?),
            (Network::Ethernet, None) => GroupNetwork::Ethernet,
            _ => return Err(invalid()),
        };
        Ok(Self {
            network,
            cidr: group
                .cidr
                .map(|text| super::arg_from_str(&text, "invalid Home condition prefix"))
                .transpose()?,
        })
    }
}

/// Gives the conditions of a client that doesn't know groups those of `saved`, where it has left
/// their old form as it was. To be done before `policy` is read. Not with an expected policy: without
/// groups, that one only equals a saved one whose old form says it all.
pub fn keep_condition_groups(policy: &mut proto::LocalNetworkAccess, saved: &LocalNetworkAccess) {
    for tunnel in &mut policy.home_tunnels {
        let Some(conditions) = tunnel.conditions.as_mut() else {
            continue;
        };
        let id = tunnel.id.parse().ok();
        let mut saved = saved.home_tunnels.iter();
        let Some(saved) = saved.find(|saved| Some(saved.id) == id) else {
            continue;
        };
        let has_same_old_form =
            read_old_conditions(conditions).is_ok_and(|old| old == saved.conditions.old_form());
        if conditions.groups.is_empty() && has_same_old_form {
            conditions.groups = saved.conditions.groups.iter().map(Into::into).collect();
        }
    }
}

impl From<&SplitDnsPolicy> for proto::SplitDnsPolicy {
    fn from(policy: &SplitDnsPolicy) -> Self {
        Self {
            enabled: policy.enabled,
            suffixes: policy.suffixes.clone(),
            home_resolver: policy.home_resolver.map(|ip| ip.to_string()),
            local_rule_id: policy.local_rule_id.map(|id| id.to_string()),
            home_tunnel: policy
                .home_tunnel
                .map(|association| proto::TunnelDnsAssociation {
                    profile_id: association.profile_id.map(|id| id.to_string()),
                }),
            path_mode: policy.path_mode.map(|mode| {
                let wire = match mode {
                    SplitDnsPathMode::Local => proto::SplitDnsPathMode::Local,
                    SplitDnsPathMode::Tunnel => proto::SplitDnsPathMode::Tunnel,
                    SplitDnsPathMode::Automatic => proto::SplitDnsPathMode::Automatic,
                };
                wire as i32
            }),
        }
    }
}

impl TryFrom<proto::SplitDnsPolicy> for SplitDnsPolicy {
    type Error = FromProtobufTypeError;

    fn try_from(policy: proto::SplitDnsPolicy) -> Result<Self, Self::Error> {
        Ok(Self {
            enabled: policy.enabled,
            suffixes: policy.suffixes,
            home_resolver: policy
                .home_resolver
                .map(|text| super::arg_from_str(&text, "invalid Home resolver address"))
                .transpose()?,
            local_rule_id: policy
                .local_rule_id
                .map(|text| super::arg_from_str(&text, "invalid Home Local rule identifier"))
                .transpose()?,
            home_tunnel: policy.home_tunnel.map(read_tunnel_dns).transpose()?,
            path_mode: policy.path_mode.map(read_split_dns_mode).transpose()?,
        })
    }
}

fn read_split_dns_mode(mode: i32) -> Result<SplitDnsPathMode, FromProtobufTypeError> {
    match proto::SplitDnsPathMode::try_from(mode) {
        Ok(proto::SplitDnsPathMode::Local) => Ok(SplitDnsPathMode::Local),
        Ok(proto::SplitDnsPathMode::Tunnel) => Ok(SplitDnsPathMode::Tunnel),
        Ok(proto::SplitDnsPathMode::Automatic) => Ok(SplitDnsPathMode::Automatic),
        Err(_) => Err(FromProtobufTypeError::invalid_argument(
            "unknown split DNS path mode",
        )),
    }
}

fn read_tunnel_dns(
    association: proto::TunnelDnsAssociation,
) -> Result<TunnelDnsAssociation, FromProtobufTypeError> {
    Ok(TunnelDnsAssociation {
        profile_id: association
            .profile_id
            .map(|text| super::arg_from_str(&text, "invalid Home DNS profile identifier"))
            .transpose()?,
    })
}

impl TryFrom<proto::LocalBypassRule> for LocalBypassRule {
    type Error = FromProtobufTypeError;

    fn try_from(rule: proto::LocalBypassRule) -> Result<Self, Self::Error> {
        if rule.cidrs.len() > MAX_CIDRS_PER_RULE
            || rule.ssid_ids.len() > MAX_SSIDS_PER_RULE
            || rule.name.chars().count() > MAX_RULE_NAME_CHARS
        {
            return Err(FromProtobufTypeError::invalid_argument(
                "local rule exceeds input limits",
            ));
        }
        read_local_rule(rule)
    }
}

fn read_local_rule(rule: proto::LocalBypassRule) -> Result<LocalBypassRule, FromProtobufTypeError> {
    Ok(LocalBypassRule {
        id: super::arg_from_str(&rule.id, "invalid local rule identifier")?,
        name: rule.name,
        enabled: rule.enabled,
        // Parsing errors can contain suggested addresses. Never put their
        // payload into the RPC status or its diagnostic representation.
        cidrs: rule
            .cidrs
            .into_iter()
            .map(|text| super::arg_from_str(&text, "invalid local prefix"))
            .collect::<Result<_, _>>()?,
        ssid_ids: rule
            .ssid_ids
            .into_iter()
            .map(|bytes| {
                SsidIdentity::from_bytes(bytes).ok_or_else(|| {
                    FromProtobufTypeError::invalid_argument("invalid SSID byte identity")
                })
            })
            .collect::<Result<_, _>>()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use prost::Message;

    #[test]
    fn split_dns_mode_round_trips_absence_and_all_explicit_values() {
        for mode in [
            None,
            Some(SplitDnsPathMode::Local),
            Some(SplitDnsPathMode::Tunnel),
            Some(SplitDnsPathMode::Automatic),
        ] {
            let policy = SplitDnsPolicy {
                path_mode: mode,
                ..SplitDnsPolicy::default()
            };
            let bytes = proto::SplitDnsPolicy::from(&policy).encode_to_vec();
            let wire = proto::SplitDnsPolicy::decode(bytes.as_slice()).unwrap();
            assert_eq!(SplitDnsPolicy::try_from(wire).unwrap(), policy);
        }
        assert!(
            SplitDnsPolicy::try_from(proto::SplitDnsPolicy {
                path_mode: Some(99),
                ..Default::default()
            })
            .is_err()
        );
        assert!(
            proto::LocalNetworkAccess::from(&LocalNetworkAccess::default())
                .supports_split_dns_path_modes
        );
    }

    #[test]
    fn home_tunnel_round_trip_preserves_exact_compare_token() {
        let legacy = proto::LocalNetworkAccess::decode(&[][..]).unwrap();
        assert!(
            local_policy_for_compare_set(legacy)
                .unwrap()
                .home_tunnels
                .is_empty()
        );
        let profile = proto::HomeTunnel {
            id: "b0b28095-1f34-48e9-b432-7844a81d7ca5".into(),
            secret_ref: "1084667e-b00b-4dc6-918d-a30f7a8d647c".into(),
            addresses: vec!["10.0.0.2/24".into()],
            routed_prefixes: vec!["10.3.0.0/16".into(), "10.3.0.0/16".into()],
            peer_allowed_ips: vec!["0.0.0.0/0".into()],
            peer_public_key: vec![9; 32],
            endpoint_host: "home.example".into(),
            endpoint_port: 51820,
            persistent_keepalive: Some(0),
            ..Default::default()
        };
        let wire = proto::LocalNetworkAccess {
            home_tunnels: vec![profile.clone()],
            ..Default::default()
        };
        let read = local_policy_for_compare_set(wire).unwrap();
        assert_eq!(
            proto::LocalNetworkAccess::from(&read).home_tunnels,
            vec![profile]
        );
        let mut stale = read.clone();
        stale.home_tunnels[0].routed_prefixes.pop();
        assert_ne!(read, stale);
    }

    #[test]
    fn amnezia_settings_round_trip_exactly_and_are_hidden_in_debug_text() {
        let wire = |parameters: &str, header_protection| {
            let mut wire = proto::LocalNetworkAccess::from(&policy());
            wire.home_tunnels = vec![proto::HomeTunnel {
                id: "b0b28095-1f34-48e9-b432-7844a81d7ca5".into(),
                secret_ref: "1084667e-b00b-4dc6-918d-a30f7a8d647c".into(),
                peer_public_key: vec![9; 32],
                amnezia: Some(proto::HomeAmnezia {
                    parameters: parameters.into(),
                    header_protection,
                }),
                ..Default::default()
            }];
            wire
        };
        let valid = wire("Jc = 4\nJmin = 4711\nJmax = 4711\n", false);
        // Not valid for a tunnel, but still an exact compare token.
        let broken = wire("Later = 4711\n", true);
        assert!(LocalNetworkAccess::try_from(broken.clone()).is_err());
        for sent in [valid, broken] {
            let received = proto::LocalNetworkAccess::decode(&sent.encode_to_vec()[..]).unwrap();
            let read = local_policy_for_compare_set(received).unwrap();
            assert!(read.home_tunnels[0].amnezia.is_some());
            assert_eq!(proto::LocalNetworkAccess::from(&read), sent);
            let tunnel = &sent.home_tunnels[0];
            for shown in [
                format!("{sent:?}"),
                format!("{tunnel:?}"),
                format!("{:?}", tunnel.amnezia),
                format!("{read:?}"),
            ] {
                assert!(!shown.contains("4711") && !shown.contains("Later"));
            }
        }
    }

    #[test]
    fn unreadable_amnezia_settings_pass_only_as_an_unchanged_part_of_the_expected_policy() {
        let mut wire = proto::LocalNetworkAccess::from(&policy());
        wire.home_tunnels = vec![proto::HomeTunnel {
            id: "b0b28095-1f34-48e9-b432-7844a81d7ca5".into(),
            enabled: true,
            secret_ref: "1084667e-b00b-4dc6-918d-a30f7a8d647c".into(),
            peer_public_key: vec![9; 32],
            amnezia: Some(proto::HomeAmnezia {
                parameters: "Later = 4711\n".into(),
                header_protection: true,
            }),
            ..Default::default()
        }];
        let expected = local_policy_for_compare_set(wire.clone()).unwrap();
        let replace = |policy: &proto::LocalNetworkAccess, expected| {
            let bytes = policy.encode_to_vec();
            let received = proto::LocalNetworkAccess::decode(bytes.as_slice()).unwrap();
            local_policy_replacement(received, expected)
        };
        let mut off = wire.clone();
        off.home_tunnels[0].enabled = false;
        for unchanged in [&off, &wire] {
            let accepted = replace(unchanged, Some(&expected)).unwrap();
            assert_eq!(proto::LocalNetworkAccess::from(&accepted), *unchanged);
        }

        let mut changed = off.clone();
        changed.home_tunnels[0].amnezia.as_mut().unwrap().parameters = "Later = 4712\n".into();
        let mut second_fault = off.clone();
        second_fault.home_tunnels[0].routed_prefixes = vec!["0.0.0.0/0".into()];
        for (refused, expected) in [
            (&off, None),
            (&changed, Some(&expected)),
            (&second_fault, Some(&expected)),
        ] {
            let error = replace(refused, expected).unwrap_err();
            assert!(!format!("{error} {error:?}").contains("471"));
        }
    }

    #[test]
    fn a_range_that_is_used_twice_is_refused_with_its_own_word() {
        let mut wire = proto::LocalNetworkAccess::from(&policy());
        wire.home_tunnels = vec![proto::HomeTunnel {
            id: "b0b28095-1f34-48e9-b432-7844a81d7ca5".into(),
            secret_ref: "1084667e-b00b-4dc6-918d-a30f7a8d647c".into(),
            peer_public_key: vec![9; 32],
            ..Default::default()
        }];
        let saved = local_policy_for_compare_set(wire.clone()).unwrap();
        wire.home_tunnels[0].routed_prefixes = vec![wire.rules[0].cidrs[0].clone()];
        for expected in [None, Some(&saved)] {
            let error = local_policy_replacement(wire.clone(), expected).unwrap_err();
            let status = crate::Status::from(error);
            assert_eq!(status.code(), crate::Code::InvalidArgument);
            assert_eq!(status.details(), crate::RANGE_USED_TWICE_DETAILS);
        }
        wire.home_tunnels[0].routed_prefixes = vec!["0.0.0.0/0".into()];
        let error = local_policy_replacement(wire, Some(&saved)).unwrap_err();
        assert!(crate::Status::from(error).details().is_empty());
    }

    #[test]
    fn a_rule_over_the_limits_does_not_lock_the_others() {
        let mut wire = proto::LocalNetworkAccess::from(&policy());
        let mut long = wire.rules[0].clone();
        long.id = "b0b28095-1f34-48e9-b432-7844a81d7ca5".into();
        long.name = "n".repeat(MAX_RULE_NAME_CHARS + 1);
        wire.rules.push(long);
        let saved = local_policy_for_compare_set(wire.clone()).unwrap();

        let mut renamed = wire.clone();
        renamed.rules[0].name = "Other".into();
        let mut deleted = wire.clone();
        deleted.rules.pop();
        for next in [renamed, deleted] {
            let accepted = local_policy_replacement(next.clone(), Some(&saved)).unwrap();
            assert_eq!(proto::LocalNetworkAccess::from(&accepted), next);
        }
        wire.rules[1].name.push('n');
        assert!(local_policy_replacement(wire, Some(&saved)).is_err());
    }

    #[test]
    fn home_condition_policy_round_trips_exact_names_and_canonical_ipv4_ranges() {
        let conditions = HomeConditions {
            enabled: true,
            mode: HomeConditionMode::ConnectOnlyOnMatch,
            groups: vec![
                HomeConditionGroup {
                    network: GroupNetwork::Wifi(ssid(" Home Wi-Fi ")),
                    cidr: None,
                },
                HomeConditionGroup {
                    network: GroupNetwork::Any,
                    cidr: Some("0.0.0.0/0".parse().unwrap()),
                },
                HomeConditionGroup {
                    network: GroupNetwork::Any,
                    cidr: Some("192.168.42.1/32".parse().unwrap()),
                },
            ],
        };
        let wire = proto::HomeConditions::from(&conditions);
        assert!(!format!("{wire:?}").contains("192.168.42.1"));
        assert_eq!((wire.ssid_hex.len(), wire.cidrs.len()), (1, 2));
        assert_eq!(HomeConditions::try_from(wire.clone()).unwrap(), conditions);
        let invalid = proto::HomeConditions { mode: 12, ..wire };
        assert!(HomeConditions::try_from(invalid).is_err());
    }

    fn ssid(name: &str) -> SsidIdentity {
        SsidIdentity::from_bytes(name.as_bytes().to_vec()).unwrap()
    }

    #[test]
    fn groups_round_trip_and_wrong_ones_are_refused() {
        use proto::home_condition_group::Network;
        let group = |network: Network, ssid: Option<&str>, cidr: Option<&str>| {
            HomeConditionGroup::try_from(proto::HomeConditionGroup {
                network: network.into(),
                ssid_hex: ssid.map(str::to_owned),
                cidr: cidr.map(str::to_owned),
            })
        };
        const RANGE: Option<&str> = Some("10.4.0.0/16");
        const NAME: Option<&str> = Some("616c70696e65");
        for (network, name) in [
            (Network::Any, None),
            (Network::AnyWifi, None),
            (Network::Wifi, NAME),
            (Network::Ethernet, None),
        ] {
            let read = group(network, name, RANGE).unwrap();
            let wire = proto::HomeConditionGroup::from(&read);
            assert!(wire.network() == network);
            assert_eq!(
                (wire.ssid_hex.as_deref(), wire.cidr.as_deref()),
                (name, RANGE)
            );
            let other = if name.is_some() { None } else { NAME };
            assert!(group(network, other, RANGE).is_err());
            assert!(group(network, name, Some("home")).is_err());
        }
        let unknown = proto::HomeConditionGroup {
            network: 9,
            ..Default::default()
        };
        assert!(HomeConditionGroup::try_from(unknown).is_err());
    }

    /// The Electron and the Android app send back only what they know.
    #[test]
    fn a_client_without_groups_keeps_them_unless_it_changes_their_old_form() {
        let mut saved = policy();
        let range = Some("10.4.0.0/16".parse().unwrap());
        let groups = vec![
            HomeConditionGroup {
                network: GroupNetwork::Wifi(ssid("alpine")),
                cidr: range,
            },
            HomeConditionGroup {
                network: GroupNetwork::Ethernet,
                cidr: range,
            },
        ];
        saved.home_tunnels = vec![HomeTunnel {
            id: "00000000-0000-0000-0000-000000000007".parse().unwrap(),
            enabled: true,
            route_through_mullvad: false,
            conditions: HomeConditions {
                enabled: true,
                mode: HomeConditionMode::PauseOnMatch,
                groups: groups.clone(),
            },
            routed_prefixes: vec!["10.4.0.0/16".parse().unwrap()],
            peer_allowed_ips: vec![],
            addresses: vec![],
            endpoint_host: "home.example".into(),
            endpoint_port: 51820,
            peer_public_key: [0; 32],
            persistent_keepalive: None,
            mtu: None,
            dns_servers: vec![],
            secret_ref: "00000000-0000-0000-0000-000000000008".parse().unwrap(),
            amnezia: None,
        }];

        let mut old_client = proto::LocalNetworkAccess::from(&saved);
        let conditions =
            |wire: &mut proto::LocalNetworkAccess| wire.home_tunnels[0].conditions.take().unwrap();
        let mut sent = conditions(&mut old_client);
        sent.groups.clear();
        let read = |sent: &proto::HomeConditions| {
            let mut wire = old_client.clone();
            wire.home_tunnels[0].conditions = Some(sent.clone());
            keep_condition_groups(&mut wire, &saved);
            let read = local_policy_for_compare_set(wire).unwrap();
            read.home_tunnels[0].conditions.clone()
        };
        assert_eq!(read(&sent), saved.home_tunnels[0].conditions);

        // Another setting is not about the groups, and the old form of the mode is another one.
        let mut other_mode = sent.clone();
        other_mode.enabled = false;
        other_mode.mode = proto::home_conditions::Mode::ConnectOnlyOnMatch.into();
        let changed = read(&other_mode);
        assert_eq!(changed.groups, groups);
        assert!(!changed.enabled && changed.mode == HomeConditionMode::ConnectOnlyOnMatch);

        let mut other_range = sent.clone();
        other_range.cidrs = vec!["10.5.0.0/16".into()];
        let changed = read(&other_range);
        let expected = OldConditions {
            ssids: vec![ssid("alpine")],
            cidrs: vec!["10.5.0.0/16".parse().unwrap()],
        };
        assert_eq!(changed.groups, expected.groups());

        let mut without = sent.clone();
        without.ssid_hex.clear();
        without.cidrs.clear();
        assert_eq!(read(&without).groups, []);

        // A client that knows groups need not keep the old form.
        let mut new_client = without;
        new_client.groups = vec![(&groups[1]).into()];
        assert_eq!(read(&new_client).groups, groups[1..]);
    }

    fn policy() -> LocalNetworkAccess {
        LocalNetworkAccess {
            enabled: true,
            skip_local_rules_for_excluded_apps: false,
            split_dns: Default::default(),
            home_tunnels: vec![],
            rules: vec![LocalBypassRule {
                id: "00000000-0000-0000-0000-000000000001".parse().unwrap(),
                name: "test rule".into(),
                enabled: true,
                cidrs: vec![
                    "192.168.240.0/28".parse().unwrap(),
                    "fe80::10/128".parse().unwrap(),
                ],
                ssid_ids: vec![SsidIdentity::from_bytes(vec![0, 255, 65, 32]).unwrap()],
            }],
        }
    }

    #[test]
    fn local_read_conversion_isolated_from_unrelated_settings() {
        let base = mullvad_types::settings::Settings::default();
        // Compare with the original settings read projection. Its existing
        // allowed-IP normalization is not a Local-policy behavior change.
        let base =
            mullvad_types::settings::Settings::try_from(proto::Settings::from(&base)).unwrap();
        let mut semantic = policy();
        semantic.enabled = false;
        semantic.rules[0].cidrs.clear();
        for invalid in [
            semantic.clone(),
            {
                let mut duplicate = policy();
                duplicate.rules.push(duplicate.rules[0].clone());
                duplicate
            },
            {
                let mut long = policy();
                long.rules[0].name = "x".repeat(65);
                long
            },
        ] {
            assert!(invalid.validate().is_err());
            let mut wire = proto::Settings::from(&base);
            wire.local_network_access = Some((&invalid).into());
            let read = crate::types::SettingsRead::try_from(wire).unwrap();
            assert_eq!(read.relay_settings, base.relay_settings);
            assert_eq!(read.tunnel_options, base.tunnel_options);
            assert_eq!(read.api_access_methods, base.api_access_methods);
            assert_eq!(read.local_network_access.policy.as_ref(), Some(&invalid));
            assert!(read.local_network_access.raw().is_none());
            assert_eq!(
                read.into_representable_settings()
                    .unwrap()
                    .local_network_access,
                invalid
            );
        }
        let mut wire = proto::Settings::from(&base);
        wire.local_network_access = None;
        let absent = crate::types::SettingsRead::try_from(wire.clone()).unwrap();
        assert_eq!(
            absent.local_network_access.policy,
            Some(LocalNetworkAccess::default())
        );
        let mut raw = proto::LocalNetworkAccess::from(&policy());
        raw.rules[0].id = "secret-invalid-id".into();
        wire.local_network_access = Some(raw.clone());
        let read = crate::types::SettingsRead::try_from(wire).unwrap();
        assert!(read.local_network_access.policy.is_none());
        assert_eq!(read.local_network_access.raw(), Some(&raw));
        assert_eq!(read.tunnel_options, base.tunnel_options);
        assert!(!format!("{read:?}").contains("secret-invalid-id"));
        assert!(read.into_representable_settings().is_err());
        let malformed_event = crate::client::DaemonEvent::try_from(
            proto::daemon_event::Event::LocalNetworkStatus(proto::LocalNetworkStatus::default()),
        )
        .unwrap();
        assert!(matches!(
            malformed_event,
            crate::client::DaemonEvent::LocalNetworkStatusUnavailable
        ));
    }

    #[test]
    fn local_mutation_validation_and_compare_set_remain_strict() {
        let original = policy();
        let mut invalid = proto::LocalNetworkAccess::from(&original);
        invalid.enabled = false;
        invalid.rules[0].cidrs.clear();
        for (new, expected) in [
            (invalid.clone(), Some((&original).into())),
            ((&original).into(), Some(invalid)),
        ] {
            let update = proto::LocalNetworkPolicyUpdate {
                policy: Some(new),
                expected,
            };
            let new = LocalNetworkAccess::try_from(update.policy.unwrap());
            let expected = update
                .expected
                .map(local_policy_for_compare_set)
                .transpose();
            if new.is_err() {
                assert!(expected.is_ok());
            } else {
                assert_eq!(expected.unwrap().unwrap().rules[0].cidrs, vec![]);
            }
        }
        let mut repeated = original.clone();
        let prefix = repeated.rules[0].cidrs[0];
        let ssid = repeated.rules[0].ssid_ids[0].clone();
        repeated.rules[0].cidrs.push(prefix);
        repeated.rules[0].ssid_ids.push(ssid);
        let wire = proto::LocalNetworkAccess::from(&repeated);
        assert_eq!(
            local_policy_for_compare_set(wire.clone()).unwrap(),
            repeated
        );
        assert_eq!(LocalNetworkAccess::try_from(wire).unwrap(), original);
        assert_eq!(
            proto::SettingsKey::from(mullvad_types::settings::SettingsKey::LocalNetworkAccess)
                as i32,
            13
        );
        let encoded = proto::Settings {
            local_network_access: Some(Default::default()),
            ..Default::default()
        }
        .encode_to_vec();
        assert_eq!(encoded, vec![0x7a, 0]); // Settings field 15, length-delimited.
    }

    #[test]
    fn expected_policy_preserves_invalid_read_snapshots_without_normalizing() {
        let mut stored = policy();
        stored.rules[0].name = "x".repeat(65);
        stored.rules[0].cidrs.clear();
        let read = read_local_policy((&stored).into()).unwrap();
        assert_eq!(read, stored);
        assert_eq!(
            local_policy_for_compare_set((&read).into()).unwrap(),
            stored
        );
        assert!(LocalNetworkAccess::try_from(proto::LocalNetworkAccess::from(&read)).is_err());
    }

    #[test]
    fn wire_round_trip_preserves_policy_and_binary_identities() {
        let original = policy();
        let encoded = proto::LocalNetworkAccess::from(&original).encode_to_vec();
        let decoded = proto::LocalNetworkAccess::decode(encoded.as_slice()).unwrap();
        assert_eq!(LocalNetworkAccess::try_from(decoded).unwrap(), original);
    }

    #[test]
    fn excluded_apps_optional_wire_defaults_and_exact_expected_are_presence_aware() {
        for value in [None, Some(false), Some(true)] {
            let mut wire = proto::LocalNetworkAccess::from(&policy());
            wire.skip_local_rules_for_excluded_apps = value;
            let decoded =
                proto::LocalNetworkAccess::decode(wire.encode_to_vec().as_slice()).unwrap();
            assert_eq!(decoded.skip_local_rules_for_excluded_apps, value);
            let mut expected = policy();
            expected.skip_local_rules_for_excluded_apps = value.unwrap_or(true);
            assert_eq!(read_local_policy(decoded.clone()).unwrap(), expected);
            assert_eq!(
                LocalNetworkAccess::try_from(decoded.clone()).unwrap(),
                expected
            );
            assert_eq!(local_policy_for_compare_set(decoded).unwrap(), expected);
            assert_eq!(
                proto::LocalNetworkAccess::from(&expected).skip_local_rules_for_excluded_apps,
                Some(value.unwrap_or(true))
            );
        }
        let mut legacy = proto::LocalNetworkAccess::from(&policy());
        legacy.skip_local_rules_for_excluded_apps = None;
        assert_ne!(local_policy_for_compare_set(legacy).unwrap(), policy());
        let legacy_empty = read_local_policy(proto::LocalNetworkAccess::default()).unwrap();
        assert_eq!(legacy_empty, LocalNetworkAccess::default());
        assert!(legacy_empty.skip_local_rules_for_excluded_apps);
    }

    #[test]
    fn policy_update_preserves_absent_and_explicit_empty_expected_values() {
        for expected in [
            None,
            Some(proto::LocalNetworkAccess::default()),
            Some((&policy()).into()),
        ] {
            let update = proto::LocalNetworkPolicyUpdate {
                policy: Some((&policy()).into()),
                expected,
            };
            let decoded =
                proto::LocalNetworkPolicyUpdate::decode(update.encode_to_vec().as_slice()).unwrap();
            assert_eq!(decoded, update);
            assert_eq!(
                LocalNetworkAccess::try_from(decoded.policy.unwrap()).unwrap(),
                policy()
            );
        }
    }

    #[test]
    fn settings_without_policy_default_and_reset_key_is_additive() {
        let mut settings = mullvad_types::settings::Settings::default();
        let mut wire = proto::Settings::from(&settings);
        wire.local_network_access = None;
        let parsed = mullvad_types::settings::Settings::try_from(wire).unwrap();
        assert_eq!(parsed.local_network_access, LocalNetworkAccess::default());
        settings.local_network_access = policy();
        let parsed =
            mullvad_types::settings::Settings::try_from(proto::Settings::from(&settings)).unwrap();
        assert_eq!(parsed.local_network_access, settings.local_network_access);
        let key = mullvad_types::settings::SettingsKey::LocalNetworkAccess;
        let wire_key = proto::SettingsKey::from(key.clone());
        assert_eq!(wire_key as i32, 13);
        assert_eq!(
            mullvad_types::settings::SettingsKey::try_from(wire_key).unwrap(),
            key
        );
    }

    #[test]
    fn split_dns_wire_absence_and_present_empty_mean_disabled_without_changing_local_fields() {
        let original = policy();
        for split_dns in [None, Some(proto::SplitDnsPolicy::default())] {
            let mut wire = proto::LocalNetworkAccess::from(&original);
            wire.split_dns = split_dns;
            let decoded =
                proto::LocalNetworkAccess::decode(wire.encode_to_vec().as_slice()).unwrap();
            assert_eq!(read_local_policy(decoded.clone()).unwrap(), original);
            assert_eq!(
                local_policy_for_compare_set(decoded.clone()).unwrap(),
                original
            );
            assert_eq!(LocalNetworkAccess::try_from(decoded).unwrap(), original);
        }
        let tagged = proto::LocalNetworkAccess {
            split_dns: Some(proto::SplitDnsPolicy {
                enabled: true,
                ..Default::default()
            }),
            ..Default::default()
        }
        .encode_to_vec();
        assert_eq!(tagged, [0x22, 2, 8, 1]); // Nested split DNS is field 4.
    }

    #[test]
    fn split_dns_wire_read_and_expected_are_lossless_but_replacements_normalize() {
        let mut stored = policy();
        stored.split_dns = SplitDnsPolicy {
            enabled: true,
            suffixes: vec![".HOME.".into(), "home".into(), "nas.home".into()],
            home_resolver: Some("192.168.240.10".parse().unwrap()),
            local_rule_id: Some(stored.rules[0].id),
            home_tunnel: None,
            path_mode: None,
        };
        let wire = proto::LocalNetworkAccess::from(&stored);
        let decoded = proto::LocalNetworkAccess::decode(wire.encode_to_vec().as_slice()).unwrap();
        assert_eq!(decoded, wire);
        assert_eq!(read_local_policy(decoded.clone()).unwrap(), stored);
        assert_eq!(
            local_policy_for_compare_set(decoded.clone()).unwrap(),
            stored
        );
        let accepted = LocalNetworkAccess::try_from(decoded).unwrap();
        assert_eq!(accepted.split_dns.suffixes, ["home.", "nas.home."]);
        assert_eq!(accepted.rules, stored.rules);
        assert!(!accepted.skip_local_rules_for_excluded_apps);
        assert_eq!(
            accepted.split_dns.home_resolver,
            stored.split_dns.home_resolver
        );
        assert_eq!(
            accepted.split_dns.local_rule_id,
            stored.split_dns.local_rule_id
        );

        stored.split_dns.suffixes = vec!["*.secret.home".into(), "*.secret.home".into()];
        let wire = proto::LocalNetworkAccess::from(&stored);
        assert_eq!(read_local_policy(wire.clone()).unwrap(), stored);
        assert_eq!(local_policy_for_compare_set(wire.clone()).unwrap(), stored);
        let error = LocalNetworkAccess::try_from(wire).unwrap_err();
        assert!(!format!("{error} {error:?}").contains("secret"));
        assert_eq!(stored.announced_routes(), policy().announced_routes());
    }

    #[test]
    fn home_dns_tunnel_wire_preserves_drafts_and_exact_compare_tokens() {
        let mut stored = policy();
        let resolver = Some("192.168.240.10".parse().unwrap());
        let local_id = stored.rules[0].id;
        let home_id = "00000000-0000-0000-0000-000000000046".parse().unwrap();
        stored.home_tunnels.push(HomeTunnel {
            id: home_id,
            enabled: false,
            route_through_mullvad: true,
            conditions: Default::default(),
            routed_prefixes: vec![],
            peer_allowed_ips: vec!["192.168.240.0/24".parse().unwrap()],
            addresses: vec!["10.0.0.2/32".parse().unwrap()],
            endpoint_host: "router.test".into(),
            endpoint_port: 51820,
            peer_public_key: [9; 32],
            persistent_keepalive: None,
            mtu: None,
            dns_servers: vec![],
            secret_ref: "00000000-0000-0000-0000-000000000047".parse().unwrap(),
            amnezia: None,
        });
        for (enabled, local_rule_id, profile_id) in [
            (false, None, None),
            (false, None, Some(home_id)),
            (false, Some(local_id), Some(home_id)),
            (true, Some(local_id), Some(home_id)),
            (true, None, Some(local_id)),
            (true, None, Some(home_id)),
        ] {
            stored.split_dns = SplitDnsPolicy {
                enabled,
                suffixes: vec![".HOME.".into()],
                home_resolver: resolver,
                local_rule_id,
                home_tunnel: Some(TunnelDnsAssociation { profile_id }),
                path_mode: None,
            };
            let wire = proto::LocalNetworkAccess::from(&stored);
            let bytes = wire.encode_to_vec();
            let decoded = proto::LocalNetworkAccess::decode(bytes.as_slice()).unwrap();
            assert_eq!(decoded, wire);
            assert_eq!(read_local_policy(decoded.clone()).unwrap(), stored);
            assert_eq!(
                local_policy_for_compare_set(decoded.clone()).unwrap(),
                stored
            );
            let replacement = LocalNetworkAccess::try_from(decoded);
            if local_rule_id.is_some() || (enabled && profile_id != Some(home_id)) {
                // The Local id is not a tunnel profile id, and both associations are invalid.
                assert!(replacement.is_err());
            } else {
                let accepted = replacement.unwrap();
                assert_eq!(accepted.split_dns.suffixes, ["home."]);
                assert!(accepted.split_dns.home_tunnel == stored.split_dns.home_tunnel);
            }
        }
        let mut wire = proto::LocalNetworkAccess::from(&stored);
        wire.split_dns
            .as_mut()
            .unwrap()
            .home_tunnel
            .as_mut()
            .unwrap()
            .profile_id = Some("unrepresentable-profile-id".into());
        let error = local_policy_for_compare_set(wire).unwrap_err();
        assert!(!format!("{error:?}").contains("unrepresentable-profile-id"));
    }

    #[test]
    fn split_dns_unrepresentable_wire_isolated_from_other_settings_and_never_defaulted() {
        for (resolver, rule_id) in [
            (Some("secret.invalid"), None),
            (None, Some("secret-invalid-id")),
            (Some(""), None),
            (None, Some("")),
        ] {
            let base = mullvad_types::settings::Settings::default();
            let mut local = proto::LocalNetworkAccess::from(&policy());
            local.split_dns = Some(proto::SplitDnsPolicy {
                home_resolver: resolver.map(str::to_owned),
                local_rule_id: rule_id.map(str::to_owned),
                ..Default::default()
            });
            let mut wire = proto::Settings::from(&base);
            wire.local_network_access = Some(local.clone());
            let read = crate::types::SettingsRead::try_from(wire).unwrap();
            assert!(read.local_network_access.policy.is_none());
            assert_eq!(read.local_network_access.raw(), Some(&local));
            assert_eq!(read.tunnel_options, base.tunnel_options);
            assert_eq!(read.api_access_methods, base.api_access_methods);
            assert!(!format!("{read:?}").contains("secret"));
            assert!(read.into_representable_settings().is_err());
            for error in [
                read_local_policy(local.clone()).unwrap_err(),
                LocalNetworkAccess::try_from(local).unwrap_err(),
            ] {
                assert!(!format!("{error} {error:?}").contains("secret"));
            }
        }
    }

    #[test]
    fn invalid_wire_inputs_never_echo_values_in_status_or_debug() {
        for field in 0..4 {
            let mut wire = proto::LocalNetworkAccess::from(&policy());
            match field {
                0 => wire.rules[0].id = "secret-id".into(),
                1 => wire.rules[0].cidrs = vec!["secret-prefix".into()],
                2 => wire.rules[0].cidrs = vec!["192.168.241.27/24".into()],
                _ => {
                    wire.rules[0].ssid_ids =
                        vec![b"secret-ssid-that-is-over-thirty-two-bytes".to_vec()]
                }
            }
            let error = LocalNetworkAccess::try_from(wire).unwrap_err();
            let diagnostic = format!("{error} {error:?}");
            let status: crate::Status = error.into();
            assert_eq!(status.code(), crate::Code::InvalidArgument);
            for secret in ["secret-id", "secret-prefix", "192.168.241", "secret-ssid"] {
                assert!(!diagnostic.contains(secret));
                assert!(!status.message().contains(secret));
            }
        }
    }

    #[test]
    fn wire_limits_reject_excess_before_deduplication() {
        let original = proto::LocalNetworkAccess::from(&policy());
        for field in 0..4 {
            let mut wire = original.clone();
            let rule = &mut wire.rules[0];
            match field {
                0 => rule.cidrs = vec![rule.cidrs[0].clone(); MAX_CIDRS_PER_RULE + 1],
                1 => rule.ssid_ids = vec![rule.ssid_ids[0].clone(); MAX_SSIDS_PER_RULE + 1],
                2 => rule.name = "x".repeat(MAX_RULE_NAME_CHARS + 1),
                _ => wire.rules = vec![rule.clone(); MAX_RULES + 1],
            }
            assert!(LocalNetworkAccess::try_from(wire).is_err());
        }
    }

    #[test]
    fn wire_rejects_duplicate_ids_and_empty_enabled_rules_and_deduplicates_entries() {
        let mut wire = proto::LocalNetworkAccess::from(&policy());
        wire.rules.push(wire.rules[0].clone());
        assert!(LocalNetworkAccess::try_from(wire).is_err());
        let mut wire = proto::LocalNetworkAccess::from(&policy());
        wire.rules[0].cidrs.clear();
        assert!(LocalNetworkAccess::try_from(wire.clone()).is_err());
        wire.rules[0].enabled = false;
        assert_eq!(
            LocalNetworkAccess::try_from(wire).unwrap().rules[0]
                .ssid_ids
                .len(),
            1
        );
        let mut wire = proto::LocalNetworkAccess::from(&policy());
        let rule = &mut wire.rules[0];
        rule.cidrs.push(rule.cidrs[0].clone());
        rule.ssid_ids.push(rule.ssid_ids[0].clone());
        assert_eq!(LocalNetworkAccess::try_from(wire).unwrap(), policy());
    }
}
