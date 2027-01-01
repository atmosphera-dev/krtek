//! Makes [`Networks`] of what the kernel lists.

use super::super::{
    guard::Candidate,
    routing::{MAIN_TABLE, ip, table_of_route},
    wifi::{WifiInterfaces, WifiUse},
};
use crate::names::INTERFACE_PREFIX;
use crate::networks::{
    DnsManager, InterfaceIndex, Network, Networks, Outlet, Route, RouteKind, Transport, Vpn,
    WifiConnection,
};
use ipnetwork::IpNetwork;
use netlink_packet_route::{
    AddressFamily,
    address::{AddressAttribute, AddressFlags, AddressMessage},
    link::{InfoKind, LinkAttribute, LinkFlags, LinkInfo, LinkLayerType, LinkMessage},
    route::{RouteAttribute, RouteMessage, RouteType, RouteVia},
};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

pub struct Listed {
    pub links: Vec<LinkMessage>,
    pub addresses: Vec<AddressMessage>,
    pub routes: Vec<RouteMessage>,
}

impl Listed {
    /// Whether a default route leads into a link that is not listed. It has come meanwhile, or it
    /// can't be read. In both cases it is not clear which network is selected.
    pub fn has_default_into_unknown_link(&self) -> bool {
        let is_unknown = |interface: InterfaceIndex| {
            let mut links = self.links.iter();
            links.all(|link| link.header.index != interface.0)
        };
        let mut ways = self.routes.iter().flat_map(ways);
        ways.any(|way| way.is_default() && way.interface.is_some_and(is_unknown))
    }

    pub fn networks(&self, wifi: &WifiInterfaces) -> Networks {
        let routes: Vec<_> = self.routes.iter().flat_map(ways).collect();
        let links = self.links.iter().filter_map(|link| {
            let interface = InterfaceIndex(link.header.index);
            let wifi_below = self.wifi_below(link, wifi);
            let (transport, wifi) = match self.is_bridged_network(link, &routes, wifi) {
                true => (Transport::Cable, None),
                false => transport(link, wifi.get(&interface))?,
            };
            let addresses = self.addresses.iter();
            Some(Network {
                interface,
                transport,
                addresses: addresses
                    .filter(|address| address.header.index == interface.0)
                    .filter_map(usable_address)
                    .collect(),
                routes: routes_into(interface, &routes),
                wifi,
                dns_servers: vec![],
                wifi_below,
                carrier_losses: self.carrier_losses(link),
                count: None,
                awaits_count: false,
            })
        });
        let mut list: Vec<_> = links.collect();
        list.sort_by_key(|network| network.interface);
        // They compete with the networks, and when one of them wins, none is selected.
        let hidden = self.links.iter().filter(|link| hides_a_network(link));
        let hidden = hidden.map(|link| InterfaceIndex(link.header.index));
        let is_listed = |hidden: &InterfaceIndex| {
            let mut list = list.iter();
            list.any(|network| network.interface == *hidden)
        };
        let hidden: Vec<_> = hidden.filter(|hidden| !is_listed(hidden)).collect();
        let selected = selected(&list, &hidden, &routes);
        let index = |link: &LinkMessage| InterfaceIndex(link.header.index);
        let others = self.links.iter();
        let others = others.filter(|link| !is_listed(&index(link)) && !is_loopback(link));
        let (others, unread): (Vec<_>, Vec<_>) =
            others.partition(|link| self.is_other_outlet(link, wifi));
        let other_outlets = others.iter().map(|link| Outlet {
            interface: index(link),
            source: None,
        });
        let vpns = others.iter().filter(|link| can_be_vpn(link));
        let vpns = vpns.map(|link| Vpn {
            interface: index(link),
            ..Vpn::default()
        });
        Networks {
            other_outlets: other_outlets.collect(),
            unread_links: unread.into_iter().map(index).collect(),
            vpns: vpns.collect(),
            list,
            selected,
            // Read elsewhere.
            own_dns_servers: vec![],
            dns_manager: DnsManager::Unknown,
            is_dns_outdated: false,
            unsettled: vec![],
            just_changed: vec![],
            with_old_servers: vec![],
            with_counts: false,
            awaits_address: false,
        }
    }

    /// Whether a link can only lead to tunnels, containers and virtual machines. Not for a bridge
    /// with a cable that is no network, for the lack of a default route: there may be DNS servers
    /// at its other end, and nobody reads which ones.
    fn is_other_outlet(&self, link: &LinkMessage, wifi: &WifiInterfaces) -> bool {
        let mut ports = self.links.iter();
        let has_cable =
            ports.any(|port| is_port_of(port, link.header.index) && can_be_network(port, wifi));
        !has_cable && !can_be_network(link, wifi)
    }

    /// Whether this machine is on its network through a bridge, as is usual with virtual machines.
    /// The bridge has a default route, and a cable is plugged into one of its ports. Bridges that
    /// are only for containers or virtual machines have no such port.
    fn is_bridged_network(&self, link: &LinkMessage, ways: &[Way], wifi: &WifiInterfaces) -> bool {
        let bridge = link.header.index;
        let has_default = || {
            let mut ways = ways.iter();
            ways.any(|way| way.is_into(InterfaceIndex(bridge)) && way.is_default())
        };
        has_default() && is_bridge_with_cable(link, &self.links, wifi)
    }

