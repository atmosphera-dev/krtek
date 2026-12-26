use ipnetwork::IpNetwork;
use mullvad_types::settings::local_network_access::LocalNetworkAccess;

/// App-facing coverage for both private paths. A saved Home prefix stays
/// captured even while its carrier is disabled or unavailable.
pub fn private_capture_routes(policy: &LocalNetworkAccess) -> Vec<IpNetwork> {
    let mut routes = policy
        .announced_routes()
        .into_iter()
        .map(|cidr| cidr.network())
        .collect::<Vec<_>>();
    routes.extend(policy.selected_home_routes());
    routes.sort_unstable_by_key(|route| (route.network(), route.prefix()));
    routes.dedup();
    routes
}

/// App-facing coverage for Partial capture (when Mullvad is disconnected).
/// Extends [`private_capture_routes`] with any canonical `/0` default routes
/// owned by enabled custom tunnels so default-exit custom tunnels work even
/// without Mullvad connected.
pub fn partial_capture_routes(policy: &LocalNetworkAccess) -> Vec<IpNetwork> {
    let mut routes = private_capture_routes(policy);
    routes.extend(policy.selected_home_default_routes());
    routes.sort_unstable_by_key(|route| (route.network(), route.prefix()));
    routes.dedup();
    routes
}

/// Does the policy need to know about networks and Wi-Fi at all?
pub fn needs_policy_observation(policy: &LocalNetworkAccess) -> bool {
    policy.split_dns.enabled
        || !policy.announced_routes().is_empty()
        || policy
            .home_tunnels
            .iter()
            .any(|profile| profile.enabled && profile.conditions.enabled)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::home_profile;

    #[test]
    fn enabled_home_conditions_request_feed_without_local_routes() {
        let mut profile = home_profile(false);
        profile.conditions.enabled = true;
        profile.conditions.cidrs = vec!["10.0.0.0/8".parse().unwrap()];
        let mut policy = LocalNetworkAccess {
            home_tunnels: vec![profile],
            ..Default::default()
        };
        let routes = private_capture_routes(&policy);
        assert!(!routes.is_empty());
        assert!(!needs_policy_observation(&policy));
        policy.home_tunnels[0].enabled = true;
        assert!(needs_policy_observation(&policy));
        assert_eq!(routes, private_capture_routes(&policy));
        policy.home_tunnels[0].conditions.enabled = false;
        assert!(!needs_policy_observation(&policy));
    }
}
