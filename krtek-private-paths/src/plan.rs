use crate::{
    OtherDns, PathInputs, Ranges, WireGuardIntent, WireGuardTarget, intent::tunnel_resolver,
    needs_policy_observation,
};
use mullvad_types::settings::local_network_access::{
    LocalNetworkAccess,
    eligibility::NetworkLease,
    home_tunnel::{
        HomeConditionDecision, HomePauseReason, HomeTunnel, HomeTunnelProblem, HomeTunnelState,
    },
    split_dns::{SplitDnsPathMode, SuffixMatcher, resolve_effective_split_dns_mode},
    status::LocalGuard,
};
use std::{io, net::IpAddr, sync::Arc};
use tokio::sync::watch;

/// Everything that is wanted of the private paths, complete each time.
///
/// It never contains a key. The credentials are found with `CredentialRef::from(&profile)`.
pub struct Plan {
    /// Grows with every new plan.
    pub revision: u64,
    pub ranges: Ranges,
    pub wireguard: WireGuard,
    pub dns: Dns,
    /// Apps that are excluded from Mullvad don't use private paths either.
    pub excluded_apps_skip: bool,
    /// The policy depends on networks and Wi-Fi names, so somebody has to watch them.
    pub observe: bool,
    /// There are networks where a range goes directly, wherever this machine is now.
    pub may_go_directly: bool,
}

/// What the WireGuard tunnel should be doing. Its ranges are private in every case but `None`: they go
/// into the tunnel, directly where the conditions say that this is home, or nowhere.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum WireGuard {
    /// No tunnel is saved.
    None,
    Off,
    Paused(HomePauseReason),
    /// Its conditions can't be decided before a network is known.
    WaitingForNetwork,
    On(Arc<WireGuardSpec>),
}

/// The tunnel to run.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WireGuardSpec {
    /// Another number means that a running tunnel has to be replaced, even by an equal one.
    pub generation: u64,
    pub profile: HomeTunnel,
    /// The DNS server this tunnel may serve.
    pub resolver: Option<IpAddr>,
}

pub struct Dns {
    /// Changes with every policy and every phase of Mullvad's tunnel.
    pub revision: u64,
    /// The names that go over a private path or fail. `None` if there are none.
    pub matcher: Option<Arc<SuffixMatcher>>,
    /// The server for these names inside the WireGuard tunnel, also while the tunnel does not run.
    /// It need not be in one of the tunnel's ranges, and is not private by itself.
    pub tunnel_server: Option<IpAddr>,
    /// The server for these names on the network that the rule of split DNS permits right now.
    pub local_server: Option<LocalServer>,
    /// The tunnel's server for these names on the network that is home, if its range goes directly
    /// there. Then it is asked there, and not through the tunnel.
    pub home_server: Option<LocalServer>,
    /// Which of the two is asked.
    pub mode: Option<SplitDnsPathMode>,
    /// Who answers all other names.
    pub other: OtherDns,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LocalServer {
    pub address: IpAddr,
    pub interface_index: i32,
}

impl Plan {
    pub fn new(
        revision: u64,
        inputs: &PathInputs,
        intent: &WireGuardIntent,
        other: OtherDns,
    ) -> Self {
        Self {
            revision,
            ranges: Ranges::new(inputs),
            wireguard: WireGuard::of(intent),
            dns: Dns {
                revision: inputs.dns_revision,
                matcher: inputs.dns_matcher.clone(),
                tunnel_server: tunnel_server(&inputs.policy),
                local_server: local_server(inputs),
                home_server: home_server(inputs),
                mode: resolve_effective_split_dns_mode(&inputs.policy.split_dns).ok(),
                other,
            },
            excluded_apps_skip: inputs.policy.skip_local_rules_for_excluded_apps,
            observe: needs_policy_observation(&inputs.policy) || inputs.may_be_at_home(),
            may_go_directly: !inputs.policy.announced_routes().is_empty()
                || inputs.may_be_at_home(),
        }
    }
}

fn tunnel_server(policy: &LocalNetworkAccess) -> Option<IpAddr> {
    let tunnels = &policy.home_tunnels;
    policy.split_dns.validate(&policy.rules, tunnels).ok()?;
    tunnel_resolver(policy, tunnels.first()?)
}

fn local_server(inputs: &PathInputs) -> Option<LocalServer> {
    let address = inputs.policy.split_dns.home_resolver?;
    let lease = inputs.dns_lease(address);
    lease
        .filter(|_| inputs.observation_confirmed)
        .map(LocalServer::from)
}

fn home_server(inputs: &PathInputs) -> Option<LocalServer> {
    let address = tunnel_server(&inputs.policy)?;
    inputs.home_lease(address).map(LocalServer::from)
}

impl From<NetworkLease> for LocalServer {
    fn from(lease: NetworkLease) -> Self {
        Self {
            address: lease.destination,
            interface_index: lease.interface_index,
        }
    }
}

impl WireGuard {
    fn of(intent: &WireGuardIntent) -> Self {
        if !intent.has_profile {
            return Self::None;
        }
        if intent.stopped || intent.profile.is_none() {
            return Self::Off;
        }
        let WireGuardTarget {
            revision,
            profile,
            resolver,
        } = intent.target();
        match (&intent.decision, profile) {
            (HomeConditionDecision::Pause(reason), _) => Self::Paused(reason.clone()),
            (HomeConditionDecision::WaitForNetwork, _) => Self::WaitingForNetwork,
            (HomeConditionDecision::Allow, None) => Self::Off,
            (HomeConditionDecision::Allow, Some(profile)) => Self::On(Arc::new(WireGuardSpec {
                generation: revision,
                profile,
                resolver,
            })),
        }
    }