    /// The Wi-Fi connection of the link that carries this one.
    fn wifi_below(&self, link: &LinkMessage, wifi: &WifiInterfaces) -> Option<WifiConnection> {
        let below = carrying(link, &self.links)?.header.index;
        match wifi.get(&InterfaceIndex(below))? {
            WifiUse::Client(connection) if below != link.header.index => connection.clone(),
            _ => None,
        }
    }

    fn carrier_losses(&self, link: &LinkMessage) -> Option<u32> {
        let attributes = &carrying(link, &self.links)?.attributes;
        attributes.iter().find_map(|attribute| match attribute {
            LinkAttribute::CarrierDownCount(losses) => Some(*losses),
            _ => None,
        })
    }
}

fn is_loopback(link: &LinkMessage) -> bool {
    link.header.flags.contains(LinkFlags::Loopback)
}

/// Whether another program may have made this outlet for a VPN. Not Krtek's own ones, and not those
/// for containers and virtual machines.
fn can_be_vpn(link: &LinkMessage) -> bool {
    let is_krteks = link.attributes.iter().any(|attribute| match attribute {
        LinkAttribute::IfName(name) => name.starts_with(INTERFACE_PREFIX),
        _ => false,
    });
    let is_port = |attribute: &LinkAttribute| matches!(attribute, LinkAttribute::Controller(_));
    let is_for_containers = matches!(
        kind(link),
        Some(
            InfoKind::Bridge
                | InfoKind::Veth
                | InfoKind::MacVlan
                | InfoKind::MacVtap
                | InfoKind::IpVlan
                | InfoKind::IpVtap
        )
    );
    is_connected(link) && !is_krteks && !is_for_containers && !link.attributes.iter().any(is_port)
}

fn is_connected(link: &LinkMessage) -> bool {
    let up = LinkFlags::Up | LinkFlags::LowerUp;
    link.header.flags.contains(up)
}

/// Not made for a tunnel, a container or a virtual machine.
fn is_socket(link: &LinkMessage) -> bool {
    let is_wire = matches!(
        kind(link),
        None | Some(InfoKind::Vlan | InfoKind::Bond | InfoKind::Team)
    );
    link.header.link_layer_type == LinkLayerType::Ether && is_wire
}

fn is_cable(link: &LinkMessage) -> bool {
    is_connected(link) && is_socket(link)
}

/// A tunnel always says of what kind it is.
fn is_modem(link: &LinkMessage) -> bool {
    matches!(
        (link.header.link_layer_type, kind(link)),
        (_, Some(InfoKind::Wwan)) | (LinkLayerType::Rawip | LinkLayerType::None, None)
    )
}

/// Whether a link leads into a network as soon as it is connected.
fn can_be_network(link: &LinkMessage, wifi: &WifiInterfaces) -> bool {
    match wifi.get(&InterfaceIndex(link.header.index)) {
        Some(WifiUse::Client(_)) => true,
        Some(WifiUse::Other) => false,
        None => is_socket(link) || is_modem(link),
    }
}

fn is_port_of(link: &LinkMessage, bridge: u32) -> bool {
    link.attributes.contains(&LinkAttribute::Controller(bridge))
}

/// A bridge that is connected, and a cable is plugged into one of its ports.
fn is_bridge_with_cable(link: &LinkMessage, links: &[LinkMessage], wifi: &WifiInterfaces) -> bool {
    let is_plugged_in = |port: &LinkMessage| {
        is_port_of(port, link.header.index)
            && !wifi.contains_key(&InterfaceIndex(port.header.index))
            && is_cable(port)
    };
    kind(link) == Some(&InfoKind::Bridge) && is_connected(link) && links.iter().any(is_plugged_in)
}

/// The link whose carrier is that of the cable. For a virtual LAN and a bridge that is a link below
/// it, of which the kernel tells them later, and not at all when the cable is back by then.
///
/// `None` for a bond, which can move to another cable by itself, and for a bridge that does not have
/// exactly one cable. Its other ports are of containers and virtual machines.
fn carrying<'a>(link: &'a LinkMessage, links: &'a [LinkMessage]) -> Option<&'a LinkMessage> {
    match kind(link) {
        Some(InfoKind::Bond | InfoKind::Team) => None,
        Some(InfoKind::Vlan) => {
            let below = link
                .attributes
                .iter()
                .find_map(|attribute| match attribute {
                    LinkAttribute::Link(below) => Some(*below),
                    _ => None,
                })?;
            let mut links_below = links
                .iter()
                .filter(|one| one.header.index < link.header.index);
            let below = links_below.find(|one| one.header.index == below)?;
            carrying(below, links)
        }
        Some(InfoKind::Bridge) => {
            let ports = links
                .iter()
                .filter(|one| is_port_of(one, link.header.index));
            let of_containers = [
                InfoKind::Veth,
                InfoKind::Tun,
                InfoKind::Bridge,
                InfoKind::Dummy,
            ];
            let is_cable =
                |port: &&LinkMessage| kind(port).is_none_or(|kind| !of_containers.contains(kind));
            let mut cables = ports.filter(is_cable);
            let cable = cables.next().filter(|_| cables.next().is_none())?;
            carrying(cable, links)
        }
        _ => Some(link),
    }
}

