use crate::WireGuardIntent;
use mullvad_types::settings::local_network_access::home_tunnel::{
    HomeConditionDecision, HomeConditionNetwork, HomeTunnelProblem, HomeTunnelState,
    HomeTunnelStatus,
};

impl WireGuardIntent {
    /// The current status, and whether it differs from the last one. Only then
    /// is its revision one higher.
    ///
    /// The live facts are asked for only if nothing stronger applies. No
    /// carrier means that one is still being prepared. `problem` is what keeps it from connecting.
    pub fn sample_status(
        &mut self,
        mullvad_verified: impl FnOnce() -> bool,
        carrier: impl FnOnce() -> Option<HomeTunnelState>,
        problem: Option<HomeTunnelProblem>,
    ) -> (HomeTunnelStatus, bool) {
        let state = self.state(mullvad_verified, carrier);
        // In every other state it is not what the tunnel waits for.
        let is_trying = matches!(
            state,
            HomeTunnelState::Connecting | HomeTunnelState::CarrierFailed
        );
        let problem = problem.filter(|_| is_trying);
        let network = self
            .has_profile
            .then(|| HomeConditionNetwork::from_observation(&self.observation))
            .flatten();
        if let Some(previous) = &self.status
            && previous.state == state
            && previous.problem == problem
            && previous.network == network
        {
            return (previous.clone(), false);
        }
        let status = HomeTunnelStatus {
            revision: self.status.as_ref().map_or(1, |previous| {
                previous
                    .revision
                    .checked_add(1)
                    .expect("Home status revision")
            }),
            state,
            problem,
            network,
        };
        self.status = Some(status.clone());
        (status, true)
    }

