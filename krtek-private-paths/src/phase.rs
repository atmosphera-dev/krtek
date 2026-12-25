use mullvad_types::states::TunnelState;

/// Where Mullvad's own tunnel is, without its details.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TunnelPhase {
    Disconnected,
    Connecting,
    Connected,
    Disconnecting,
    Error,
}

impl From<&TunnelState> for TunnelPhase {
    fn from(state: &TunnelState) -> Self {
        match state {
            TunnelState::Disconnected { .. } => Self::Disconnected,
            TunnelState::Connecting { .. } => Self::Connecting,
            TunnelState::Connected { .. } => Self::Connected,
            TunnelState::Disconnecting(_) => Self::Disconnecting,
            TunnelState::Error(_) => Self::Error,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tunnel_state_has_its_own_phase() {
        let endpoint = r#"{
            "address": "192.0.2.1:51820", "protocol": "udp", "quantum_resistant": false,
            "obfuscation": null, "entry_endpoint": null, "tunnel_interface": null, "daita": false
        }"#;
        let connection =
            format!(r#"{{"endpoint": {endpoint}, "location": null, "feature_indicators": []}}"#);
        // As JSON, because the fields differ per platform.
        for (state, details, phase) in [
            (
                "disconnected",
                r#"{"location": null, "locked_down": false}"#,
                TunnelPhase::Disconnected,
            ),
            ("connecting", &connection, TunnelPhase::Connecting),
            ("connected", &connection, TunnelPhase::Connected),
            ("disconnecting", r#""nothing""#, TunnelPhase::Disconnecting),
            (
                "error",
                r#"{"cause": {"reason": "is_offline"}, "block_failure": null}"#,
                TunnelPhase::Error,
            ),
        ] {
            let state: TunnelState =
                serde_json::from_str(&format!(r#"{{"state": "{state}", "details": {details}}}"#))
                    .unwrap();
            assert_eq!(TunnelPhase::from(&state), phase);
        }
    }
}
