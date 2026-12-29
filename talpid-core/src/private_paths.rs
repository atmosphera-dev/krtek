//! What the tunnel state machine shares with Krtek's private paths on Linux.

mod dns;

pub use crate::firewall::linux::{SharedOpenings, TableStatus};
pub(crate) use dns::SystemDns;
pub use dns::{Forwarder, ForwarderError};

use std::net::IpAddr;
use talpid_dns::{DnsMonitor, ResolvedDnsConfig};
use talpid_tunnel::TunnelMetadata;
use tokio::sync::watch;

/// Both sides hold a clone. Nothing happens until private paths use it.
#[derive(Clone, Default)]
pub struct Hooks {
    /// What private paths need open in Mullvad's firewall table.
    pub openings: SharedOpenings,
    connection: watch::Sender<Option<MullvadConnection>>,
    dns: dns::SharedDns,
}

/// A connected Mullvad tunnel, with its firewall rules and DNS in place.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MullvadConnection {
    /// Another number means that Mullvad was not connected in between.
    pub generation: u64,
    /// The interface and its addresses.
    pub tunnel: TunnelMetadata,
    /// The DNS servers that Mullvad's settings ask for. They can change within a connection. The
    /// new ones are listed once they are in place.
    pub dns_servers: Vec<IpAddr>,
    /// Those of them that are on the network, and are asked there instead of through the tunnel.
    pub network_dns_servers: Vec<IpAddr>,
}

impl Hooks {
    /// Follow Mullvad's connection.
    ///
    /// It becomes `None` before Mullvad takes away its DNS, routes and firewall rules.
    pub fn mullvad_connection(&self) -> watch::Receiver<Option<MullvadConnection>> {
        self.connection.subscribe()
    }

    /// The side of the state machine.
    pub(crate) fn connection_reporter(&self) -> ConnectionReporter {
        ConnectionReporter {
            connection: self.connection.clone(),
            generation: 0,
        }
    }

    /// The side of the state machine, which sets system DNS with `monitor`.
    pub(crate) fn system_dns(&self, monitor: DnsMonitor) -> SystemDns {
        SystemDns::new(self.dns.clone(), monitor)
    }
}

/// Reports what the state machine does. Withdraws the connection when it is dropped.
pub(crate) struct ConnectionReporter {
    connection: watch::Sender<Option<MullvadConnection>>,
    generation: u64,
}

impl ConnectionReporter {
    /// To be called once firewall and DNS are set, and again when the DNS servers change.
    pub(crate) fn connected(&mut self, tunnel: &TunnelMetadata, dns: ResolvedDnsConfig) {
        if self.connection.borrow().is_none() {
            self.generation += 1;
            log::debug!("Mullvad's connection is open for private paths");
        }
        self.connection.send_replace(Some(MullvadConnection {
            generation: self.generation,
            tunnel: tunnel.clone(),
            network_dns_servers: dns.non_tunnel_config().to_vec(),
            dns_servers: dns.addresses().collect(),
        }));
    }

    /// To be called before anything of the connection is taken away.
    pub(crate) fn withdraw(&mut self) {
        if self
            .connection
            .send_if_modified(|connection| connection.take().is_some())
        {
            log::debug!("Mullvad's connection is closed for private paths");
        }
    }
}

impl Drop for ConnectionReporter {
    fn drop(&mut self) {
        self.withdraw();
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use std::net::Ipv4Addr;
    use talpid_dns::DnsConfig;

    const GATEWAY: Ipv4Addr = Ipv4Addr::new(10, 64, 0, 1);
    const CUSTOM: Ipv4Addr = Ipv4Addr::new(192, 0, 2, 53);

    fn tunnel() -> TunnelMetadata {
        TunnelMetadata {
            interface: "krtek-mullvad".to_owned(),
            dummy_dns: None,
            ips: vec![[10, 64, 0, 2].into()],
            ipv4_gateway: GATEWAY,
            ipv6_gateway: None,
        }
    }

    fn dns(server: Ipv4Addr) -> ResolvedDnsConfig {
        DnsConfig::default().resolve(&[server.into()])
    }

    #[test]
    fn nothing_is_connected_at_first() {
        assert_eq!(*Hooks::default().mullvad_connection().borrow(), None);
    }

    #[test]
    fn other_dns_servers_are_the_same_connection() {
        let hooks = Hooks::default();
        let mut reporter = hooks.connection_reporter();
        let mut seen = hooks.mullvad_connection();
        reporter.connected(&tunnel(), dns(GATEWAY));
        let first = seen.borrow_and_update().clone().unwrap();
        assert_eq!(first.tunnel, tunnel());
        assert_eq!(first.dns_servers, [IpAddr::from(GATEWAY)]);

        reporter.connected(&tunnel(), dns(CUSTOM));
        assert!(seen.has_changed().unwrap());
        let second = seen.borrow_and_update().clone().unwrap();
        assert_eq!(second.generation, first.generation);
        assert_eq!(second.dns_servers, [IpAddr::from(CUSTOM)]);
    }

    #[test]
    fn dns_servers_on_the_network_are_told_apart() {
        let hooks = Hooks::default();
        let mut reporter = hooks.connection_reporter();
        let local: IpAddr = [192, 168, 1, 53].into();
        let dns = DnsConfig::from_addresses(&[CUSTOM.into()], &[local]);
        reporter.connected(&tunnel(), dns.resolve(&[]));
        let connection = hooks.mullvad_connection().borrow().clone().unwrap();
        assert_eq!(connection.network_dns_servers, [local]);
        assert!(connection.dns_servers.contains(&local));
        assert!(connection.dns_servers.contains(&CUSTOM.into()));
    }

    /// Someone who looks too late to see the gap still learns about it.
    #[test]
    fn a_new_connection_has_another_generation() {
        let hooks = Hooks::default();
        let mut reporter = hooks.connection_reporter();
        let seen = hooks.mullvad_connection();
        reporter.connected(&tunnel(), dns(GATEWAY));
        let first = seen.borrow().clone().unwrap();
        reporter.withdraw();
        assert_eq!(*seen.borrow(), None);
        reporter.connected(&tunnel(), dns(GATEWAY));
        assert_ne!(seen.borrow().clone().unwrap().generation, first.generation);
    }

    #[test]
    fn withdrawing_twice_is_one_change() {
        let hooks = Hooks::default();
        let mut reporter = hooks.connection_reporter();
        reporter.connected(&tunnel(), dns(GATEWAY));
        reporter.withdraw();
        let mut seen = hooks.mullvad_connection();
        seen.mark_unchanged();
        reporter.withdraw();
        assert!(!seen.has_changed().unwrap());
    }

    #[test]
    fn a_state_machine_that_is_gone_is_not_connected() {
        let hooks = Hooks::default();
        let mut reporter = hooks.connection_reporter();
        reporter.connected(&tunnel(), dns(GATEWAY));
        drop(reporter);
        assert_eq!(*hooks.mullvad_connection().borrow(), None);
    }
}
