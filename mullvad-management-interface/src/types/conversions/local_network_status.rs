use crate::types::{FromProtobufTypeError, proto};
use mullvad_types::settings::local_network_access::{SsidIdentity, status::*};

impl From<&LocalNetworkStatus> for proto::LocalNetworkStatus {
    fn from(status: &LocalNetworkStatus) -> Self {
        Self {
            revision: status.revision,
            observation_sequence: status.observation_sequence,
            observer_available: status.observer_available,
            forwarding: proto::local_network_status::ForwardingAvailability::from(status.forwarding)
                as i32,
            current_wifi: Some(proto::ConnectedWifi {
                identity: Some(match &status.current_wifi {
                    ConnectedWifi::Known(ssid) => {
                        proto::connected_wifi::Identity::Ssid(ssid.bytes().to_vec())
                    }
                    ConnectedWifi::Unknown(reason) => proto::connected_wifi::Identity::Unknown(
                        proto::connected_wifi::UnknownReason::from(*reason) as i32,
                    ),
                }),
            }),
            rules: status
                .rules
                .iter()
                .map(|rule| proto::LocalRuleStatus {
                    id: rule.id.to_string(),
                    state: match rule.state {
                        RuleState::ConditionsMet => proto::local_rule_status::State::ConditionsMet,
                        RuleState::Forwarding => proto::local_rule_status::State::Forwarding,
                        RuleState::Inactive(_) => proto::local_rule_status::State::Inactive,
                    } as i32,
                    reason: match rule.state {
                        RuleState::ConditionsMet | RuleState::Forwarding => None,
                        RuleState::Inactive(reason) => {
                            Some(proto::LocalRuleInactiveReason::from(reason) as i32)
                        }
                    },
                })
                .collect(),
            unprotected: status
                .unprotected
                .map(|reason| proto::local_network_status::UnprotectedReason::from(reason) as i32),
            split_dns: proto::local_network_status::SplitDnsState::from(status.split_dns) as i32,
            local_guard: proto::local_network_status::LocalGuard::from(status.local_guard) as i32,
            settings_source: proto::local_network_status::SettingsSource::from(
                status.settings_source,
            ) as i32,
            blocked_dns: status.blocked_dns.iter().map(From::from).collect(),
            mullvad_table: status.mullvad_table.map(|problem| {
                proto::local_network_status::MullvadTableProblem::from(problem) as i32
            }),
            ranges_direct: status.ranges_direct,
            split_dns_answers: status.split_dns_answers.as_ref().map(From::from),
        }
    }
}

