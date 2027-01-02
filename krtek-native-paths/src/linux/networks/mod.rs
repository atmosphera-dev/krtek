//! Which networks exist, read from the kernel whenever something changes.

mod dns;
mod dns_files;
mod snapshot;

use super::{
    Error, Result,
    guard::{Counted, Demand, Guard},
    lookup::interface_with_mark,
    netlink::Connection,
    routing::has_ipv6,
    wifi::{Family, Wifi, WifiInterfaces},
};
use crate::{
    InterfaceIndex,
    names::DNS_DIRECT_MARK,
    networks::{Confirmed, Network, Networks, Transport},
};
use dns::DnsServers;
use dns_files::DnsFiles;
use krtek_netlink::Listener;
use netlink_packet_core::NLM_F_DUMP;
use netlink_packet_route::{
    RouteNetlinkMessage, address::AddressMessage, link::LinkMessage, route::RouteMessage,
};
use netlink_sys::protocols::{NETLINK_GENERIC, NETLINK_ROUTE};
use snapshot::{Listed, candidates};
use std::{
    io,
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
    time::Duration,
};
use tokio::{
    sync::watch,
    time::{Instant, sleep_until},
};

/// Addresses for documentation, which nobody has a route for. No packet is sent there.
const SOMEWHERE: [IpAddr; 2] = [
    IpAddr::V4(Ipv4Addr::new(192, 0, 2, 1)),
    IpAddr::V6(Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 1)),
];
/// The kernel drops messages about changes when there are too many. So look anyway.
const CHECK_INTERVAL: Duration = Duration::from_secs(10);
/// Between two looks, so that a machine that starts many containers does nothing else.
const PAUSE: Duration = Duration::from_millis(50);
/// After connecting to an access point, until it has proved that it knows the password. Not every
/// kernel and supplicant report that. It doubles each time.
const FIRST_WIFI_PAUSE: Duration = Duration::from_millis(100);
/// After the networks could not be read.
const RETRY_PAUSE: Duration = Duration::from_secs(1);
/// After a change, because its messages do not come all at once.
const SETTLED: Duration = Duration::from_secs(1);
/// How long a network may have a route and no address before it counts as it is. NetworkManager sets the
/// address up to 0.2 s after the route.
const LONGEST_WITHOUT_ADDRESS: Duration = Duration::from_secs(2);
/// How often to start over in one look, when something changes during it.
const ATTEMPTS: u32 = 10;
const ATTEMPT_PAUSE: Duration = Duration::from_millis(10);

/// The networks of this machine, a new value whenever something about them changes. `None` before
/// the first look, and while they can't be read.
///
/// `guard` counts the changes of each network, while it is needed.
///
/// Has to be called inside a Tokio runtime. It ends when nobody has the receiver any more.
pub fn watch_networks(guard: &Guard) -> Result<watch::Receiver<Option<Networks>>> {
    let watcher = Watcher {
        guard_demand: guard.demand(),
        reader: Some(Reader::new(guard.clone()).map_err(Error::Watch)?),
        changes: Changes::new().map_err(Error::Watch)?,
        networks: watch::Sender::default(),
        dns: DnsServers::default(),
        dns_files: DnsFiles::new().map_err(Error::Watch)?,
        arrival: Arrival::default(),
    };
    let networks = watcher.networks.subscribe();
    tokio::spawn(watcher.run());
    Ok(networks)
}

/// Whether an interface still has this connection, asked right now.
pub fn still_has(connection: &Confirmed) -> io::Result<bool> {
    let networks = Reader::new(Guard::default())?.look()?;
    let network = networks.get(connection.interface);
    let now = network.and_then(Network::confirmed);
    Ok(now.is_some_and(|now| now.connection == connection.connection))
}

struct Watcher {
    /// The counts come and go with it.
    guard_demand: watch::Receiver<Demand>,
    /// Not here while it is looking.
    reader: Option<Reader>,
    changes: Changes,
    networks: watch::Sender<Option<Networks>>,
    dns: DnsServers,
    dns_files: DnsFiles,
    arrival: Arrival,
}

