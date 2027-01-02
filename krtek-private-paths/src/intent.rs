use crate::pause::home_decision_after_observation;
use mullvad_types::settings::local_network_access::{
    LocalNetworkAccess,
    eligibility::{NetworkObservation, SelectedNetwork},
    home_tunnel::{
        HomeConditionDecision, HomeConditionMode, HomeConditionTransport, HomeTunnel,
        HomeTunnelStatus, evaluate_home_conditions,
    },
};
use std::net::IpAddr;

/// What the WireGuard tunnel should be doing, from the committed policy and
/// the networks seen so far.
///
/// The owner keeps this and the running carrier behind one lock, and carries
/// out each [`IntentChange`] before it lets go of that lock.
#[derive(Default)]
pub struct WireGuardIntent {
    /// A tunnel is saved, whether or not it is on.
    pub has_profile: bool,
    /// The tunnel, if it is on and the policy is valid.
    pub profile: Option<HomeTunnel>,
    /// The saved tunnel, on or off, has AmneziaWG settings that cannot be used.
    pub settings_unusable: bool,
    pub observation: NetworkObservation,
    /// The last Local sample was incomplete.
    pub local_witness_pending: bool,
    pub decision: HomeConditionDecision,
    /// The DNS server this tunnel may serve.
    pub resolver: Option<IpAddr>,
    /// Changes whenever the carrier has to be replaced.
    pub revision: u64,
    pub stopped: bool,
    pub credentials_unavailable: bool,
    /// The last status that was sampled.
    pub(crate) status: Option<HomeTunnelStatus>,
}

/// What the owner of a [`WireGuardIntent`] has to do after an input.
#[must_use]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct IntentChange {
    /// Revoke the running carrier now, then wake the worker.
    pub restart: bool,
    /// The status may have changed.
    pub status: bool,
}

/// One carrier to run, or none, as of a revision.
#[derive(Clone)]
pub struct WireGuardTarget {
    pub revision: u64,
    pub profile: Option<HomeTunnel>,
    pub resolver: Option<IpAddr>,
}

impl WireGuardIntent {
    /// A new policy was saved. Only a different enabled tunnel or resolver
    /// restarts the carrier.
    pub fn commit(&mut self, policy: &LocalNetworkAccess) -> IntentChange {
        let mut change = IntentChange::default();
        if self.stopped {
            return change;
        }
        let has_profile = !policy.home_tunnels.is_empty();
        if has_profile != self.has_profile {
            self.has_profile = has_profile;
            change.status = true;
        }
        let settings_unusable = policy
            .home_tunnels
            .first()
            .is_some_and(HomeTunnel::amnezia_unusable);
        if settings_unusable != self.settings_unusable {
            self.settings_unusable = settings_unusable;
            change.status = true;
        }
        let enabled = enabled_profile(policy);
        let resolver = enabled.and_then(|profile| tunnel_resolver(policy, profile));
        if self.profile.as_ref() != enabled || self.resolver != resolver {
            self.profile = enabled.cloned();
            self.resolver = resolver;
            self.decision = self.confirmed_decision(self.evaluate(&self.observation));
            self.invalidate_carrier();
            change = IntentChange {
                restart: true,
                status: true,
            };
        }
        change
    }

    /// The network the system uses for its own traffic changed.
    pub fn observe_selected(&mut self, selected: Option<SelectedNetwork>) -> IntentChange {
        self.observation.selected_home = selected;
        let decision = self.evaluate(&self.observation);
        self.update_decision(decision)
    }

    /// A new sample of the physical networks. An incomplete one can pause the
    /// tunnel, but not resume it.
    pub fn observe_networks(
        &mut self,
        mut observation: NetworkObservation,
        complete: bool,
    ) -> IntentChange {
        observation.selected_home = self.observation.selected_home.take();
        let decision = self.evaluate(&observation);
        if !complete {
            // A witness can withdraw authority immediately, never admit a new
            // SSID. Only the next complete snapshot can resume on that identity.
            observation.permissions = None;
            observation.networks.clear();
        }
        self.observation = observation;
        self.local_witness_pending = !complete;
        if complete || decision != HomeConditionDecision::Allow {
            self.update_decision(decision)
        } else {
            IntentChange::default()
        }
    }

