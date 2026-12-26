//! The DNS servers that each network advertises. Other programs are asked for them, which may take
//! long, so nothing else waits for that.

use crate::{names::DNS_ADDRESS, networks::Networks};
use std::{future::pending, net::IpAddr};
use talpid_dns::{DnsServersInUse, dns_servers_in_use};
use tokio::task::JoinHandle;

#[derive(Default)]
pub struct DnsServers {
    known: DnsServersInUse,
    reading: Option<JoinHandle<DnsServersInUse>>,
    /// Asked for while another reading was going on.
    again: Option<Vec<u32>>,
}

impl DnsServers {
    pub fn start_reading(&mut self, networks: &Networks) {
        let interfaces = networks.list.iter().map(|network| network.interface.0);
        let interfaces = interfaces.collect();
        match self.reading {
            Some(_) => self.again = Some(interfaces),
            None => self.reading = Some(start(interfaces)),
        }
    }

    /// Ends when a reading is done. Can be dropped and called again.
    pub async fn read(&mut self) {
        let Some(reading) = &mut self.reading else {
            return pending().await;
        };
        // It only fails when the runtime is shutting down.
        if let Ok(servers) = reading.await {
            self.known = servers;
        }
        self.reading = self.again.take().map(start);
    }

    /// Those of no known interface are the ones of the selected network, unless they are on this
    /// machine.
    pub fn add_to(&self, networks: &mut Networks) {
        let of_interfaces = self.known.of_interfaces.iter().map(|(_, server)| server);
        let all = of_interfaces.chain(&self.known.of_system);
        networks.own_dns_servers = each_once(all.filter(|server| is_own(**server)));
        let selected = networks.selected;
        for network in &mut networks.list {
            let own = self.known.of_interfaces.iter();
            let own = own.filter(|(interface, _)| *interface == network.interface.0);
            let of_system = self.known.of_system.iter();
            let of_system = of_system.filter(|_| Some(network.interface) == selected);
            let all = own.map(|(_, server)| server).chain(of_system);
            network.dns_servers = each_once(all.filter(|server| is_on_a_network(**server)));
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

fn start(interfaces: Vec<u32>) -> JoinHandle<DnsServersInUse> {
    tokio::task::spawn_blocking(move || dns_servers_in_use(&interfaces))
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
    use crate::networks::{InterfaceIndex, Network, Transport};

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
        }
    }

    #[test]
    fn each_network_gets_its_own_servers_and_the_selected_one_the_rest() {
        let ip = |text: &str| text.parse::<IpAddr>().unwrap();
        let (one, other, system) = (ip("192.168.1.1"), ip("fd02::1"), ip("192.168.9.1"));
        let known = DnsServersInUse {
            of_interfaces: vec![(3, one), (4, other), (3, one), (9, ip("10.64.0.1"))],
            of_system: vec![ip("127.0.0.53"), system, one, ip("::1"), ip("0.0.0.0")],
        };
        let servers = DnsServers {
            known,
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
    fn a_server_on_this_machine_is_told_apart_from_krteks() {
        let ip = |text: &str| text.parse::<IpAddr>().unwrap();
        let known = DnsServersInUse {
            of_interfaces: vec![(3, ip("127.0.0.1")), (3, ip("192.168.1.1"))],
            of_system: vec![DNS_ADDRESS.into(), ip("::1"), ip("127.0.0.1")],
        };
        let servers = DnsServers {
            known,
            ..Default::default()
        };
        let mut networks = Networks::default();
        servers.add_to(&mut networks);
        assert_eq!(networks.own_dns_servers, [ip("127.0.0.1"), ip("::1")]);
    }
}