impl Watcher {
    async fn run(mut self) {
        let mut wifi_pause = FIRST_WIFI_PAUSE;
        let mut next_look = Instant::now();
        let mut last_look = None;
        let mut has_changed = true;
        let mut is_failing = false;
        loop {
            let next_reading = self.dns.next_reading(Instant::now());
            // Until something changes.
            let next_reading = next_reading.unwrap_or(next_look + CHECK_INTERVAL);
            tokio::select! {
                () = self.networks.closed() => return,
                () = self.changes.changed() => {
                    wifi_pause = FIRST_WIFI_PAUSE;
                    has_changed = true;
                    next_look = next_look.min(look_after_change(last_look, Instant::now()));
                    continue;
                }
                // The reader keeps the other end.
                Ok(()) = self.guard_demand.changed() => {
                    next_look = Instant::now();
                    continue;
                }
                () = self.dns.read() => {
                    self.publish_dns();
                    continue;
                }
                () = self.dns_files.changed() => {
                    // It may be a link to another folder now.
                    self.dns_files.follow();
                    self.dns.were_set(Instant::now());
                    self.dns.start_reading();
                    self.publish_dns();
                    continue;
                }
                () = sleep_until(next_reading) => {
                    self.dns.start_reading();
                    continue;
                }
                () = sleep_until(next_look) => (),
            }
            let Some((networks, family)) = self.look().await else {
                return;
            };
            let pause = match &networks {
                Err(error) => {
                    if !is_failing {
                        log::error!("The networks of this machine can't be read: {error}");
                    }
                    RETRY_PAUSE
                }
                Ok(networks) if waits_for_wifi(networks) => {
                    let pause = wifi_pause;
                    wifi_pause = (2 * wifi_pause).min(CHECK_INTERVAL);
                    pause
                }
                Ok(_) if has_changed => SETTLED,
                Ok(_) => CHECK_INTERVAL,
            };
            last_look = Some(Instant::now());
            is_failing = networks.is_err();
            has_changed = false;
            next_look = Instant::now() + pause;
            let mut networks = networks.ok();
            if let Some(networks) = &mut networks {
                let until = self
                    .arrival
                    .waits_until(networks.selected(), Instant::now());
                networks.awaits_address = until.is_some();
                next_look = until.map_or(next_look, |until| next_look.min(until));
                self.dns_files.follow();
                let before = self.networks.borrow();
                self.dns.follow(before.as_ref(), networks, Instant::now());
                // Those from before, until the new ones are known.
                self.dns.add_to(networks);
                self.dns.start_reading();
            }
            self.publish(networks);
            match self.changes.follow_wifi(family) {
                // What happened before that was not reported.
                Ok(true) => next_look = Instant::now(),
                Ok(false) => (),
                Err(error) => log::warn!("Changes of Wi-Fi are noticed late: {error}"),
            }
        }
    }

    /// `None` if the runtime is shutting down.
    async fn look(&mut self) -> Option<(io::Result<Networks>, Option<Family>)> {
        let mut reader = self.reader.take()?;
        let looked = tokio::task::spawn_blocking(move || {
            let networks = reader.look();
            (reader, networks)
        });
        let (reader, networks) = looked.await.ok()?;
        let family = reader.family;
        self.reader = Some(reader);
        Some((networks, family))
    }

    fn publish_dns(&self) {
        let mut networks = self.networks.borrow().clone();
        if let Some(networks) = &mut networks {
            self.dns.add_to(networks);
        }
        self.publish(networks);
    }

    fn publish(&self, networks: Option<Networks>) {
        self.networks.send_if_modified(|current| {
            let changed = *current != networks;
            if changed {
                *current = networks;
            }
            changed
        });
    }
}

