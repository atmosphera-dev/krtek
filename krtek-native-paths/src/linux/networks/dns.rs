//! The DNS servers that each network advertises. Other programs are asked for them, which may take
//! long, so nothing else waits for that.

use crate::{
    names::DNS_ADDRESS,
    networks::{DnsManager, InterfaceIndex, Network, Networks},
};
use std::{collections::BTreeMap, future::pending, net::IpAddr, time::Duration};
use talpid_dns::{DnsServersInUse, NoAnswer, dns_servers_in_use};
use tokio::{task::JoinHandle, time::Instant};

/// The servers of a network are often set a moment after its addresses. What was read later than
/// this after the last change counts.
const SETTLING: Duration = Duration::from_secs(1);
/// When to ask again, if the program that knows them has not answered.
const RETRY_PAUSE: Duration = Duration::from_secs(1);
/// When to read them after a change, so that new ones are known soon. The last one settles it.
const READINGS: [Duration; 4] = [
    Duration::from_millis(100),
    Duration::from_millis(250),
    Duration::from_millis(500),
    SETTLING,
];

#[derive(Default)]
pub struct DnsServers {
    /// `None`: nobody has answered yet.
    known: Option<DnsServersInUse>,
    /// When the reading began that they are from.
    known_since: Option<Instant>,
    reading: Option<Reading>,
    /// Asked for while another reading was going on.
    again: bool,
    /// Somebody has set something, and it is still to be read.
    is_outdated: bool,
    /// When that was. What belongs to it may follow, also if no network is known.
    set_at: Option<Instant>,
    interfaces: Vec<u32>,
    /// After a reading that has failed.
    not_before: Option<Instant>,
    /// The networks and VPNs that have changed, and since when nothing more has come.
    just_changed: BTreeMap<InterfaceIndex, Instant>,
}

struct Reading {
    since: Instant,
    servers: JoinHandle<Result<DnsServersInUse, NoAnswer>>,
}

impl DnsServers {
    /// To be called with every new look at the networks. `before` is the last one.
    pub fn follow(&mut self, before: Option<&Networks>, networks: &Networks, now: Instant) {
        let is_same = |network: &Network| {
            let before = before.and_then(|before| before.get(network.interface));
            before.is_some_and(|before| is_same_connection(before, network))
        };
        let vpns = |networks: &Networks| -> Vec<_> {
            networks.vpns.iter().map(|vpn| vpn.interface).collect()
        };
        let known_vpns = before.map(vpns).unwrap_or_default();
        let list = networks.list.iter().map(|network| network.interface);
        let interfaces: Vec<_> = list.chain(vpns(networks)).collect();
        self.just_changed
            .retain(|interface, _| interfaces.contains(interface));
        self.interfaces = interfaces.iter().map(|interface| interface.0).collect();
        for network in networks.list.iter().filter(|network| !is_same(network)) {
            self.just_changed.insert(network.interface, now);
        }
        let new_vpns = vpns(networks).into_iter();
        let new_vpns = new_vpns.filter(|vpn| !known_vpns.contains(vpn));
        self.just_changed.extend(new_vpns.map(|vpn| (vpn, now)));
    }

    /// Somebody has set other servers, and it is not known for which network. Krtek itself does that
    /// too, each time the system is to ask it or no longer. So it does not say that a network is
    /// another one. But for one that is, the servers are on their way now.
    pub fn were_set(&mut self, now: Instant) {
        self.is_outdated = true;
        self.set_at = Some(now);
        for changed in self.just_changed.values_mut() {
            *changed = now;
        }
    }

    /// Those that may have other servers by now.
    fn unsettled(&self) -> Vec<InterfaceIndex> {
        match self.set_at {
            Some(_) => self
                .interfaces
                .iter()
                .copied()
                .map(InterfaceIndex)
                .collect(),
            None => self.just_changed.keys().copied().collect(),
        }
    }

    pub fn start_reading(&mut self) {
        match self.reading {
            Some(_) => self.again = true,
            None => self.reading = Some(start(self.interfaces.clone())),
        }
    }

