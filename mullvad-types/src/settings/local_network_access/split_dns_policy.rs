//! Persisted split-DNS draft, distinct from ordinary DNS preferences.

use std::{fmt, net::IpAddr};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::super::{LocalBypassRule, home_tunnel::HomeTunnel};
use super::{DomainError, SuffixMatcher};

#[derive(Clone, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct SplitDnsPolicy {
    pub enabled: bool,
    pub suffixes: Vec<String>,
    pub home_resolver: Option<IpAddr>,
    pub local_rule_id: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub home_tunnel: Option<TunnelDnsAssociation>,
    /// Old policies selected a single path by the presence of a tunnel association.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path_mode: Option<SplitDnsPathMode>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SplitDnsPathMode {
    Local,
    Tunnel,
    Automatic,
}

impl SplitDnsPathMode {
    pub fn uses_local(self) -> bool {
        matches!(self, Self::Local | Self::Automatic)
    }

    pub fn uses_tunnel(self) -> bool {
        matches!(self, Self::Tunnel | Self::Automatic)
    }
}

#[derive(Clone, Copy, Deserialize, Eq, PartialEq, Serialize)]
pub struct TunnelDnsAssociation {
    pub profile_id: Option<Uuid>,
}

impl fmt::Debug for SplitDnsPolicy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SplitDnsPolicy")
            .field("enabled", &self.enabled)
            .field("suffix_count", &self.suffixes.len())
            .field("has_resolver", &self.home_resolver.is_some())
            .field("has_association", &self.local_rule_id.is_some())
            .field("via_tunnel", &self.home_tunnel.is_some())
            .finish()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum SplitDnsPolicyError {
    #[error("invalid split DNS domain")]
    InvalidDomain,
    #[error("enabled split DNS has no domains")]
    MissingSuffix,
    #[error("enabled split DNS has no Home resolver")]
    MissingResolver,
    #[error("enabled split DNS has no association for its selected path")]
    MissingAssociation,
    #[error("split DNS contains an association outside its selected path")]
    ConflictingAssociations,
    #[error("split DNS references an absent rule or profile")]
    UnknownAssociation,
    #[error("the selected path does not cover the Home resolver")]
    ResolverNotCovered,
    #[error("the Home tunnel cannot address the resolver")]
    UnusableTunnelResolver,
}

pub fn resolve_effective_split_dns_mode(
    policy: &SplitDnsPolicy,
) -> Result<SplitDnsPathMode, SplitDnsPolicyError> {
    let mode = policy.path_mode.unwrap_or(if policy.home_tunnel.is_some() {
        SplitDnsPathMode::Tunnel
    } else {
        SplitDnsPathMode::Local
    });
    if (!mode.uses_local() && policy.local_rule_id.is_some())
        || (!mode.uses_tunnel() && policy.home_tunnel.is_some())
    {
        return Err(SplitDnsPolicyError::ConflictingAssociations);
    }
    Ok(mode)
}

impl SplitDnsPolicy {
    /// An invalid read cannot grant authority to either path.
    pub fn local_association(&self) -> Option<Uuid> {
        resolve_effective_split_dns_mode(self)
            .ok()
            .filter(|mode| mode.uses_local())
            .and(self.local_rule_id)
    }

    pub fn tunnel_association(&self) -> Option<TunnelDnsAssociation> {
        resolve_effective_split_dns_mode(self)
            .ok()
            .filter(|mode| mode.uses_tunnel())
            .and(self.home_tunnel)
    }