/// When to look again after a change: at once, unless the last look was just now. Whoever arrives at home
/// waits for this.
fn look_after_change(last_look: Option<Instant>, now: Instant) -> Instant {
    last_look.map_or(now, |last| now.max(last + PAUSE))
}

/// How long the selected network has been there without an address.
#[derive(Default)]
struct Arrival {
    without_address: Option<(InterfaceIndex, Instant)>,
}

impl Arrival {
    /// Until when an address may still come. `None` if there is one, or if none has come for so long that
    /// the link may borrow one for good.
    fn waits_until(&mut self, selected: Option<&Network>, now: Instant) -> Option<Instant> {
        let new = selected.filter(|network| !has_address(network));
        let since = new.map(|network| match self.without_address {
            Some((interface, since)) if interface == network.interface => (interface, since),
            _ => (network.interface, now),
        });
        self.without_address = since;
        let until = since?.1 + LONGEST_WITHOUT_ADDRESS;
        (now < until).then_some(until)
    }
}

/// With IPv6 every link has an address that gets no further, before a network gives any.
fn has_address(network: &Network) -> bool {
    let mut addresses = network.addresses.iter();
    addresses.any(|address| match address.ip() {
        IpAddr::V4(_) => true,
        IpAddr::V6(address) => !address.is_unicast_link_local(),
    })
}

/// Whether a Wi-Fi network is there of which it is not known yet which one it is.
fn waits_for_wifi(networks: &Networks) -> bool {
    let mut networks = networks.list.iter();
    networks.any(|network| network.transport == Transport::Wifi && network.wifi.is_none())
}

/// Reads everything at once. It waits for nothing but the kernel.
struct Reader {
    routing: Connection,
    wifi: Wifi,
    guard: Guard,
    /// As of the last look.
    family: Option<Family>,
}

impl Reader {
    fn new(guard: Guard) -> io::Result<Self> {
        Ok(Reader {
            guard,
            routing: Connection::new(NETLINK_ROUTE)?,
            wifi: Wifi::new()?,
            family: None,
        })
    }

    fn look(&mut self) -> io::Result<Networks> {
        let mut attempt = 1;
        loop {
            match self.look_once() {
                Err(error) if is_change(&error) && attempt < ATTEMPTS => {
                    attempt += 1;
                    std::thread::sleep(ATTEMPT_PAUSE);
                }
                result => return result,
            }
        }
    }

    /// Wi-Fi is read before and after everything else. When it has changed, the addresses and
    /// routes could be the ones of another Wi-Fi network.
    ///
    /// The kernel's counts come before all that they stand for: the links, addresses and routes, and
    /// the second look at Wi-Fi. So a change during the look makes them outdated, even if it is not
    /// seen here.
    fn look_once(&mut self) -> io::Result<Networks> {
        self.family = self.wifi.family()?;
        let wifi = self.wifi_interfaces()?;
        let is_needed = self.guard.is_needed();
        let candidates = match is_needed {
            true => candidates(&self.links()?, &wifi),
            false => vec![],
        };
        let counted = self.guard.counts(&candidates, !wifi.is_empty());
        // If that has changed just now, there is another look.
        let counted = counted.filter(|_| is_needed);
        let listed = Listed {
            links: self.links()?,
            addresses: self.addresses()?,
            routes: self.routes()?,
        };
        if self.wifi_interfaces()? != wifi || listed.has_default_into_unknown_link() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let mut networks = listed.networks(&wifi);
        networks.with_counts = counted.is_some();
        for network in &mut networks.list {
            let counted = counted.as_ref();
            network.count = counted.and_then(|counted| counted.count(network.interface));
            network.awaits_count = awaits_count(counted, is_needed, network.interface);
        }
        if !networks.vpns.is_empty() {
            // A kernel without IPv6 can't even be asked.
            let somewhere = SOMEWHERE.into_iter();
            let somewhere = somewhere.filter(|address| address.is_ipv4() || has_ipv6());
            let leads_into = somewhere.map(|address| interface_with_mark(address, DNS_DIRECT_MARK));
            let leads_into = leads_into.collect::<io::Result<Vec<_>>>()?;
            for vpn in &mut networks.vpns {
                vpn.has_default_route = leads_into.contains(&Some(vpn.interface));
            }
        }
        Ok(networks)
    }