/// The links that lead into networks, as far as that can be said without their connection.
pub fn candidates(links: &[LinkMessage], wifi: &WifiInterfaces) -> Vec<Candidate> {
    let candidates = links.iter().filter_map(|link| {
        let interface = InterfaceIndex(link.header.index);
        if !is_bridge_with_cable(link, links, wifi) {
            transport(link, wifi.get(&interface))?;
        }
        let counted = carrying(link, links).map(|link| InterfaceIndex(link.header.index));
        Some(Candidate {
            interface,
            // Also a virtual LAN on top of one.
            is_wifi: wifi.contains_key(&counted.unwrap_or(interface)),
            counted,
        })
    });
    candidates.collect()
}

/// What kind of network a link leads into. `None` if it is down, or no network at all.
fn transport(
    link: &LinkMessage,
    wifi: Option<&WifiUse>,
) -> Option<(Transport, Option<WifiConnection>)> {
    // The port of a bridge or a bond is only a part of that.
    let is_port = |attribute: &LinkAttribute| matches!(attribute, LinkAttribute::Controller(_));
    if !is_connected(link) || link.attributes.iter().any(is_port) {
        return None;
    }
    match wifi {
        Some(WifiUse::Client(connection)) => return Some((Transport::Wifi, connection.clone())),
        Some(WifiUse::Other) => return None,
        None => (),
    }
    match link {
        _ if is_cable(link) => Some((Transport::Cable, None)),
        _ if is_modem(link) => Some((Transport::Other, None)),
        // Bridges, tunnels, and links of containers and virtual machines.
        _ => None,
    }
}

/// Whether the system's own traffic could leave this way without a tunnel, over a network that is
/// not known: a bridge without a cable, or the link of a container that this runs in.
fn hides_a_network(link: &LinkMessage) -> bool {
    is_connected(link)
        && matches!(
            kind(link),
            Some(InfoKind::Bridge | InfoKind::Veth | InfoKind::MacVlan | InfoKind::IpVlan)
        )
}

/// Only what software has made has a kind.
fn kind(link: &LinkMessage) -> Option<&InfoKind> {
    link.attributes.iter().find_map(|attribute| {
        let LinkAttribute::LinkInfo(info) = attribute else {
            return None;
        };
        info.iter().find_map(|info| match info {
            LinkInfo::Kind(kind) => Some(kind),
            _ => None,
        })
    })
}

/// The machine's own address, once it is certain that no other device has it.
fn usable_address(message: &AddressMessage) -> Option<IpNetwork> {
    let (mut own, mut other, mut flags) = (None, None, AddressFlags::empty());
    for attribute in &message.attributes {
        match attribute {
            AddressAttribute::Local(address) => own = Some(*address),
            // The other end of a direct line, or the same if there is none.
            AddressAttribute::Address(address) => other = Some(*address),
            AddressAttribute::Flags(all) => flags = *all,
            _ => (),
        }
    }
    let is_unproved =
        flags.contains(AddressFlags::Tentative) && !flags.contains(AddressFlags::Optimistic);
    if is_unproved || flags.contains(AddressFlags::Dadfailed) {
        return None;
    }
    IpNetwork::new(own.or(other)?, message.header.prefix_len).ok()
}

/// One route of the main table over one interface.
struct Way {
    /// `None` for a route that delivers nothing. It is one for every network.
    interface: Option<InterfaceIndex>,
    /// The smaller number wins.
    metric: u32,
    route: Route,
}

impl Way {
    fn is_default(&self) -> bool {
        self.route.destination.prefix() == 0
    }

    fn is_into(&self, interface: InterfaceIndex) -> bool {
        self.interface == Some(interface)
    }
}

/// A route can lead over several interfaces at once.
fn ways(message: &RouteMessage) -> Vec<Way> {
    if table_of_route(message) != MAIN_TABLE {
        return vec![];
    }
    let kind = match message.header.kind {
        RouteType::Unicast => RouteKind::Unicast,
        RouteType::Throw => RouteKind::Throw,
        _ => RouteKind::Unreachable,
    };
    let Some(destination) = destination(message) else {
        return vec![];
    };
    let metric = message
        .attributes
        .iter()
        .find_map(|attribute| match attribute {
            RouteAttribute::Priority(metric) => Some(*metric),
            _ => None,
        });
    let way = |interface: Option<u32>, attributes: &[RouteAttribute]| Way {
        interface: interface.map(InterfaceIndex),
        metric: metric.unwrap_or(0),
        route: Route {
            destination,
            gateway: attributes.iter().find_map(gateway),
            kind,
        },
    };
    if kind != RouteKind::Unicast {
        // For IPv6 the kernel names the loopback interface.
        return vec![way(None, &[])];
    }
    let mut ways = vec![];
    for attribute in &message.attributes {
        match attribute {
            RouteAttribute::Oif(interface) => ways.push(way(Some(*interface), &message.attributes)),
            RouteAttribute::MultiPath(hops) => ways.extend(
                hops.iter()
                    .map(|hop| way(Some(hop.interface_index), &hop.attributes)),
            ),
            _ => (),
        }
    }
    ways
}

fn destination(message: &RouteMessage) -> Option<IpNetwork> {
    let everything = match message.header.address_family {
        AddressFamily::Inet => IpAddr::V4(Ipv4Addr::UNSPECIFIED),
        AddressFamily::Inet6 => IpAddr::V6(Ipv6Addr::UNSPECIFIED),
        _ => return None,
    };
    let address = message
        .attributes
        .iter()
        .find_map(|attribute| match attribute {
            RouteAttribute::Destination(address) => Some(address),
            _ => None,
        });
    let address = address.map_or(Some(everything), ip)?;
    IpNetwork::new(address, message.header.destination_prefix_length).ok()
}

