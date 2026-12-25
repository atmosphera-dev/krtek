//! Turn what the platform reports into observations the policy can use.
//!
//! The numbers are Android's: transports as `LocalNetworkWatcher.kt` sends
//! them, and route types as its `RTN_*` values.
use ipnetwork::IpNetwork;
use mullvad_types::settings::local_network_access::{
    SsidIdentity,
    eligibility::{
        NetworkObservation, PermissionState, PhysicalAddress, PhysicalNetwork, PhysicalRoute,
        PhysicalTransport, RouteKind,
    },
};
#[cfg(any(target_os = "android", test))]
use mullvad_types::settings::local_network_access::{
    eligibility::SelectedNetwork, home_tunnel::HomeConditionTransport,
};
#[cfg(any(target_os = "android", test))]
use talpid_types::home_network::HomeNetworkObservation;
use talpid_types::local_network::{LocalNetworkSnapshot, LocalPhysicalPrefix, LocalPhysicalRoute};

pub(crate) fn network_observation(snapshot: &LocalNetworkSnapshot) -> NetworkObservation {
    NetworkObservation {
        sequence: snapshot.sequence,
        selected_home: None,
        permissions: Some(PermissionState {
            local_network: snapshot.local_ready,
            precise_location: snapshot.fine_ready,
            background_location: snapshot.background_ready,
            location_enabled: snapshot.location_enabled,
            // AppOps can deny access because Location is off or the grant is
            // foreground-only. Keep that fact separate from permission grants
            // so both consumers report the actual missing prerequisite.
            location_allowed: snapshot.location_allowed,
        }),
        networks: snapshot
            .networks
            .iter()
            .map(|network| PhysicalNetwork {
                handle: network.network_handle,
                transport: physical_transport(network.transport),
                capabilities_fresh: network.capabilities_fresh,
                links_fresh: network.links_fresh,
                blocked: network.blocked,
                interface_index: network.interface_index,
                addresses: network
                    .addresses
                    .iter()
                    .filter_map(|address| {
                        Some(PhysicalAddress {
                            prefix: prefix(&address.prefix)?,
                            usable: address.usable,
                        })
                    })
                    .collect(),
                routes: network.routes.iter().map(physical_route).collect(),
                // Stale identities cannot survive a permission change, even if
                // an adapter accidentally supplies an old name with new facts.
                ssid: (snapshot.fine_ready
                    && snapshot.background_ready
                    && snapshot.location_enabled
                    && snapshot.location_allowed)
                    .then(|| {
                        network
                            .ssid_hex
                            .as_deref()
                            .and_then(SsidIdentity::from_encoded_bytes)
                    })
                    .flatten(),
            })
            .collect(),
    }
}

#[cfg(any(target_os = "android", test))]
pub(crate) fn selected_network(selected: &HomeNetworkObservation) -> SelectedNetwork {
    SelectedNetwork {
        handle: selected.handle,
        transport: match selected.transport {
            HomeNetworkObservation::WIFI => HomeConditionTransport::Wifi,
            2 => HomeConditionTransport::Ethernet,
            3 => HomeConditionTransport::Cellular,
            _ => HomeConditionTransport::Other,
        },
        addresses: selected.addresses.iter().filter_map(prefix).collect(),
    }
}

fn physical_transport(transport: i32) -> PhysicalTransport {
    match transport {
        1 => PhysicalTransport::Wifi,
        2 => PhysicalTransport::Ethernet,
        _ => PhysicalTransport::Other,
    }
}

fn prefix(prefix: &LocalPhysicalPrefix) -> Option<IpNetwork> {
    IpNetwork::new(prefix.address, prefix.prefix_length.try_into().ok()?).ok()
}

