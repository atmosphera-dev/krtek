use super::FromProtobufTypeError;
use crate::types::{self as proto, home_tunnel_status as wire};
use mullvad_types::settings::local_network_access::SsidIdentity;
use mullvad_types::settings::local_network_access::home_tunnel::{
    GroupNetwork, HomeConditionGroup, HomeConditionNetwork, HomeConditionTransport,
    HomePauseReason, HomeTunnelProblem, HomeTunnelState, HomeTunnelStatus,
};

impl From<HomeTunnelStatus> for proto::HomeTunnelStatus {
    fn from(status: HomeTunnelStatus) -> Self {
        let state = match status.state {
            HomeTunnelState::Inactive => wire::State::Inactive(()),
            HomeTunnelState::Connecting => wire::State::Connecting(()),
            HomeTunnelState::Connected {
                last_handshake_unix_seconds,
            } => wire::State::LastHandshakeUnixSeconds(last_handshake_unix_seconds),
            HomeTunnelState::CredentialsUnavailable => {
                wire::State::Error(wire::Error::CredentialsUnavailable.into())
            }
            HomeTunnelState::CarrierFailed => wire::State::Error(wire::Error::CarrierFailed.into()),
            HomeTunnelState::WaitingForMullvad => {
                wire::State::Error(wire::Error::WaitingForMullvad.into())
            }
            HomeTunnelState::PausedByCondition { reason } => {
                wire::State::PausedByCondition(reason.into())
            }
            HomeTunnelState::WaitingForNetwork => wire::State::WaitingForNetwork(()),
        };
        Self {
            revision: status.revision,
            state: Some(state),
            network: status.network.map(Into::into),
            problem: status
                .problem
                .map_or(wire::Problem::NoProblem, Into::into)
                .into(),
        }
    }
}

impl From<HomeTunnelProblem> for wire::Problem {
    fn from(problem: HomeTunnelProblem) -> Self {
        match problem {
            HomeTunnelProblem::KeysUnreadable => Self::KeysUnreadable,
            HomeTunnelProblem::ServerNotFound => Self::ServerNotFound,
            HomeTunnelProblem::NoNetwork => Self::NoNetwork,
            HomeTunnelProblem::NoAnswer => Self::NoAnswer,
            HomeTunnelProblem::SystemRefused => Self::SystemRefused,
            HomeTunnelProblem::ConfigurationUnusable => Self::ConfigurationUnusable,
            HomeTunnelProblem::MullvadNotConnected => Self::MullvadNotConnected,
        }
    }
}

/// One that only a newer service knows is none.
fn problem(problem: i32) -> Option<HomeTunnelProblem> {
    Some(match wire::Problem::try_from(problem).unwrap_or_default() {
        wire::Problem::NoProblem => return None,
        wire::Problem::KeysUnreadable => HomeTunnelProblem::KeysUnreadable,
        wire::Problem::ServerNotFound => HomeTunnelProblem::ServerNotFound,
        wire::Problem::NoNetwork => HomeTunnelProblem::NoNetwork,
        wire::Problem::NoAnswer => HomeTunnelProblem::NoAnswer,
        wire::Problem::SystemRefused => HomeTunnelProblem::SystemRefused,
        wire::Problem::ConfigurationUnusable => HomeTunnelProblem::ConfigurationUnusable,
        wire::Problem::MullvadNotConnected => HomeTunnelProblem::MullvadNotConnected,
    })
}

impl TryFrom<proto::HomeTunnelStatus> for HomeTunnelStatus {
    type Error = FromProtobufTypeError;

    fn try_from(status: proto::HomeTunnelStatus) -> Result<Self, Self::Error> {
        let invalid = || FromProtobufTypeError::invalid_argument("invalid Home status");
        let state = match status.state.ok_or_else(invalid)? {
            wire::State::Inactive(()) => HomeTunnelState::Inactive,
            wire::State::Connecting(()) => HomeTunnelState::Connecting,
            // Positive Unix seconds in the range supported by java.time.Instant.
            wire::State::LastHandshakeUnixSeconds(seconds)
                if (1..=31_556_889_864_403_199).contains(&seconds) =>
            {
                HomeTunnelState::Connected {
                    last_handshake_unix_seconds: seconds,
                }
            }
            wire::State::Error(error) => match wire::Error::try_from(error) {
                Ok(wire::Error::CredentialsUnavailable) => HomeTunnelState::CredentialsUnavailable,
                Ok(wire::Error::CarrierFailed) => HomeTunnelState::CarrierFailed,
                Ok(wire::Error::WaitingForMullvad) => HomeTunnelState::WaitingForMullvad,
                _ => return Err(invalid()),
            },
            wire::State::PausedByCondition(pause) => HomeTunnelState::PausedByCondition {
                reason: pause.try_into()?,
            },
            wire::State::WaitingForNetwork(()) => HomeTunnelState::WaitingForNetwork,
            _ => return Err(invalid()),
        };
        if status.revision == 0 {
            return Err(invalid());
        }
        Ok(Self {
            revision: status.revision,
            state,
            problem: problem(status.problem),
            network: status
                .network
                .map(HomeConditionNetwork::try_from)
                .transpose()?,
        })
    }
}

