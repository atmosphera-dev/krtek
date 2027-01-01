//! The networks a machine is connected to. Names, addresses and hardware addresses stay out of
//! `Debug`, so that they can't end up in a log.

use ipnetwork::IpNetwork;
use std::{fmt, net::IpAddr, time::Duration};

/// The kernel's number of an interface. A name can be given to another interface, on another
/// network. A number is not used again.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct InterfaceIndex(pub u32);

/// Every network there is, complete each time.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Networks {
    /// In the order of their numbers. Tunnels, bridges and links of containers are no networks.
    pub list: Vec<Network>,
    /// The one the system sends its own internet traffic over, never a tunnel.
    pub selected: Option<InterfaceIndex>,
    /// Those that may hand out other DNS servers than what is known here, because they have just
    /// changed, or because somebody has set servers and does not say for which network.
    pub unsettled: Vec<InterfaceIndex>,
    /// Those among them that have changed themselves. The servers that are known may be the ones of
    /// the network before.
    pub just_changed: Vec<InterfaceIndex>,
    /// Those among them whose servers nobody has read since. What is known here is from before.
    pub with_old_servers: Vec<InterfaceIndex>,
    /// Ways into something else than a network: tunnels, containers and virtual machines.
    pub other_outlets: Vec<Outlet>,
    /// All other links. There may be DNS servers behind them of which nobody knows.
    pub unread_links: Vec<InterfaceIndex>,
    /// Links of other programs that may be a VPN. They are among the other outlets, too.
    pub vpns: Vec<Vpn>,
    /// The guard was needed when they were read, and ready. Then a network without a count is one that
    /// the kernel can't guard, unless it awaits one. Without this, nobody has asked, and none should be
    /// opened yet: it would stay unguarded for as long as it is open.
    pub with_counts: bool,
    /// The selected network is new. It has a route and no address yet, so nobody can tell which one it is.
    /// Not for long: there are links that never get an address of their own.
    pub awaits_address: bool,
    /// DNS servers on this machine that the user has set up and the system asks, such as one that
    /// encrypts every question. Never Krtek's own.
    pub own_dns_servers: Vec<IpAddr>,
    #[cfg(target_os = "linux")]
    pub dns_manager: DnsManager,
    /// Somebody has just set something else, and nobody knows yet what.
    pub is_dns_outdated: bool,
}

/// Who decides which DNS server is asked for a name.
#[cfg(target_os = "linux")]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum DnsManager {
    /// Whoever it is has not answered yet.
    #[default]
    Unknown,
    /// This is the only one that tells names apart.
    Resolved(talpid_dns::Resolved),
    /// The system asks systemd-resolved, and that is not there. It may be starting again.
    ResolvedIsGone,
    Other,
}

impl fmt::Debug for Networks {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Networks")
            .field("list", &self.list)
            .field("selected", &self.selected)
            .field("unsettled", &self.unsettled)
            .field("just_changed", &self.just_changed)
            .field("with_old_servers", &self.with_old_servers)
            .field("other_outlets", &self.other_outlets)
            .field("unread_links", &self.unread_links)
            .field("vpns", &self.vpns)
            .field("with_counts", &self.with_counts)
            .field("awaits_address", &self.awaits_address)
            .field("own_dns_server_count", &self.own_dns_servers.len())
            .field("is_dns_outdated", &self.is_dns_outdated)
            .finish_non_exhaustive()
    }
}

/// A link that is no network, and what its program has told the system about DNS.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Vpn {
    pub interface: InterfaceIndex,
    /// Packets that go past Krtek enter it if there is no closer route.
    pub has_default_route: bool,
    pub dns_servers: Vec<IpAddr>,
}

impl fmt::Debug for Vpn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Vpn")
            .field("interface", &self.interface)
            .field("has_default_route", &self.has_default_route)
            .field("dns_server_count", &self.dns_servers.len())
            .finish()
    }
}

/// Where packets of this machine leave.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Outlet {
    pub interface: InterfaceIndex,
    /// Only those from this address. `None`: from any.
    pub source: Option<IpAddr>,
}