    fn wifi_interfaces(&mut self) -> io::Result<WifiInterfaces> {
        let family = self.family;
        family.map_or_else(
            || Ok(WifiInterfaces::new()),
            |family| self.wifi.interfaces(family),
        )
    }

    fn links(&mut self) -> io::Result<Vec<LinkMessage>> {
        let all = RouteNetlinkMessage::GetLink(LinkMessage::default());
        let links = self.list(all, |answer| match answer {
            RouteNetlinkMessage::NewLink(link) => Some(link),
            _ => None,
        })?;
        // There are many kinds, and one that can't be read is no reason to know nothing about the
        // others. It is not listed, and noticed when the default route leads into it.
        Ok(links.entries)
    }

    fn addresses(&mut self) -> io::Result<Vec<AddressMessage>> {
        let all = RouteNetlinkMessage::GetAddress(AddressMessage::default());
        let addresses = self.list(all, |answer| match answer {
            RouteNetlinkMessage::NewAddress(address) => Some(address),
            _ => None,
        })?;
        addresses.all()
    }

    fn routes(&mut self) -> io::Result<Vec<RouteMessage>> {
        let all = RouteNetlinkMessage::GetRoute(RouteMessage::default());
        let routes = self.list(all, |answer| match answer {
            RouteNetlinkMessage::NewRoute(route) => Some(route),
            _ => None,
        })?;
        routes.all()
    }

    fn list<T>(
        &mut self,
        request: RouteNetlinkMessage,
        wanted: impl Fn(RouteNetlinkMessage) -> Option<T>,
    ) -> io::Result<List<T>> {
        let answers = self.routing.request(request, NLM_F_DUMP)?;
        if !answers.is_consistent {
            return Err(io::ErrorKind::Interrupted.into());
        }
        Ok(List {
            entries: answers.messages.into_iter().filter_map(wanted).collect(),
            has_unreadable: answers.has_unreadable,
        })
    }
}

struct List<T> {
    entries: Vec<T>,
    has_unreadable: bool,
}

impl<T> List<T> {
    /// What is missing could be what a decision depends on, so then there is no list.
    fn all(self) -> io::Result<Vec<T>> {
        match self.has_unreadable {
            true => Err(io::ErrorKind::InvalidData.into()),
            false => Ok(self.entries),
        }
    }
}

/// Whether the kernel may still come to count on `interface`. Nothing counts yet while its programs are
/// loaded for the first time. Where nobody needs them it never will, and that is no reason to wait.
fn awaits_count(counted: Option<&Counted>, is_needed: bool, interface: InterfaceIndex) -> bool {
    counted.map_or(is_needed, |counted| counted.is_awaited(interface))
}

/// Something changed while it was read. Looking again helps.
fn is_change(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::Interrupted
}

/// Hears from the kernel that something has changed. What it was is looked up.
struct Changes {
    routing: Listener,
    wifi: Listener,
    /// The group that `wifi` listens to.
    wifi_group: Option<u32>,
}

impl Changes {
    fn new() -> io::Result<Self> {
        const fn bit(group: u32) -> u32 {
            1 << (group - 1)
        }
        // Links, and addresses, routes and rules of both families. As bits.
        const GROUPS: u32 = bit(libc::RTNLGRP_LINK)
            | bit(libc::RTNLGRP_IPV4_IFADDR)
            | bit(libc::RTNLGRP_IPV4_ROUTE)
            | bit(libc::RTNLGRP_IPV4_RULE)
            | bit(libc::RTNLGRP_IPV6_IFADDR)
            | bit(libc::RTNLGRP_IPV6_ROUTE)
            | bit(libc::RTNLGRP_IPV6_RULE);
        Ok(Changes {
            routing: Listener::new(NETLINK_ROUTE, GROUPS)?,
            wifi: Listener::new(NETLINK_GENERIC, 0)?,
            wifi_group: None,
        })
    }

