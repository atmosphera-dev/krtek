//! Persisted local-network rules. Observed networks and permission state are not
//! part of the policy, so losing an observation cannot erase a Wi-Fi condition.

use ipnetwork::IpNetwork;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::{collections::HashSet, fmt, net::IpAddr, str::FromStr};
use uuid::Uuid;

pub mod eligibility;
pub mod home_tunnel;
pub mod split_dns;
pub mod status;

const LOCAL_SCOPES: [&str; 6] = [
    "10.0.0.0/8",
    "172.16.0.0/12",
    "192.168.0.0/16",
    "169.254.0.0/16",
    "fc00::/7",
    "fe80::/10",
];

pub const MAX_RULES: usize = 64;
pub const MAX_CIDRS_PER_RULE: usize = 32;
pub const MAX_SSIDS_PER_RULE: usize = 16;
pub const MAX_RULE_NAME_CHARS: usize = 64;

#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum CidrError {
    #[error("malformed local prefix")]
    Malformed,
    #[error("host bits are set; use canonical prefix {suggested}")]
    Noncanonical { suggested: IpNetwork },
    #[error("prefix is not entirely private or link-local unicast")]
    OutsideLocalScope,
}

/// A canonical prefix entirely contained within one private or link-local scope.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct LocalCidr(IpNetwork);

impl LocalCidr {
    pub fn network(self) -> IpNetwork {
        self.0
    }

    pub fn contains(self, destination: IpAddr) -> bool {
        self.0.contains(destination)
    }
}

impl FromStr for LocalCidr {
    type Err = CidrError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let (address, prefix) = text.split_once('/').ok_or(CidrError::Malformed)?;
        // Accept numeric CIDR notation only, never names or dotted netmasks.
        let address: IpAddr = address.parse().map_err(|_| CidrError::Malformed)?;
        if prefix.is_empty() || !prefix.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(CidrError::Malformed);
        }
        let prefix = prefix.parse().map_err(|_| CidrError::Malformed)?;
        let candidate = IpNetwork::new(address, prefix).map_err(|_| CidrError::Malformed)?;
        if candidate.ip() != candidate.network() {
            return Err(CidrError::Noncanonical {
                suggested: IpNetwork::new(candidate.network(), prefix)
                    .map_err(|_| CidrError::Malformed)?,
            });
        }
        let local = LOCAL_SCOPES.iter().any(|scope| {
            let scope: IpNetwork = scope.parse().expect("constant local scope");
            candidate.is_ipv4() == scope.is_ipv4()
                && candidate.prefix() >= scope.prefix()
                && scope.contains(candidate.ip())
        });
        if !local {
            return Err(CidrError::OutsideLocalScope);
        }
        Ok(Self(candidate))
    }
}

impl fmt::Display for LocalCidr {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

impl Serialize for LocalCidr {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for LocalCidr {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer)?
            .parse()
            .map_err(serde::de::Error::custom)
    }
}

/// An exact IEEE 802.11 SSID byte identity, not normalized display text.
#[derive(Clone, Eq, Hash, PartialEq)]
pub struct SsidIdentity(Vec<u8>);

impl SsidIdentity {
    pub fn from_bytes(bytes: Vec<u8>) -> Option<Self> {
        (1..=32).contains(&bytes.len()).then_some(Self(bytes))
    }

    pub fn bytes(&self) -> &[u8] {
        &self.0
    }

    pub fn encoded_bytes(&self) -> String {
        self.0.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    pub fn from_encoded_bytes(text: &str) -> Option<Self> {
        if !(2..=64).contains(&text.len()) || !text.len().is_multiple_of(2) {
            return None;
        }
        let bytes = text
            .as_bytes()
            .chunks_exact(2)
            .map(|pair| {
                let high = char::from(pair[0]).to_digit(16)?;
                let low = char::from(pair[1]).to_digit(16)?;
                Some((high * 16 + low) as u8)
            })
            .collect::<Option<Vec<_>>>()?;
        Self::from_bytes(bytes)
    }
}

impl fmt::Debug for SsidIdentity {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("SsidIdentity(redacted)")
    }
}

impl Serialize for SsidIdentity {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.encoded_bytes())
    }
}

impl<'de> Deserialize<'de> for SsidIdentity {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::from_encoded_bytes(&String::deserialize(deserializer)?)
            .ok_or_else(|| serde::de::Error::custom("invalid SSID byte identity"))
    }
}

#[derive(Clone, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct LocalNetworkAccess {
    pub enabled: bool,
    pub rules: Vec<LocalBypassRule>,
    /// Only Partial capture may include apps excluded from Mullvad.
    #[serde(default = "default_skip_local_rules_for_excluded_apps")]
    pub skip_local_rules_for_excluded_apps: bool,
    pub split_dns: split_dns::SplitDnsPolicy,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub home_tunnels: Vec<home_tunnel::HomeTunnel>,
}

fn default_skip_local_rules_for_excluded_apps() -> bool {
    true
}

impl Default for LocalNetworkAccess {
    fn default() -> Self {
        Self {
            enabled: false,
            rules: vec![],
            skip_local_rules_for_excluded_apps: default_skip_local_rules_for_excluded_apps(),
            split_dns: split_dns::SplitDnsPolicy::default(),
            home_tunnels: vec![],
        }
    }
}

#[derive(Clone, Deserialize, Eq, PartialEq, Serialize)]
pub struct LocalBypassRule {
    pub id: Uuid,
    pub name: String,
    pub enabled: bool,
    pub cidrs: Vec<LocalCidr>,
    #[serde(default)]
    pub ssid_ids: Vec<SsidIdentity>,
}

impl LocalBypassRule {
    fn concerns(&self, destination: IpAddr) -> bool {
        self.enabled && self.cidrs.iter().any(|cidr| cidr.contains(destination))
    }
}