impl TryFrom<proto::LocalNetworkStatus> for LocalNetworkStatus {
    type Error = FromProtobufTypeError;
    fn try_from(status: proto::LocalNetworkStatus) -> Result<Self, Self::Error> {
        let invalid = || FromProtobufTypeError::invalid_argument("invalid local network status");
        let forwarding =
            proto::local_network_status::ForwardingAvailability::try_from(status.forwarding)
                .map_err(|_| invalid())?
                .into();
        let current_wifi = match status
            .current_wifi
            .and_then(|wifi| wifi.identity)
            .ok_or_else(invalid)?
        {
            proto::connected_wifi::Identity::Ssid(bytes) => {
                ConnectedWifi::Known(SsidIdentity::from_bytes(bytes).ok_or_else(invalid)?)
            }
            proto::connected_wifi::Identity::Unknown(reason) => ConnectedWifi::Unknown(
                proto::connected_wifi::UnknownReason::try_from(reason)
                    .map_err(|_| invalid())?
                    .into(),
            ),
        };
        let rules = status
            .rules
            .into_iter()
            .map(|rule| {
                let state = match (
                    proto::local_rule_status::State::try_from(rule.state).map_err(|_| invalid())?,
                    rule.reason,
                ) {
                    (proto::local_rule_status::State::ConditionsMet, None) => {
                        RuleState::ConditionsMet
                    }
                    (proto::local_rule_status::State::Forwarding, None) => RuleState::Forwarding,
                    (proto::local_rule_status::State::Inactive, Some(reason)) => {
                        RuleState::Inactive(
                            proto::LocalRuleInactiveReason::try_from(reason)
                                .map_err(|_| invalid())?
                                .into(),
                        )
                    }
                    _ => return Err(invalid()),
                };
                Ok(LocalRuleStatus {
                    id: super::arg_from_str(&rule.id, "invalid local rule identifier")?,
                    state,
                })
            })
            .collect::<Result<_, FromProtobufTypeError>>()?;
        let unprotected = status
            .unprotected
            .map(|reason| {
                proto::local_network_status::UnprotectedReason::try_from(reason)
                    .map(UnprotectedReason::from)
                    .map_err(|_| invalid())
            })
            .transpose()?;
        let split_dns = proto::local_network_status::SplitDnsState::try_from(status.split_dns)
            .map_err(|_| invalid())?
            .into();
        let local_guard = proto::local_network_status::LocalGuard::try_from(status.local_guard)
            .map_err(|_| invalid())?
            .into();
        let settings_source =
            proto::local_network_status::SettingsSource::try_from(status.settings_source)
                .map_err(|_| invalid())?
                .into();
        Ok(Self {
            revision: status.revision,
            observation_sequence: status.observation_sequence,
            observer_available: status.observer_available,
            forwarding,
            current_wifi,
            rules,
            unprotected,
            split_dns,
            local_guard,
            settings_source,
            blocked_dns: status
                .blocked_dns
                .into_iter()
                .map(BlockedDnsServer::try_from)
                .collect::<Result<_, _>>()?,
            ranges_direct: status.ranges_direct,
            split_dns_answers: status
                .split_dns_answers
                .map(SplitDnsAnswers::try_from)
                .transpose()?,
            mullvad_table: status
                .mullvad_table
                .map(|problem| {
                    proto::local_network_status::MullvadTableProblem::try_from(problem)
                        .map(MullvadTableProblem::from)
                        .map_err(|_| invalid())
                })
                .transpose()?,
        })
    }
}

impl From<&SplitDnsAnswers> for proto::SplitDnsAnswers {
    fn from(answers: &SplitDnsAnswers) -> Self {
        use proto::split_dns_answers::Way;
        let way = match answers.way {
            SplitDnsWay::Nobody => Way::Nobody,
            SplitDnsWay::WireGuard => Way::Wireguard,
            SplitDnsWay::ThisNetwork => Way::ThisNetwork,
            SplitDnsWay::LocalRule => Way::LocalRule,
            SplitDnsWay::LikeOtherNames => Way::LikeOtherNames,
        };
        Self {
            way: way as i32,
            servers: answers.servers.iter().map(ToString::to_string).collect(),
        }
    }
}

impl TryFrom<proto::SplitDnsAnswers> for SplitDnsAnswers {
    type Error = FromProtobufTypeError;

    fn try_from(answers: proto::SplitDnsAnswers) -> Result<Self, Self::Error> {
        use proto::split_dns_answers::Way;
        let invalid = || FromProtobufTypeError::invalid_argument("invalid split DNS answers");
        let way = match Way::try_from(answers.way).map_err(|_| invalid())? {
            Way::Nobody => SplitDnsWay::Nobody,
            Way::Wireguard => SplitDnsWay::WireGuard,
            Way::ThisNetwork => SplitDnsWay::ThisNetwork,
            Way::LocalRule => SplitDnsWay::LocalRule,
            Way::LikeOtherNames => SplitDnsWay::LikeOtherNames,
        };
        let servers = answers.servers.iter();
        let servers = servers.map(|server| server.parse().map_err(|_| invalid()));
        Ok(Self {
            way,
            servers: servers.collect::<Result<_, _>>()?,
        })
    }
}

