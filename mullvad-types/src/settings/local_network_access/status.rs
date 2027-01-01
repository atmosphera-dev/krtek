//! Runtime status, deliberately separate from policy and forwarding authority.
use super::{
    LocalNetworkAccess, SsidIdentity,
    eligibility::{NetworkObservation, PhysicalTransport, condition_readiness},
};
use std::{
    fmt,
    net::{IpAddr, SocketAddr},
};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InactiveReason {
    PolicyOff,
    RuleOff,
    LocalPermissionMissing,
    LocationPermissionMissing,
    BackgroundLocationMissing,
    LocationOff,
    NoEligibleNetwork,
    WaitingForNetworkDetails,
    DifferentWifi,
    WifiNameUnknown,
    MultipleNetworks,
    ObserverUnavailable,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RuleState {
    ConditionsMet,
    Forwarding,
    Inactive(InactiveReason),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LocalRuleStatus {
    pub id: Uuid,
    pub state: RuleState,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ForwardingAvailability {
    #[default]
    NotAvailable,
    Off,
    Active,
    PausedWhileConnected,
    Failed,
}

/// Why ranges that should be held are not. Traffic for them can go out directly.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UnprotectedReason {
    /// The interface was lost or could not be set up, or on Linux the system refused the firewall
    /// rules that block the ranges. It is tried again.
    Interrupted,
    OtherVpn,
    VpnPermissionMissing,
}

/// Whether split DNS is in place. It says nothing about the path to its server.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SplitDnsState {
    #[default]
    NotReported,
    Off,
    /// It is being turned on or off.
    Changing,
    Active,
    /// Listed names are private, but another DNS server on this computer keeps Krtek from being
    /// the system's.
    PortInUse,
    Failed,
}

/// What closes the local networks when this machine moves to another one.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum LocalGuard {
    #[default]
    NotReported,
    /// None is open.
    Closed,
    /// The system itself, before a packet can get into the next network.
    System,
    /// Only Krtek, once it has noticed. This system can't do it.
    BestEffort,
    /// The same, for a connection over several cables. When one of them is moved, nobody notices.
    SeveralCables,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WifiUnknownReason {
    PermissionMissing,
    LocationOff,
    NotOnWifi,
    MultipleWifi,
    Pending,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ConnectedWifi {
    Known(SsidIdentity),
    Unknown(WifiUnknownReason),
}

/// Where the settings of this run came from.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SettingsSource {
    /// The settings file, or a new installation.
    #[default]
    File,
    /// The settings file could not be used, but its copy.
    Copy,
    /// Neither could be used.
    Defaults,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LocalNetworkStatus {
    pub revision: u64,
    pub observation_sequence: u64,
    pub observer_available: bool,
    pub forwarding: ForwardingAvailability,
    pub current_wifi: ConnectedWifi,
    pub rules: Vec<LocalRuleStatus>,
    /// Concerns the WireGuard ranges as well, also while WireGuard is off.
    pub unprotected: Option<UnprotectedReason>,
    pub split_dns: SplitDnsState,
    pub local_guard: LocalGuard,
    /// Concerns all settings, not only these.
    pub settings_source: SettingsSource,
    /// Only on Linux, where systemd-resolved asks several servers by itself.
    pub blocked_dns: Vec<BlockedDnsServer>,
    /// Concerns everything, not only these settings, in every state of Mullvad's tunnel. Only on Linux.
    pub mullvad_table: Option<MullvadTableProblem>,
    /// The ranges of the WireGuard tunnel go directly into the network of this machine, because the
    /// conditions of the tunnel say that it is home. Also while the tunnel is off. Public addresses in
    /// them stay blocked. Only on Linux.
    pub ranges_direct: bool,
    /// Who answers listed names right now. `None` while split DNS is not in place. Only on Linux.
    pub split_dns_answers: Option<SplitDnsAnswers>,
}

/// Who answers listed names.
#[derive(Clone, Eq, PartialEq)]
pub struct SplitDnsAnswers {
    pub way: SplitDnsWay,
    /// In the order in which they are asked. None for `Nobody` and `LikeOtherNames`.
    pub servers: Vec<IpAddr>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SplitDnsWay {
    Nobody,
    /// The server in the settings. It can only answer while the tunnel is connected.
    WireGuard,
    /// This is home, so the servers that this network hands out.
    ThisNetwork,
    /// The server in the settings, over the network of the Local rule.
    LocalRule,
    /// This is home, and the network hands out no private server. So whoever answers all other names.
    LikeOtherNames,
}

/// Addresses stay out of logs.
impl fmt::Debug for SplitDnsAnswers {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SplitDnsAnswers")
            .field("way", &self.way)
            .field("server_count", &self.servers.len())
            .finish()
    }
}

/// Why Mullvad's firewall table is not in place although it should be. So nothing is blocked.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MullvadTableProblem {
    /// The system refuses it.
    Refused,
    /// Another program has a table with the same name, and nobody else can change that.
    OwnedByAnother,
}

/// A DNS server that systemd-resolved may not ask, because it would get listed names there without
/// Krtek seeing it. So names that only this server knows are not found.
#[derive(Clone, Eq, PartialEq)]
pub struct BlockedDnsServer {
    pub address: SocketAddr,
    /// The name of its connection. `None`: it is from the settings of systemd-resolved.
    pub connection: Option<String>,
    pub reason: BlockedDnsReason,
}

#[derive(Clone, Eq, PartialEq)]
pub enum BlockedDnsReason {
    /// It is also set for this domain, which is on the list or below an entry of it.
    SameDomain(String),
    /// `ResolveUnicastSingleLabel=yes` has this entry, a name without a dot, looked up everywhere.
    OneLabel(String),
    /// One of the two was true a moment ago, or systemd-resolved had lost the list. Lookups from that
    /// time can go on for two minutes, or until it is restarted.
    EarlierLookups,
}

/// Names and addresses stay out of logs.
impl fmt::Debug for BlockedDnsServer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self.reason {
            BlockedDnsReason::SameDomain(_) => "SameDomain(redacted)",
            BlockedDnsReason::OneLabel(_) => "OneLabel(redacted)",
            BlockedDnsReason::EarlierLookups => "EarlierLookups",
        })
    }
}