pub(crate) fn physical_route(route: &LocalPhysicalRoute) -> PhysicalRoute {
    // AndroidLocalNetworkSource.linksEvent records RouteInfo.type on API 33+,
    // and 0 where older APIs cannot prove it.
    const RTN_UNICAST: i32 = 1;
    const RTN_UNREACHABLE: i32 = 7;
    const RTN_THROW: i32 = 9;
    PhysicalRoute {
        destination: prefix(&route.destination),
        gateway: route.gateway,
        interface_index: route.interface_index,
        kind: match route.route_type {
            RTN_UNICAST => RouteKind::Unicast,
            RTN_UNREACHABLE => RouteKind::Unreachable,
            RTN_THROW => RouteKind::Throw,
            other => RouteKind::Unknown(other),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mullvad_types::settings::local_network_access::{
        LocalBypassRule, LocalNetworkAccess,
        eligibility::RouteDelivery,
        status::{
            ConnectedWifi, InactiveReason, LocalNetworkStatus, RuleState, WifiUnknownReason,
            current_wifi, rule_statuses,
        },
    };
    use talpid_types::local_network::{LocalPhysicalAddress, LocalPhysicalNetwork};
    use uuid::Uuid;

    fn identity() -> SsidIdentity {
        SsidIdentity::from_bytes(b"synthetic wifi".to_vec()).unwrap()
    }

    fn policy(conditioned: bool) -> LocalNetworkAccess {
        LocalNetworkAccess {
            enabled: true,
            rules: vec![LocalBypassRule {
                id: Uuid::nil(),
                name: "synthetic rule".into(),
                enabled: true,
                cidrs: vec!["192.168.0.0/16".parse().unwrap()],
                ssid_ids: conditioned.then(identity).into_iter().collect(),
            }],
            ..Default::default()
        }
    }

    fn state(policy: &LocalNetworkAccess, observation: Option<&NetworkObservation>) -> RuleState {
        rule_statuses(policy, observation)[0].state.clone()
    }

    fn inactive(reason: InactiveReason) -> RuleState {
        RuleState::Inactive(reason)
    }

    fn route(route_type: i32, gateway: Option<&str>) -> LocalPhysicalRoute {
        LocalPhysicalRoute {
            destination: LocalPhysicalPrefix {
                address: "10.0.2.0".parse().unwrap(),
                prefix_length: 24,
            },
            gateway: gateway.map(|ip| ip.parse().unwrap()),
            interface_index: 15,
            route_type,
        }
    }

    #[test]
    fn every_transport_number_is_converted() {
        for (number, physical, selected) in [
            (0, PhysicalTransport::Other, HomeConditionTransport::Other),
            (1, PhysicalTransport::Wifi, HomeConditionTransport::Wifi),
            (
                2,
                PhysicalTransport::Ethernet,
                HomeConditionTransport::Ethernet,
            ),
            (
                3,
                PhysicalTransport::Other,
                HomeConditionTransport::Cellular,
            ),
            (4, PhysicalTransport::Other, HomeConditionTransport::Other),
            (-1, PhysicalTransport::Other, HomeConditionTransport::Other),
        ] {
            assert_eq!(physical_transport(number), physical, "{number}");
            let network = selected_network(&HomeNetworkObservation {
                handle: 5,
                transport: number,
                addresses: vec![],
            });
            assert_eq!((network.handle, network.transport), (5, selected));
        }
    }

    #[test]
    fn invalid_prefixes_are_dropped_from_addresses_but_kept_as_unusable_routes() {
        let prefix = |address: &str, prefix_length| LocalPhysicalPrefix {
            address: address.parse().unwrap(),
            prefix_length,
        };
        let network = selected_network(&HomeNetworkObservation {
            handle: 5,
            transport: 1,
            addresses: vec![
                prefix("10.4.200.42", 24),
                prefix("10.4.200.42", 33),
                prefix("10.4.200.42", -1),
                prefix("fd00::1", 64),
            ],
        });
        // The host part of an address stays.
        assert_eq!(
            network.addresses,
            [
                "10.4.200.42/24".parse().unwrap(),
                "fd00::1/64".parse().unwrap()
            ]
        );
        for prefix_length in [-1, 33, 256] {
            let mut route = route(1, None);
            route.destination.prefix_length = prefix_length;
            assert_eq!(physical_route(&route).destination, None);
        }
    }

    /// Two routes that differ must still differ, even if both types are unknown.
    #[test]
    fn different_routes_stay_different() {
        let routes = [
            route(0, None),
            route(42, None),
            route(1, None),
            route(7, None),
            route(7, Some("10.0.2.2")),
            route(9, None),
        ]
        .map(|route| physical_route(&route));
        for (index, route) in routes.iter().enumerate() {
            assert_eq!(routes.iter().position(|other| other == route), Some(index));
        }
    }

    #[test]
    fn route_delivery_uses_proven_numeric_types_not_gateway_hints() {
        for (kind, gateway, expected) in [
            (1, None, RouteDelivery::OnLink),
            (
                1,
                Some("10.0.2.2"),
                RouteDelivery::Gateway("10.0.2.2".parse().unwrap()),
            ),
            (7, None, RouteDelivery::Unreachable),
            (9, None, RouteDelivery::Throw),
            (0, Some("10.0.2.2"), RouteDelivery::Unknown),
            (42, None, RouteDelivery::Unknown),
        ] {
            assert_eq!(
                RouteDelivery::from(&physical_route(&route(kind, gateway))),
                expected
            );
        }
    }

    #[test]
    fn snapshot_sequence_is_retained_for_observation_freshness() {
        let snapshot = LocalNetworkSnapshot {
            sequence: 97,
            ..Default::default()
        };
        assert_eq!(network_observation(&snapshot).sequence, 97);
        assert_eq!(
            LocalNetworkStatus::from_observation(
                &LocalNetworkAccess::default(),
                Some(&network_observation(&snapshot))
            )
            .observation_sequence,
            97
        );
    }

    fn snapshot() -> LocalNetworkSnapshot {
        let prefix = LocalPhysicalPrefix {
            address: "192.168.7.9".parse().unwrap(),
            prefix_length: 24,
        };
        let route = LocalPhysicalRoute {
            destination: prefix.clone(),
            gateway: None,
            interface_index: 4,
            route_type: 1,
        };
        LocalNetworkSnapshot {
            sequence: 1,
            authority_revision: 0,
            observer_running: true,
            local_ready: true,
            fine_ready: true,
            background_ready: true,
            location_enabled: true,
            location_allowed: true,
            networks: vec![LocalPhysicalNetwork {
                network_handle: 1,
                transport: 1,
                capabilities_fresh: true,
                links_fresh: true,
                blocked: false,
                interface_index: 4,
                addresses: vec![LocalPhysicalAddress {
                    prefix,
                    usable: true,
                }],
                routes: vec![route],
                ssid_hex: Some(identity().encoded_bytes()),
            }],
        }
    }

    #[test]
    fn location_off_with_granted_permissions_is_not_a_missing_permission() {
        let mut snapshot = snapshot();
        snapshot.location_enabled = false;
        snapshot.location_allowed = false;
        let observed = network_observation(&snapshot);
        assert!(observed.networks[0].ssid.is_none());
        assert_eq!(
            state(&policy(true), Some(&observed)),
            inactive(InactiveReason::LocationOff)
        );
        assert_eq!(
            current_wifi(Some(&observed)),
            ConnectedWifi::Unknown(WifiUnknownReason::LocationOff)
        );
        assert_eq!(
            state(&policy(false), Some(&observed)),
            RuleState::ConditionsMet
        );
    }

    #[test]
    fn foreground_only_location_reports_missing_background_access() {
        let mut snapshot = snapshot();
        snapshot.background_ready = false;
        snapshot.location_allowed = false;
        let observed = network_observation(&snapshot);
        assert!(observed.networks[0].ssid.is_none());
        assert_eq!(
            state(&policy(true), Some(&observed)),
            inactive(InactiveReason::BackgroundLocationMissing)
        );
        assert_eq!(
            current_wifi(Some(&observed)),
            ConnectedWifi::Unknown(WifiUnknownReason::PermissionMissing)
        );
        assert_eq!(
            state(&policy(false), Some(&observed)),
            RuleState::ConditionsMet
        );
    }

    #[test]
    fn snapshot_mapping_keeps_routes_and_discards_unreadable_identity() {
        let mut snapshot = snapshot();
        let observed = network_observation(&snapshot);
        assert_eq!(
            observed.networks[0].routes,
            [physical_route(&snapshot.networks[0].routes[0])]
        );
        assert_eq!(
            state(&policy(true), Some(&observed)),
            RuleState::ConditionsMet
        );
        snapshot.location_allowed = false;
        let observed = network_observation(&snapshot);
        assert!(observed.networks[0].ssid.is_none());
        assert_eq!(
            current_wifi(Some(&observed)),
            ConnectedWifi::Unknown(WifiUnknownReason::PermissionMissing)
        );
        assert_eq!(
            state(&policy(true), Some(&observed)),
            inactive(InactiveReason::LocationPermissionMissing)
        );
        assert_eq!(
            state(&policy(false), Some(&observed)),
            RuleState::ConditionsMet
        );
    }
}