    pub fn spec(&self) -> Option<&Arc<WireGuardSpec>> {
        match self {
            Self::On(spec) => Some(spec),
            _ => None,
        }
    }
}

/// Why a plan is applied.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Cause {
    /// The user or Mullvad's tunnel changed something, which is also a reason to try again what
    /// has failed.
    UserOrTunnel,
    /// Something was observed. That alone revives nothing.
    Internal,
}

/// How far an implementation is with one part of the plan.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub enum Applied {
    /// This system can't do it yet.
    Unsupported,
    /// There is nothing to do.
    #[default]
    Idle,
    /// Not in place, or not completely.
    Working,
    Active,
    /// Not in place, and why. Never contains names, addresses or keys.
    Failed(String),
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ImplementationStatus {
    /// Revision of the plan that is in force.
    pub applied: Option<u64>,
    pub ranges: Applied,
    /// Not even the block of the ranges is in place, so traffic for them can go out directly.
    pub is_unprotected: bool,
    pub dns: Applied,
    /// `None`: no tunnel is running, or it is being prepared.
    pub wireguard: Option<HomeTunnelState>,
    /// What keeps that tunnel from connecting.
    pub wireguard_problem: Option<HomeTunnelProblem>,
    pub local: LocalGuard,
    /// The ranges of the tunnel go directly into the network that is home.
    pub ranges_direct: bool,
}

impl ImplementationStatus {
    /// What to say about a tunnel that should run. Without its ranges it is of no use.
    pub fn carrier(&self) -> Option<HomeTunnelState> {
        match self.ranges {
            Applied::Failed(_) => Some(HomeTunnelState::CarrierFailed),
            _ => self.wireguard.clone(),
        }
    }

    /// Why that is so.
    pub fn problem(&self) -> Option<HomeTunnelProblem> {
        match self.ranges {
            Applied::Failed(_) => Some(HomeTunnelProblem::SystemRefused),
            _ => self.wireguard_problem,
        }
    }
}

/// What brings one operating system to a [`Plan`]. It decides no policy, and what it can't carry
/// out stays blocked.
pub trait PrivatePaths: Send {
    /// Stop everything that `plan` no longer allows, before this returns. Opens nothing, and does
    /// not call back into the caller.
    fn restrict(&self, plan: &Arc<Plan>);

    /// Bring the system to `plan`. A failure is a status, never a fallback.
    fn apply(&mut self, plan: Arc<Plan>, cause: Cause) -> impl Future<Output = ()> + Send;

    fn status(&self) -> watch::Receiver<ImplementationStatus>;

    /// `Ok` only when nothing is left behind. After an error it can be called again.
    fn shutdown(&mut self) -> impl Future<Output = io::Result<()>> + Send;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{condition, home_profile};
    use mullvad_types::settings::local_network_access::split_dns::{
        SplitDnsPolicy, TunnelDnsAssociation,
    };