impl From<&BlockedDnsServer> for proto::BlockedDnsServer {
    fn from(server: &BlockedDnsServer) -> Self {
        use proto::blocked_dns_server::Reason;
        let (reason, domain) = match &server.reason {
            BlockedDnsReason::SameDomain(domain) => (Reason::SameDomain, domain.clone()),
            BlockedDnsReason::OneLabel(entry) => (Reason::OneLabel, entry.clone()),
            BlockedDnsReason::EarlierLookups => (Reason::EarlierLookups, String::new()),
        };
        Self {
            address: server.address.to_string(),
            connection: server.connection.clone(),
            reason: reason as i32,
            domain,
        }
    }
}

impl TryFrom<proto::BlockedDnsServer> for BlockedDnsServer {
    type Error = FromProtobufTypeError;

    fn try_from(server: proto::BlockedDnsServer) -> Result<Self, Self::Error> {
        use proto::blocked_dns_server::Reason;
        let invalid = || FromProtobufTypeError::invalid_argument("invalid blocked DNS server");
        Ok(Self {
            address: super::arg_from_str(&server.address, "invalid address of a DNS server")?,
            connection: server.connection,
            reason: match Reason::try_from(server.reason).map_err(|_| invalid())? {
                Reason::SameDomain => BlockedDnsReason::SameDomain(server.domain),
                Reason::OneLabel => BlockedDnsReason::OneLabel(server.domain),
                Reason::EarlierLookups => BlockedDnsReason::EarlierLookups,
            },
        })
    }
}

macro_rules! enum_conversion {
    ($domain:ty, $wire:ty, $($variant:ident),+ $(,)?) => {
        impl From<$domain> for $wire {
            fn from(value: $domain) -> Self { match value { $(<$domain>::$variant => Self::$variant),+ } }
        }
        impl From<$wire> for $domain {
            fn from(value: $wire) -> Self { match value { $(<$wire>::$variant => Self::$variant),+ } }
        }
    };
}
enum_conversion!(
    ForwardingAvailability,
    proto::local_network_status::ForwardingAvailability,
    NotAvailable,
    Off,
    Active,
    PausedWhileConnected,
    Failed
);
impl From<LocalGuard> for proto::local_network_status::LocalGuard {
    fn from(guard: LocalGuard) -> Self {
        match guard {
            LocalGuard::NotReported => Self::NotReported,
            LocalGuard::Closed => Self::Closed,
            LocalGuard::System => Self::System,
            LocalGuard::BestEffort => Self::BestEffort,
            LocalGuard::SeveralCables => Self::SeveralCables,
        }
    }
}
impl From<proto::local_network_status::LocalGuard> for LocalGuard {
    fn from(guard: proto::local_network_status::LocalGuard) -> Self {
        use proto::local_network_status::LocalGuard as Wire;
        match guard {
            Wire::NotReported => Self::NotReported,
            Wire::Closed => Self::Closed,
            Wire::System => Self::System,
            Wire::BestEffort => Self::BestEffort,
            Wire::SeveralCables => Self::SeveralCables,
        }
    }
}
impl From<SplitDnsState> for proto::local_network_status::SplitDnsState {
    fn from(state: SplitDnsState) -> Self {
        match state {
            SplitDnsState::NotReported => Self::SplitDnsNotReported,
            SplitDnsState::Off => Self::SplitDnsOff,
            SplitDnsState::Changing => Self::SplitDnsChanging,
            SplitDnsState::Active => Self::SplitDnsActive,
            SplitDnsState::PortInUse => Self::SplitDnsPortInUse,
            SplitDnsState::Failed => Self::SplitDnsFailed,
        }
    }
}
impl From<proto::local_network_status::SplitDnsState> for SplitDnsState {
    fn from(state: proto::local_network_status::SplitDnsState) -> Self {
        use proto::local_network_status::SplitDnsState as Wire;
        match state {
            Wire::SplitDnsNotReported => Self::NotReported,
            Wire::SplitDnsOff => Self::Off,
            Wire::SplitDnsChanging => Self::Changing,
            Wire::SplitDnsActive => Self::Active,
            Wire::SplitDnsPortInUse => Self::PortInUse,
            Wire::SplitDnsFailed => Self::Failed,
        }
    }
}
enum_conversion!(
    UnprotectedReason,
    proto::local_network_status::UnprotectedReason,
    Interrupted,
    OtherVpn,
    VpnPermissionMissing
);
enum_conversion!(
    MullvadTableProblem,
    proto::local_network_status::MullvadTableProblem,
    Refused,
    OwnedByAnother
);
enum_conversion!(
    SettingsSource,
    proto::local_network_status::SettingsSource,
    File,
    Copy,
    Defaults
);
enum_conversion!(
    InactiveReason,
    proto::LocalRuleInactiveReason,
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
    ObserverUnavailable
);
enum_conversion!(
    WifiUnknownReason,
    proto::connected_wifi::UnknownReason,
    PermissionMissing,
    LocationOff,
    NotOnWifi,
    MultipleWifi,
    Pending
);