    /// The first reason that applies. Unlike [`Self::sample_status`], this leaves a change for
    /// the one who reports it.
    pub fn state(
        &self,
        mullvad_verified: impl FnOnce() -> bool,
        carrier: impl FnOnce() -> Option<HomeTunnelState>,
    ) -> HomeTunnelState {
        if self.stopped {
            return HomeTunnelState::Inactive;
        }
        if self.settings_unusable {
            return HomeTunnelState::CredentialsUnavailable;
        }
        let Some(profile) = &self.profile else {
            return HomeTunnelState::Inactive;
        };
        match &self.decision {
            HomeConditionDecision::Pause(reason) => {
                return HomeTunnelState::PausedByCondition {
                    reason: reason.clone(),
                };
            }
            HomeConditionDecision::WaitForNetwork => return HomeTunnelState::WaitingForNetwork,
            HomeConditionDecision::Allow => {}
        }
        if profile.route_through_mullvad && !mullvad_verified() {
            // The committed policy is visible while its new worker is still
            // loading credentials or joining the previous carrier.
            HomeTunnelState::WaitingForMullvad
        } else if self.credentials_unavailable {
            HomeTunnelState::CredentialsUnavailable
        } else {
            carrier().unwrap_or(HomeTunnelState::Connecting)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::home_profile;
    use mullvad_types::settings::local_network_access::{
        eligibility::SelectedNetwork,
        home_tunnel::{HomeConditionTransport, HomePauseReason, HomeTunnel},
    };

    fn unasked<T>() -> T {
        panic!("a stronger reason applies")
    }

    #[test]
    fn the_strongest_reason_is_shown_and_weaker_facts_are_not_asked_for() {
        use HomeTunnelState::*;
        // Every reason at once, then remove the strongest one each time.
        let mut intent = WireGuardIntent {
            stopped: true,
            settings_unusable: true,
            profile: Some(HomeTunnel {
                route_through_mullvad: true,
                ..home_profile(true)
            }),
            decision: HomeConditionDecision::Pause(HomePauseReason::NoMatch),
            credentials_unavailable: true,
            ..Default::default()
        };
        assert_eq!(intent.state(unasked, unasked), Inactive);
        intent.stopped = false;
        assert_eq!(intent.state(unasked, unasked), CredentialsUnavailable);
        intent.settings_unusable = false;
        assert_eq!(
            intent.state(unasked, unasked),
            PausedByCondition {
                reason: HomePauseReason::NoMatch
            }
        );
        intent.decision = HomeConditionDecision::WaitForNetwork;
        assert_eq!(intent.state(unasked, unasked), WaitingForNetwork);
        intent.decision = HomeConditionDecision::Allow;
        assert_eq!(intent.state(|| false, unasked), WaitingForMullvad);
        assert_eq!(intent.state(|| true, unasked), CredentialsUnavailable);
        intent.credentials_unavailable = false;
        assert_eq!(intent.state(|| true, || None), Connecting);
        assert_eq!(intent.state(|| true, || Some(CarrierFailed)), CarrierFailed);
        intent.profile.as_mut().unwrap().route_through_mullvad = false;
        assert_eq!(
            intent.state(unasked, || Some(WaitingForMullvad)),
            WaitingForMullvad
        );
        intent.profile = None;
        assert_eq!(intent.state(unasked, unasked), Inactive);
        // A tunnel that is off is not in the intent, but its settings are still checked.
        intent.settings_unusable = true;
        assert_eq!(intent.state(unasked, unasked), CredentialsUnavailable);
    }

    #[test]
    fn only_a_changed_state_or_network_gets_a_new_revision() {
        let mut intent = WireGuardIntent {
            profile: Some(home_profile(true)),
            ..Default::default()
        };
        let sample = |intent: &mut WireGuardIntent, carrier| {
            let (status, changed) = intent.sample_status(unasked, || carrier, None);
            (status.revision, changed, status.network.is_some())
        };
        assert_eq!(sample(&mut intent, None), (1, true, false));
        assert_eq!(
            sample(&mut intent, Some(HomeTunnelState::Connecting)),
            (1, false, false)
        );
        assert_eq!(
            sample(&mut intent, Some(HomeTunnelState::CarrierFailed)),
            (2, true, false)
        );

        // The network is shown only while a tunnel is saved.
        intent.observation.selected_home = Some(SelectedNetwork {
            handle: 1,
            transport: HomeConditionTransport::Ethernet,
            addresses: vec!["10.4.1.2/16".parse().unwrap()],
        });
        let failed = || Some(HomeTunnelState::CarrierFailed);
        assert_eq!(sample(&mut intent, failed()), (2, false, false));
        intent.has_profile = true;
        assert_eq!(sample(&mut intent, failed()), (3, true, true));
        assert_eq!(sample(&mut intent, failed()), (3, false, true));
    }

    #[test]
    fn a_problem_is_shown_only_while_the_tunnel_connects() {
        let mut intent = WireGuardIntent {
            profile: Some(home_profile(true)),
            ..Default::default()
        };
        let problem = Some(HomeTunnelProblem::KeysUnreadable);
        let mut sample = |carrier, problem| {
            let (status, changed) = intent.sample_status(unasked, || carrier, problem);
            (status.problem, status.revision, changed)
        };
        assert_eq!(sample(None, None), (None, 1, true));
        assert_eq!(sample(None, problem), (problem, 2, true));
        assert_eq!(sample(None, problem), (problem, 2, false));
        let connected = HomeTunnelState::Connected {
            last_handshake_unix_seconds: 1,
        };
        assert_eq!(sample(Some(connected), problem), (None, 3, true));
        let gone = HomeTunnelState::CredentialsUnavailable;
        assert_eq!(sample(Some(gone), problem), (None, 4, true));
        let refused = Some(HomeTunnelProblem::SystemRefused);
        let failed = HomeTunnelState::CarrierFailed;
        assert_eq!(sample(Some(failed), refused), (refused, 5, true));
    }

    #[test]
    fn reading_the_state_leaves_a_change_for_the_one_who_reports_it() {
        let mut intent = WireGuardIntent {
            settings_unusable: true,
            ..Default::default()
        };
        assert!(intent.sample_status(unasked, unasked, None).1);
        intent.settings_unusable = false;
        assert_eq!(intent.state(unasked, unasked), HomeTunnelState::Inactive);
        let (status, changed) = intent.sample_status(unasked, unasked, None);
        assert_eq!(
            (status.state, status.revision, changed),
            (HomeTunnelState::Inactive, 2, true)
        );
    }
}