pub fn rule_statuses(
    policy: &LocalNetworkAccess,
    observation: Option<&NetworkObservation>,
) -> Vec<LocalRuleStatus> {
    policy
        .rules
        .iter()
        .enumerate()
        .map(|(index, rule)| {
            let readiness = if !policy.enabled {
                Err(InactiveReason::PolicyOff)
            } else if !rule.enabled || policy.rule_fault(index).is_some() {
                Err(InactiveReason::RuleOff)
            } else {
                observation
                    .ok_or(InactiveReason::ObserverUnavailable)
                    .and_then(|observation| {
                        let permissions = observation
                            .permissions
                            .ok_or(InactiveReason::WaitingForNetworkDetails)?;
                        condition_readiness(rule, &observation.networks, permissions)
                    })
            };
            LocalRuleStatus {
                id: rule.id,
                state: match readiness {
                    Ok(()) => RuleState::ConditionsMet,
                    Err(reason) => RuleState::Inactive(reason),
                },
            }
        })
        .collect()
}

pub fn current_wifi(observation: Option<&NetworkObservation>) -> ConnectedWifi {
    use WifiUnknownReason::*;
    let unknown = ConnectedWifi::Unknown;
    let Some(observation) = observation else {
        return unknown(Pending);
    };
    let Some(permissions) = observation.permissions else {
        return unknown(Pending);
    };
    let wifi: Vec<_> = observation
        .networks
        .iter()
        .filter(|network| network.transport == PhysicalTransport::Wifi && !network.blocked)
        .collect();
    if wifi.is_empty() {
        return unknown(NotOnWifi);
    }
    if wifi.len() > 1 {
        return unknown(MultipleWifi);
    }
    if let Err(reason) = permissions.ssid_readiness() {
        return unknown(match reason {
            InactiveReason::LocationOff => LocationOff,
            _ => PermissionMissing,
        });
    }
    let network = wifi[0];
    if !network.capabilities_fresh
        || !network.links_fresh
        || network.handle <= 0
        || network.interface_index <= 0
    {
        return unknown(Pending);
    }
    network
        .ssid
        .clone()
        .map(ConnectedWifi::Known)
        .unwrap_or_else(|| unknown(Pending))
}