#[cfg(test)]
mod tests {
    use super::*;
    use prost::Message;

    fn samples() -> Vec<LocalNetworkStatus> {
        let reasons = [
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
        ];
        let wifi = [
            ConnectedWifi::Known(SsidIdentity::from_bytes(vec![0, 255, 65, 32]).unwrap()),
            ConnectedWifi::Unknown(WifiUnknownReason::PermissionMissing),
            ConnectedWifi::Unknown(WifiUnknownReason::LocationOff),
            ConnectedWifi::Unknown(WifiUnknownReason::NotOnWifi),
            ConnectedWifi::Unknown(WifiUnknownReason::MultipleWifi),
            ConnectedWifi::Unknown(WifiUnknownReason::Pending),
        ];
        wifi.into_iter()
            .map(|current_wifi| LocalNetworkStatus {
                revision: u64::MAX,
                observation_sequence: 0,
                observer_available: true,
                forwarding: ForwardingAvailability::NotAvailable,
                current_wifi,
                rules: std::iter::once(LocalRuleStatus {
                    id: "00000000-0000-0000-0000-000000000000".parse().unwrap(),
                    state: RuleState::ConditionsMet,
                })
                .chain(reasons.into_iter().enumerate().map(|(i, reason)| {
                    LocalRuleStatus {
                        id: format!("00000000-0000-0000-0000-{:012x}", i + 1)
                            .parse()
                            .unwrap(),
                        state: RuleState::Inactive(reason),
                    }
                }))
                .collect(),
                unprotected: None,
                split_dns: SplitDnsState::NotReported,
                local_guard: LocalGuard::NotReported,
                settings_source: SettingsSource::File,
                blocked_dns: vec![],
                mullvad_table: None,
                ranges_direct: false,
                split_dns_answers: None,
            })
            .collect()
    }

    #[test]
    fn who_answers_listed_names_is_an_additional_field_that_others_leave_out() {
        let policy = Default::default();
        let servers = ["10.4.10.53", "fd00::53"].map(|server| server.parse().unwrap());
        for (number, way) in [
            (0, SplitDnsWay::Nobody),
            (1, SplitDnsWay::WireGuard),
            (2, SplitDnsWay::ThisNetwork),
            (3, SplitDnsWay::LocalRule),
            (4, SplitDnsWay::LikeOtherNames),
        ] {
            let answers = SplitDnsAnswers {
                way,
                servers: servers.into(),
            };
            assert!(!format!("{answers:?}").contains("10.4"));
            let sample = LocalNetworkStatus {
                split_dns_answers: Some(answers),
                ..LocalNetworkStatus::from_observation(&policy, None)
            };
            let encoded = proto::LocalNetworkStatus::from(&sample).encode_to_vec();
            let wire = proto::LocalNetworkStatus::decode(encoded.as_slice()).unwrap();
            assert_eq!(wire.split_dns_answers.as_ref().unwrap().way, number);
            assert_eq!(LocalNetworkStatus::try_from(wire.clone()).unwrap(), sample);
            for change in [
                |answers: &mut proto::SplitDnsAnswers| answers.way = 99,
                |answers: &mut proto::SplitDnsAnswers| answers.servers.push("home".into()),
            ] {
                let mut wire = wire.clone();
                change(wire.split_dns_answers.as_mut().unwrap());
                assert!(LocalNetworkStatus::try_from(wire).is_err());
            }
        }
        let without = LocalNetworkStatus::from_observation(&policy, None);
        let wire = proto::LocalNetworkStatus::from(&without);
        assert_eq!(wire.split_dns_answers, None);
    }