impl fmt::Debug for Outlet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Outlet")
            .field("interface", &self.interface)
            .field("from_any", &self.source.is_none())
            .finish()
    }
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
    /// The Wi-Fi connection of the link below a virtual LAN. Its network is another one than that
    /// one, but it changes with it.
    pub wifi_below: Option<WifiConnection>,
    /// How often the kernel has seen the link lose its carrier. A cable that was unplugged for a
    /// moment may be in another network now.
    pub carrier_losses: Option<u32>,
    /// What the kernel had counted before any of this was read. See [`Confirmed`].
    pub count: Option<u64>,
    /// The kernel is still being prepared to count here, which can take long. Nothing is opened
    /// before that, because it would stay unguarded.
    pub awaits_count: bool,
}

/// One connection to a network that was looked at. A permission for the network belongs to it, and
/// ends with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Confirmed {
    pub interface: InterfaceIndex,
    /// The kernel's count of changes, read before anything else about the network. `None`: the
    /// kernel does not count, so a change may be noticed too late.
    pub count: Option<u64>,
    pub connection: Connection,
}

/// What tells a connection from an earlier one of the same interface.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Connection {
    pub access_point: Option<MacAddress>,
    pub since: Option<BootTime>,
    pub carrier_losses: Option<u32>,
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
    pub kind: RouteKind,
}

/// Whether anything is delivered over a route. One that refuses a part of a wider range has no
/// interface, and counts for every network.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouteKind {
    Unicast,
    /// Refused or dropped, or it is this machine itself.
    Unreachable,
    /// As if this table had no route there.
    Throw,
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

    fn is_settled(&self, interface: InterfaceIndex) -> bool {
        !self.unsettled.contains(&interface)
    }

    fn settled_other_outlets(&self) -> impl Iterator<Item = Outlet> + '_ {
        let others = self.other_outlets.iter().copied();
        others.filter(|outlet| self.is_settled(outlet.interface))
    }

    /// Every way except into a network or a VPN whose DNS servers are not known for certain. One
    /// that nobody has looked at yet is not among them, and neither is a new address in a known
    /// network.
    pub fn settled_outlets(&self) -> Vec<Outlet> {
        let networks = self.list.iter();
        let networks = networks.filter(|network| self.is_settled(network.interface));
        let outlets = networks.flat_map(Network::outlets);
        outlets.chain(self.settled_other_outlets()).collect()
    }

    /// Every way except into a VPN whose DNS servers are not known for certain, or into a link that
    /// nobody has looked at yet. That may be one, and the system asks a VPN for every name even if
    /// it has another DNS server for them already.
    pub fn outlets_except_new_vpns(&self) -> Vec<Outlet> {
        let networks = self.list.iter().map(|network| network.interface);
        let links = networks.chain(self.unread_links.iter().copied());
        let outlets = links.map(|interface| Outlet {
            interface,
            source: None,
        });
        outlets.chain(self.settled_other_outlets()).collect()
    }
}