    /// When to call [`Self::start_reading`] again, if nothing changes.
    pub fn next_reading(&self, now: Instant) -> Option<Instant> {
        let last = *self.just_changed.values().chain(&self.set_at).max()?;
        if self.reading.is_some() {
            return None;
        }
        let mut readings = READINGS.iter().map(|pause| last + *pause);
        let next = readings.find(|at| *at > now);
        Some(next.unwrap_or_else(|| self.not_before.map_or(now, |at| at.max(now))))
    }

    /// Ends when a reading is done. Can be dropped and called again.
    ///
    /// Without an answer, everything stays as it was: a network whose servers are not known has not
    /// settled, however long that takes.
    pub async fn read(&mut self) {
        let Some(reading) = &mut self.reading else {
            return pending().await;
        };
        // The task itself only fails when the runtime is shutting down.
        let servers = (&mut reading.servers).await.unwrap_or(Err(NoAnswer));
        self.not_before = None;
        match servers {
            Ok(servers) => {
                let since = reading.since;
                let is_open = |changed: &Instant| since < *changed + SETTLING;
                self.just_changed.retain(|_, changed| is_open(changed));
                self.set_at = self.set_at.filter(is_open);
                self.known = Some(servers);
                self.known_since = Some(since);
                self.is_outdated = self.again;
            }
            Err(NoAnswer) => self.not_before = Some(Instant::now() + RETRY_PAUSE),
        }
        self.reading = None;
        if std::mem::take(&mut self.again) {
            self.start_reading();
        }
    }

    /// Those of no known interface are the ones of the selected network, unless they are on this
    /// machine.
    pub fn add_to(&self, networks: &mut Networks) {
        let known = self.known.clone();
        networks.dns_manager = match &known {
            None => DnsManager::Unknown,
            Some(DnsServersInUse {
                resolved: Some(resolved),
                ..
            }) => DnsManager::Resolved(resolved.clone()),
            Some(known) if known.is_resolved_gone => DnsManager::ResolvedIsGone,
            Some(_) => DnsManager::Other,
        };
        networks.is_dns_outdated = self.is_outdated;
        let known = known.unwrap_or_default();
        let of_interfaces = known.of_interfaces.iter().map(|(_, server)| server);
        let all = of_interfaces.chain(&known.of_system);
        networks.own_dns_servers = each_once(all.filter(|server| is_own(**server)));
        networks.unsettled = self.unsettled();
        networks.just_changed = self.just_changed.keys().copied().collect();
        let is_old = |changed: &Instant| self.known_since.is_none_or(|since| since <= *changed);
        let old = self.just_changed.iter().filter(|(_, one)| is_old(one));
        networks.with_old_servers = old.map(|(interface, _)| *interface).collect();
        let selected = networks.selected;
        for network in &mut networks.list {
            let own = known.of_interfaces.iter();
            let own = own.filter(|(interface, _)| *interface == network.interface.0);
            let of_system = known.of_system.iter();
            let of_system = of_system.filter(|_| Some(network.interface) == selected);
            let all = own.map(|(_, server)| server).chain(of_system);
            network.dns_servers = each_once(all.filter(|server| is_on_a_network(**server)));
        }
        for vpn in &mut networks.vpns {
            let index = vpn.interface.0;
            let own = known.of_interfaces.iter();
            let own = own.filter(|(interface, _)| *interface == index);
            let own = own.map(|(_, server)| server);
            vpn.dns_servers = each_once(own.filter(|server| is_on_a_network(**server)));
        }
    }
}

/// In their order.
fn each_once<'a>(servers: impl Iterator<Item = &'a IpAddr>) -> Vec<IpAddr> {
    servers.fold(vec![], |mut servers, server| {
        if !servers.contains(server) {
            servers.push(*server);
        }
        servers
    })
}

/// Whether nothing has changed that could bring other servers along.
fn is_same_connection(before: &Network, now: &Network) -> bool {
    before.addresses == now.addresses
        && before.routes == now.routes
        && before.wifi == now.wifi
        && before.wifi_below == now.wifi_below
        && before.carrier_losses == now.carrier_losses
}

fn start(interfaces: Vec<u32>) -> Reading {
    Reading {
        since: Instant::now(),
        servers: tokio::task::spawn_blocking(move || dns_servers_in_use(&interfaces)),
    }
}