    #[test]
    fn unprotected_reasons_round_trip_and_unknown_ones_are_refused() {
        for reason in [
            UnprotectedReason::Interrupted,
            UnprotectedReason::OtherVpn,
            UnprotectedReason::VpnPermissionMissing,
        ] {
            let sample = LocalNetworkStatus {
                unprotected: Some(reason),
                ..samples().remove(0)
            };
            let encoded = proto::LocalNetworkStatus::from(&sample).encode_to_vec();
            let wire = proto::LocalNetworkStatus::decode(encoded.as_slice()).unwrap();
            assert_eq!(LocalNetworkStatus::try_from(wire).unwrap(), sample);
        }
        let mut wire = proto::LocalNetworkStatus::from(&samples()[0]);
        wire.unprotected = Some(99);
        assert!(LocalNetworkStatus::try_from(wire).is_err());
    }

    #[test]
    fn the_source_of_the_settings_round_trips_and_an_unknown_one_is_refused() {
        for source in [
            SettingsSource::File,
            SettingsSource::Copy,
            SettingsSource::Defaults,
        ] {
            let sample = samples().remove(0).with_settings_source(source);
            assert_eq!(sample.settings_source, source);
            let encoded = proto::LocalNetworkStatus::from(&sample).encode_to_vec();
            let wire = proto::LocalNetworkStatus::decode(encoded.as_slice()).unwrap();
            assert_eq!(LocalNetworkStatus::try_from(wire).unwrap(), sample);
        }
        let mut wire = proto::LocalNetworkStatus::from(&samples()[0]);
        wire.settings_source = 99;
        assert!(LocalNetworkStatus::try_from(wire).is_err());
    }

    #[test]
    fn local_status_all_variants_round_trip() {
        let fixtures = include_str!("../../../testdata/local-network-status.hex");
        let samples = samples();
        assert_eq!(fixtures.lines().count(), samples.len());
        for (sample, fixture) in samples.into_iter().zip(fixtures.lines()) {
            let wire = proto::LocalNetworkStatus::from(&sample);
            let encoded = wire.encode_to_vec();
            let hex: String = encoded.iter().map(|byte| format!("{byte:02x}")).collect();
            assert_eq!(hex, fixture);
            let wire = proto::LocalNetworkStatus::decode(encoded.as_slice()).unwrap();
            assert_eq!(LocalNetworkStatus::try_from(wire.clone()).unwrap(), sample);
            let event = proto::DaemonEvent {
                event: Some(proto::daemon_event::Event::LocalNetworkStatus(wire)),
            };
            let event = proto::DaemonEvent::decode(event.encode_to_vec().as_slice()).unwrap();
            assert!(
                matches!(crate::client::DaemonEvent::try_from(event.event.unwrap()).unwrap(), crate::client::DaemonEvent::LocalNetworkStatus(status) if status == sample)
            );
        }
    }

    #[test]
    fn source_observation_identity_is_additive_and_lossless() {
        let mut sample = samples().remove(0);
        assert_eq!(sample.observation_sequence, 0);
        sample.observation_sequence = 97;
        let encoded = proto::LocalNetworkStatus::from(&sample).encode_to_vec();
        assert!(encoded.ends_with(&[0x30, 97])); // Additive field 6.
        assert_eq!(
            LocalNetworkStatus::try_from(
                proto::LocalNetworkStatus::decode(encoded.as_slice()).unwrap()
            )
            .unwrap(),
            sample
        );
    }

