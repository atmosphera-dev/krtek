use mullvad_types::settings::local_network_access::home_tunnel::HomeConditionDecision;

/// Keep the previous decision while the Wi-Fi name is still pending. A missing
/// name can pause the tunnel, but never resume it.
pub fn home_decision_after_observation(
    previous: &HomeConditionDecision,
    next: HomeConditionDecision,
    wifi_identity_pending: bool,
) -> HomeConditionDecision {
    if wifi_identity_pending && next == HomeConditionDecision::Allow {
        previous.clone()
    } else {
        next
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn incomplete_wifi_observation_cannot_resume_a_conditionally_paused_worker() {
        use mullvad_types::settings::local_network_access::home_tunnel::HomePauseReason;
        let paused = HomeConditionDecision::Pause(HomePauseReason::NoMatch);
        let allow = HomeConditionDecision::Allow;
        assert_eq!(
            home_decision_after_observation(&paused, allow.clone(), true),
            paused
        );
        assert_eq!(
            home_decision_after_observation(&paused, allow.clone(), false),
            allow
        );
        assert_eq!(
            home_decision_after_observation(&allow, paused.clone(), true),
            paused
        );
    }
}
