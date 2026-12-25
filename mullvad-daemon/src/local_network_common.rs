pub use krtek_private_paths::TunnelPhase;
pub(super) use krtek_private_paths::publish_status;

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