fn gateway(attribute: &RouteAttribute) -> Option<IpAddr> {
    match attribute {
        RouteAttribute::Gateway(address) => ip(address),
        RouteAttribute::Via(RouteVia::Inet(address)) => Some((*address).into()),
        RouteAttribute::Via(RouteVia::Inet6(address)) => Some((*address).into()),
        _ => None,
    }
}

/// Without those that never count, because there is a better one to the same destination. With those
/// that refuse a destination.
fn routes_into(interface: InterfaceIndex, ways: &[Way]) -> Vec<Route> {
    let own = || {
        let ways = ways.iter();
        ways.filter(|way| way.interface.is_none_or(|own| own == interface))
    };
    let mut routes: Vec<Route> = vec![];
    for way in own() {
        let mut same = own().filter(|other| other.route.destination == way.route.destination);
        let is_best = same.all(|other| way.metric <= other.metric);
        if is_best && !routes.contains(&way.route) {
            routes.push(way.route);
        }
    }
    routes
}

/// The network with the best default route, for IPv4 if there is one. While Mullvad or another
/// VPN takes the traffic, this is the network that carries the VPN. `None` if one of the `hidden`
/// links has the best route.
fn selected(list: &[Network], hidden: &[InterfaceIndex], ways: &[Way]) -> Option<InterfaceIndex> {
    let is_network = |interface| {
        let mut list = list.iter();
        list.any(|network| Some(network.interface) == interface)
    };
    let is_hidden = |interface: Option<InterfaceIndex>| {
        interface.is_some_and(|interface| hidden.contains(&interface))
    };
    let best = |is_ipv4: bool| {
        let defaults = ways.iter().filter(|way| {
            way.is_default()
                && way.route.destination.is_ipv4() == is_ipv4
                && (is_network(way.interface) || is_hidden(way.interface))
        });
        // Of equal ones a hidden link, because then it is not clear which network is used.
        // Otherwise the first one, as the kernel does.
        defaults.min_by_key(|way| (way.metric, is_network(way.interface)))
    };
    let best = best(true).or_else(|| best(false))?.interface;
    best.filter(|_| is_network(best))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::networks::MacAddress;
    use netlink_packet_route::route::{RouteAddress, RouteNextHop};

    fn link(index: u32, kind: Option<InfoKind>) -> LinkMessage {
        let mut link = LinkMessage::default();
        link.header.index = index;
        link.header.link_layer_type = LinkLayerType::Ether;
        link.header.flags = LinkFlags::Up | LinkFlags::LowerUp;
        let info = kind.map(|kind| LinkAttribute::LinkInfo(vec![LinkInfo::Kind(kind)]));
        link.attributes = info.into_iter().collect();
        link
    }

    fn address(index: u32, own: &str, flags: AddressFlags) -> AddressMessage {
        let own: IpNetwork = own.parse().unwrap();
        let mut address = AddressMessage::default();
        address.header.index = index;
        address.header.prefix_len = own.prefix();
        address.attributes = vec![
            AddressAttribute::Address(own.ip()),
            AddressAttribute::Flags(flags),
        ];
        address
    }

    fn route(index: u32, destination: &str, gateway: Option<&str>, metric: u32) -> RouteMessage {
        let destination: IpNetwork = destination.parse().unwrap();
        let mut route = RouteMessage::default();
        route.header.address_family = match destination {
            IpNetwork::V4(_) => AddressFamily::Inet,
            IpNetwork::V6(_) => AddressFamily::Inet6,
        };
        route.header.destination_prefix_length = destination.prefix();
        route.header.kind = RouteType::Unicast;
        route.attributes = vec![
            RouteAttribute::Table(MAIN_TABLE),
            RouteAttribute::Priority(metric),
            RouteAttribute::Oif(index),
        ];
        if destination.prefix() > 0 {
            let address = RouteAddress::from(destination.ip());
            route.attributes.push(RouteAttribute::Destination(address));
        }
        route.attributes.extend(gateway.map(via));
        route
    }

    fn via(gateway: &str) -> RouteAttribute {
        RouteAttribute::Gateway(gateway.parse::<IpAddr>().unwrap().into())
    }

    fn networks(links: Vec<LinkMessage>, routes: Vec<RouteMessage>) -> Networks {
        let addresses = vec![];
        let listed = Listed {
            links,
            addresses,
            routes,
        };
        listed.networks(&WifiInterfaces::new())
    }

    fn only(links: Vec<LinkMessage>) -> Option<Transport> {
        let networks = networks(links, vec![]);
        assert!(networks.list.len() < 2);
        networks.list.first().map(|network| network.transport)
    }

    #[test]
    fn tunnels_bridges_and_container_links_are_no_networks() {
        for kind in [
            InfoKind::Wireguard,
            InfoKind::Tun,
            InfoKind::Bridge,
            InfoKind::Veth,
            InfoKind::MacVlan,
            InfoKind::Dummy,
            InfoKind::Other("ppp".into()),
        ] {
            assert_eq!(only(vec![link(3, Some(kind))]), None);
        }
        for kind in [None, Some(InfoKind::Vlan), Some(InfoKind::Bond)] {
            assert_eq!(only(vec![link(3, kind)]), Some(Transport::Cable));
        }
    }

    #[test]
    fn a_modem_is_a_network_and_a_tunnel_without_a_hardware_address_is_not() {
        let without_address = |kind| {
            let mut link = link(3, kind);
            link.header.link_layer_type = LinkLayerType::None;
            link
        };
        assert_eq!(only(vec![without_address(None)]), Some(Transport::Other));
        let wwan = without_address(Some(InfoKind::Wwan));
        assert_eq!(only(vec![wwan]), Some(Transport::Other));
        assert_eq!(only(vec![without_address(Some(InfoKind::Tun))]), None);

        let mut loopback = link(1, None);
        loopback.header.link_layer_type = LinkLayerType::Loopback;
        assert_eq!(only(vec![loopback]), None);
    }

    #[test]
    fn what_can_be_a_network_is_followed_before_it_is_known() {
        let wifi = WifiInterfaces::from([(InterfaceIndex(3), WifiUse::Client(None))]);
        let bridge = link(5, Some(InfoKind::Bridge));
        let found = candidates(&[link(3, None), link(4, None), bridge], &wifi);
        let candidate = |interface, is_wifi| Candidate {
            interface: InterfaceIndex(interface),
            is_wifi,
            counted: Some(InterfaceIndex(interface)),
        };
        assert_eq!(found, [candidate(3, true), candidate(4, false)]);

        let mut vlan = link(6, Some(InfoKind::Vlan));
        vlan.attributes.push(LinkAttribute::Link(3));
        let over_wifi = Candidate {
            interface: InterfaceIndex(6),
            is_wifi: true,
            counted: Some(InterfaceIndex(3)),
        };
        assert_eq!(candidates(&[link(3, None), vlan], &wifi)[1], over_wifi);
    }

    #[test]
    fn the_carrier_of_a_virtual_lan_is_that_of_the_link_below() {
        let mut cable = link(3, None);
        cable.attributes.push(LinkAttribute::CarrierDownCount(5));
        let above = |index, below| {
            let mut vlan = link(index, Some(InfoKind::Vlan));
            vlan.attributes.push(LinkAttribute::Link(below));
            vlan.attributes.push(LinkAttribute::CarrierDownCount(0));
            vlan
        };
        let bond = link(6, Some(InfoKind::Bond));
        let links = vec![
            cable,
            above(4, 3),
            above(5, 4),
            bond,
            above(7, 6),
            above(8, 8),
        ];
        let candidates = candidates(&links, &WifiInterfaces::new());
        let counted: Vec<_> = candidates.iter().map(|one| one.counted).collect();
        let cable = Some(InterfaceIndex(3));
        assert_eq!(counted, [cable, cable, cable, None, None, None]);
        let list = networks(links, vec![]).list;
        let losses: Vec<_> = list.iter().map(|network| network.carrier_losses).collect();
        assert_eq!(losses, [Some(5), Some(5), Some(5), None, None, None]);
    }

    #[test]
    fn a_virtual_lan_changes_with_the_wifi_below_it() {
        let connection = WifiConnection {
            ssid: b"HomeNet".to_vec(),
            access_point: MacAddress([0x02, 0xaa, 0xbb, 0xcc, 0xdd, 0xee]),
            since: None,
        };
        let client = WifiUse::Client(Some(connection.clone()));
        let wifi = WifiInterfaces::from([(InterfaceIndex(3), client)]);
        let mut vlan = link(4, Some(InfoKind::Vlan));
        vlan.attributes.push(LinkAttribute::Link(3));
        let listed = Listed {
            links: vec![link(3, None), vlan, link(5, None)],
            addresses: vec![],
            routes: vec![],
        };
        let list = listed.networks(&wifi).list;
        let below: Vec<_> = list.iter().map(|one| one.wifi_below.clone()).collect();
        assert!(below == [None, Some(connection), None]);
        assert!(list[1].wifi.is_none(), "it is another network");
    }

    #[test]
    fn the_carrier_of_a_bridge_is_that_of_its_only_cable() {
        let port = |index, kind| {
            let mut port = link(index, kind);
            port.attributes.push(LinkAttribute::Controller(9));
            port
        };
        let counted = |ports: &[LinkMessage]| {
            let bridge = link(9, Some(InfoKind::Bridge));
            carrying(&bridge, ports).map(|link| link.header.index)
        };
        let machine = port(5, Some(InfoKind::Tun));
        let container = port(6, Some(InfoKind::Veth));
        let cable = port(3, None);
        assert_eq!(
            counted(&[machine.clone(), cable.clone(), container]),
            Some(3)
        );
        assert_eq!(counted(&[machine]), None);
        assert_eq!(counted(&[cable, port(4, None)]), None);
        assert_eq!(counted(&[link(3, None)]), None);
    }

    #[test]
    fn a_link_that_is_down_or_a_port_is_no_network() {
        for flags in [LinkFlags::Up, LinkFlags::LowerUp, LinkFlags::empty()] {
            let mut down = link(3, None);
            down.header.flags = flags;
            assert_eq!(only(vec![down]), None);
        }
        let mut port = link(3, None);
        port.attributes.push(LinkAttribute::Controller(9));
        assert_eq!(only(vec![port]), None);
    }

    #[test]
    fn wifi_is_told_apart_and_only_a_client_counts() {
        let home = WifiConnection {
            ssid: b"home".to_vec(),
            access_point: MacAddress([2; 6]),
            since: None,
        };
        let wifi = WifiInterfaces::from([
            (InterfaceIndex(3), WifiUse::Client(Some(home.clone()))),
            (InterfaceIndex(4), WifiUse::Client(None)),
            (InterfaceIndex(5), WifiUse::Other),
        ]);
        let links = [6, 5, 4, 3].map(|index| link(index, None)).to_vec();
        let listed = Listed {
            links,
            addresses: vec![],
            routes: vec![],
        };
        let networks = listed.networks(&wifi);
        let found: Vec<_> = networks
            .list
            .iter()
            .map(|network| (network.interface.0, network.transport, network.wifi.clone()))
            .collect();
        assert_eq!(
            found,
            [
                (3, Transport::Wifi, Some(home)),
                (4, Transport::Wifi, None),
                (6, Transport::Cable, None)
            ]
        );
    }

    #[test]
    fn an_address_counts_once_nobody_else_can_have_it() {
        use AddressFlags as Flags;
        for (flags, is_usable) in [
            (Flags::empty(), true),
            (Flags::Permanent, true),
            (Flags::Deprecated, true),
            (Flags::Tentative, false),
            (Flags::Tentative | Flags::Optimistic, true),
            (Flags::Tentative | Flags::Dadfailed, false),
            (Flags::Dadfailed, false),
        ] {
            let found = usable_address(&address(3, "fd07::100/64", flags));
            let expected = is_usable.then(|| "fd07::100/64".parse().unwrap());
            assert_eq!(found, expected, "{flags:?}");
        }
        // A direct line: the other end is listed too.
        let mut line = address(3, "10.0.0.1/32", Flags::Permanent);
        let own = "10.0.0.2".parse().unwrap();
        line.attributes.push(AddressAttribute::Local(own));
        assert_eq!(usable_address(&line), Some("10.0.0.2/32".parse().unwrap()));
    }

    #[test]
    fn each_network_has_its_own_addresses_and_routes() {
        let listed = Listed {
            links: vec![link(3, None), link(4, None)],
            addresses: vec![
                address(3, "192.168.1.5/24", AddressFlags::Permanent),
                address(4, "192.168.2.5/24", AddressFlags::Permanent),
                address(9, "192.168.9.5/24", AddressFlags::Permanent),
            ],
            routes: vec![
                route(3, "0.0.0.0/0", Some("192.168.1.1"), 100),
                route(3, "192.168.1.0/24", None, 100),
                route(4, "192.168.2.0/24", None, 100),
            ],
        };
        let networks = listed.networks(&WifiInterfaces::new());
        let first = &networks.list[0];
        assert_eq!(first.addresses, ["192.168.1.5/24".parse().unwrap()]);
        let expected = [
            Route {
                destination: "0.0.0.0/0".parse().unwrap(),
                gateway: Some("192.168.1.1".parse().unwrap()),
                kind: RouteKind::Unicast,
            },
            Route {
                destination: "192.168.1.0/24".parse().unwrap(),
                gateway: None,
                kind: RouteKind::Unicast,
            },
        ];
        assert!(first.routes == expected);
        assert_eq!(networks.list[1].routes.len(), 1);
        assert_eq!(networks.selected, Some(InterfaceIndex(3)));
    }

    #[test]
    fn a_route_that_refuses_a_part_counts_for_every_network() {
        let refusing = |kind, destination: &str, metric| {
            let mut route = route(1, destination, None, metric);
            route.header.kind = kind;
            route
        };
        let kinds = |routes: Vec<RouteMessage>| -> Vec<Vec<(String, RouteKind)>> {
            let networks = networks(vec![link(3, None), link(4, None)], routes);
            assert_eq!(networks.selected, None);
            let of = |network: &Network| {
                let routes = network.routes.iter();
                routes
                    .map(|route| (route.destination.to_string(), route.kind))
                    .collect()
            };
            networks.list.iter().map(of).collect()
        };
        let part = "10.0.9.0/24";
        for (kind, expected) in [
            (RouteType::Unreachable, RouteKind::Unreachable),
            (RouteType::BlackHole, RouteKind::Unreachable),
            (RouteType::Prohibit, RouteKind::Unreachable),
            (RouteType::Throw, RouteKind::Throw),
        ] {
            let found = kinds(vec![refusing(kind, part, 0)]);
            assert_eq!(found, vec![vec![(part.to_owned(), expected)]; 2]);
        }
        // Of two to the same destination the better one counts, on each network by itself.
        for (metric, first) in [(200, RouteKind::Unicast), (50, RouteKind::Unreachable)] {
            let routes = vec![
                route(3, part, None, 100),
                refusing(RouteType::Unreachable, part, metric),
            ];
            let found = kinds(routes);
            assert_eq!(found[0], [(part.to_owned(), first)]);
            assert_eq!(found[1], [(part.to_owned(), RouteKind::Unreachable)]);
        }
        // As a last resort, which is no network.
        let default = refusing(RouteType::Unreachable, "0.0.0.0/0", 4_000_000_000);
        let behind = route(3, "0.0.0.0/0", Some("192.168.1.1"), 100);
        let networks = networks(vec![link(3, None)], vec![default, behind]);
        assert_eq!(networks.selected, Some(InterfaceIndex(3)));
        assert_eq!(networks.list[0].routes[0].kind, RouteKind::Unicast);
    }

    #[test]
    fn only_the_best_route_to_a_destination_counts() {
        let gateways = |routes: Vec<RouteMessage>| -> Vec<Option<String>> {
            let networks = networks(vec![link(3, None)], routes);
            let routes = networks.list[0].routes.iter();
            routes
                .map(|route| route.gateway.map(|gateway| gateway.to_string()))
                .collect()
        };
        let one = |gateway, metric| route(3, "10.0.0.0/8", gateway, metric);
        let better = vec![one(Some("10.0.0.1"), 600), one(None, 0)];
        assert_eq!(gateways(better), [None]);
        let twice = vec![one(None, 100), one(None, 100)];
        assert_eq!(gateways(twice), [None]);
        // Two that are equally good.
        let both = vec![one(Some("10.0.0.1"), 100), one(Some("10.0.0.2"), 100)];
        assert_eq!(gateways(both).len(), 2);
    }

    #[test]
    fn other_tables_and_blocks_are_not_the_way_into_a_network() {
        let mut other_table = route(3, "0.0.0.0/0", Some("192.168.1.1"), 0);
        other_table.attributes[0] = RouteAttribute::Table(0x6b72);
        let mut block = route(3, "0.0.0.0/0", None, 0);
        block.header.kind = RouteType::Unreachable;
        let networks = networks(vec![link(3, None)], vec![other_table, block]);
        let [route] = &networks.list[0].routes[..] else {
            panic!("only the block is there: {networks:?}");
        };
        assert_eq!(route.kind, RouteKind::Unreachable);
        assert_eq!(networks.selected, None);
    }

    fn selected_of(routes: Vec<RouteMessage>) -> Option<u32> {
        let tunnel = link(9, Some(InfoKind::Tun));
        let links = vec![link(3, None), link(4, None), tunnel];
        Some(networks(links, routes).selected?.0)
    }

    #[test]
    fn the_best_default_route_selects_the_network() {
        let default = |index, metric| route(index, "0.0.0.0/0", Some("192.168.1.1"), metric);
        assert_eq!(selected_of(vec![]), None);
        assert_eq!(selected_of(vec![default(3, 600)]), Some(3));
        assert_eq!(selected_of(vec![default(3, 600), default(4, 100)]), Some(4));
        assert_eq!(selected_of(vec![default(4, 100), default(3, 100)]), Some(4));
        assert_eq!(selected_of(vec![route(3, "10.0.0.0/8", None, 0)]), None);
    }

    #[test]
    fn a_tunnel_with_the_default_route_is_never_selected() {
        let tunnel = route(9, "0.0.0.0/0", None, 0);
        assert_eq!(selected_of(vec![tunnel.clone()]), None);
        let behind = route(3, "0.0.0.0/0", Some("192.168.1.1"), 100);
        assert_eq!(selected_of(vec![tunnel, behind]), Some(3));
    }

    #[test]
    fn a_worse_network_does_not_take_the_place_of_a_bridge() {
        let default = |index, metric| route(index, "0.0.0.0/0", Some("192.168.1.1"), metric);
        let selected = |kind, metric| {
            let links = vec![link(3, None), link(8, Some(kind))];
            networks(links, vec![default(3, 600), default(8, metric)]).selected
        };
        let network = Some(InterfaceIndex(3));
        assert_eq!(selected(InfoKind::Bridge, 100), None);
        assert_eq!(selected(InfoKind::Bridge, 600), None);
        assert_eq!(selected(InfoKind::Bridge, 700), network);
        assert_eq!(selected(InfoKind::Veth, 100), None);
        assert_eq!(selected(InfoKind::Wireguard, 100), network);
        assert_eq!(selected(InfoKind::Tun, 100), network);
    }

    /// Its number is 8, and the port's is 5.
    fn bridged(port: LinkMessage, routes: Vec<RouteMessage>) -> Networks {
        let mut port = port;
        port.attributes.push(LinkAttribute::Controller(8));
        networks(vec![link(8, Some(InfoKind::Bridge)), port], routes)
    }

    #[test]
    fn a_bridge_with_a_cable_and_the_default_route_is_a_cable_network() {
        let default = || vec![route(8, "0.0.0.0/0", Some("192.168.1.1"), 100)];
        for kind in [None, Some(InfoKind::Vlan), Some(InfoKind::Bond)] {
            let found = bridged(link(5, kind), default());
            assert_eq!(found.selected, Some(InterfaceIndex(8)));
            // The port itself is only a part of it.
            assert_eq!(found.list.len(), 1);
            assert_eq!(found.list[0].transport, Transport::Cable);
            assert_eq!(found.list[0].routes.len(), 1);
        }
        let nothing = |networks: Networks| {
            assert_eq!((networks.list, networks.selected), (vec![], None));
        };
        // Virtual machines, containers, and an unplugged cable.
        for kind in [InfoKind::Tun, InfoKind::Veth, InfoKind::Dummy] {
            nothing(bridged(link(5, Some(kind)), default()));
        }
        let mut unplugged = link(5, None);
        unplugged.header.flags = LinkFlags::Up;
        nothing(bridged(unplugged, default()));
        nothing(bridged(
            link(5, None),
            vec![route(8, "10.0.0.0/8", None, 0)],
        ));
        // The cable of another bridge.
        let mut other = link(5, None);
        other.attributes.push(LinkAttribute::Controller(7));
        let bridge = link(8, Some(InfoKind::Bridge));
        nothing(networks(vec![bridge, other], default()));
    }

    #[test]
    fn only_what_can_not_become_a_network_is_another_outlet() {
        let mut unplugged = link(4, None);
        unplugged.header.flags = LinkFlags::empty();
        let port = |index, kind, bridge| {
            let mut port = link(index, kind);
            port.attributes.push(LinkAttribute::Controller(bridge));
            port
        };
        let listed = Listed {
            links: vec![
                link(3, None),
                unplugged,
                link(5, Some(InfoKind::Wireguard)),
                link(6, Some(InfoKind::Bridge)),
                port(7, Some(InfoKind::Veth), 6),
                link(8, Some(InfoKind::Bridge)),
                port(9, None, 8),
            ],
            addresses: vec![
                address(3, "192.168.1.5/24", AddressFlags::Permanent),
                address(8, "192.168.2.5/24", AddressFlags::Permanent),
            ],
            routes: vec![],
        };
        let mut networks = listed.networks(&WifiInterfaces::new());
        // Neither the cables nor the bridge with one, which is no network.
        let others = [5, 6, 7].map(|interface| Outlet {
            interface: InterfaceIndex(interface),
            source: None,
        });
        assert_eq!(networks.other_outlets, others);
        assert_eq!(networks.unread_links, [4, 8, 9].map(InterfaceIndex));
        networks.unsettled = vec![InterfaceIndex(3)];
        assert_eq!(networks.settled_outlets(), others);

        // With a default route the bridge is a network, and comes with those.
        let routes = vec![route(8, "0.0.0.0/0", Some("192.168.2.1"), 100)];
        let networks = Listed { routes, ..listed }.networks(&WifiInterfaces::new());
        assert_eq!(networks.other_outlets, others);
        assert!(networks.settled_outlets().contains(&Outlet {
            interface: InterfaceIndex(8),
            source: Some("192.168.2.5".parse().unwrap()),
        }));
    }

    #[test]
    fn a_link_of_another_program_can_be_a_vpn() {
        let named = |index, name: &str, kind| {
            let mut link = link(index, Some(kind));
            link.attributes.push(LinkAttribute::IfName(name.to_owned()));
            link
        };
        let mut port = named(6, "tap0", InfoKind::Tun);
        port.attributes.push(LinkAttribute::Controller(7));
        let mut down = named(8, "tun1", InfoKind::Tun);
        down.header.flags = LinkFlags::Up;
        let mut loopback = named(1, "lo", InfoKind::Dummy);
        loopback.header.flags |= LinkFlags::Loopback;
        let links = vec![
            loopback,
            link(3, None),
            named(4, "wg0", InfoKind::Wireguard),
            named(5, "tun0", InfoKind::Tun),
            port,
            named(7, "br0", InfoKind::Bridge),
            down,
            named(9, "veth0", InfoKind::Veth),
            named(10, "krtek-wg", InfoKind::Tun),
            named(11, "krtek-mullvad", InfoKind::Wireguard),
        ];
        let found = networks(links, vec![]).vpns;
        let found: Vec<_> = found.iter().map(|vpn| vpn.interface.0).collect();
        assert_eq!(found, [4, 5]);
    }

    #[test]
    fn a_default_route_into_an_unknown_link_is_noticed() {
        let is_noticed = |route: RouteMessage| {
            let listed = Listed {
                links: vec![link(3, None)],
                addresses: vec![],
                routes: vec![route],
            };
            listed.has_default_into_unknown_link()
        };
        assert!(!is_noticed(route(3, "0.0.0.0/0", None, 0)));
        assert!(is_noticed(route(4, "0.0.0.0/0", None, 0)));
        assert!(is_noticed(route(4, "::/0", Some("fe80::1"), 600)));
        assert!(!is_noticed(route(4, "10.0.0.0/8", None, 0)));
    }

    #[test]
    fn ipv6_selects_only_without_ipv4() {
        let ipv6 = || route(4, "::/0", Some("fe80::1"), 1);
        assert_eq!(selected_of(vec![ipv6()]), Some(4));
        let ipv4 = route(3, "0.0.0.0/0", Some("192.168.1.1"), 600);
        assert_eq!(selected_of(vec![ipv6(), ipv4]), Some(3));
    }

    #[test]
    fn a_route_over_two_interfaces_belongs_to_both() {
        let hop = |index, gateway| {
            let mut hop = RouteNextHop::default();
            hop.interface_index = index;
            hop.attributes = vec![via(gateway)];
            hop
        };
        let mut default = route(0, "0.0.0.0/0", None, 100);
        default.attributes[2] =
            RouteAttribute::MultiPath(vec![hop(4, "192.168.2.1"), hop(3, "192.168.1.1")]);
        let networks = networks(vec![link(3, None), link(4, None)], vec![default]);
        let gateway = |at: usize| networks.list[at].routes[0].gateway.unwrap().to_string();
        assert_eq!([gateway(0), gateway(1)], ["192.168.1.1", "192.168.2.1"]);
        assert_eq!(networks.selected, Some(InterfaceIndex(4)));
    }
}