/// Another server on this machine than Krtek's forwarder.
fn is_own(server: IpAddr) -> bool {
    server.is_loopback() && server != DNS_ADDRESS
}

/// A forwarder on this machine, such as Krtek's own, is no server of a network.
fn is_on_a_network(server: IpAddr) -> bool {
    !server.is_loopback() && !server.is_unspecified()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::networks::{InterfaceIndex, Network, Transport, Vpn};

    fn network(number: u32) -> Network {
        Network {
            interface: InterfaceIndex(number),
            transport: Transport::Cable,
            addresses: vec![],
            routes: vec![],
            wifi: None,
            dns_servers: vec!["192.0.2.1".parse().unwrap()],
            wifi_below: None,
            carrier_losses: None,
            count: None,
            awaits_count: false,
        }
    }

    fn networks_of(numbers: &[u32]) -> Networks {
        Networks {
            list: numbers.iter().copied().map(network).collect(),
            ..Networks::default()
        }
    }

    #[test]
    fn each_network_gets_its_own_servers_and_the_selected_one_the_rest() {
        let ip = |text: &str| text.parse::<IpAddr>().unwrap();
        let (one, other, system) = (ip("192.168.1.1"), ip("fd02::1"), ip("192.168.9.1"));
        let known = DnsServersInUse {
            of_interfaces: vec![(3, one), (4, other), (3, one), (9, ip("10.64.0.1"))],
            of_system: vec![ip("127.0.0.53"), system, one, ip("::1"), ip("0.0.0.0")],
            ..DnsServersInUse::default()
        };
        let servers = DnsServers {
            known: Some(known),
            ..Default::default()
        };
        let mut networks = Networks {
            list: vec![network(3), network(4), network(5)],
            selected: Some(InterfaceIndex(3)),
            ..Networks::default()
        };
        let mut found = |selected| {
            networks.selected = selected;
            servers.add_to(&mut networks);
            let list = networks.list.iter();
            list.map(|network| network.dns_servers.clone())
                .collect::<Vec<_>>()
        };
        let selected = Some(InterfaceIndex(3));
        assert_eq!(found(selected), [vec![one, system], vec![other], vec![]]);
        assert_eq!(found(None), [vec![one], vec![other], vec![]]);
    }

    #[test]
    fn a_vpn_gets_its_own_servers_and_is_new_only_once() {
        let ip = |text: &str| text.parse::<IpAddr>().unwrap();
        let resolved = talpid_dns::Resolved {
            user: 990,
            run: None,
            scopes: vec![],
            asks_all_for_one_label: false,
        };
        let known = DnsServersInUse {
            of_interfaces: vec![(3, ip("192.168.1.1")), (7, ip("10.8.0.1"))],
            of_system: vec![ip("192.168.9.1")],
            resolved: Some(resolved.clone()),
            is_resolved_gone: false,
        };
        let mut servers = DnsServers {
            known: Some(known),
            ..Default::default()
        };
        let vpn = |number| Vpn {
            interface: InterfaceIndex(number),
            ..Vpn::default()
        };
        let mut networks = Networks {
            list: vec![network(3)],
            vpns: vec![vpn(7)],
            ..Networks::default()
        };
        let now = Instant::now();
        servers.follow(None, &networks, now);
        servers.add_to(&mut networks);
        assert_eq!(networks.vpns[0].dns_servers, [ip("10.8.0.1")]);
        assert_eq!(networks.dns_manager, DnsManager::Resolved(resolved));
        assert_eq!(networks.unsettled, [3, 7].map(InterfaceIndex));
        assert_eq!(servers.interfaces, [3, 7]);

        servers.just_changed.clear();
        servers.follow(Some(&networks), &networks, now);
        assert!(servers.just_changed.is_empty());
        let mut with_another = networks.clone();
        with_another.vpns.push(vpn(8));
        servers.follow(Some(&networks), &with_another, now);
        servers.add_to(&mut with_another);
        assert_eq!(with_another.unsettled, [InterfaceIndex(8)]);
        servers.follow(Some(&with_another), &networks, now);
        assert!(servers.just_changed.is_empty());
    }

    /// Krtek does that itself whenever the system is to ask it, or no longer.
    #[tokio::test(start_paused = true)]
    async fn setting_servers_makes_no_other_network_and_makes_a_new_one_wait_longer() {
        let interface = InterfaceIndex(3);
        let mut networks = networks_of(&[3]);
        let mut servers = DnsServers::default();
        let mut look = async |servers: &mut DnsServers, pause| {
            tokio::time::sleep(pause).await;
            servers.reading = Some(Reading {
                since: Instant::now(),
                servers: tokio::spawn(async { Ok(DnsServersInUse::default()) }),
            });
            servers.read().await;
            servers.add_to(&mut networks);
            assert_eq!(networks.with_old_servers, []);
            (networks.unsettled.clone(), networks.just_changed.clone())
        };
        let (before, after) = (SETTLING * 3 / 4, SETTLING);
        let both = (vec![interface], vec![interface]);

        // The address comes first, and the servers of the network that belongs to it later.
        servers.follow(None, &networks_of(&[3]), Instant::now());
        assert_eq!(look(&mut servers, before).await, both);
        servers.were_set(Instant::now());
        assert_eq!(look(&mut servers, before).await, both);
        assert_eq!(look(&mut servers, after).await, (vec![], vec![]));

        servers.were_set(Instant::now());
        let only_set = (vec![interface], vec![]);
        assert_eq!(look(&mut servers, before).await, only_set);
        assert_eq!(look(&mut servers, after).await, (vec![], vec![]));
    }

    #[tokio::test(start_paused = true)]
    async fn a_changed_network_settles_with_a_reading_from_a_moment_later() {
        let mut servers = DnsServers::default();
        let one = |losses| {
            let mut one = network(3);
            one.carrier_losses = Some(losses);
            Networks {
                list: vec![one, network(4)],
                ..Networks::default()
            }
        };
        let unsettled = |servers: &DnsServers| {
            let mut networks = one(1);
            servers.add_to(&mut networks);
            networks.unsettled
        };
        let read = async |servers: &mut DnsServers| {
            let found = tokio::spawn(async { Ok(DnsServersInUse::default()) });
            let since = Instant::now();
            servers.reading = Some(Reading {
                since,
                servers: found,
            });
            servers.read().await;
        };
        let [first, second] = [3, 4].map(InterfaceIndex);
        let start = Instant::now();
        servers.follow(None, &one(1), start);
        assert_eq!(unsettled(&servers), [first, second]);
        // Read again and again until then, and not after that.
        for pause in READINGS {
            read(&mut servers).await;
            assert_eq!(unsettled(&servers), [first, second]);
            let next = servers.next_reading(Instant::now()).unwrap();
            assert_eq!(next, start + pause);
            tokio::time::sleep_until(next).await;
        }
        read(&mut servers).await;
        assert!(unsettled(&servers).is_empty());
        assert_eq!(servers.next_reading(Instant::now()), None);

        // Another cable in the same socket.
        servers.follow(Some(&one(1)), &one(1), Instant::now());
        assert!(unsettled(&servers).is_empty());
        servers.follow(Some(&one(1)), &one(2), Instant::now());
        assert_eq!(unsettled(&servers), [first]);
        let is_outdated = |servers: &DnsServers| {
            let mut networks = one(1);
            servers.add_to(&mut networks);
            networks.is_dns_outdated
        };
        assert!(!is_outdated(&servers), "nobody has set anything");
        servers.were_set(Instant::now());
        assert_eq!(unsettled(&servers), [first, second]);
        assert!(is_outdated(&servers));
        read(&mut servers).await;
        assert!(!is_outdated(&servers));
        servers.were_set(Instant::now());

        // Nobody answers. What was known stays, and it is asked again and again.
        servers.known = Some(DnsServersInUse {
            of_interfaces: vec![(3, "192.168.1.1".parse().unwrap())],
            ..DnsServersInUse::default()
        });
        let known = servers.known.clone();
        for _ in 0..20 {
            tokio::time::sleep_until(servers.next_reading(Instant::now()).unwrap()).await;
            let asked = Instant::now();
            servers.reading = Some(Reading {
                since: asked,
                servers: tokio::spawn(async { Err(NoAnswer) }),
            });
            assert_eq!(servers.next_reading(Instant::now()), None);
            servers.read().await;
            assert_eq!(unsettled(&servers), [first, second]);
            assert_eq!(servers.known, known);
            assert!(is_outdated(&servers));
            assert!(servers.next_reading(Instant::now()).unwrap() > asked);
        }
        assert!(Instant::now() > start + 10 * SETTLING);
        read(&mut servers).await;
        assert!(unsettled(&servers).is_empty());
    }

    /// The list from before stays until there is another one, which can take long.
    #[tokio::test(start_paused = true)]
    async fn servers_are_old_until_they_were_read_after_the_change() {
        let mut networks = networks_of(&[3]);
        let mut servers = DnsServers::default();
        let old = |servers: &DnsServers, networks: &mut Networks| {
            servers.add_to(networks);
            networks.with_old_servers.clone()
        };
        let read = async |servers: &mut DnsServers, found| {
            tokio::time::sleep(READINGS[0]).await;
            servers.reading = Some(Reading {
                since: Instant::now(),
                servers: tokio::spawn(async { found }),
            });
            servers.read().await;
        };
        let interface = InterfaceIndex(3);
        servers.follow(None, &networks_of(&[3]), Instant::now());
        for _ in 0..20 {
            assert_eq!(old(&servers, &mut networks), [interface]);
            read(&mut servers, Err(NoAnswer)).await;
        }
        assert_eq!(old(&servers, &mut networks), [interface]);
        read(&mut servers, Ok(DnsServersInUse::default())).await;
        assert_eq!(old(&servers, &mut networks), []);
        // The same socket, and another network behind it.
        let mut another = networks_of(&[3]);
        another.list[0].carrier_losses = Some(1);
        servers.follow(Some(&networks_of(&[3])), &another, Instant::now());
        assert_eq!(old(&servers, &mut another), [interface]);
    }

    /// Such as in a container.
    #[tokio::test(start_paused = true)]
    async fn servers_are_read_until_they_have_settled_also_without_a_network() {
        let mut servers = DnsServers::default();
        assert_eq!(servers.next_reading(Instant::now()), None);
        let start = Instant::now();
        servers.were_set(start);
        let mut readings = vec![];
        while let Some(next) = servers.next_reading(Instant::now()) {
            tokio::time::sleep_until(next).await;
            readings.push(next - start);
            servers.reading = Some(Reading {
                since: next,
                servers: tokio::spawn(async { Ok(DnsServersInUse::default()) }),
            });
            servers.read().await;
        }
        assert_eq!(readings, READINGS);
    }

    #[test]
    fn a_resolved_that_is_not_there_is_not_another_manager() {
        let manager = |known| {
            let servers = DnsServers {
                known,
                ..Default::default()
            };
            let mut networks = Networks::default();
            servers.add_to(&mut networks);
            networks.dns_manager
        };
        let other = DnsServersInUse::default();
        let gone = DnsServersInUse {
            is_resolved_gone: true,
            ..DnsServersInUse::default()
        };
        assert_eq!(manager(None), DnsManager::Unknown);
        assert_eq!(manager(Some(other)), DnsManager::Other);
        assert_eq!(manager(Some(gone)), DnsManager::ResolvedIsGone);
    }

    #[test]
    fn a_server_on_this_machine_is_told_apart_from_krteks() {
        let ip = |text: &str| text.parse::<IpAddr>().unwrap();
        let known = DnsServersInUse {
            of_interfaces: vec![(3, ip("127.0.0.1")), (3, ip("192.168.1.1"))],
            of_system: vec![DNS_ADDRESS.into(), ip("::1"), ip("127.0.0.1")],
            ..DnsServersInUse::default()
        };
        let servers = DnsServers {
            known: Some(known),
            ..Default::default()
        };
        let mut networks = Networks::default();
        servers.add_to(&mut networks);
        assert_eq!(networks.own_dns_servers, [ip("127.0.0.1"), ip("::1")]);
    }
}