    /// A sample that also says which network is selected, for a system that reports both at once.
    /// Nothing is decided on a selected network together with the sample before it.
    pub fn observe_both(
        &mut self,
        observation: NetworkObservation,
        complete: bool,
    ) -> IntentChange {
        self.observation.selected_home = observation.selected_home.clone();
        let networks = self.observe_networks(observation, complete);
        if complete {
            return networks;
        }
        // Without the Wi-Fi name, the rest of the selected network still counts.
        let selected = self.update_decision(self.evaluate(&self.observation));
        IntentChange {
            restart: networks.restart || selected.restart,
            status: networks.status || selected.status,
        }
    }

    /// Nothing may start any more.
    pub fn stop(&mut self) -> IntentChange {
        self.stopped = true;
        IntentChange {
            restart: true,
            status: true,
        }
    }

    pub fn target(&self) -> WireGuardTarget {
        WireGuardTarget {
            revision: self.revision,
            profile: (self.decision == HomeConditionDecision::Allow)
                .then(|| self.profile.clone())
                .flatten(),
            resolver: self.resolver,
        }
    }

    /// May a carrier prepared for this revision still start?
    pub fn accepts(&self, revision: u64) -> bool {
        !self.stopped && self.revision == revision
    }

    fn evaluate(&self, observation: &NetworkObservation) -> HomeConditionDecision {
        self.profile
            .as_ref()
            .map_or(HomeConditionDecision::Allow, |profile| {
                evaluate_home_conditions(&profile.conditions, Some(observation))
            })
    }

    fn invalidate_carrier(&mut self) {
        self.credentials_unavailable = false;
        self.revision = self.revision.checked_add(1).expect("Home policy revision");
    }

    fn update_decision(&mut self, decision: HomeConditionDecision) -> IntentChange {
        if self.stopped {
            return IntentChange::default();
        }
        let decision = self.confirmed_decision(decision);
        let restart = (self.decision == HomeConditionDecision::Allow)
            != (decision == HomeConditionDecision::Allow);
        if restart {
            self.invalidate_carrier();
        }
        self.decision = decision;
        IntentChange {
            restart,
            status: self.has_profile,
        }
    }

    fn confirmed_decision(&self, decision: HomeConditionDecision) -> HomeConditionDecision {
        // The selected handle can update between the Local witness and its
        // complete sample. Do not restart on the temporarily redacted SSID.
        let wifi_identity_pending = self.local_witness_pending
            && self.profile.as_ref().is_some_and(|profile| {
                profile.conditions.enabled
                    && profile.conditions.mode == HomeConditionMode::PauseOnMatch
                    && profile.conditions.looks_at_names()
            })
            && self
                .observation
                .selected_home
                .as_ref()
                .is_some_and(|selected| selected.transport == HomeConditionTransport::Wifi);
        home_decision_after_observation(&self.decision, decision, wifi_identity_pending)
    }
}

/// The tunnel that should run. A damaged one counts as off. Damaged rules or split DNS settings
/// don't concern it.
fn enabled_profile(policy: &LocalNetworkAccess) -> Option<&HomeTunnel> {
    policy
        .home_tunnels
        .first()
        .filter(|profile| profile.enabled && policy.tunnel_fault().is_none())
}