    /// Android 0.1.1 already reads it.
    #[test]
    fn unprotected_keeps_its_published_field_and_numbers() {
        let mut sample = samples().remove(0);
        for (number, reason) in [
            (0, UnprotectedReason::Interrupted),
            (1, UnprotectedReason::OtherVpn),
            (2, UnprotectedReason::VpnPermissionMissing),
        ] {
            sample.unprotected = Some(reason);
            let encoded = proto::LocalNetworkStatus::from(&sample).encode_to_vec();
            assert!(encoded.ends_with(&[0x38, number])); // Field 7.
            let wire = proto::LocalNetworkStatus::decode(encoded.as_slice()).unwrap();
            assert_eq!(LocalNetworkStatus::try_from(wire).unwrap(), sample);
        }
    }

    #[test]
    fn split_dns_is_an_additional_field_that_older_ones_leave_out() {
        let mut sample = samples().remove(0);
        for state in [
            SplitDnsState::Off,
            SplitDnsState::Changing,
            SplitDnsState::Active,
            SplitDnsState::PortInUse,
            SplitDnsState::Failed,
        ] {
            sample.split_dns = state;
            let encoded = proto::LocalNetworkStatus::from(&sample).encode_to_vec();
            let (rest, field) = encoded.split_at(encoded.len() - 2);
            assert_eq!(field[0], 0x40); // Field 8.
            let decode = |bytes| {
                let wire = proto::LocalNetworkStatus::decode(bytes).unwrap();
                LocalNetworkStatus::try_from(wire).unwrap()
            };
            assert_eq!(decode(encoded.as_slice()), sample);
            assert_eq!(decode(rest).split_dns, SplitDnsState::NotReported);
        }
    }

    #[test]
    fn blocked_dns_servers_round_trip_and_invalid_ones_are_refused() {
        let reasons = [
            BlockedDnsReason::SameDomain("lab.home.example".to_owned()),
            BlockedDnsReason::OneLabel("nas".to_owned()),
            BlockedDnsReason::EarlierLookups,
        ];
        let servers = reasons.into_iter().zip([None, Some("corp"), None]);
        let servers = servers.map(|(reason, connection)| BlockedDnsServer {
            address: "[2001:db8::1]:853".parse().unwrap(),
            connection: connection.map(str::to_owned),
            reason,
        });
        let sample = LocalNetworkStatus {
            blocked_dns: servers.collect(),
            ..samples().remove(0)
        };
        assert!(!format!("{sample:?}").contains("example"));
        let encoded = proto::LocalNetworkStatus::from(&sample).encode_to_vec();
        let wire = proto::LocalNetworkStatus::decode(encoded.as_slice()).unwrap();
        assert_eq!(LocalNetworkStatus::try_from(wire.clone()).unwrap(), sample);
        for change in [
            |server: &mut proto::BlockedDnsServer| server.reason = 99,
            |server: &mut proto::BlockedDnsServer| server.address = "192.0.2.1".to_owned(),
        ] {
            let mut wire = wire.clone();
            change(&mut wire.blocked_dns[0]);
            assert!(LocalNetworkStatus::try_from(wire).is_err());
        }
    }

    #[test]
    fn that_the_ranges_go_directly_is_an_additional_field_that_others_leave_out() {
        let policy = Default::default();
        for ranges_direct in [true, false] {
            let sample = LocalNetworkStatus {
                ranges_direct,
                ..LocalNetworkStatus::from_observation(&policy, None)
            };
            let encoded = proto::LocalNetworkStatus::from(&sample).encode_to_vec();
            assert_eq!(encoded.ends_with(&[13 << 3, 1]), ranges_direct);
            let decoded = proto::LocalNetworkStatus::decode(encoded.as_slice()).unwrap();
            let read = LocalNetworkStatus::try_from(decoded).unwrap();
            assert_eq!(read.ranges_direct, ranges_direct);
        }
    }