impl LocalNetworkStatus {
    /// Delivery readiness is supplied by the frontend's lifecycle owner, never observation alone.
    pub fn with_forwarding(mut self, availability: ForwardingAvailability) -> Self {
        self.forwarding = availability;
        for rule in &mut self.rules {
            if matches!(rule.state, RuleState::ConditionsMet | RuleState::Forwarding) {
                rule.state = if availability == ForwardingAvailability::Active {
                    RuleState::Forwarding
                } else {
                    RuleState::ConditionsMet
                };
            }
        }
        self
    }

    /// Nothing is delivered through an interface that is not there.
    pub fn with_unprotected(mut self, reason: Option<UnprotectedReason>) -> Self {
        if reason.is_some() {
            self = self.with_forwarding(ForwardingAvailability::Failed);
        }
        self.unprotected = reason;
        self
    }

    /// Supplied by the owner of the settings.
    pub fn with_settings_source(mut self, source: SettingsSource) -> Self {
        self.settings_source = source;
        self
    }

    /// Revision is assigned only by the daemon's single publication owner.
    pub fn from_observation(
        policy: &LocalNetworkAccess,
        observation: Option<&NetworkObservation>,
    ) -> Self {
        Self {
            revision: 0,
            observation_sequence: observation
                .map_or(0, |sample| sample.sequence.try_into().unwrap_or(0)),
            observer_available: observation.is_some(),
            forwarding: ForwardingAvailability::NotAvailable,
            current_wifi: current_wifi(observation),
            rules: rule_statuses(policy, observation),
            unprotected: None,
            split_dns: SplitDnsState::default(),
            local_guard: LocalGuard::default(),
            settings_source: SettingsSource::default(),
            blocked_dns: vec![],
            mullvad_table: None,
            ranges_direct: false,
            split_dns_answers: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{
        LocalBypassRule,
        eligibility::{PermissionState, PhysicalAddress, PhysicalNetwork},
    };
    use super::*;

    fn identity() -> SsidIdentity {
        SsidIdentity::from_bytes(b"synthetic wifi".to_vec()).unwrap()
    }
    fn policy(conditioned: bool) -> LocalNetworkAccess {
        LocalNetworkAccess {
            enabled: true,
            skip_local_rules_for_excluded_apps: true,
            split_dns: Default::default(),
            home_tunnels: vec![],
            rules: vec![LocalBypassRule {
                id: Uuid::nil(),
                name: "synthetic rule".into(),
                enabled: true,
                cidrs: vec!["192.168.0.0/16".parse().unwrap()],
                ssid_ids: if conditioned {
                    vec![identity()]
                } else {
                    vec![]
                },
            }],
        }
    }
    fn observation() -> NetworkObservation {
        NetworkObservation {
            selected_home: None,
            sequence: 0,
            permissions: Some(PermissionState {
                local_network: true,
                precise_location: true,
                background_location: true,
                location_enabled: true,
                location_allowed: true,
            }),
            networks: vec![PhysicalNetwork {
                handle: 1,
                transport: PhysicalTransport::Wifi,
                capabilities_fresh: true,
                links_fresh: true,
                blocked: false,
                interface_index: 4,
                addresses: vec![PhysicalAddress {
                    prefix: "192.168.7.9/24".parse().unwrap(),
                    usable: true,
                }],
                routes: vec![],
                ssid: Some(identity()),
            }],
        }
    }
    fn state(policy: &LocalNetworkAccess, observation: Option<&NetworkObservation>) -> RuleState {
        let rows = rule_statuses(policy, observation);
        assert_eq!(rows.len(), policy.rules.len());
        assert_eq!(rows[0].id, policy.rules[0].id);
        rows[0].state.clone()
    }
    fn inactive(reason: InactiveReason) -> RuleState {
        RuleState::Inactive(reason)
    }

    #[test]
    fn a_damaged_rule_is_shown_as_off_and_the_other_as_it_is() {
        let mut policy = policy(false);
        let mut damaged = policy.rules[0].clone();
        damaged.id = Uuid::from_u128(1);
        damaged.name = "n".repeat(65);
        policy.rules.push(damaged);
        let state = |rule: &LocalRuleStatus| rule.state.clone();
        let states: Vec<_> = rule_statuses(&policy, None).iter().map(state).collect();
        assert_eq!(
            states,
            [InactiveReason::ObserverUnavailable, InactiveReason::RuleOff].map(RuleState::Inactive)
        );
    }

    #[test]
    fn conditions_met_is_not_forwarding_and_does_not_require_a_route() {
        for conditioned in [false, true] {
            let status =
                LocalNetworkStatus::from_observation(&policy(conditioned), Some(&observation()));
            assert_eq!(status.rules[0].state, RuleState::ConditionsMet);
            assert_eq!(status.forwarding, ForwardingAvailability::NotAvailable);
            assert_eq!(status.revision, 0);
            assert!(status.observer_available);
        }
    }

    #[test]
    fn policy_off_and_rule_off_precede_missing_observation() {
        let mut policy = policy(true);
        policy.enabled = false;
        policy.rules[0].enabled = false;
        assert_eq!(state(&policy, None), inactive(InactiveReason::PolicyOff));
        policy.enabled = true;
        assert_eq!(state(&policy, None), inactive(InactiveReason::RuleOff));
        policy.rules[0].enabled = true;
        assert_eq!(
            state(&policy, None),
            inactive(InactiveReason::ObserverUnavailable)
        );
        assert_eq!(
            state(&policy, Some(&NetworkObservation::default())),
            inactive(InactiveReason::WaitingForNetworkDetails)
        );
        assert!(!LocalNetworkStatus::from_observation(&policy, None).observer_available);
    }

    #[test]
    fn only_active_forwarding_promotes_met_conditions_and_preserves_other_status_facts() {
        let original = LocalNetworkStatus::from_observation(&policy(false), Some(&observation()));
        for availability in [
            ForwardingAvailability::NotAvailable,
            ForwardingAvailability::Off,
            ForwardingAvailability::Active,
            ForwardingAvailability::PausedWhileConnected,
            ForwardingAvailability::Failed,
        ] {
            let status = original.clone().with_forwarding(availability);
            assert_eq!(status.forwarding, availability);
            assert_eq!(status.revision, original.revision);
            assert_eq!(status.observer_available, original.observer_available);
            assert_eq!(status.current_wifi, original.current_wifi);
            assert_eq!(status.rules[0].id, original.rules[0].id);
            assert_eq!(
                status.rules[0].state,
                if availability == ForwardingAvailability::Active {
                    RuleState::Forwarding
                } else {
                    RuleState::ConditionsMet
                }
            );
            assert_eq!(
                original
                    .clone()
                    .with_forwarding(ForwardingAvailability::Active)
                    .with_forwarding(availability),
                status
            );
        }
        assert_eq!(
            original
                .clone()
                .with_forwarding(ForwardingAvailability::NotAvailable),
            original
        );
    }

    #[test]
    fn unprotected_ranges_are_never_reported_as_delivered() {
        let active = LocalNetworkStatus::from_observation(&policy(false), Some(&observation()))
            .with_forwarding(ForwardingAvailability::Active);
        assert_eq!(active.rules[0].state, RuleState::Forwarding);
        assert_eq!(active.clone().with_unprotected(None), active);
        let status = active.with_unprotected(Some(UnprotectedReason::OtherVpn));
        assert_eq!(status.unprotected, Some(UnprotectedReason::OtherVpn));
        assert_eq!(status.forwarding, ForwardingAvailability::Failed);
        assert_eq!(status.rules[0].state, RuleState::ConditionsMet);
    }

    #[test]
    fn active_keeps_every_inactive_reason_including_observer_unavailability() {
        for reason in [
            InactiveReason::PolicyOff,
            InactiveReason::RuleOff,
            InactiveReason::LocalPermissionMissing,
            InactiveReason::LocationPermissionMissing,
            InactiveReason::BackgroundLocationMissing,
            InactiveReason::LocationOff,
            InactiveReason::NoEligibleNetwork,
            InactiveReason::WaitingForNetworkDetails,
            InactiveReason::DifferentWifi,
            InactiveReason::WifiNameUnknown,
            InactiveReason::MultipleNetworks,
            InactiveReason::ObserverUnavailable,
        ] {
            let mut original = LocalNetworkStatus::from_observation(&policy(false), None);
            original.rules[0].state = RuleState::Inactive(reason);
            let status = original
                .clone()
                .with_forwarding(ForwardingAvailability::Active);
            assert_eq!(status.rules, original.rules);
            assert!(!status.observer_available);
            assert_eq!(status.forwarding, ForwardingAvailability::Active);
        }
    }

    #[test]
    fn each_permission_reason_is_distinct_and_plain_rules_need_no_location() {
        for (permissions, reason) in [
            (
                PermissionState {
                    local_network: false,
                    ..observation().permissions.unwrap()
                },
                InactiveReason::LocalPermissionMissing,
            ),
            (
                PermissionState {
                    precise_location: false,
                    ..observation().permissions.unwrap()
                },
                InactiveReason::LocationPermissionMissing,
            ),
            (
                PermissionState {
                    background_location: false,
                    ..observation().permissions.unwrap()
                },
                InactiveReason::BackgroundLocationMissing,
            ),
            (
                PermissionState {
                    location_enabled: false,
                    ..observation().permissions.unwrap()
                },
                InactiveReason::LocationOff,
            ),
        ] {
            let mut observed = observation();
            observed.permissions = Some(permissions);
            assert_eq!(state(&policy(true), Some(&observed)), inactive(reason));
        }
        let mut observed = observation();
        observed.permissions = Some(PermissionState {
            local_network: true,
            ..Default::default()
        });
        observed.networks[0].transport = PhysicalTransport::Ethernet;
        observed.networks[0].ssid = None;
        assert_eq!(
            state(&policy(false), Some(&observed)),
            RuleState::ConditionsMet
        );
    }

    #[test]
    fn wifi_names_are_exact_and_unknown_never_becomes_unconditioned() {
        let mut observed = observation();
        observed.networks[0].ssid =
            Some(SsidIdentity::from_bytes(b"synthetic wifi ".to_vec()).unwrap());
        assert_eq!(
            state(&policy(true), Some(&observed)),
            inactive(InactiveReason::DifferentWifi)
        );
        observed.networks[0].ssid = None;
        assert_eq!(
            state(&policy(true), Some(&observed)),
            inactive(InactiveReason::WifiNameUnknown)
        );
        assert_eq!(
            state(&policy(false), Some(&observed)),
            RuleState::ConditionsMet
        );
    }

    #[test]
    fn unknown_competitors_and_duplicate_networks_preserve_ambiguity() {
        let mut observed = observation();
        let mut other = observed.networks[0].clone();
        other.handle = 2;
        other.ssid = None;
        observed.networks.push(other);
        for conditioned in [true, false] {
            assert_eq!(
                state(&policy(conditioned), Some(&observed)),
                inactive(InactiveReason::MultipleNetworks)
            );
        }
        observed.networks[1].handle = 1;
        assert_eq!(
            state(&policy(false), Some(&observed)),
            inactive(InactiveReason::MultipleNetworks)
        );
        observed.networks[1].handle = 2;
        observed.networks[1].ssid = Some(SsidIdentity::from_bytes(b"different".to_vec()).unwrap());
        assert_eq!(
            state(&policy(true), Some(&observed)),
            RuleState::ConditionsMet
        );
    }

    #[test]
    fn freshness_scope_transport_and_usable_family_are_required() {
        let policy = policy(false);
        for missing in 0..4 {
            let mut observed = observation();
            match missing {
                0 => observed.networks[0].capabilities_fresh = false,
                1 => observed.networks[0].links_fresh = false,
                2 => observed.networks[0].handle = 0,
                _ => observed.networks[0].interface_index = 0,
            }
            assert_eq!(
                state(&policy, Some(&observed)),
                inactive(InactiveReason::WaitingForNetworkDetails)
            );
        }
        for missing in 0..5 {
            let mut observed = observation();
            match missing {
                0 => observed.networks.clear(),
                1 => observed.networks[0].blocked = true,
                2 => observed.networks[0].transport = PhysicalTransport::Other,
                3 => observed.networks[0].addresses.clear(),
                _ => observed.networks[0].addresses[0].usable = false,
            }
            assert_eq!(
                state(&policy, Some(&observed)),
                inactive(InactiveReason::NoEligibleNetwork)
            );
        }
        for address in ["0.0.0.0/0", "127.0.0.1/8", "224.0.0.1/4", "fe80::1/64"] {
            let mut observed = observation();
            observed.networks[0].addresses[0].prefix = address.parse().unwrap();
            assert_eq!(
                state(&policy, Some(&observed)),
                inactive(InactiveReason::NoEligibleNetwork)
            );
        }
        let mut v6_policy = policy.clone();
        v6_policy.rules[0].cidrs = vec!["fe80::/10".parse().unwrap()];
        let mut observed = observation();
        observed.networks[0].addresses[0].prefix = "fe80::1/64".parse().unwrap();
        assert_eq!(state(&v6_policy, Some(&observed)), RuleState::ConditionsMet);
    }

    #[test]
    fn connected_wifi_covers_every_unknown_reason_and_redacts_debug() {
        assert_eq!(
            current_wifi(None),
            ConnectedWifi::Unknown(WifiUnknownReason::Pending)
        );
        for (case, reason) in [
            (0, WifiUnknownReason::PermissionMissing),
            (1, WifiUnknownReason::LocationOff),
            (2, WifiUnknownReason::NotOnWifi),
            (3, WifiUnknownReason::MultipleWifi),
            (4, WifiUnknownReason::Pending),
        ] {
            let mut observed = observation();
            match case {
                0 => observed.permissions.as_mut().unwrap().precise_location = false,
                1 => observed.permissions.as_mut().unwrap().location_enabled = false,
                2 => observed.networks[0].transport = PhysicalTransport::Ethernet,
                3 => observed.networks.push(observed.networks[0].clone()),
                _ => observed.networks[0].ssid = None,
            }
            assert_eq!(
                current_wifi(Some(&observed)),
                ConnectedWifi::Unknown(reason)
            );
        }
        let observed = observation();
        assert_eq!(
            current_wifi(Some(&observed)),
            ConnectedWifi::Known(identity())
        );
        let status = LocalNetworkStatus::from_observation(&policy(true), Some(&observed));
        let debug = format!("{status:?} {observed:?}");
        for secret in [
            "synthetic wifi",
            "synthetic rule",
            "192.168.7.9",
            &identity().encoded_bytes(),
        ] {
            assert!(!debug.contains(secret));
        }
    }
}