/// The split DNS server, if listed names may go through this tunnel.
pub(crate) fn tunnel_resolver(policy: &LocalNetworkAccess, profile: &HomeTunnel) -> Option<IpAddr> {
    let dns = &policy.split_dns;
    (dns.enabled
        && dns
            .tunnel_association()
            .is_some_and(|association| association.profile_id == Some(profile.id)))
    .then_some(dns.home_resolver)
    .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{condition, home_profile};
    use mullvad_types::settings::local_network_access::{
        SsidIdentity,
        eligibility::{PermissionState, PhysicalNetwork, PhysicalTransport},
        home_tunnel::{
            GroupNetwork, HomeAmnezia, HomeConditionGroup, HomeConditions, HomePauseReason,
            HomeTunnelState,
        },
        split_dns::{SplitDnsPolicy, TunnelDnsAssociation},
    };
    use uuid::Uuid;

    const NOTHING: IntentChange = IntentChange {
        restart: false,
        status: false,
    };
    const STATUS_ONLY: IntentChange = IntentChange {
        restart: false,
        status: true,
    };
    const RESTART: IntentChange = IntentChange {
        restart: true,
        status: true,
    };

    fn policy(enabled: bool) -> LocalNetworkAccess {
        LocalNetworkAccess {
            home_tunnels: vec![home_profile(enabled)],
            ..Default::default()
        }
    }

    fn with_dns(profile_id: Option<Uuid>) -> LocalNetworkAccess {
        LocalNetworkAccess {
            split_dns: SplitDnsPolicy {
                enabled: true,
                suffixes: vec!["home.".into()],
                home_resolver: Some("fd00:1200::53".parse().unwrap()),
                home_tunnel: Some(TunnelDnsAssociation { profile_id }),
                ..Default::default()
            },
            ..policy(true)
        }
    }

    fn by_name() -> HomeConditionGroup {
        HomeConditionGroup {
            network: GroupNetwork::Wifi(SsidIdentity::from_bytes(b"home".to_vec()).unwrap()),
            cidr: None,
        }
    }

    fn pause_at_home() -> LocalNetworkAccess {
        let mut policy = policy(true);
        policy.home_tunnels[0].conditions = HomeConditions {
            enabled: true,
            mode: HomeConditionMode::PauseOnMatch,
            groups: vec![by_name()],
        };
        policy
    }

    fn wifi() -> Option<SelectedNetwork> {
        Some(SelectedNetwork {
            handle: 1,
            transport: HomeConditionTransport::Wifi,
            addresses: vec![],
        })
    }

    fn sample(name: &str) -> NetworkObservation {
        NetworkObservation {
            permissions: Some(PermissionState {
                precise_location: true,
                background_location: true,
                location_enabled: true,
                location_allowed: true,
                ..Default::default()
            }),
            networks: vec![PhysicalNetwork {
                handle: 1,
                transport: PhysicalTransport::Wifi,
                capabilities_fresh: true,
                links_fresh: true,
                blocked: false,
                interface_index: 1,
                addresses: vec![],
                routes: vec![],
                ssid: SsidIdentity::from_bytes(name.as_bytes().to_vec()),
            }],
            ..Default::default()
        }
    }

    #[test]
    fn only_the_enabled_tunnel_and_its_resolver_restart_the_carrier() {
        let mut invalid = policy(true);
        invalid.home_tunnels[0].routed_prefixes = vec!["::/0".parse().unwrap()];
        let own = Some(home_profile(true).id);
        let removed = LocalNetworkAccess::default();
        let mut intent = WireGuardIntent::default();
        let mut revision = 0;
        for (step, policy, change, runs, resolver) in [
            ("nothing saved", &removed, NOTHING, false, false),
            ("added, off", &policy(false), STATUS_ONLY, false, false),
            ("on", &policy(true), RESTART, true, false),
            ("same again", &policy(true), NOTHING, true, false),
            ("own DNS", &with_dns(own), RESTART, true, true),
            (
                "DNS of an unknown tunnel",
                &with_dns(None),
                RESTART,
                true,
                false,
            ),
            ("invalid route", &invalid, RESTART, false, false),
            ("valid again", &policy(true), RESTART, true, false),
            ("removed", &removed, RESTART, false, false),
        ] {
            intent.credentials_unavailable = true;
            assert_eq!(intent.commit(policy), change, "{step}");
            assert_eq!(intent.credentials_unavailable, !change.restart, "{step}");
            revision += u64::from(change.restart);
            let target = intent.target();
            assert_eq!(target.revision, revision, "{step}");
            assert_eq!(target.profile.is_some(), runs, "{step}");
            assert_eq!(target.resolver.is_some(), resolver, "{step}");
        }
    }

    fn with_amnezia(enabled: bool, parameters: &str) -> LocalNetworkAccess {
        let mut policy = policy(enabled);
        policy.home_tunnels[0].amnezia = Some(HomeAmnezia {
            parameters: parameters.into(),
            header_protection: false,
        });
        policy
    }

    #[test]
    fn unusable_amnezia_settings_are_reported_for_a_tunnel_that_is_on_or_off() {
        use HomeTunnelState::*;
        let (usable, damaged) = ("Jc = 4\nJmin = 40\nJmax = 70\n", "Jc = x4\n");
        let removed = LocalNetworkAccess::default();
        let mut intent = WireGuardIntent::default();
        for (step, policy, change, runs, state) in [
            (
                "loaded, on",
                &with_amnezia(true, damaged),
                STATUS_ONLY,
                false,
                CredentialsUnavailable,
            ),
            (
                "damaged, off",
                &with_amnezia(false, damaged),
                NOTHING,
                false,
                CredentialsUnavailable,
            ),
            ("removed", &removed, STATUS_ONLY, false, Inactive),
            (
                "loaded, off",
                &with_amnezia(false, damaged),
                STATUS_ONLY,
                false,
                CredentialsUnavailable,
            ),
            (
                "usable, off",
                &with_amnezia(false, usable),
                STATUS_ONLY,
                false,
                Inactive,
            ),
            (
                "damaged while off",
                &with_amnezia(false, damaged),
                STATUS_ONLY,
                false,
                CredentialsUnavailable,
            ),
            (
                "usable, on",
                &with_amnezia(true, usable),
                RESTART,
                true,
                Connecting,
            ),
            (
                "damaged while on",
                &with_amnezia(true, damaged),
                RESTART,
                false,
                CredentialsUnavailable,
            ),
            ("plain, on", &policy(true), RESTART, true, Connecting),
        ] {
            assert_eq!(intent.commit(policy), change, "{step}");
            assert_eq!(intent.target().profile.is_some(), runs, "{step}");
            assert_eq!(
                intent.sample_status(|| true, || None, None).0.state,
                state,
                "{step}"
            );
        }
    }

    #[test]
    fn network_changes_do_not_hide_unusable_amnezia_settings() {
        let mut damaged = pause_at_home();
        damaged.home_tunnels[0].amnezia = with_amnezia(true, "Jc = x4\n").home_tunnels[0]
            .amnezia
            .clone();
        let mut intent = WireGuardIntent::default();
        let inputs: [fn(&mut WireGuardIntent) -> IntentChange; 3] = [
            |intent| intent.observe_selected(wifi()),
            |intent| intent.observe_networks(sample("home"), true),
            |intent| intent.observe_networks(sample("cafe"), true),
        ];
        let _ = intent.commit(&damaged);
        for input in inputs {
            assert_eq!(input(&mut intent), STATUS_ONLY);
            assert_eq!(
                intent.sample_status(|| true, || None, None).0.state,
                HomeTunnelState::CredentialsUnavailable
            );
        }
        assert!(intent.target().profile.is_none());
    }

    #[test]
    fn an_incomplete_sample_can_pause_the_tunnel_but_not_resume_it() {
        let mut intent = WireGuardIntent::default();
        assert_eq!(intent.commit(&pause_at_home()), RESTART);
        assert!(intent.target().profile.is_none(), "no network yet");
        assert_eq!(intent.observe_selected(wifi()), RESTART);
        assert!(intent.target().profile.is_some());

        assert_eq!(intent.observe_networks(sample("home"), false), RESTART);
        assert!(intent.target().profile.is_none());
        assert!(intent.observation.networks.is_empty());
        assert_eq!(intent.observe_networks(sample("cafe"), false), NOTHING);
        // The name is still pending when the selected network is reported.
        assert_eq!(intent.observe_selected(wifi()), STATUS_ONLY);
        assert_eq!(
            intent.decision,
            HomeConditionDecision::Pause(HomePauseReason::MatchingGroup(by_name()))
        );

        assert_eq!(intent.observe_networks(sample("cafe"), true), RESTART);
        assert!(intent.target().profile.is_some());
    }

    /// The Wi-Fi network of [`sample`], selected, with this address.
    fn both(name: &str, address: &str) -> NetworkObservation {
        let selected = wifi().map(|network| SelectedNetwork {
            addresses: vec![address.parse().unwrap()],
            ..network
        });
        NetworkObservation {
            selected_home: selected,
            ..sample(name)
        }
    }

    #[test]
    fn a_sample_with_its_selected_network_is_decided_at_once() {
        let mut intent = WireGuardIntent::default();
        assert_eq!(intent.commit(&pause_at_home()), RESTART);
        let elsewhere = "192.0.2.5/24";
        assert_eq!(intent.observe_both(both("cafe", elsewhere), true), RESTART);
        assert!(intent.target().profile.is_some());

        // Another handle, as when a second interface takes over. The old one is not in the
        // sample, and that alone is no reason to replace the carrier.
        let mut other = both("bar", elsewhere);
        other.networks[0].handle = 2;
        other.selected_home.as_mut().unwrap().handle = 2;
        assert_eq!(intent.observe_both(other, true), STATUS_ONLY);

        assert_eq!(intent.observe_both(both("home", elsewhere), true), RESTART);
        assert!(intent.target().profile.is_none());
        assert_eq!(
            intent.observe_both(NetworkObservation::default(), true),
            STATUS_ONLY
        );
        assert_eq!(intent.decision, HomeConditionDecision::WaitForNetwork);
    }

    #[test]
    fn without_the_name_a_pause_stays_and_a_range_still_counts() {
        let elsewhere = "192.0.2.5/24";
        let mut intent = WireGuardIntent::default();
        let _ = intent.commit(&pause_at_home());
        let _ = intent.observe_both(both("home", elsewhere), true);
        let unnamed = |address| {
            let mut sample = both("home", address);
            sample.networks[0].ssid = None;
            sample
        };
        assert_eq!(intent.observe_both(unnamed(elsewhere), false), STATUS_ONLY);
        assert!(intent.target().profile.is_none(), "it may still be home");
        assert_eq!(intent.observe_both(both("cafe", elsewhere), true), RESTART);
        assert!(intent.target().profile.is_some());

        let mut only_at_work = pause_at_home();
        only_at_work.home_tunnels[0].conditions = HomeConditions {
            enabled: true,
            mode: HomeConditionMode::ConnectOnlyOnMatch,
            groups: vec![by_name(), condition("10.4.0.0/16").groups.remove(0)],
        };
        let _ = intent.commit(&only_at_work);
        let _ = intent.observe_both(unnamed(elsewhere), false);
        assert_eq!(
            intent.decision,
            HomeConditionDecision::Pause(HomePauseReason::Unknown)
        );
        assert_eq!(intent.observe_both(unnamed("10.4.1.2/24"), false), RESTART);
        assert_eq!(intent.decision, HomeConditionDecision::Allow);
    }

    #[test]
    fn a_carrier_starts_only_for_the_current_revision_and_never_after_a_stop() {
        let mut intent = WireGuardIntent::default();
        assert_eq!(intent.commit(&policy(true)), RESTART);
        let old = intent.target().revision;
        assert!(intent.accepts(old));
        assert_eq!(intent.commit(&with_dns(Some(Uuid::from_u128(1)))), RESTART);
        assert!(!intent.accepts(old));

        let current = intent.target().revision;
        assert!(intent.accepts(current));
        assert_eq!(intent.stop(), RESTART);
        assert!(!intent.accepts(current));
        assert_eq!(intent.commit(&policy(false)), NOTHING);
        assert_eq!(intent.observe_selected(None), NOTHING);
        assert_eq!(intent.target().revision, current);
    }
}