    pub fn validate(
        &self,
        rules: &[LocalBypassRule],
        tunnels: &[HomeTunnel],
    ) -> Result<(), SplitDnsPolicyError> {
        // Disabled drafts may be incomplete. Provided names still use the one
        // strict normalization contract; loading never replaces invalid strings.
        SuffixMatcher::compile(self.suffixes.iter().map(String::as_str))
            .map_err(|_| SplitDnsPolicyError::InvalidDomain)?;
        let mode = resolve_effective_split_dns_mode(self)?;
        if !self.enabled {
            return Ok(());
        }
        if self.suffixes.is_empty() {
            return Err(SplitDnsPolicyError::MissingSuffix);
        }
        let resolver = self
            .home_resolver
            .ok_or(SplitDnsPolicyError::MissingResolver)?;
        if mode.uses_local() {
            let id = self
                .local_rule_id
                .ok_or(SplitDnsPolicyError::MissingAssociation)?;
            let rule = rules
                .iter()
                .find(|rule| rule.id == id)
                .ok_or(SplitDnsPolicyError::UnknownAssociation)?;
            if !rule.cidrs.iter().any(|cidr| cidr.contains(resolver)) {
                return Err(SplitDnsPolicyError::ResolverNotCovered);
            }
        }
        if mode.uses_tunnel() {
            self.validate_tunnel_resolver(tunnels, resolver)?;
        }
        // Rule/master enablement, network identity, permissions and current
        // target/interface collisions are availability/authority checks. Saving
        // a policy never switches a Local rule on or broadens its prefixes.
        Ok(())
    }

    fn validate_tunnel_resolver(
        &self,
        tunnels: &[HomeTunnel],
        resolver: IpAddr,
    ) -> Result<(), SplitDnsPolicyError> {
        let id = self
            .home_tunnel
            .and_then(|association| association.profile_id)
            .ok_or(SplitDnsPolicyError::MissingAssociation)?;
        let tunnel = tunnels
            .iter()
            .find(|tunnel| tunnel.id == id)
            .ok_or(SplitDnsPolicyError::UnknownAssociation)?;
        // DNS is sent on the private plaintext side, not through the app route classifier.
        if !tunnel
            .peer_allowed_ips
            .iter()
            .any(|cidr| cidr.contains(resolver))
        {
            return Err(SplitDnsPolicyError::ResolverNotCovered);
        }
        let addresses = &tunnel.addresses;
        if resolver.is_unspecified()
            || resolver.is_loopback()
            || resolver.is_multicast()
            || resolver == IpAddr::V4(std::net::Ipv4Addr::BROADCAST)
            || addresses.iter().any(|addr| addr.ip() == resolver)
            || !addresses
                .iter()
                .any(|addr| addr.ip().is_ipv4() == resolver.is_ipv4())
        {
            return Err(SplitDnsPolicyError::UnusableTunnelResolver);
        }
        Ok(())
    }

