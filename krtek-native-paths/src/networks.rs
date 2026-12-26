//! The networks a machine is connected to. Names, addresses and hardware addresses stay out of
//! `Debug`, so that they can't end up in a log.

use ipnetwork::IpNetwork;
use std::{fmt, net::IpAddr, time::Duration};

/// The kernel's number of an interface. A name can be given to another interface, on another
/// network. A number is not used again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct InterfaceIndex(pub u32);

/// Every network there is, complete each time.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Networks {
    /// In the order of their numbers. Tunnels, bridges and links of containers are no networks.
    pub list: Vec<Network>,
    /// The one the system sends its own internet traffic over, never a tunnel.
    pub selected: Option<InterfaceIndex>,
    /// DNS servers on this machine that the user has set up and the system asks, such as one that
    /// encrypts every question. Never Krtek's own.
    pub own_dns_servers: Vec<IpAddr>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Network {
    pub interface: InterfaceIndex,
    pub transport: Transport,
    /// The machine's own addresses that are ready for use, each with the length of its range.
    pub addresses: Vec<IpNetwork>,
    /// Those of the main routing table that lead into this network.
    pub routes: Vec<Route>,
    /// `None` on Wi-Fi means that it is not known, or not proved yet, which network this is.
    pub wifi: Option<WifiConnection>,
    /// The DNS servers that this network advertises.
    pub dns_servers: Vec<IpAddr>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transport {
    Wifi,
    Cable,
    /// Such as a mobile modem.
    Other,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Route {
    pub destination: IpNetwork,
    /// `None`: the destination is directly on the network.
    pub gateway: Option<IpAddr>,
}

/// One connection to one access point. Present only after the access point has proved that it
/// knows the password. In a network without a password there is nothing to prove, so there it is
/// present at once, and anybody can offer a network with that name.
#[derive(Clone, PartialEq, Eq)]
pub struct WifiConnection {
    /// Bytes, not text.
    pub ssid: Vec<u8>,
    pub access_point: MacAddress,
    /// Tells this connection from an earlier one to the same access point. `None` if the driver
    /// does not say, and then they can't be told apart.
    pub since: Option<BootTime>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct MacAddress(pub [u8; 6]);

/// Time since the machine started, including the time it was suspended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct BootTime(pub Duration);

impl Networks {
    pub fn get(&self, interface: InterfaceIndex) -> Option<&Network> {
        self.list
            .iter()
            .find(|network| network.interface == interface)
    }

    pub fn selected(&self) -> Option<&Network> {
        self.get(self.selected?)
    }
}

impl fmt::Debug for Network {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Network")
            .field("interface", &self.interface)
            .field("transport", &self.transport)
            .field("address_count", &self.addresses.len())
            .field("route_count", &self.routes.len())
            .field("wifi", &self.wifi)
            .field("dns_server_count", &self.dns_servers.len())
            .finish()
    }
}

impl fmt::Debug for Route {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Route(redacted)")
    }
}

impl fmt::Debug for WifiConnection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("WifiConnection(redacted)")
    }
}

impl fmt::Debug for MacAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("MacAddress(redacted)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wifi() -> Network {
        Network {
            interface: InterfaceIndex(3),
            transport: Transport::Wifi,
            addresses: vec!["192.168.7.100/24".parse().unwrap()],
            routes: vec![Route {
                destination: "0.0.0.0/0".parse().unwrap(),
                gateway: Some("192.168.7.1".parse().unwrap()),
            }],
            wifi: Some(WifiConnection {
                ssid: b"HomeNet".to_vec(),
                access_point: MacAddress([0x02, 0xaa, 0xbb, 0xcc, 0xdd, 0xee]),
                since: Some(BootTime(Duration::from_secs(60))),
            }),
            dns_servers: vec!["192.168.7.53".parse().unwrap()],
        }
    }

    #[test]
    fn the_selected_network_is_the_one_with_that_number() {
        let mut networks = Networks {
            list: vec![wifi()],
            ..Networks::default()
        };
        assert_eq!(networks.selected(), None);
        networks.selected = Some(InterfaceIndex(3));
        assert_eq!(networks.selected(), Some(&wifi()));
        networks.selected = Some(InterfaceIndex(4));
        assert_eq!(networks.selected(), None);
    }

    #[test]
    fn debug_output_tells_no_names_and_no_addresses() {
        let network = wifi();
        let connection = network.wifi.clone().unwrap();
        let text = format!(
            "{network:?} {connection:?} {:?} {:?}",
            connection.access_point, network.routes
        );
        // The name as text and as a list of bytes.
        for secret in ["HomeNet", "72, 111", "192.168", "170", "aa"] {
            assert!(!text.to_lowercase().contains(&secret.to_lowercase()));
        }
    }
}
