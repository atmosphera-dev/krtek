//! Turns settings and Mullvad's state into plans. No system code.

use super::observation::Observed;
use krtek_private_paths::{
    Cause, ImplementationStatus, IntentChange, OtherDns, PathInputs, Plan, RangesAtHome,
    TunnelPhase, WireGuardIntent, other_dns,
};
use mullvad_types::{
    settings::local_network_access::{
        LocalNetworkAccess, home_tunnel::HomeTunnelStatus, status::LocalNetworkStatus,
    },
    states::TargetState,
};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// The one owner of what is wanted. A plan is handed on under the lock it was made under, so
/// plans arrive in their order, and an old one can't undo the restriction of a newer one.
pub struct Policy(Mutex<State>);

struct State {
    inputs: PathInputs,
    intent: WireGuardIntent,
    other_dns: OtherDns,
    plan: Arc<Plan>,
    /// How often the networks were looked at.
    samples: i64,
}

impl State {
    fn new_plan(&mut self) {
        self.plan = Arc::new(self.next_plan());
    }

    fn next_plan(&self) -> Plan {
        Plan::new(
            self.plan.revision + 1,
            &self.inputs,
            &self.intent,
            self.other_dns,
        )
    }
}

impl Policy {
    pub fn new(policy: &LocalNetworkAccess) -> Self {
        // The guard in the kernel closes the network before another one gets a packet.
        let inputs = PathInputs::new(policy).with_ranges_at_home(RangesAtHome::Direct);
        let mut intent = WireGuardIntent::default();
        // Nobody has seen a status yet, and no tunnel runs.
        let _ = intent.commit(policy);
        let other_dns = OtherDns::Nowhere;
        let plan = Arc::new(Plan::new(1, &inputs, &intent, other_dns));
        Self(Mutex::new(State {
            inputs,
            intent,
            other_dns,
            plan,
            samples: 0,
        }))
    }

    pub fn plan(&self) -> Arc<Plan> {
        self.lock().plan.clone()
    }

    /// New settings were saved. Returns whether the tunnel's status may have changed.
    pub fn commit(&self, policy: &LocalNetworkAccess, restrict: impl FnOnce(&Arc<Plan>)) -> bool {
        let mut state = self.lock();
        if state.inputs.set_policy(policy).is_none() {
            return false;
        }
        let change = state.intent.commit(policy);
        state.new_plan();
        restrict(&state.plan);
        change.status
    }

    /// Mullvad's tunnel changed, or the user wants it to.
    pub fn observe_mullvad(&self, target: TargetState, phase: TunnelPhase) {
        let mut state = self.lock();
        let other_dns = other_dns(target, phase);
        state.inputs.set_dns_phase(
            other_dns == OtherDns::System,
            other_dns == OtherDns::Mullvad,
        );
        if state.other_dns != other_dns {
            state.other_dns = other_dns;
            state.new_plan();
        }
    }

    /// Other networks, or something new about them. A tunnel that has to pause is stopped, and a
    /// local network that is no longer permitted is closed, before this returns. After that the plan
    /// has to be applied.
    ///
    /// `restrict` gets every new plan, so that whoever carries it out can keep the networks that it
    /// was made from.
    pub fn observe_networks(
        &self,
        Observed {
            mut observation,
            is_known,
            is_complete,
            awaits_address,
        }: Observed,
        restrict: impl FnOnce(&Arc<Plan>),
    ) -> IntentChange {
        let mut state = self.lock();
        state.samples += 1;
        observation.sequence = state.samples;
        // Otherwise home is taken for another network until its address is there, and a tunnel is started
        // that has to go at once. One that runs goes on.
        if awaits_address && state.plan.wireguard.spec().is_none() {
            observation.selected_home = None;
        }
        let known = is_known.then(|| observation.clone());
        state.inputs.observe(known, is_complete);
        let change = state.intent.observe_both(observation, is_complete);
        state.new_plan();
        restrict(&state.plan);
        change
    }

    /// What is known about the Local rules and their networks. Not whether anything is open.
    pub fn local_status(&self) -> LocalNetworkStatus {
        let state = self.lock();
        let inputs = &state.inputs;
        let status =
            LocalNetworkStatus::from_observation(&inputs.policy, inputs.observation.as_ref());
        LocalNetworkStatus {
            rules: state.plan.ranges.local_rules(),
            ..status
        }
    }

    /// No tunnel may run any more. Its ranges stay private.
    pub fn stop(&self, restrict: impl FnOnce(&Arc<Plan>)) {
        let mut state = self.lock();
        let _ = state.intent.stop();
        state.new_plan();
        restrict(&state.plan);
    }

    /// Returns the tunnel's status and whether it is a new one.
    pub fn sample_status(
        &self,
        is_mullvad_connected: bool,
        status: &ImplementationStatus,
    ) -> (HomeTunnelStatus, bool) {
        let mut state = self.lock();
        let carrier = || status.carrier();
        state
            .intent
            .sample_status(|| is_mullvad_connected, carrier, status.problem())
    }