    fn policy(enabled: bool) -> LocalNetworkAccess {
        LocalNetworkAccess {
            home_tunnels: vec![home_profile(enabled)],
            ..Default::default()
        }
    }

    fn plan(policy: &LocalNetworkAccess, change: impl FnOnce(&mut WireGuardIntent)) -> Plan {
        let mut intent = WireGuardIntent::default();
        let _ = intent.commit(policy);
        change(&mut intent);
        Plan::new(3, &PathInputs::new(policy), &intent, OtherDns::System)
    }

    #[test]
    fn each_state_of_the_tunnel_is_told_apart() {
        let unchanged = |_: &mut WireGuardIntent| ();
        let nothing = LocalNetworkAccess::default();
        assert_eq!(plan(&nothing, unchanged).wireguard, WireGuard::None);
        assert_eq!(plan(&policy(false), unchanged).wireguard, WireGuard::Off);
        let on = plan(&policy(true), unchanged).wireguard;
        let spec = on.spec().unwrap();
        assert_eq!(spec.profile, home_profile(true));
        assert_eq!(spec.generation, 1);

        let paused = |intent: &mut WireGuardIntent| {
            intent.decision = HomeConditionDecision::Pause(HomePauseReason::NoMatch);
        };
        let paused = plan(&policy(true), paused).wireguard;
        assert_eq!(paused, WireGuard::Paused(HomePauseReason::NoMatch));
        let stop = |intent: &mut WireGuardIntent| {
            let _ = intent.stop();
        };
        let stopped = plan(&policy(true), stop).wireguard;
        assert_eq!(stopped, WireGuard::Off);
        assert!(paused.spec().is_none() && stopped.spec().is_none());
    }

    /// Before a network was seen, such a tunnel must not start.
    #[test]
    fn conditions_wait_for_a_network_and_ask_for_observation() {
        let mut policy = policy(true);
        assert!(!plan(&policy, |_| ()).observe);
        policy.home_tunnels[0].conditions = condition("192.168.8.0/24");
        let plan = plan(&policy, |_| ());
        assert_eq!(plan.wireguard, WireGuard::WaitingForNetwork);
        assert!(plan.observe);
        assert_eq!(
            plan.ranges.coverage(),
            policy.home_tunnels[0].routed_prefixes
        );
    }

    #[test]
    fn the_dns_server_in_the_tunnel_is_known_while_the_tunnel_is_off() {
        for enabled in [true, false] {
            let mut policy = policy(enabled);
            let tunnel = &policy.home_tunnels[0];
            let server: IpAddr = "fd00:1200::53".parse().unwrap();
            assert!(
                tunnel
                    .peer_allowed_ips
                    .iter()
                    .any(|range| range.contains(server))
            );
            policy.split_dns = SplitDnsPolicy {
                enabled: true,
                suffixes: vec!["home.".into()],
                home_resolver: Some(server),
                home_tunnel: Some(TunnelDnsAssociation {
                    profile_id: Some(tunnel.id),
                }),
                ..Default::default()
            };
            assert_eq!(plan(&policy, |_| ()).dns.tunnel_server, Some(server));
            policy.split_dns.home_resolver = Some("::".parse().unwrap());
            assert_eq!(plan(&policy, |_| ()).dns.tunnel_server, None, "not valid");
            policy.split_dns.enabled = false;
            assert_eq!(plan(&policy, |_| ()).dns.tunnel_server, None);
        }
    }

    #[test]
    fn a_tunnel_without_its_ranges_has_failed() {
        let mut status = ImplementationStatus {
            wireguard: Some(HomeTunnelState::Connecting),
            wireguard_problem: Some(HomeTunnelProblem::NoAnswer),
            ..Default::default()
        };
        assert_eq!(status.carrier(), Some(HomeTunnelState::Connecting));
        assert_eq!(status.problem(), Some(HomeTunnelProblem::NoAnswer));
        status.ranges = Applied::Failed("on purpose".into());
        assert_eq!(status.carrier(), Some(HomeTunnelState::CarrierFailed));
        assert_eq!(status.problem(), Some(HomeTunnelProblem::SystemRefused));
    }
}