impl From<HomePauseReason> for proto::HomeConditionPause {
    fn from(reason: HomePauseReason) -> Self {
        use proto::home_condition_pause::Reason;
        let reason = match reason {
            // Old clients know these two.
            HomePauseReason::MatchingGroup(group) => match (&group.network, group.cidr) {
                (GroupNetwork::Wifi(ssid), None) => Reason::MatchingSsidHex(ssid.encoded_bytes()),
                (GroupNetwork::Any, Some(cidr)) => Reason::MatchingCidr(cidr.to_string()),
                _ => Reason::MatchingGroup((&group).into()),
            },
            HomePauseReason::NoMatch => Reason::NoMatch(()),
            HomePauseReason::Unknown => Reason::Unknown(()),
        };
        Self {
            reason: Some(reason),
        }
    }
}

impl TryFrom<proto::HomeConditionPause> for HomePauseReason {
    type Error = FromProtobufTypeError;

    fn try_from(pause: proto::HomeConditionPause) -> Result<Self, Self::Error> {
        use proto::home_condition_pause::Reason;
        let invalid = || FromProtobufTypeError::invalid_argument("invalid Home pause reason");
        Ok(match pause.reason.ok_or_else(invalid)? {
            Reason::MatchingSsidHex(ssid) => {
                let ssid = SsidIdentity::from_encoded_bytes(&ssid).ok_or_else(invalid)?;
                Self::MatchingGroup(HomeConditionGroup {
                    network: GroupNetwork::Wifi(ssid),
                    cidr: None,
                })
            }
            Reason::MatchingCidr(cidr) => Self::MatchingGroup(HomeConditionGroup {
                network: GroupNetwork::Any,
                cidr: Some(super::arg_from_str(&cidr, "invalid Home pause prefix")?),
            }),
            Reason::MatchingGroup(group) => Self::MatchingGroup(group.try_into()?),
            Reason::NoMatch(()) => Self::NoMatch,
            Reason::Unknown(()) => Self::Unknown,
        })
    }
}

impl From<HomeConditionNetwork> for proto::HomeConditionNetwork {
    fn from(network: HomeConditionNetwork) -> Self {
        use proto::home_condition_network::Transport;
        let transport = match network.transport {
            HomeConditionTransport::Wifi => Transport::Wifi,
            HomeConditionTransport::Ethernet => Transport::Ethernet,
            HomeConditionTransport::Cellular => Transport::Cellular,
            HomeConditionTransport::Other => Transport::Other,
        };
        Self {
            transport: transport.into(),
            ssid_hex: network.ssid.as_ref().map(SsidIdentity::encoded_bytes),
            addresses: network.addresses.iter().map(ToString::to_string).collect(),
        }
    }
}

impl TryFrom<proto::HomeConditionNetwork> for HomeConditionNetwork {
    type Error = FromProtobufTypeError;