    /// Every change is complete before the lock is released.
    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub fn cause(external: bool) -> Cause {
    match external {
        true => Cause::UserOrTunnel,
        false => Cause::Internal,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native_paths::{
        fixtures::{condition, home_policy, network, networks},
        observation::observed,
    };
    use krtek_native_paths::Transport;
    use krtek_private_paths::{Applied, WireGuard};
    use mullvad_types::settings::local_network_access::home_tunnel::HomeTunnelState;

    fn state(policy: &Policy, status: &ImplementationStatus) -> HomeTunnelState {
        policy.sample_status(false, status).0.state
    }

    #[test]
    fn a_plan_follows_each_change_of_the_settings_and_is_handed_on_at_once() {
        let saved = home_policy(&["192.168.50.0/24"]);
        let policy = Policy::new(&saved);
        assert_eq!(policy.plan().revision, 1);
        assert!(!policy.commit(&saved, |_| panic!("nothing changed")));

        let mut wider = saved.clone();
        wider.home_tunnels[0]
            .routed_prefixes
            .push("192.168.60.0/24".parse().unwrap());
        let mut seen = None;
        assert!(policy.commit(&wider, |plan| seen = Some(plan.clone())));
        let seen = seen.unwrap();
        assert_eq!(seen.revision, 2);
        assert_eq!(
            seen.ranges.coverage(),
            wider.home_tunnels[0].routed_prefixes
        );
        assert_eq!(seen.wireguard.spec().unwrap().generation, 2);
        assert_eq!(policy.plan().revision, 2);
    }

    /// NetworkManager sets the route of a network before its address.
    #[test]
    fn no_tunnel_starts_for_a_network_that_has_no_address_yet() {
        let mut saved = home_policy(&["192.168.50.0/24"]);
        saved.home_tunnels[0].conditions = condition("192.168.7.0/24");
        let policy = Policy::new(&saved);
        let see = |address: Option<&str>, awaits_address| {
            let address = address.map(|address| address.parse().unwrap());
            let mut seen = networks(&[network(3, Transport::Cable, "192.168.7.100/24", None)]);
            seen.list[0].addresses = address.into_iter().collect();
            seen.awaits_address = awaits_address;
            let _ = policy.observe_networks(observed(Some(&seen)), |_| ());
            policy.plan().wireguard.spec().is_some()
        };
        assert!(!see(None, true), "nobody knows yet that this is home");
        assert!(!see(Some("192.168.7.100/24"), false), "it is home");
        assert!(!see(None, true));
        assert!(see(Some("10.1.1.5/24"), false), "it is another network");
        assert!(see(None, true), "the tunnel goes on in the meantime");
        assert!(!see(Some("192.168.7.100/24"), false));
        assert!(see(None, false), "a link that never gets an address");
    }

    #[test]
    fn mullvads_state_changes_who_answers_other_names_and_not_the_tunnel() {
        let policy = Policy::new(&home_policy(&["192.168.50.0/24"]));
        let generation = |policy: &Policy| policy.plan().wireguard.spec().unwrap().generation;
        let before = generation(&policy);
        for (target, phase, expected) in [
            (
                TargetState::Unsecured,
                TunnelPhase::Disconnected,
                OtherDns::System,
            ),
            (
                TargetState::Secured,
                TunnelPhase::Connecting,
                OtherDns::Nowhere,
            ),
            (
                TargetState::Secured,
                TunnelPhase::Connected,
                OtherDns::Mullvad,
            ),
        ] {
            let revision = policy.plan().revision;
            for _ in 0..2 {
                policy.observe_mullvad(target, phase);
                assert_eq!(policy.plan().dns.other, expected);
                assert_eq!(policy.plan().revision, revision + 1);
            }
            assert_eq!(generation(&policy), before);
        }
    }

    #[test]
    fn stopping_ends_the_tunnel_and_keeps_its_ranges() {
        let saved = home_policy(&["192.168.50.0/24"]);
        let policy = Policy::new(&saved);
        let mut stopped = false;
        policy.stop(|plan| {
            stopped = plan.wireguard == WireGuard::Off;
            assert_eq!(
                plan.ranges.coverage(),
                saved.home_tunnels[0].routed_prefixes
            );
        });
        assert!(stopped);
    }

    #[test]
    fn the_status_says_what_keeps_the_tunnel_from_running() {
        let mut saved = home_policy(&["192.168.50.0/24"]);
        let policy = Policy::new(&saved);
        let mut status = ImplementationStatus::default();
        assert_eq!(state(&policy, &status), HomeTunnelState::Connecting);
        status.wireguard = Some(HomeTunnelState::CredentialsUnavailable);
        assert_eq!(
            state(&policy, &status),
            HomeTunnelState::CredentialsUnavailable
        );
        status.ranges = Applied::Failed("on purpose".into());
        assert_eq!(state(&policy, &status), HomeTunnelState::CarrierFailed);

        // No network was seen yet.
        saved.home_tunnels[0].conditions = condition("192.168.8.0/24");
        assert!(policy.commit(&saved, |_| ()));
        assert_eq!(state(&policy, &status), HomeTunnelState::WaitingForNetwork);
        assert!(policy.plan().wireguard.spec().is_none());

        saved.home_tunnels[0].conditions = Default::default();
        saved.home_tunnels[0].route_through_mullvad = true;
        assert!(policy.commit(&saved, |_| ()));
        assert_eq!(state(&policy, &status), HomeTunnelState::WaitingForMullvad);

        saved.home_tunnels[0].enabled = false;
        assert!(policy.commit(&saved, |_| ()));
        assert_eq!(state(&policy, &status), HomeTunnelState::Inactive);
    }
}
