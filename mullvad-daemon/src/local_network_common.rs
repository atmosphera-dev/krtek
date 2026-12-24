use mullvad_types::settings::local_network_access::status::LocalNetworkStatus;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TunnelPhase {
    Disconnected,
    Connecting,
    Connected,
    Disconnecting,
    Error,
}

impl From<&mullvad_types::states::TunnelState> for TunnelPhase {
    fn from(state: &mullvad_types::states::TunnelState) -> Self {
        use mullvad_types::states::TunnelState;
        match state {
            TunnelState::Disconnected { .. } => Self::Disconnected,
            TunnelState::Connecting { .. } => Self::Connecting,
            TunnelState::Connected { .. } => Self::Connected,
            TunnelState::Disconnecting(_) => Self::Disconnecting,
            TunnelState::Error(_) => Self::Error,
        }
    }
}

/// Track queued commands until the TSM has observed and joined them. This is
/// shutdown bookkeeping, not a second owner of normal reconnect ordering.
#[derive(Default)]
pub struct ConnectContinuation {
    requested: bool,
    observed_initial: bool,
    joined: bool,
}

impl ConnectContinuation {
    pub fn joined(&self) -> bool {
        self.observed_initial && self.joined
    }
    pub fn disconnected_and_joined(&self, state: &mullvad_types::states::TunnelState) -> bool {
        state.is_disconnected() && self.joined()
    }
    pub fn connect(&mut self) {
        self.requested = true;
    }
    pub fn disconnect(&mut self) {
        self.requested = false;
    }
    pub fn observe(&mut self, phase: TunnelPhase) {
        self.observed_initial = true;
        self.joined = phase == TunnelPhase::Disconnected;
    }
    pub(super) fn take_connect(&mut self) -> bool {
        let requested = std::mem::take(&mut self.requested);
        if requested {
            self.joined = false;
        }
        requested
    }
}

pub(super) fn publish_status(
    current: &mut LocalNetworkStatus,
    mut sample: LocalNetworkStatus,
) -> Option<LocalNetworkStatus> {
    sample.revision = current.revision;
    if sample == *current {
        return None;
    }
    sample.revision = sample
        .revision
        .checked_add(1)
        .expect("local status revision exhausted");
    *current = sample.clone();
    Some(sample)
}