    fn try_from(network: proto::HomeConditionNetwork) -> Result<Self, Self::Error> {
        use proto::home_condition_network::Transport;
        let invalid = || FromProtobufTypeError::invalid_argument("invalid Home observed network");
        let transport = match Transport::try_from(network.transport).map_err(|_| invalid())? {
            Transport::Wifi => HomeConditionTransport::Wifi,
            Transport::Ethernet => HomeConditionTransport::Ethernet,
            Transport::Cellular => HomeConditionTransport::Cellular,
            Transport::Other => HomeConditionTransport::Other,
        };
        Ok(Self {
            transport,
            ssid: network
                .ssid_hex
                .as_deref()
                .map(|text| SsidIdentity::from_encoded_bytes(text).ok_or_else(invalid))
                .transpose()?,
            addresses: network
                .addresses
                .iter()
                .map(|address| super::arg_from_str(address, "invalid Home observed address"))
                .collect::<Result<_, _>>()?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wifi() -> GroupNetwork {
        GroupNetwork::Wifi(SsidIdentity::from_bytes(b"Home Wi-Fi".to_vec()).unwrap())
    }

    fn paused(network: GroupNetwork, cidr: Option<&str>) -> HomeTunnelState {
        let cidr = cidr.map(|cidr| cidr.parse().unwrap());
        HomeTunnelState::PausedByCondition {
            reason: HomePauseReason::MatchingGroup(HomeConditionGroup { network, cidr }),
        }
    }

    #[test]
    fn old_clients_get_the_reasons_that_they_know() {
        use proto::home_condition_pause::Reason;
        let reason = |network, cidr| match paused(network, cidr) {
            HomeTunnelState::PausedByCondition { reason } => {
                proto::HomeConditionPause::from(reason).reason.unwrap()
            }
            _ => unreachable!(),
        };
        const RANGE: Option<&str> = Some("10.4.0.0/16");
        assert!(matches!(reason(wifi(), None), Reason::MatchingSsidHex(_)));
        assert!(matches!(
            reason(GroupNetwork::Any, RANGE),
            Reason::MatchingCidr(_)
        ));
        for (network, cidr) in [
            (wifi(), RANGE),
            (GroupNetwork::Ethernet, RANGE),
            (GroupNetwork::Ethernet, None),
            (GroupNetwork::AnyWifi, None),
        ] {
            assert!(matches!(reason(network, cidr), Reason::MatchingGroup(_)));
        }
    }

    #[test]
    fn home_tunnel_status_round_trips_all_observations() {
        for state in [
            HomeTunnelState::Inactive,
            HomeTunnelState::Connecting,
            HomeTunnelState::Connected {
                last_handshake_unix_seconds: 1_700_000_000,
            },
            HomeTunnelState::CredentialsUnavailable,
            HomeTunnelState::CarrierFailed,
            HomeTunnelState::WaitingForMullvad,
            HomeTunnelState::WaitingForNetwork,
            paused(wifi(), None),
            paused(GroupNetwork::Any, Some("10.4.200.0/24")),
            paused(wifi(), Some("10.4.200.0/24")),
            paused(GroupNetwork::AnyWifi, None),
            paused(GroupNetwork::Ethernet, Some("10.4.200.0/24")),
            HomeTunnelState::PausedByCondition {
                reason: HomePauseReason::NoMatch,
            },
            HomeTunnelState::PausedByCondition {
                reason: HomePauseReason::Unknown,
            },
        ] {
            let status = HomeTunnelStatus {
                revision: u64::MAX,
                state,
                problem: None,
                network: Some(HomeConditionNetwork {
                    transport: HomeConditionTransport::Wifi,
                    ssid: SsidIdentity::from_bytes(b"Home Wi-Fi".to_vec()),
                    addresses: vec!["10.4.200.42/24".parse().unwrap()],
                }),
            };
            assert_eq!(
                HomeTunnelStatus::try_from(proto::HomeTunnelStatus::from(status.clone())).unwrap(),
                status
            );
        }
    }

    #[test]
    fn a_problem_that_is_not_known_here_is_left_out() {
        use HomeTunnelProblem::*;
        for known in [
            None,
            Some(KeysUnreadable),
            Some(ServerNotFound),
            Some(NoNetwork),
            Some(NoAnswer),
            Some(SystemRefused),
            Some(ConfigurationUnusable),
            Some(MullvadNotConnected),
        ] {
            let status = HomeTunnelStatus {
                revision: 1,
                state: HomeTunnelState::Connecting,
                problem: known,
                network: None,
            };
            let mut sent = proto::HomeTunnelStatus::from(status.clone());
            assert_eq!(HomeTunnelStatus::try_from(sent.clone()).unwrap(), status);
            sent.problem = 99;
            assert_eq!(HomeTunnelStatus::try_from(sent).unwrap().problem, None);
        }
    }

    #[test]
    fn home_tunnel_status_rejects_malformed_samples() {
        for (revision, state) in [
            (0, Some(wire::State::Inactive(()))),
            (1, None),
            (1, Some(wire::State::LastHandshakeUnixSeconds(0))),
            (1, Some(wire::State::LastHandshakeUnixSeconds(i64::MAX))),
            (1, Some(wire::State::Error(0))),
            (1, Some(wire::State::Error(99))),
            (
                1,
                Some(wire::State::PausedByCondition(
                    proto::HomeConditionPause::default(),
                )),
            ),
        ] {
            assert!(
                HomeTunnelStatus::try_from(proto::HomeTunnelStatus {
                    revision,
                    state,
                    ..Default::default()
                })
                .is_err()
            );
        }
    }
}