// Debug summaries intentionally contain no user names, SSIDs or addresses.
impl fmt::Debug for LocalNetworkAccess {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("LocalNetworkAccess")
            .field("enabled", &self.enabled)
            .field("rule_count", &self.rules.len())
            .finish()
    }
}

impl fmt::Debug for LocalBypassRule {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("LocalBypassRule")
            .field("id", &self.id)
            .field("enabled", &self.enabled)
            .field("cidr_count", &self.cidrs.len())
            .field("ssid_count", &self.ssid_ids.len())
            .finish()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum PolicyError {
    #[error("local policy changed concurrently")]
    Conflict,
    #[error("duplicate local rule identifier")]
    DuplicateRuleId,
    #[error("enabled local rule has no prefixes")]
    EmptyEnabledRule,
    #[error("too many local rules")]
    TooManyRules,
    #[error("too many local prefixes in a rule")]
    TooManyCidrs,
    #[error("too many Wi-Fi identities in a rule")]
    TooManySsids,
    #[error("local rule name is too long")]
    NameTooLong,
    #[error(transparent)]
    SplitDns(#[from] split_dns::SplitDnsPolicyError),
    #[error(transparent)]
    HomeTunnel(#[from] home_tunnel::PolicyError),
}

impl LocalBypassRule {
    /// Remove what is there twice, in the same order.
    fn deduplicate(&mut self) {
        let mut cidrs = HashSet::new();
        self.cidrs.retain(|cidr| cidrs.insert(*cidr));
        let mut ssids = HashSet::new();
        self.ssid_ids.retain(|ssid| ssids.insert(ssid.clone()));
    }
}

impl LocalNetworkAccess {
    /// Validate updates before deduplication, including disabled rules. Loading
    /// existing settings uses the normal upstream deserialization path instead.
    pub fn validate(&self) -> Result<(), PolicyError> {
        self.validate_local_rules()?;
        self.split_dns.validate(&self.rules, &self.home_tunnels)?;
        home_tunnel::validate(&self.home_tunnels, &self.rules)?;
        Ok(())
    }

    /// Validate a policy that would replace `saved`. What is damaged there already, and is the same
    /// here or only off now, is no fault: one damaged entry must not block every other change. Any
    /// other damaged entry is refused, also a copy of one.
    pub fn validate_replacement(&self, saved: &Self) -> Result<(), PolicyError> {
        let mut damaged: Vec<_> = (0..saved.rules.len())
            .filter(|index| saved.rule_fault(*index).is_some())
            .map(|index| &saved.rules[index])
            .collect();
        for (index, rule) in self.rules.iter().enumerate() {
            let Some(fault) = self.rule_fault(index) else {
                continue;
            };
            let is_old = |old: &&LocalBypassRule| {
                let off = LocalBypassRule {
                    enabled: false,
                    ..(*old).clone()
                };
                *old == rule || off == *rule
            };
            // Each excuses only one.
            let old = damaged.iter().position(is_old).ok_or(fault)?;
            damaged.swap_remove(old);
        }
        if let Err(fault) = self.split_dns.validate(&self.rules, &self.home_tunnels)
            && !self.keeps_damaged_split_dns(saved)
        {
            return Err(fault.into());
        }
        home_tunnel::validate_replacement(
            (&self.home_tunnels, &self.rules),
            (&saved.home_tunnels, &saved.rules),
        )?;
        Ok(())
    }

    fn keeps_damaged_split_dns(&self, saved: &Self) -> bool {
        let off = split_dns::SplitDnsPolicy {
            enabled: false,
            ..saved.split_dns.clone()
        };
        let was_damaged = saved
            .split_dns
            .validate(&saved.rules, &saved.home_tunnels)
            .is_err();
        was_damaged && (self.split_dns == saved.split_dns || self.split_dns == off)
    }

    /// Every rule is without a fault. Says nothing about split DNS or the tunnel.
    pub fn validate_local_rules(&self) -> Result<(), PolicyError> {
        let fault = (0..self.rules.len()).find_map(|index| self.rule_fault(index));
        fault.map_or(Ok(()), Err)
    }

    /// What is wrong with one rule, for example after the settings file was edited by hand. Such a
    /// rule permits nothing. If it is on, its ranges are still private, so they are blocked. The
    /// other rules are not concerned.
    pub fn rule_fault(&self, index: usize) -> Option<PolicyError> {
        let rule = self.rules.get(index)?;
        let has_same_id = |other: &LocalBypassRule| other.id == rule.id;
        if index >= MAX_RULES {
            Some(PolicyError::TooManyRules)
        } else if self.rules[..index].iter().any(has_same_id) {
            Some(PolicyError::DuplicateRuleId)
        } else if rule.name.chars().count() > MAX_RULE_NAME_CHARS {
            Some(PolicyError::NameTooLong)
        } else if rule.cidrs.len() > MAX_CIDRS_PER_RULE {
            Some(PolicyError::TooManyCidrs)
        } else if rule.ssid_ids.len() > MAX_SSIDS_PER_RULE {
            Some(PolicyError::TooManySsids)
        } else if rule.enabled && rule.cidrs.is_empty() {
            Some(PolicyError::EmptyEnabledRule)
        } else {
            None
        }
    }

    /// What is wrong with the tunnel, or with several. It doesn't run then, and its ranges stay
    /// blocked.
    pub fn tunnel_fault(&self) -> Option<home_tunnel::PolicyError> {
        home_tunnel::validate(&self.home_tunnels, &self.rules).err()
    }

    /// Remove repeated entries without changing rule order or exact identities. A damaged rule stays
    /// as it is: without its repeated ranges it could be under the limit, and permit something that
    /// nobody has looked at.
    pub fn deduplicate(&mut self) {
        let is_valid: Vec<_> = (0..self.rules.len())
            .map(|index| self.rule_fault(index).is_none())
            .collect();
        let rules = self.rules.iter_mut().zip(is_valid);
        for (rule, _) in rules.filter(|(_, is_valid)| *is_valid) {
            rule.deduplicate();
        }
    }

    /// Turn off each rule that only a fault has kept from permitting something in `saved`, if it has
    /// none any more although nobody has edited it: another rule was deleted, or somebody has removed
    /// what was there twice. Turning it on is up to the user.
    pub fn turn_off_what_a_fault_has_held(&mut self, saved: &Self) {
        let content = |rule: &LocalBypassRule| {
            let mut rule = rule.clone();
            rule.deduplicate();
            rule
        };
        let split = |policy: &Self| -> (Vec<_>, Vec<_>) {
            let rules = policy.rules.iter().enumerate();
            let (damaged, valid): (Vec<_>, Vec<_>) = rules
                .filter(|(_, rule)| rule.enabled)
                .partition(|(index, _)| policy.rule_fault(*index).is_some());
            let contents = |rules: Vec<(usize, &LocalBypassRule)>| {
                let rules = rules.into_iter();
                rules.map(|(_, rule)| content(rule)).collect()
            };
            (contents(damaged), contents(valid))
        };
        let (mut held, mut in_use) = split(saved);
        // These are still held, or were in use before. Two rules can be the same.
        for rule in split(self).0 {
            held.iter()
                .position(|held| *held == rule)
                .map(|index| held.swap_remove(index));
        }
        for index in 0..self.rules.len() {
            if !self.rules[index].enabled || self.rule_fault(index).is_some() {
                continue;
            }
            let rule = content(&self.rules[index]);
            if let Some(before) = in_use.iter().position(|before| *before == rule) {
                in_use.swap_remove(before);
            } else if held.contains(&rule) {
                self.rules[index].enabled = false;
            }
        }
    }

    /// Normalize only accepted replacements, never read snapshots or CAS tokens.
    pub fn normalize(&mut self) -> Result<(), PolicyError> {
        self.validate()?;
        self.normalize_validated()
    }

    /// [`Self::normalize`] for a policy that would replace `saved`.
    pub fn normalize_replacement(&mut self, saved: &Self) -> Result<(), PolicyError> {
        self.validate_replacement(saved)?;
        if self.keeps_damaged_split_dns(saved) {
            self.deduplicate();
            return Ok(());
        }
        self.normalize_validated()
    }

    fn normalize_validated(&mut self) -> Result<(), PolicyError> {
        self.split_dns
            .normalize_suffixes()
            .map_err(|_| PolicyError::SplitDns(split_dns::SplitDnsPolicyError::InvalidDomain))?;
        self.deduplicate();
        Ok(())
    }

    /// Those that are on and concern this address. A damaged one only blocks it.
    pub fn matching_rules(&self, destination: IpAddr) -> impl Iterator<Item = &LocalBypassRule> {
        let rules = self.rules.iter();
        rules.filter(move |rule| self.enabled && rule.concerns(destination))
    }

    /// Those of them that can permit something.
    pub fn permitting_rules(&self, destination: IpAddr) -> impl Iterator<Item = &LocalBypassRule> {
        let usable = |(index, _): &(usize, _)| self.rule_fault(*index).is_none();
        let rules = self.rules.iter().enumerate().filter(usable);
        let rules = rules.map(|(_, rule)| rule);
        rules.filter(move |rule| self.enabled && rule.concerns(destination))
    }

    /// Capture destinations, not delivery grants. Conditions never affect routes.
    /// Keep overlapping prefixes intact: widening or merging changes policy.
    pub fn announced_routes(&self) -> Vec<LocalCidr> {
        if !self.enabled {
            return vec![];
        }
        let mut routes: Vec<_> = self
            .rules
            .iter()
            .filter(|rule| rule.enabled)
            .flat_map(|rule| rule.cidrs.iter().copied())
            .collect();
        routes.sort_unstable_by_key(|cidr| (cidr.network().network(), cidr.network().prefix()));
        routes.dedup();
        routes
    }

    /// Selected Home ranges reserve coverage, independently of carrier
    /// availability or the Local master switch. Never project a default route
    /// from older or damaged settings. One that isn't normalized means its range.
    pub fn selected_home_routes(&self) -> impl Iterator<Item = IpNetwork> + '_ {
        self.home_tunnels
            .iter()
            .flat_map(|tunnel| tunnel.routed_prefixes.iter().copied())
            .filter(|route| route.prefix() != 0)
            .map(canonical)
    }
}

/// The range that an address with a prefix is in.
fn canonical(route: IpNetwork) -> IpNetwork {
    IpNetwork::new(route.network(), route.prefix()).expect("the same prefix")
}

/// Physical link prefixes define broadcasts, not the policy's authorization CIDRs.
/// Point-to-point /31 and host /32 prefixes have no directed broadcast.
pub fn is_directed_broadcast(destination: IpAddr, physical_links: &[IpNetwork]) -> bool {
    destination.is_ipv4()
        && physical_links
            .iter()
            .any(|link| link.is_ipv4() && link.prefix() < 31 && link.broadcast() == destination)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy() -> LocalNetworkAccess {
        LocalNetworkAccess {
            enabled: true,
            skip_local_rules_for_excluded_apps: true,
            split_dns: Default::default(),
            home_tunnels: vec![],
            rules: vec![LocalBypassRule {
                id: Uuid::nil(),
                name: "test-rule".into(),
                enabled: true,
                cidrs: vec!["192.168.240.0/28".parse().unwrap()],
                ssid_ids: vec![SsidIdentity::from_bytes(b"test-wifi".to_vec()).unwrap()],
            }],
        }
    }

    #[test]
    fn matching_rules_require_both_switches_and_exact_destination_membership() {
        let mut policy = policy();
        let destination = "192.168.240.10".parse().unwrap();
        assert_eq!(policy.matching_rules(destination).count(), 1);
        assert_eq!(
            policy
                .matching_rules("192.168.240.16".parse().unwrap())
                .count(),
            0
        );
        assert_eq!(
            policy.matching_rules("fe80::10".parse().unwrap()).count(),
            0
        );
        policy.rules[0].enabled = false;
        assert_eq!(policy.matching_rules(destination).count(), 0);
        policy.rules[0].enabled = true;
        policy.enabled = false;
        assert_eq!(policy.matching_rules(destination).count(), 0);
    }

    #[test]
    fn announcements_preserve_exact_ipv4_ipv6_mixed_and_overlapping_prefixes() {
        for prefixes in [
            vec!["10.0.2.2/32"],
            vec!["fd42::/64", "fe80::10/128"],
            vec!["10.0.0.0/8", "10.0.2.2/32", "fd42::/64"],
        ] {
            let mut policy = policy();
            policy.rules[0].cidrs = prefixes.iter().map(|text| text.parse().unwrap()).collect();
            let routes = policy.announced_routes();
            assert_eq!(routes, policy.rules[0].cidrs);
            assert!(routes.iter().all(|cidr| cidr.network().prefix() != 0));
        }
    }

    #[test]
    fn announcements_ignore_names_order_duplicates_and_wifi_conditions() {
        let mut policy = policy();
        policy.rules[0].cidrs = vec!["fd42::/64".parse().unwrap(), "10.0.2.2/32".parse().unwrap()];
        let mut other = policy.rules[0].clone();
        other.id = Uuid::from_u128(1);
        policy.rules.push(other);
        let routes = policy.announced_routes();
        assert_eq!(
            routes,
            vec!["10.0.2.2/32".parse().unwrap(), "fd42::/64".parse().unwrap()]
        );
        policy.rules.reverse();
        for rule in &mut policy.rules {
            rule.name = "renamed".into();
            rule.cidrs.reverse();
            rule.cidrs.push(rule.cidrs[0]);
            rule.ssid_ids.clear();
        }
        assert_eq!(policy.announced_routes(), routes);
    }

    #[test]
    fn announcements_track_enabled_destination_edits_additions_and_deletions() {
        let mut policy = policy();
        let original = policy.announced_routes();
        policy.rules[0].enabled = false;
        assert!(policy.announced_routes().is_empty());
        policy.rules[0].enabled = true;
        assert_eq!(policy.announced_routes(), original);
        policy.rules[0].cidrs[0] = "10.0.2.2/32".parse().unwrap();
        let edited = policy.announced_routes();
        assert_ne!(edited, original);
        let mut extra = policy.rules[0].clone();
        extra.id = Uuid::from_u128(1);
        extra.cidrs = vec!["fd42::/64".parse().unwrap()];
        policy.rules.push(extra);
        assert_eq!(policy.announced_routes().len(), 2);
        policy.rules.pop();
        assert_eq!(policy.announced_routes(), edited);
        policy.rules.clear();
        assert!(policy.announced_routes().is_empty());
    }

    #[test]
    fn nothing_is_announced_while_the_rules_are_off() {
        let mut policy = policy();
        policy.enabled = false;
        assert!(policy.announced_routes().is_empty());
    }

    /// Every way in which one rule can be damaged by hand.
    fn damaged_rules() -> Vec<(PolicyError, LocalBypassRule)> {
        let rule = |change: fn(&mut LocalBypassRule)| {
            let mut rule = policy().rules.remove(0);
            rule.id = Uuid::from_u128(7);
            rule.cidrs = vec!["10.7.0.0/16".parse().unwrap()];
            change(&mut rule);
            rule
        };
        vec![
            (
                PolicyError::DuplicateRuleId,
                rule(|rule| rule.id = Uuid::nil()),
            ),
            (
                PolicyError::NameTooLong,
                rule(|rule| rule.name = "n".repeat(MAX_RULE_NAME_CHARS + 1)),
            ),
            (
                PolicyError::TooManyCidrs,
                rule(|rule| rule.cidrs = vec![rule.cidrs[0]; MAX_CIDRS_PER_RULE + 1]),
            ),
            (
                PolicyError::TooManySsids,
                rule(|rule| {
                    rule.ssid_ids = vec![rule.ssid_ids[0].clone(); MAX_SSIDS_PER_RULE + 1];
                }),
            ),
            (
                PolicyError::EmptyEnabledRule,
                rule(|rule| rule.cidrs.clear()),
            ),
        ]
    }

    #[test]
    fn a_damaged_rule_permits_nothing_and_its_ranges_stay_private() {
        for (fault, damaged) in damaged_rules() {
            let mut policy = policy();
            policy.rules.push(damaged);
            assert_eq!(policy.rule_fault(1), Some(fault));
            assert_eq!(policy.validate_local_rules(), Err(fault));

            let address = "10.7.1.1".parse().unwrap();
            let is_private = fault != PolicyError::EmptyEnabledRule;
            let announced = policy.announced_routes();
            let covers = |cidr: &LocalCidr| cidr.contains(address);
            assert_eq!(announced.iter().any(covers), is_private, "{fault}");
            assert_eq!(policy.permitting_rules(address).count(), 0, "{fault}");
            // The other rule goes on.
            assert_eq!(policy.rule_fault(0), None);
            let address = "192.168.240.10".parse().unwrap();
            assert_eq!(policy.permitting_rules(address).count(), 1, "{fault}");
        }
    }

    #[test]
    fn saving_something_else_does_not_repair_a_damaged_rule() {
        let address = "10.7.1.1".parse().unwrap();
        for split_dns_is_damaged in [false, true] {
            let mut saved = policy();
            let mut damaged = saved.rules[0].clone();
            damaged.id = Uuid::from_u128(7);
            damaged.cidrs = vec!["10.7.0.0/16".parse().unwrap(); MAX_CIDRS_PER_RULE + 1];
            damaged.ssid_ids.clear();
            saved.rules.push(damaged);
            saved.split_dns.enabled = split_dns_is_damaged;
            let mut next = saved.clone();
            next.rules[0].name = "Other".into();
            let range = next.rules[0].cidrs[0];
            next.rules[0].cidrs.push(range);
            next.normalize_replacement(&saved).unwrap();
            assert_eq!(next.rules[0].cidrs, [range]);
            assert_eq!(next.rules[1], saved.rules[1]);
            assert_eq!(next.permitting_rules(address).count(), 0);
        }
    }

    fn numbered(number: u128) -> LocalBypassRule {
        LocalBypassRule {
            id: Uuid::from_u128(number),
            name: format!("Rule {number}"),
            enabled: true,
            cidrs: vec![format!("10.{number}.0.0/16").parse().unwrap()],
            ssid_ids: vec![],
        }
    }

    fn with_rules(rules: impl IntoIterator<Item = LocalBypassRule>) -> LocalNetworkAccess {
        LocalNetworkAccess {
            enabled: true,
            rules: rules.into_iter().collect(),
            ..Default::default()
        }
    }

    type Change = fn(&mut LocalNetworkAccess);

    /// Saves a change. Returns whether the last rule is on, and whether it permits something.
    fn last_after(saved: &LocalNetworkAccess, change: Change) -> (bool, bool) {
        let last = saved.rules.last().unwrap();
        let address = last.cidrs[0].network().ip();
        assert_eq!(saved.permitting_rules(address).count(), 0);
        let mut next = saved.clone();
        change(&mut next);
        assert_eq!(next.validate_replacement(saved), Ok(()));
        next.turn_off_what_a_fault_has_held(saved);
        let rule = next.rules.iter().rfind(|rule| rule.name == last.name);
        let is_on = rule.is_some_and(|rule| rule.enabled);
        (is_on, next.permitting_rules(address).count() > 0)
    }

    #[test]
    fn no_rule_begins_to_permit_because_something_else_was_changed() {
        let first = || numbered(1);
        let repeated = |change: fn(&mut LocalBypassRule)| {
            let mut rule = numbered(2);
            change(&mut rule);
            with_rules([first(), rule])
        };
        let clean: Change = |next| next.rules[1].deduplicate();
        let delete: Change = |next| drop(next.rules.remove(0));
        for (kind, saved, change) in [
            ("over the limit", with_rules((1..=65).map(numbered)), delete),
            (
                "same ID",
                with_rules([
                    first(),
                    LocalBypassRule {
                        id: first().id,
                        ..numbered(2)
                    },
                ]),
                delete,
            ),
            (
                "too many ranges",
                repeated(|rule| rule.cidrs = vec![rule.cidrs[0]; MAX_CIDRS_PER_RULE + 1]),
                clean,
            ),
            (
                "too many Wi-Fi names",
                repeated(|rule| {
                    let name = SsidIdentity::from_bytes(b"Home".to_vec()).unwrap();
                    rule.ssid_ids = vec![name; MAX_SSIDS_PER_RULE + 1];
                }),
                clean,
            ),
        ] {
            assert_eq!(last_after(&saved, change), (false, false), "{kind}");
            // Still held, so it stays as it is.
            let unrelated: Change = |next| next.rules[0].name = "Other".into();
            assert_eq!(last_after(&saved, unrelated), (true, false), "{kind}");
        }
        // These can only be repaired by editing the rule itself.
        for fault in [
            LocalBypassRule {
                name: "n".repeat(MAX_RULE_NAME_CHARS + 1),
                ..numbered(2)
            },
            LocalBypassRule {
                cidrs: (0..=MAX_CIDRS_PER_RULE)
                    .map(|number| format!("10.2.{number}.0/24").parse().unwrap())
                    .collect(),
                ..numbered(2)
            },
        ] {
            let saved = with_rules([first(), fault]);
            assert_eq!(last_after(&saved, delete), (true, false));
        }
    }

    #[test]
    fn a_rule_that_the_user_repairs_or_turns_on_stays_on() {
        let twin = LocalBypassRule {
            id: numbered(1).id,
            ..numbered(2)
        };
        let saved = with_rules([numbered(1), twin.clone()]);
        let own_id: Change = |next| next.rules[1].id = Uuid::from_u128(3);
        assert_eq!(last_after(&saved, own_id), (true, true));

        let mut off = saved.clone();
        off.rules[1].enabled = false;
        let delete: Change = |next| drop(next.rules.remove(0));
        assert_eq!(last_after(&off, delete), (false, false));
        let delete_and_turn_on: Change = |next| {
            next.rules.remove(0);
            next.rules[0].enabled = true;
        };
        assert_eq!(last_after(&off, delete_and_turn_on), (true, true));

        // The other one is not concerned, also if it looks the same.
        for second in [twin, numbered(1)] {
            let saved = with_rules([numbered(1), second]);
            let mut next = saved.clone();
            next.rules.pop();
            next.turn_off_what_a_fault_has_held(&saved);
            assert_eq!(next, with_rules([numbered(1)]));
        }
        let mut first_off = with_rules([numbered(1), numbered(1)]);
        first_off.rules[0].enabled = false;
        let mut next = first_off.clone();
        next.rules[0].enabled = true;
        next.turn_off_what_a_fault_has_held(&first_off);
        assert!(next.rules[0].enabled);
    }

    #[test]
    fn a_saved_rule_is_no_excuse_for_a_copy_of_it() {
        let valid = policy();
        let mut copied = valid.clone();
        copied.rules.push(valid.rules[0].clone());
        let refused = Err(PolicyError::DuplicateRuleId);
        assert_eq!(copied.validate_replacement(&valid), refused);
        assert_eq!(copied.validate_replacement(&copied), Ok(()));
        let mut twice = copied.clone();
        twice.rules.push(valid.rules[0].clone());
        assert_eq!(twice.validate_replacement(&copied), refused);
    }

    #[test]
    fn a_damaged_rule_can_stay_or_be_turned_off_deleted_or_repaired() {
        for (fault, damaged) in damaged_rules() {
            let mut saved = policy();
            saved.rules.push(damaged);
            let next = |change: fn(&mut LocalNetworkAccess)| {
                let mut next = saved.clone();
                change(&mut next);
                next.validate_replacement(&saved)
            };
            for change in [
                (|next| next.enabled = false) as fn(&mut LocalNetworkAccess),
                |next| next.rules[0].name = "Other".into(),
                |next| next.rules[1].enabled = false,
                |next| next.rules.truncate(1),
                |next| {
                    next.rules[1] = LocalBypassRule {
                        id: Uuid::from_u128(8),
                        ..next.rules[0].clone()
                    }
                },
            ] {
                assert_eq!(next(change), Ok(()), "{fault}");
            }
            // Something else about it is another fault, and there may be no second one.
            let too_long = |next: &mut LocalNetworkAccess| {
                next.rules[0].name = "n".repeat(MAX_RULE_NAME_CHARS + 1);
            };
            assert_eq!(next(too_long), Err(PolicyError::NameTooLong), "{fault}");
            assert_eq!(saved.validate_replacement(&policy()), Err(fault));
        }
    }

    #[test]
    fn damaged_split_dns_does_not_lock_the_rules() {
        let mut saved = policy();
        saved.split_dns.enabled = true;
        saved.split_dns.suffixes = vec!["*.home".into()];
        let mut next = saved.clone();
        next.rules[0].name = "Other".into();
        let expected = next.clone();
        assert_eq!(next.normalize_replacement(&saved), Ok(()));
        assert!(next == expected);
        next.split_dns.enabled = false;
        assert_eq!(next.normalize_replacement(&saved), Ok(()));
        next.split_dns.suffixes = vec!["*.other".into()];
        assert!(next.normalize_replacement(&saved).is_err());
        // Settings that were fine can't be broken by another change.
        let mut fine = policy();
        fine.split_dns = split_dns::SplitDnsPolicy {
            enabled: true,
            suffixes: vec!["home".into()],
            home_resolver: Some("192.168.240.10".parse().unwrap()),
            local_rule_id: Some(fine.rules[0].id),
            ..Default::default()
        };
        assert_eq!(fine.validate(), Ok(()));
        let mut without_rule = fine.clone();
        without_rule.rules.clear();
        assert!(without_rule.validate_replacement(&fine).is_err());
    }

    #[test]
    fn the_ranges_of_a_damaged_tunnel_stay_private() {
        let tunnel: home_tunnel::HomeTunnel = serde_json::from_value(serde_json::json!({
            "id": Uuid::from_u128(1), "enabled": true, "route_through_mullvad": false,
            "routed_prefixes": ["10.7.1.1/16", "0.0.0.0/0", "fd00::/64"],
            "peer_allowed_ips": [], "addresses": [], "endpoint_host": "192.0.2.1",
            "endpoint_port": 51820, "peer_public_key": vec![1; 32], "dns_servers": [],
            "secret_ref": Uuid::from_u128(2),
        }))
        .unwrap();
        let policy = LocalNetworkAccess {
            home_tunnels: vec![tunnel],
            ..policy()
        };
        let fault = home_tunnel::PolicyError::InvalidRoute;
        assert_eq!(policy.tunnel_fault(), Some(fault));
        let routes: Vec<_> = policy.selected_home_routes().collect();
        let expected: [IpNetwork; 2] = ["10.7.0.0/16", "fd00::/64"].map(|r| r.parse().unwrap());
        assert_eq!(routes, expected);
        assert_eq!(policy.validate_local_rules(), Ok(()));
    }

    #[test]
    fn directed_broadcast_uses_physical_prefixes_not_authorization_ranges() {
        let links = ["192.168.240.105/24".parse().unwrap()];
        assert!(is_directed_broadcast(
            "192.168.240.255".parse().unwrap(),
            &links
        ));
        assert!(!is_directed_broadcast(
            "192.168.240.15".parse().unwrap(),
            &links
        ));
        for prefix in ["192.168.240.10/31", "192.168.240.11/32"] {
            assert!(!is_directed_broadcast(
                "192.168.240.11".parse().unwrap(),
                &[prefix.parse().unwrap()]
            ));
        }
        assert!(!is_directed_broadcast(
            "fe80::ffff".parse().unwrap(),
            &links
        ));
    }

    #[test]
    fn prefixes_are_entirely_within_local_scopes() {
        for text in [
            "10.0.0.0/8",
            "172.16.0.0/12",
            "192.168.0.0/16",
            "169.254.0.0/16",
            "fc00::/7",
            "fe80::/10",
            "192.168.240.10/32",
            "fd42::10/124",
            "fe80::10/128",
        ] {
            let cidr: LocalCidr = text.parse().unwrap();
            assert!(cidr.contains(cidr.network().network()));
            assert!(cidr.contains(cidr.network().broadcast()));
        }
        for text in [
            "0.0.0.0/0",
            "10.0.0.0/7",
            "172.0.0.0/8",
            "192.0.0.0/8",
            "100.64.0.0/10",
            "127.0.0.1/32",
            "203.0.113.0/24",
            "224.0.0.0/4",
            "255.255.255.255/32",
            "::/0",
            "::1/128",
            "2001:db8::/32",
            "ff02::/16",
        ] {
            assert_eq!(
                text.parse::<LocalCidr>(),
                Err(CidrError::OutsideLocalScope),
                "{text}"
            );
        }
        let cidr: LocalCidr = "192.168.240.0/28".parse().unwrap();
        assert!(cidr.contains("192.168.240.15".parse().unwrap()));
        assert!(!cidr.contains("192.168.240.16".parse().unwrap()));
        assert!(!cidr.contains("fd42::1".parse().unwrap()));
    }

    #[test]
    fn prefixes_require_numeric_canonical_cidr_notation() {
        for text in [
            " 10.0.0.0/8",
            "10.0.0.0/8 ",
            "10.0.0.1",
            "localhost/32",
            "10.0.0.0/255.0.0.0",
            "10.0.0.0/+8",
            "10.0.0.0/33",
            "fc00::/129",
        ] {
            assert_eq!(
                text.parse::<LocalCidr>(),
                Err(CidrError::Malformed),
                "{text}"
            );
        }
        assert_eq!(
            "192.168.3.27/23".parse::<LocalCidr>(),
            Err(CidrError::Noncanonical {
                suggested: "192.168.2.0/23".parse().unwrap(),
            })
        );
    }

    #[test]
    fn archive_format_round_trips_exact_identities() {
        // Public synthetic data in the archive's field/string format, including
        // an SSID that cannot be represented as UTF-8 text.
        let value = serde_json::json!({
            "enabled": true,
            "rules": [{
                "id": "00000000-0000-0000-0000-000000000000",
                "name": "archive sample",
                "enabled": true,
                "cidrs": ["192.168.240.0/28", "fe80::10/128"],
                "ssid_ids": ["00ff4120", "746573742d77696669"]
            }]
        });
        let policy: LocalNetworkAccess = serde_json::from_value(value.clone()).unwrap();
        policy.validate().unwrap();
        assert_eq!(policy.rules[0].ssid_ids[0].bytes(), &[0, 255, 65, 32]);
        assert!(policy.skip_local_rules_for_excluded_apps);
        let mut canonical = value;
        canonical["skip_local_rules_for_excluded_apps"] = true.into();
        canonical["split_dns"] =
            serde_json::to_value(split_dns::SplitDnsPolicy::default()).unwrap();
        assert_eq!(serde_json::to_value(policy).unwrap(), canonical);
    }

    #[test]
    fn additive_defaults_do_not_grant_access() {
        let empty: LocalNetworkAccess = serde_json::from_str("{}").unwrap();
        assert_eq!(empty, LocalNetworkAccess::default());
        assert!(!empty.enabled);
        assert!(empty.rules.is_empty());
        assert!(empty.skip_local_rules_for_excluded_apps);
        let mut value = serde_json::to_value(policy()).unwrap();
        value["rules"][0]
            .as_object_mut()
            .unwrap()
            .remove("ssid_ids");
        let without_condition: LocalNetworkAccess = serde_json::from_value(value).unwrap();
        assert!(without_condition.rules[0].ssid_ids.is_empty());
    }

    #[test]
    fn excluded_apps_preference_defaults_on_and_round_trips_both_values() {
        let old = serde_json::to_value(policy()).unwrap();
        let mut absent = old.clone();
        absent
            .as_object_mut()
            .unwrap()
            .remove("skip_local_rules_for_excluded_apps");
        assert_eq!(
            serde_json::from_value::<LocalNetworkAccess>(absent).unwrap(),
            policy()
        );
        for skip in [false, true] {
            let mut configured = policy();
            configured.skip_local_rules_for_excluded_apps = skip;
            let bytes = serde_json::to_vec(&configured).unwrap();
            assert_eq!(
                serde_json::from_slice::<LocalNetworkAccess>(&bytes).unwrap(),
                configured
            );
            assert_eq!(configured.announced_routes(), policy().announced_routes());
            assert_eq!(
                configured
                    .matching_rules("192.168.240.10".parse().unwrap())
                    .count(),
                1
            );
            configured.deduplicate();
            assert_eq!(configured.skip_local_rules_for_excluded_apps, skip);
        }
        for invalid in [serde_json::Value::Null, "false".into(), 0.into()] {
            let mut malformed = old.clone();
            malformed["skip_local_rules_for_excluded_apps"] = invalid;
            assert!(serde_json::from_value::<LocalNetworkAccess>(malformed).is_err());
        }
        let settings: super::super::Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(settings.local_network_access, LocalNetworkAccess::default());
        assert!(
            settings
                .local_network_access
                .skip_local_rules_for_excluded_apps
        );
    }

    #[test]
    fn split_dns_legacy_defaults_and_invalid_drafts_preserve_exact_local_policy() {
        let legacy: LocalNetworkAccess =
            serde_json::from_str(r#"{"enabled":true,"rules":[]}"#).unwrap();
        assert_eq!(legacy.split_dns, split_dns::SplitDnsPolicy::default());
        assert!(legacy.skip_local_rules_for_excluded_apps);
        let mut configured = policy();
        let routes = configured.announced_routes();
        let local_rule = configured.rules[0].clone();
        configured.skip_local_rules_for_excluded_apps = false;
        configured.split_dns = split_dns::SplitDnsPolicy {
            enabled: true,
            suffixes: vec!["*.secret.home".into(), "*.secret.home".into()],
            home_resolver: Some("192.168.240.10".parse().unwrap()),
            local_rule_id: Some(local_rule.id),
            home_tunnel: None,
            path_mode: None,
        };
        assert!(configured.validate().is_err());
        assert_eq!(configured.validate_local_rules(), Ok(()));
        assert_eq!(configured.announced_routes(), routes);
        assert_eq!(configured.rules, vec![local_rule]);
        let snapshot = configured.clone();
        assert!(configured.normalize().is_err());
        assert_eq!(configured, snapshot);
        let read: LocalNetworkAccess =
            serde_json::from_slice(&serde_json::to_vec(&configured).unwrap()).unwrap();
        assert_eq!(read, configured);
        let diagnostic = format!("{read:?} {:?}", read.split_dns);
        assert!(!diagnostic.contains("secret") && !diagnostic.contains("192.168"));
    }

    #[test]
    fn split_dns_replacement_normalizes_only_suffixes_and_keeps_independent_local_fields() {
        let mut configured = policy();
        configured.skip_local_rules_for_excluded_apps = false;
        configured.split_dns = split_dns::SplitDnsPolicy {
            enabled: true,
            suffixes: vec![".HOME.".into(), "home".into(), "nas.home".into()],
            home_resolver: Some("192.168.240.10".parse().unwrap()),
            local_rule_id: Some(configured.rules[0].id),
            home_tunnel: None,
            path_mode: None,
        };
        let before = configured.clone();
        configured.normalize().unwrap();
        assert_eq!(configured.split_dns.suffixes, ["home.", "nas.home."]);
        assert_eq!(configured.rules, before.rules);
        assert_eq!(configured.enabled, before.enabled);
        assert!(!configured.skip_local_rules_for_excluded_apps);
        assert_eq!(
            configured.split_dns.home_resolver,
            before.split_dns.home_resolver
        );
        assert_eq!(
            configured.split_dns.local_rule_id,
            before.split_dns.local_rule_id
        );
        configured.enabled = false;
        configured.rules[0].enabled = false;
        configured.validate().unwrap();
        assert!(!configured.enabled && !configured.rules[0].enabled);
    }

    #[test]
    fn ssid_bytes_have_no_text_normalization() {
        for bytes in [vec![0], vec![255; 32], b"test-wifi ".to_vec()] {
            let ssid = SsidIdentity::from_bytes(bytes.clone()).unwrap();
            assert_eq!(ssid.bytes(), bytes);
            assert_eq!(
                SsidIdentity::from_encoded_bytes(&ssid.encoded_bytes()),
                Some(ssid)
            );
        }
        assert_ne!(
            SsidIdentity::from_bytes(b"test-wifi".to_vec()),
            SsidIdentity::from_bytes(b"test-wifi ".to_vec())
        );
        assert_eq!(
            SsidIdentity::from_encoded_bytes("Ff"),
            SsidIdentity::from_bytes(vec![255])
        );
        assert!(SsidIdentity::from_bytes(vec![]).is_none());
        assert!(SsidIdentity::from_bytes(vec![0; 33]).is_none());
        for invalid in ["", "0", "zz", "secret-ssid", "é", &"00".repeat(33)] {
            assert!(SsidIdentity::from_encoded_bytes(invalid).is_none());
        }
    }

    #[test]
    fn diagnostics_do_not_expose_rule_contents() {
        let policy = policy();
        let diagnostic = format!(
            "{policy:?} {:?} {:?}",
            policy.rules, policy.rules[0].ssid_ids
        );
        for secret in [
            "test-rule",
            "test-wifi",
            "746573742d77696669",
            "192.168.240",
        ] {
            assert!(!diagnostic.contains(secret));
        }
        let error = serde_json::from_str::<SsidIdentity>("\"secret-ssid\"").unwrap_err();
        assert!(!error.to_string().contains("secret-ssid"));
    }

    #[test]
    fn deduplication_preserves_order_and_distinct_conditions() {
        let mut policy = policy();
        let rule = &mut policy.rules[0];
        let other_cidr = "fe80::10/128".parse().unwrap();
        let other_ssid = SsidIdentity::from_bytes(b"test-wifi ".to_vec()).unwrap();
        rule.cidrs.extend([other_cidr, rule.cidrs[0]]);
        rule.ssid_ids
            .extend([other_ssid.clone(), rule.ssid_ids[0].clone()]);
        policy.deduplicate();
        assert_eq!(
            policy.rules[0].cidrs,
            vec!["192.168.240.0/28".parse().unwrap(), other_cidr]
        );
        assert_eq!(
            policy.rules[0].ssid_ids,
            vec![
                SsidIdentity::from_bytes(b"test-wifi".to_vec()).unwrap(),
                other_ssid
            ]
        );
    }

    #[test]
    fn duplicate_ids_and_empty_enabled_rules_are_invalid() {
        let mut policy = policy();
        policy.rules.push(policy.rules[0].clone());
        assert_eq!(policy.validate(), Err(PolicyError::DuplicateRuleId));
        policy.rules.pop();
        policy.rules[0].cidrs.clear();
        assert_eq!(policy.validate(), Err(PolicyError::EmptyEnabledRule));
        policy.rules[0].enabled = false;
        policy.validate().unwrap();
        assert_eq!(policy.rules[0].ssid_ids.len(), 1);
    }

    #[test]
    fn input_limits_accept_boundaries_and_reject_excess_even_when_disabled() {
        let mut policy = policy();
        let rule = &mut policy.rules[0];
        rule.enabled = false;
        rule.name = "é".repeat(MAX_RULE_NAME_CHARS);
        rule.cidrs = vec![rule.cidrs[0]; MAX_CIDRS_PER_RULE];
        rule.ssid_ids = vec![rule.ssid_ids[0].clone(); MAX_SSIDS_PER_RULE];
        policy.validate().unwrap();
        policy.rules[0].name.push('é');
        assert_eq!(policy.validate(), Err(PolicyError::NameTooLong));
        policy.rules[0].name.pop();
        policy.rules[0].cidrs.push("10.0.0.0/8".parse().unwrap());
        assert_eq!(policy.validate(), Err(PolicyError::TooManyCidrs));
        policy.rules[0].cidrs.pop();
        policy.rules[0]
            .ssid_ids
            .push(SsidIdentity::from_bytes(vec![0]).unwrap());
        assert_eq!(policy.validate(), Err(PolicyError::TooManySsids));
        policy.rules[0].ssid_ids.pop();
        let rule = policy.rules[0].clone();
        policy.rules = (0..MAX_RULES)
            .map(|id| LocalBypassRule {
                id: Uuid::from_u128(id as u128),
                ..rule.clone()
            })
            .collect();
        policy.validate().unwrap();
        policy.rules.push(LocalBypassRule {
            id: Uuid::from_u128(MAX_RULES as u128),
            ..rule
        });
        assert_eq!(policy.validate(), Err(PolicyError::TooManyRules));
    }
}
