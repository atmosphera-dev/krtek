use mullvad_management_interface::types::{ToolRouteInfo, tool_route_info::Kind};
use mullvad_types::settings::local_network_access::eligibility::{
    NetworkObservation, PhysicalTransport,
};
use talpid_tunnel::android_frontend::SystemDnsSnapshot;

pub(super) fn tunnel_dns_route(
    kind: Kind,
    relay: Option<String>,
    snapshot: Option<&SystemDnsSnapshot>,
    observation: Option<&NetworkObservation>,
) -> ToolRouteInfo {
    let mut route = ToolRouteInfo {
        kind: kind as i32,
        relay,
        ..Default::default()
    };
    attach_physical_egress(&mut route, snapshot, observation);
    route
}

/// Add the observed underlay to the diagnostic result. This does not select a
/// network for the probe or grant it permission to send.
pub(super) fn attach_physical_egress(
    route: &mut ToolRouteInfo,
    snapshot: Option<&SystemDnsSnapshot>,
    observation: Option<&NetworkObservation>,
) {
    if route.interface_name.is_none()
        && let Some(snapshot) = snapshot
    {
        route.network_handle = snapshot.network_handle;
        route.transport.clone_from(&snapshot.transport);
        route.interface_name = interface_name(snapshot.interface_index);
        observe_local_network(route, observation);
    }
}

pub(super) fn interface_name(index: i32) -> Option<String> {
    nix::net::if_::if_indextoname(u32::try_from(index).ok()?)
        .ok()
        .and_then(|name| name.into_string().ok())
}

pub(super) fn observe_local_network(
    route: &mut ToolRouteInfo,
    observation: Option<&NetworkObservation>,
) {
    if let Some(network) = observation
        .and_then(|observation| {
            observation
                .networks
                .iter()
                .find(|network| network.handle == route.network_handle)
        })
        .filter(|network| network.capabilities_fresh && network.links_fresh)
    {
        route.wifi_name = network
            .ssid
            .as_ref()
            .and_then(|ssid| String::from_utf8(ssid.bytes().to_vec()).ok());
        route.transport = match network.transport {
            PhysicalTransport::Wifi => Some("wifi".into()),
            PhysicalTransport::Ethernet => Some("ethernet".into()),
            PhysicalTransport::Other => route.transport.take(),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::classify_ping_route;
    use krtek_private_paths::tools::PingLane;
    use mullvad_types::settings::local_network_access::{
        SsidIdentity, eligibility::PhysicalNetwork,
    };

    fn wifi_snapshot() -> SystemDnsSnapshot {
        SystemDnsSnapshot {
            token: 1,
            dns_servers: vec![],
            interface_index: nix::net::if_::if_nametoindex("lo").unwrap() as i32,
            probe_plaintext_allowed: false,
            network_handle: 42,
            transport: Some("wifi".into()),
        }
    }

    #[test]
    fn wireguard_dns_reports_physical_interface_in_both_tunnel_modes() {
        let snapshot = wifi_snapshot();
        for relay in [None, Some("Test relay".to_owned())] {
            let route =
                tunnel_dns_route(Kind::WireguardTunnel, relay.clone(), Some(&snapshot), None);

            assert_eq!(route.kind, Kind::WireguardTunnel as i32);
            assert_eq!(route.relay, relay);
            assert_eq!(route.interface_name.as_deref(), Some("lo"));
            assert_eq!(route.transport.as_deref(), Some("wifi"));
            assert_eq!(route.network_handle, snapshot.network_handle);
        }
    }

    #[test]
    fn mullvad_dns_reports_physical_interface() {
        let snapshot = wifi_snapshot();
        let route = tunnel_dns_route(Kind::MullvadVpnDns, None, Some(&snapshot), None);

        assert_eq!(route.kind, Kind::MullvadVpnDns as i32);
        assert_eq!(route.interface_name.as_deref(), Some("lo"));
        assert_eq!(route.transport.as_deref(), Some("wifi"));
        assert_eq!(route.network_handle, snapshot.network_handle);
    }

    #[test]
    fn tunnel_dns_does_not_guess_egress_without_a_snapshot() {
        let snapshot = wifi_snapshot();
        let observation = NetworkObservation {
            networks: vec![observed_wifi(&snapshot, snapshot.network_handle)],
            ..Default::default()
        };
        for kind in [Kind::WireguardTunnel, Kind::MullvadVpnDns] {
            let route = tunnel_dns_route(kind, None, None, Some(&observation));

            assert_eq!(route.kind, kind as i32);
            assert_eq!(route.network_handle, 0);
            assert_eq!(route.interface_name, None);
            assert_eq!(route.transport, None);
            assert_eq!(route.wifi_name, None);
        }
    }

    #[test]
    fn tunnel_ping_reports_only_the_matching_physical_observation() {
        let snapshot = wifi_snapshot();
        for lane in [PingLane::WireGuard, PingLane::Mullvad] {
            let mut route = classify_ping_route(lane);
            let mut observation = NetworkObservation {
                networks: vec![observed_wifi(&snapshot, snapshot.network_handle + 1)],
                ..Default::default()
            };
            attach_physical_egress(&mut route, Some(&snapshot), Some(&observation));
            assert_eq!(route.interface_name.as_deref(), Some("lo"));
            assert_eq!(route.transport.as_deref(), Some("wifi"));
            assert_eq!(route.network_handle, snapshot.network_handle);
            assert_eq!(route.wifi_name, None);

            observation.networks[0].handle = snapshot.network_handle;
            attach_physical_egress(&mut route, Some(&snapshot), Some(&observation));
            assert_eq!(route.wifi_name, None);

            let mut route = classify_ping_route(lane);
            attach_physical_egress(&mut route, Some(&snapshot), Some(&observation));
            assert_eq!(route.wifi_name.as_deref(), Some("Test Wi-Fi"));
        }
    }

    fn observed_wifi(snapshot: &SystemDnsSnapshot, handle: i64) -> PhysicalNetwork {
        PhysicalNetwork {
            handle,
            transport: PhysicalTransport::Wifi,
            capabilities_fresh: true,
            links_fresh: true,
            blocked: false,
            interface_index: snapshot.interface_index,
            addresses: vec![],
            routes: vec![],
            ssid: SsidIdentity::from_bytes(b"Test Wi-Fi".to_vec()),
        }
    }
}