    #[test]
    fn a_missing_mullvad_table_is_an_additional_field_that_others_leave_out() {
        for (number, problem) in [
            (0, MullvadTableProblem::Refused),
            (1, MullvadTableProblem::OwnedByAnother),
        ] {
            let sample = LocalNetworkStatus {
                mullvad_table: Some(problem),
                ..samples().remove(0)
            };
            let encoded = proto::LocalNetworkStatus::from(&sample).encode_to_vec();
            let (rest, field) = encoded.split_at(encoded.len() - 2);
            assert_eq!(field, [0x60, number]); // Field 12.
            for (bytes, expected) in [(&encoded[..], Some(problem)), (rest, None)] {
                let wire = proto::LocalNetworkStatus::decode(bytes).unwrap();
                let status = LocalNetworkStatus::try_from(wire).unwrap();
                assert_eq!(status.mullvad_table, expected);
            }
        }
        let mut wire = proto::LocalNetworkStatus::from(&samples()[0]);
        wire.mullvad_table = Some(99);
        assert!(LocalNetworkStatus::try_from(wire).is_err());
    }

    #[test]
    fn the_guard_is_an_additional_field_that_older_ones_leave_out() {
        let mut sample = samples().remove(0);
        for guard in [
            LocalGuard::Closed,
            LocalGuard::System,
            LocalGuard::BestEffort,
            LocalGuard::SeveralCables,
        ] {
            sample.local_guard = guard;
            let encoded = proto::LocalNetworkStatus::from(&sample).encode_to_vec();
            let (rest, field) = encoded.split_at(encoded.len() - 2);
            assert_eq!(field[0], 0x48); // Field 9.
            let decode = |bytes| {
                let wire = proto::LocalNetworkStatus::decode(bytes).unwrap();
                LocalNetworkStatus::try_from(wire).unwrap()
            };
            assert_eq!(decode(encoded.as_slice()), sample);
            assert_eq!(decode(rest).local_guard, LocalGuard::NotReported);
        }
    }

    #[test]
    fn forwarding_values_and_rule_states_round_trip_without_changing_legacy_fixtures() {
        for availability in [
            ForwardingAvailability::NotAvailable,
            ForwardingAvailability::Off,
            ForwardingAvailability::Active,
            ForwardingAvailability::PausedWhileConnected,
            ForwardingAvailability::Failed,
        ] {
            for state in [
                RuleState::ConditionsMet,
                RuleState::Forwarding,
                RuleState::Inactive(InactiveReason::ObserverUnavailable),
            ] {
                let mut sample = samples().remove(0);
                sample.forwarding = availability;
                sample.rules[0].state = state;
                let encoded = proto::LocalNetworkStatus::from(&sample).encode_to_vec();
                let wire = proto::LocalNetworkStatus::decode(encoded.as_slice()).unwrap();
                assert_eq!(LocalNetworkStatus::try_from(wire).unwrap(), sample);
            }
        }
        let mut wire = proto::LocalNetworkStatus::from(&samples()[0]);
        wire.rules[0].state = proto::local_rule_status::State::Forwarding as i32;
        wire.rules[0].reason = Some(0);
        assert!(LocalNetworkStatus::try_from(wire).is_err());
    }

    #[test]
    fn local_status_rejects_incoherent_or_unknown_wire_values_without_payloads() {
        let original = proto::LocalNetworkStatus::from(&samples()[0]);
        for case in 0..7 {
            let mut wire = original.clone();
            match case {
                0 => wire.forwarding = 99,
                1 => wire.current_wifi = None,
                2 => {
                    wire.current_wifi.as_mut().unwrap().identity =
                        Some(proto::connected_wifi::Identity::Ssid(vec![]))
                }
                3 => wire.rules[0].reason = Some(0),
                4 => wire.rules[1].reason = None,
                5 => wire.split_dns = 99,
                _ => wire.rules[1].reason = Some(99),
            }
            let error = LocalNetworkStatus::try_from(wire).unwrap_err();
            assert!(!format!("{error:?}").contains("00ff"));
        }
    }
}
