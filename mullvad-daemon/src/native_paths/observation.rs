//! Turns the networks that the kernel reports into what the policy decides on.

use krtek_native_paths::{Network, Networks, Transport};
use mullvad_types::settings::local_network_access::{
    SsidIdentity,
    eligibility::{
        NetworkObservation, PermissionState, PhysicalAddress, PhysicalNetwork, PhysicalRoute,
        PhysicalTransport, RouteKind, SelectedNetwork,
    },
    home_tunnel::HomeConditionTransport,
};

pub struct Observed {
    pub observation: NetworkObservation,
    /// The networks could be read.
    pub is_known: bool,
    /// If not, it can pause the tunnel and not resume it.
    pub is_complete: bool,
    /// The selected network may get an address at any moment, and then be another one than it seems.
    pub awaits_address: bool,
}

/// `None` if the networks can't be read. Then none is known, also not the one from before.
pub fn observed(networks: Option<&Networks>) -> Observed {
    let selected = networks.and_then(Networks::selected);
    let list = networks.map_or(&[][..], |networks| &networks.list);
    Observed {
        observation: NetworkObservation {
            // The policy counts its samples.
            sequence: 0,
            permissions: Some(PERMISSIONS),
            networks: list.iter().map(physical_network).collect(),
            selected_home: selected.map(selected_network),
        },
        is_known: networks.is_some(),
        is_complete: networks.is_some() && !selected.is_some_and(waits_for_its_name),
        awaits_address: networks.is_some_and(|networks| networks.awaits_address),
    }
}

/// Linux asks nobody for permission to see the networks.
const PERMISSIONS: PermissionState = PermissionState {
    local_network: true,
    precise_location: true,
    background_location: true,
    location_enabled: true,
    location_allowed: true,
};

fn waits_for_its_name(network: &Network) -> bool {
    network.transport == Transport::Wifi && network.wifi.is_none()
}

fn handle(network: &Network) -> i64 {
    network.interface.0.into()
}

fn physical_network(network: &Network) -> PhysicalNetwork {
    // The kernel's numbers are positive.
    let interface_index = i32::try_from(network.interface.0).unwrap_or(0);
    let addresses = network.addresses.iter();
    let routes = network.routes.iter();
    let ssid = network.wifi.as_ref().map(|wifi| wifi.ssid.clone());
    PhysicalNetwork {
        handle: handle(network),
        transport: match network.transport {
            Transport::Wifi => PhysicalTransport::Wifi,
            Transport::Cable => PhysicalTransport::Ethernet,
            Transport::Other => PhysicalTransport::Other,
        },
        // A sample is read at once.
        capabilities_fresh: true,
        links_fresh: true,
        blocked: false,
        interface_index,
        addresses: addresses
            .map(|prefix| PhysicalAddress {
                prefix: *prefix,
                usable: true,
            })
            .collect(),
        routes: routes
            .map(|route| PhysicalRoute {
                destination: Some(route.destination),
                gateway: route.gateway,
                interface_index,
                kind: match route.kind {
                    krtek_native_paths::RouteKind::Unicast => RouteKind::Unicast,
                    krtek_native_paths::RouteKind::Unreachable => RouteKind::Unreachable,
                    krtek_native_paths::RouteKind::Throw => RouteKind::Throw,
                },
            })
            .collect(),
        ssid: ssid.and_then(SsidIdentity::from_bytes),
    }
}

fn selected_network(network: &Network) -> SelectedNetwork {
    SelectedNetwork {
        handle: handle(network),
        transport: match network.transport {
            Transport::Wifi => HomeConditionTransport::Wifi,
            Transport::Cable => HomeConditionTransport::Ethernet,
            Transport::Other => HomeConditionTransport::Other,
        },
        addresses: network.addresses.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native_paths::fixtures::{network, networks};
    use mullvad_types::settings::local_network_access::home_tunnel::HomeConditionNetwork;

    const ADDRESS: &str = "192.168.7.100/24";

    #[test]
    fn the_policy_sees_the_name_and_the_addresses_of_the_selected_network() {
        let wifi = network(3, Transport::Wifi, ADDRESS, Some(b"\xffhome"));
        let cable = network(4, Transport::Cable, ADDRESS, None);
        let observed = observed(Some(&networks(&[wifi, cable])));
        assert!(observed.is_complete);
        let seen = HomeConditionNetwork::from_observation(&observed.observation).unwrap();
        assert_eq!(seen.transport, HomeConditionTransport::Wifi);
        assert_eq!(seen.ssid.unwrap().bytes(), b"\xffhome");
        assert_eq!(seen.addresses, [ADDRESS.parse().unwrap()]);

        let [wifi, cable] = &observed.observation.networks[..] else {
            panic!("both networks are there");
        };
        assert_eq!((wifi.handle, wifi.interface_index), (3, 3));
        assert_eq!(cable.transport, PhysicalTransport::Ethernet);
        assert_eq!(cable.ssid, None);
        let route = &cable.routes[0];
        assert_eq!(route.gateway, Some("192.168.7.1".parse().unwrap()));
        assert_eq!((route.interface_index, route.kind), (4, RouteKind::Unicast));
    }

    #[test]
    fn a_sample_is_complete_unless_the_selected_wifi_has_no_name_yet() {
        let named = || network(3, Transport::Wifi, ADDRESS, Some(b"home"));
        let unnamed = || network(4, Transport::Wifi, ADDRESS, None);
        let cable = || network(5, Transport::Cable, ADDRESS, None);
        for (list, is_complete) in [
            (vec![], true),
            (vec![named(), unnamed()], true),
            (vec![cable(), unnamed()], true),
            (vec![unnamed(), named()], false),
        ] {
            let observed = observed(Some(&networks(&list)));
            assert_eq!(observed.is_complete, is_complete, "{list:?}");
        }
    }

    #[test]
    fn networks_that_can_not_be_read_are_not_there() {
        let observed = observed(None);
        assert!(!observed.is_complete);
        assert!(observed.observation.networks.is_empty());
        assert_eq!(observed.observation.selected_home, None);
    }
}
