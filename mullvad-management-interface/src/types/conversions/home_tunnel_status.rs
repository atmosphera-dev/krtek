use super::FromProtobufTypeError;
use crate::types::{self as proto, home_tunnel_status as wire};
use mullvad_types::settings::local_network_access::home_tunnel::{
    HomeTunnelState, HomeTunnelStatus,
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
        };
        Self {
            revision: status.revision,
            state: Some(state),
        }
    }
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
            _ => return Err(invalid()),
        };
        if status.revision == 0 {
            return Err(invalid());
        }
        Ok(Self {
            revision: status.revision,
            state,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        ] {
            let status = HomeTunnelStatus {
                revision: u64::MAX,
                state,
            };
            assert_eq!(
                HomeTunnelStatus::try_from(proto::HomeTunnelStatus::from(status)).unwrap(),
                status
            );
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
        ] {
            assert!(
                HomeTunnelStatus::try_from(proto::HomeTunnelStatus { revision, state }).is_err()
            );
        }
    }
}