impl Network {
    fn outlets(&self) -> impl Iterator<Item = Outlet> + '_ {
        self.addresses.iter().map(|address| Outlet {
            interface: self.interface,
            source: Some(address.ip()),
        })
    }

    /// The connection to this network, for a permission. `None` while it is not known which network
    /// it is or whether the kernel will guard it, and for links that are not a local network, such as
    /// a mobile modem.
    pub fn confirmed(&self) -> Option<Confirmed> {
        if self.awaits_count {
            return None;
        }
        let wifi = self.wifi.as_ref().or(self.wifi_below.as_ref());
        match self.transport {
            Transport::Wifi if wifi.is_some() => (),
            Transport::Cable => (),
            Transport::Wifi | Transport::Other => return None,
        }
        Some(Confirmed {
            interface: self.interface,
            count: self.count,
            connection: self.connection(),
        })
    }

    /// Also of one that can't be confirmed.
    pub fn connection(&self) -> Connection {
        let wifi = self.wifi.as_ref().or(self.wifi_below.as_ref());
        Connection {
            access_point: wifi.map(|wifi| wifi.access_point),
            since: wifi.and_then(|wifi| wifi.since),
            carrier_losses: self.carrier_losses,
        }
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
            .field("carrier_losses", &self.carrier_losses)
            .field("count", &self.count)
            .field("awaits_count", &self.awaits_count)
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
                kind: RouteKind::Unicast,
            }],
            wifi: Some(WifiConnection {
                ssid: b"HomeNet".to_vec(),
                access_point: MacAddress([0x02, 0xaa, 0xbb, 0xcc, 0xdd, 0xee]),
                since: Some(BootTime(Duration::from_secs(60))),
            }),
            dns_servers: vec!["192.168.7.53".parse().unwrap()],
            wifi_below: None,
            carrier_losses: Some(2),
            count: Some(9),
            awaits_count: false,
        }
    }

    #[test]
    fn only_a_network_that_is_known_can_be_confirmed() {
        let mut network = wifi();
        let first = network.confirmed().unwrap();
        assert_eq!((first.interface, first.count), (InterfaceIndex(3), Some(9)));
        // The same access point again, a minute later.
        let since = Some(BootTime(Duration::from_secs(120)));
        network.wifi.as_mut().unwrap().since = since;
        assert_ne!(network.confirmed().unwrap(), first);

        network.wifi = None;
        assert_eq!(network.confirmed(), None);
        network.transport = Transport::Other;
        assert_eq!(network.confirmed(), None);
        network.transport = Transport::Cable;
        let first = network.confirmed().unwrap();
        network.carrier_losses = Some(3);
        assert_ne!(network.confirmed().unwrap(), first);

        // A virtual LAN on top of Wi-Fi, which goes to another access point.
        network.wifi_below = wifi().wifi;
        let first = network.confirmed().unwrap();
        let below = network.wifi_below.as_mut().unwrap();
        below.access_point = MacAddress([0x02, 0xaa, 0xbb, 0xcc, 0xdd, 0xff]);
        assert_ne!(network.confirmed().unwrap(), first);

        network.awaits_count = true;
        assert_eq!(network.confirmed(), None, "it would be open and unguarded");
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
    fn a_network_is_an_outlet_with_its_own_addresses_once_it_has_settled() {
        let tunnel = Outlet {
            interface: InterfaceIndex(7),
            source: None,
        };
        let mut networks = Networks {
            list: vec![wifi()],
            other_outlets: vec![tunnel],
            ..Networks::default()
        };
        let own = wifi().addresses.into_iter().map(|address| Outlet {
            interface: InterfaceIndex(3),
            source: Some(address.ip()),
        });
        let expected: Vec<_> = own.chain([tunnel]).collect();
        assert!(expected.len() > 1);
        assert_eq!(networks.settled_outlets(), expected);
        networks.unsettled = vec![InterfaceIndex(3)];
        assert_eq!(networks.settled_outlets(), [tunnel]);
        networks.unsettled = vec![InterfaceIndex(7)];
        assert!(!networks.settled_outlets().contains(&tunnel));
    }

    #[test]
    fn only_a_new_vpn_is_no_outlet_while_the_networks_do_not_matter() {
        let from_any = |number| Outlet {
            interface: InterfaceIndex(number),
            source: None,
        };
        let mut networks = Networks {
            list: vec![wifi()],
            unread_links: vec![InterfaceIndex(5)],
            other_outlets: vec![from_any(7), from_any(8)],
            unsettled: vec![InterfaceIndex(3)],
            ..Networks::default()
        };
        let all = [3, 5, 7, 8].map(from_any);
        assert_eq!(networks.outlets_except_new_vpns(), all);
        networks.unsettled.push(InterfaceIndex(7));
        let others = [3, 5, 8].map(from_any);
        assert_eq!(networks.outlets_except_new_vpns(), others);
    }

    #[test]
    fn debug_output_tells_no_names_and_no_addresses() {
        let network = wifi();
        let connection = network.wifi.clone().unwrap();
        let networks = Networks {
            list: vec![network.clone()],
            other_outlets: network.outlets().collect(),
            own_dns_servers: vec!["127.0.0.77".parse().unwrap()],
            vpns: vec![Vpn {
                dns_servers: vec!["192.168.8.1".parse().unwrap()],
                ..Vpn::default()
            }],
            ..Networks::default()
        };
        let text = format!(
            "{networks:?} {network:?} {connection:?} {:?} {:?} {:?} {:?}",
            network.outlets().collect::<Vec<_>>(),
            connection.access_point,
            network.routes,
            network.confirmed()
        );
        // The name as text and as a list of bytes.
        for secret in [
            "HomeNet", "72, 111", "192.168", "127.0", "170", "aa", "company",
        ] {
            assert!(!text.to_lowercase().contains(&secret.to_lowercase()));
        }
    }
}