    /// Called only for an accepted replacement. Expected tokens and stored
    /// invalid reads retain their exact strings, order and incomplete fields.
    pub fn normalize_suffixes(&mut self) -> Result<(), DomainError> {
        self.suffixes =
            SuffixMatcher::compile(self.suffixes.iter().map(String::as_str))?.canonical_entries();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule() -> LocalBypassRule {
        LocalBypassRule {
            id: Uuid::from_u128(11),
            name: "synthetic home".into(),
            enabled: false,
            cidrs: vec!["10.77.10.0/24".parse().unwrap()],
            ssid_ids: vec![],
        }
    }

    fn policy(rule: &LocalBypassRule) -> SplitDnsPolicy {
        SplitDnsPolicy {
            enabled: true,
            suffixes: vec![".HOME.".into()],
            home_resolver: Some("10.77.10.53".parse().unwrap()),
            local_rule_id: Some(rule.id),
            home_tunnel: None,
            path_mode: None,
        }
    }

    #[test]
    fn split_dns_absence_is_disabled_and_incomplete_disabled_drafts_round_trip() {
        let absent: SplitDnsPolicy = serde_json::from_str("{}").unwrap();
        assert_eq!(absent, SplitDnsPolicy::default());
        assert_eq!(absent.validate(&[], &[]), Ok(()));
        let legacy = r#"{"enabled":true,"suffixes":[".HOME."],"home_resolver":"10.77.10.53","local_rule_id":"00000000-0000-0000-0000-00000000000b"}"#;
        let local = rule();
        let read: SplitDnsPolicy = serde_json::from_str(legacy).unwrap();
        assert_eq!(read, policy(&local));
        assert_eq!(read.local_association(), Some(local.id));
        assert_eq!(read.validate(&[local], &[]), Ok(()));
        assert_eq!(serde_json::to_string(&read).unwrap(), legacy);
        let draft = SplitDnsPolicy {
            suffixes: vec!["home".into()],
            home_tunnel: Some(TunnelDnsAssociation { profile_id: None }),
            ..SplitDnsPolicy::default()
        };
        assert_eq!(draft.validate(&[], &[]), Ok(()));
        assert_ne!(draft, SplitDnsPolicy::default());
        assert_eq!(
            serde_json::from_str::<SplitDnsPolicy>(&serde_json::to_string(&draft).unwrap())
                .unwrap(),
            draft
        );
    }

    #[test]
    fn split_dns_enabling_requires_complete_covered_association_without_enabling_local() {
        let rule = rule();
        let complete = policy(&rule);
        assert_eq!(complete.validate(std::slice::from_ref(&rule), &[]), Ok(()));
        assert!(!rule.enabled);
        let mut missing = complete.clone();
        missing.suffixes.clear();
        assert_eq!(
            missing.validate(std::slice::from_ref(&rule), &[]),
            Err(SplitDnsPolicyError::MissingSuffix)
        );
        missing = complete.clone();
        missing.home_resolver = None;
        assert_eq!(
            missing.validate(std::slice::from_ref(&rule), &[]),
            Err(SplitDnsPolicyError::MissingResolver)
        );
        missing = complete.clone();
        missing.local_rule_id = None;
        assert_eq!(
            missing.validate(std::slice::from_ref(&rule), &[]),
            Err(SplitDnsPolicyError::MissingAssociation)
        );
        assert_eq!(
            complete.validate(&[], &[]),
            Err(SplitDnsPolicyError::UnknownAssociation)
        );
        missing = complete;
        missing.home_resolver = Some("1.1.1.1".parse().unwrap());
        assert_eq!(
            missing.validate(std::slice::from_ref(&rule), &[]),
            Err(SplitDnsPolicyError::ResolverNotCovered)
        );
    }

    #[test]
    fn home_dns_tunnel_association_requires_peer_coverage_and_a_source_in_each_resolver_family() {
        let local = rule();
        let id = Uuid::from_u128(20);
        let mut profile = HomeTunnel {
            id,
            enabled: false,
            route_through_mullvad: false,
            conditions: Default::default(),
            routed_prefixes: vec![],
            peer_allowed_ips: vec![
                "10.77.10.0/24".parse().unwrap(),
                "fd77::/64".parse().unwrap(),
            ],
            addresses: vec![
                "10.77.10.3/32".parse().unwrap(),
                "fd77::3/128".parse().unwrap(),
            ],
            endpoint_host: "router.test".into(),
            endpoint_port: 51820,
            peer_public_key: [0; 32],
            persistent_keepalive: None,
            mtu: None,
            dns_servers: vec![],
            secret_ref: Uuid::from_u128(21),
            amnezia: None,
        };
        let mut dns = policy(&local);
        let rules = &[local];
        dns.home_tunnel = Some(TunnelDnsAssociation {
            profile_id: Some(id),
        });
        assert_eq!(dns.local_association(), None);
        assert_eq!(
            dns.validate(rules, std::slice::from_ref(&profile)),
            Err(SplitDnsPolicyError::ConflictingAssociations)
        );
        assert_eq!(
            SplitDnsPolicy {
                enabled: false,
                ..dns.clone()
            }
            .validate(rules, std::slice::from_ref(&profile)),
            Err(SplitDnsPolicyError::ConflictingAssociations)
        );
        for mode in [SplitDnsPathMode::Local, SplitDnsPathMode::Tunnel] {
            dns.path_mode = Some(mode);
            assert_eq!(
                resolve_effective_split_dns_mode(&dns),
                Err(SplitDnsPolicyError::ConflictingAssociations)
            );
            assert_eq!(dns.local_association(), None);
            assert_eq!(dns.tunnel_association().map(|a| a.profile_id), None);
        }
        dns.path_mode = Some(SplitDnsPathMode::Automatic);
        assert_eq!(dns.local_association(), Some(rules[0].id));
        assert_eq!(dns.tunnel_association().unwrap().profile_id, Some(id));
        assert_eq!(dns.validate(rules, std::slice::from_ref(&profile)), Ok(()));
        assert_eq!(
            serde_json::from_str::<SplitDnsPolicy>(&serde_json::to_string(&dns).unwrap()).unwrap(),
            dns
        );
        dns.home_resolver = Some("fd77::53".parse().unwrap());
        assert_eq!(
            dns.validate(rules, std::slice::from_ref(&profile)),
            Err(SplitDnsPolicyError::ResolverNotCovered)
        );
        dns.home_resolver = Some("10.77.10.53".parse().unwrap());
        assert_eq!(
            dns.validate(rules, &[]),
            Err(SplitDnsPolicyError::UnknownAssociation)
        );
        dns.local_rule_id = None;
        assert_eq!(
            dns.validate(rules, std::slice::from_ref(&profile)),
            Err(SplitDnsPolicyError::MissingAssociation)
        );
        dns.path_mode = None;
        assert_eq!(
            resolve_effective_split_dns_mode(&dns),
            Ok(SplitDnsPathMode::Tunnel)
        );
        assert_eq!(
            dns.validate(rules, &[]),
            Err(SplitDnsPolicyError::UnknownAssociation)
        );
        dns.home_tunnel = Some(TunnelDnsAssociation {
            profile_id: Some(rules[0].id),
        });
        assert_eq!(
            dns.validate(rules, std::slice::from_ref(&profile)),
            Err(SplitDnsPolicyError::UnknownAssociation)
        );
        dns.home_tunnel = Some(TunnelDnsAssociation { profile_id: None });
        assert_eq!(
            dns.validate(rules, std::slice::from_ref(&profile)),
            Err(SplitDnsPolicyError::MissingAssociation)
        );
        dns.home_tunnel = Some(TunnelDnsAssociation {
            profile_id: Some(id),
        });
        for (resolver, result) in [
            ("10.77.10.53", Ok(())),
            ("fd77::53", Ok(())),
            (
                "10.77.10.3",
                Err(SplitDnsPolicyError::UnusableTunnelResolver),
            ),
            ("fd88::53", Err(SplitDnsPolicyError::ResolverNotCovered)),
        ] {
            dns.home_resolver = Some(resolver.parse().unwrap());
            assert_eq!(dns.validate(rules, std::slice::from_ref(&profile)), result);
        }
        dns.home_resolver = Some("fd77::53".parse().unwrap());
        profile.addresses.pop();
        assert_eq!(
            dns.validate(rules, &[profile]),
            Err(SplitDnsPolicyError::UnusableTunnelResolver)
        );
        assert_eq!(
            serde_json::from_str::<SplitDnsPolicy>(&serde_json::to_string(&dns).unwrap()).unwrap(),
            dns
        );
        assert!(!format!("{dns:?}").contains(&id.to_string()));
    }

    #[test]
    fn split_dns_invalid_representable_read_retains_exact_fields_for_repair() {
        let rule = rule();
        let mut invalid = policy(&rule);
        invalid.suffixes = vec!["*.home".into(), "*.home".into()];
        let bytes = serde_json::to_string(&invalid).unwrap();
        let mut read: SplitDnsPolicy = serde_json::from_str(&bytes).unwrap();
        assert_eq!(read, invalid);
        assert_eq!(
            read.validate(std::slice::from_ref(&rule), &[]),
            Err(SplitDnsPolicyError::InvalidDomain)
        );
        assert!(read.normalize_suffixes().is_err());
        assert_eq!(read, invalid);
        assert_eq!(serde_json::to_string(&read).unwrap(), bytes);
    }

    #[test]
    fn split_dns_replacement_normalization_deduplicates_without_losing_resolver_or_association() {
        let rule = rule();
        let mut configured = policy(&rule);
        configured.suffixes.extend([
            "home".into(),
            "nas.home".into(),
            "b\u{fc}cher.example".into(),
            "XN--BCHER-KVA.EXAMPLE.".into(),
        ]);
        configured.normalize_suffixes().unwrap();
        assert_eq!(
            configured.suffixes,
            ["home.", "nas.home.", "xn--bcher-kva.example."]
        );
        assert_eq!(configured.home_resolver, policy(&rule).home_resolver);
        assert_eq!(configured.local_rule_id, Some(rule.id));
        let diagnostic = format!("{configured:?}");
        assert!(
            !diagnostic.contains("10.77")
                && !diagnostic.contains("home.")
                && !diagnostic.contains("bcher")
                && !diagnostic.contains(&rule.id.to_string())
        );
    }
}