    /// Returns whether it listens to another group than before.
    fn follow_wifi(&mut self, family: Option<Family>) -> io::Result<bool> {
        let wanted = family.map(|family| family.connection_events);
        if self.wifi_group == wanted {
            return Ok(false);
        }
        let socket = self.wifi.socket_mut();
        if let Some(old) = self.wifi_group.take() {
            // It may be gone together with the module.
            let _ = socket.drop_membership(old);
        }
        if let Some(new) = wanted {
            socket.add_membership(new)?;
            self.wifi_group = wanted;
        }
        Ok(true)
    }

    /// An error means that messages were dropped, and so that something has changed.
    async fn changed(&self) {
        tokio::select! {
            _ = self.routing.receive() => (),
            _ = self.wifi.receive() => (),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_changes_that_follow_a_look_at_once_wait_and_share_the_next_one() {
        let look = Instant::now();
        let after = |milliseconds| look + Duration::from_millis(milliseconds);
        assert_eq!(look_after_change(None, look), look);
        for milliseconds in [0, 1, 49] {
            let now = after(milliseconds);
            assert_eq!(look_after_change(Some(look), now), look + PAUSE);
        }
        assert_eq!(look_after_change(Some(look), after(50)), after(50));
        assert_eq!(look_after_change(Some(look), after(3000)), after(3000));
    }

    fn network(addresses: &[&str]) -> Network {
        let addresses = addresses.iter().map(|one| one.parse().unwrap());
        Network {
            interface: InterfaceIndex(3),
            transport: Transport::Cable,
            addresses: addresses.collect(),
            routes: vec![],
            wifi: None,
            dns_servers: vec![],
            wifi_below: None,
            carrier_losses: None,
            count: None,
            awaits_count: false,
        }
    }

    #[test]
    fn a_new_network_waits_for_its_address_but_not_for_ever() {
        let (mut arrival, start) = (Arrival::default(), Instant::now());
        let (ready, new) = (network(&["10.4.10.104/24"]), network(&["fe80::1/64"]));
        let end = start + LONGEST_WITHOUT_ADDRESS;
        assert_eq!(arrival.waits_until(None, start), None);
        assert_eq!(arrival.waits_until(Some(&ready), start), None);
        assert_eq!(arrival.waits_until(Some(&new), start), Some(end));
        let later = start + Duration::from_millis(150);
        assert_eq!(arrival.waits_until(Some(&new), later), Some(end));
        assert_eq!(arrival.waits_until(Some(&ready), later), None);
        // The next one has the whole time again.
        let next = Some(later + LONGEST_WITHOUT_ADDRESS);
        assert_eq!(arrival.waits_until(Some(&new), later), next);
        // A link that borrows its address never gets one.
        let after = later + LONGEST_WITHOUT_ADDRESS;
        assert_eq!(arrival.waits_until(Some(&new), after), None);
        assert_eq!(
            arrival.waits_until(Some(&new), after + LONGEST_WITHOUT_ADDRESS),
            None
        );
        // Another link has a time of its own.
        let mut other = network(&[]);
        other.interface = InterfaceIndex(4);
        assert!(arrival.waits_until(Some(&other), after).is_some());
    }

    #[test]
    fn a_network_waits_for_the_guard_only_where_that_is_needed() {
        let interface = InterfaceIndex(3);
        assert!(awaits_count(None, true, interface), "it is being loaded");
        assert!(!awaits_count(None, false, interface));
        // It is loaded, and has said all that it will about a cable.
        assert!(!awaits_count(Some(&Counted::default()), true, interface));
    }
}
