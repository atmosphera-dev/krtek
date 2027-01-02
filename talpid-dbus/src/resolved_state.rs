//! What systemd-resolved does right now. Only reads.

use dbus::blocking::{Proxy, SyncConnection, stdintf::org_freedesktop_dbus::Properties};
use std::{
    net::{IpAddr, SocketAddr},
    time::Duration,
};

const RESOLVED: &str = "org.freedesktop.resolve1";
const RESOLVED_PATH: &str = "/org/freedesktop/resolve1";
const RESOLVED_MANAGER: &str = "org.freedesktop.resolve1.Manager";
const RESOLVED_LINK: &str = "org.freedesktop.resolve1.Link";
const SYSTEMD: &str = "org.freedesktop.systemd1";
const TIMEOUT: Duration = Duration::from_secs(1);

pub type Error = dbus::Error;
type Result<T> = std::result::Result<T, Error>;

/// Interface, family, address, port, and the name in its certificate.
type Server = (i32, i32, Vec<u8>, u16, String);
/// The same as an interface has it.
type LinkServer = (i32, Vec<u8>, u16, String);

/// Zero as the number of an interface stands for the whole system.
#[derive(Debug)]
pub struct ResolvedState {
    pub process: u32,
    /// In microseconds since 1970. `None` while it is starting or loading its configuration: what is
    /// read then may be from before that.
    pub loaded: Option<u64>,
    /// The whole system can have two.
    pub servers: Vec<Servers>,
    /// They are only asked when there are no others.
    pub fallback: Vec<SocketAddr>,
    /// A name of which an interface gets everything below. `.` is every name.
    pub domains: Vec<(u32, String)>,
}

/// Those of one interface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Servers {
    pub interface: u32,
    pub encryption: Encryption,
    /// Without a port of its own, that is zero.
    pub addresses: Vec<SocketAddr>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encryption {
    No,
    /// Where the server can do it.
    IfPossible,
    Always,
}

impl Encryption {
    fn of(mode: &str) -> Self {
        match mode {
            "no" => Encryption::No,
            "yes" => Encryption::Always,
            // Also one that this version does not know. Both ways are possible then.
            _ => Encryption::IfPossible,
        }
    }
}

/// Every part of the answer is from the same run of systemd-resolved, and from after `loaded`.
pub fn read() -> Result<ResolvedState> {
    let bus = SyncConnection::new_system()?;
    let process = process(&bus)?;
    let loaded = loaded(&bus, process)?;
    let manager = Proxy::new(RESOLVED, RESOLVED_PATH, TIMEOUT, &bus);
    let servers: Vec<Server> = manager.get(RESOLVED_MANAGER, "DNSEx")?;
    let fallback: Vec<Server> = manager.get(RESOLVED_MANAGER, "FallbackDNSEx")?;
    let domains: Vec<(i32, String, bool)> = manager.get(RESOLVED_MANAGER, "Domains")?;
    let mode: String = manager.get(RESOLVED_MANAGER, "DNSOverTLS")?;
    let servers: Vec<_> = servers.iter().filter_map(address).collect();
    let domains: Vec<_> = domains
        .into_iter()
        .filter_map(|(interface, domain, _)| Some((u32::try_from(interface).ok()?, domain)))
        .collect();
    let of_links = interfaces(&servers, &domains).into_iter();
    let of_links: Vec<_> = of_links
        .filter_map(|interface| servers_of_link(&bus, &manager, interface).transpose())
        .collect::<Result<_>>()?;
    let is_same = self::process(&bus)? == process && self::loaded(&bus, process)? == loaded;
    Ok(ResolvedState {
        process,
        loaded: loaded.filter(|_| is_same),
        servers: with_systems_servers(&servers, Encryption::of(&mode), of_links),
        fallback: fallback
            .iter()
            .filter_map(address)
            .map(|(_, address)| address)
            .collect(),
        domains,
    })
}

/// systemd-resolved names this one for every server on this machine, whoever has it.
const LOOPBACK: u32 = 1;

/// Every link with a claim or a server, except those that only have servers on this machine.
fn interfaces(servers: &[(u32, SocketAddr)], domains: &[(u32, String)]) -> Vec<u32> {
    let of_servers = servers.iter().map(|(interface, _)| *interface);
    let of_domains = domains.iter().map(|(interface, _)| *interface);
    let mut interfaces: Vec<_> = of_servers
        .chain(of_domains)
        .filter(|interface| ![0, LOOPBACK].contains(interface))
        .collect();
    interfaces.sort_unstable();
    interfaces.dedup();
    interfaces
}

/// Servers on this machine that no link has said to be its own count for the whole system. That is
/// where they are, or they belong to a link without a claim, of which the encryption is not known.
fn with_systems_servers(
    servers: &[(u32, SocketAddr)],
    encryption: Encryption,
    of_links: Vec<Servers>,
) -> Vec<Servers> {
    let of = |interface| {
        let own = servers.iter().filter(move |(of, _)| *of == interface);
        own.map(|(_, address)| *address)
    };
    let mut on_this_machine: Vec<_> = of(LOOPBACK).collect();
    for address in of_links.iter().flat_map(|link| &link.addresses) {
        if let Some(position) = on_this_machine.iter().position(|one| one == address) {
            on_this_machine.swap_remove(position);
        }
    }
    let of_system = |encryption, addresses| Servers {
        interface: 0,
        encryption,
        addresses,
    };
    let mut all = vec![
        of_system(encryption, of(0).collect()),
        of_system(Encryption::IfPossible, on_this_machine),
    ];
    all.extend(of_links);
    all
}

fn process(bus: &SyncConnection) -> Result<u32> {
    const BUS: &str = "org.freedesktop.DBus";
    let proxy = Proxy::new(BUS, "/org/freedesktop/DBus", TIMEOUT, bus);
    let (process,) = proxy.method_call(BUS, "GetConnectionUnixProcessID", (RESOLVED,))?;
    Ok(process)
}

/// systemd notes when a service has started, and when it has finished to load its configuration again.
fn loaded(bus: &SyncConnection, process: u32) -> Result<Option<u64>> {
    const UNIT: &str = "org.freedesktop.systemd1.Unit";
    let systemd = Proxy::new(SYSTEMD, "/org/freedesktop/systemd1", TIMEOUT, bus);
    let manager = "org.freedesktop.systemd1.Manager";
    let (unit,): (dbus::Path<'static>,) =
        systemd.method_call(manager, "GetUnitByPID", (process,))?;
    let unit = Proxy::new(SYSTEMD, unit, TIMEOUT, bus);
    let state: String = unit.get(UNIT, "ActiveState")?;
    let changed: u64 = unit.get(UNIT, "StateChangeTimestamp")?;
    Ok((state == "active").then_some(changed))
}

/// `None`: it has gone since.
fn servers_of_link(
    bus: &SyncConnection,
    manager: &Proxy<'_, &SyncConnection>,
    interface: u32,
) -> Result<Option<Servers>> {
    const GONE: &str = "org.freedesktop.resolve1.NoSuchLink";
    let link = manager.method_call(RESOLVED_MANAGER, "GetLink", (interface as i32,));
    let (link,): (dbus::Path<'static>,) = match link {
        Err(error) if error.name() == Some(GONE) => return Ok(None),
        link => link?,
    };
    let link = Proxy::new(RESOLVED, link, TIMEOUT, bus);
    let servers: Vec<LinkServer> = link.get(RESOLVED_LINK, "DNSEx")?;
    let mode: String = link.get(RESOLVED_LINK, "DNSOverTLS")?;
    let servers = servers.into_iter();
    let servers = servers.map(|(family, address, port, name)| (0, family, address, port, name));
    Ok(Some(Servers {
        interface,
        encryption: Encryption::of(&mode),
        addresses: servers.filter_map(|one| Some(address(&one)?.1)).collect(),
    }))
}

fn address((interface, _, address, port, _): &Server) -> Option<(u32, SocketAddr)> {
    let address = match address.len() {
        4 => IpAddr::from(<[u8; 4]>::try_from(&address[..]).ok()?),
        _ => IpAddr::from(<[u8; 16]>::try_from(&address[..]).ok()?),
    };
    let interface = u32::try_from(*interface).ok()?;
    Some((interface, SocketAddr::new(address, *port)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_has_its_interface_and_its_port() {
        let server = |address: &[u8]| (3, 0, address.to_vec(), 5353, String::new());
        let found = |text: &str| Some((3, text.parse().unwrap()));
        assert_eq!(address(&server(&[192, 0, 2, 1])), found("192.0.2.1:5353"));
        let mut ipv6 = [0; 16];
        (ipv6[0], ipv6[15]) = (0xfd, 1);
        assert_eq!(address(&server(&ipv6)), found("[fd00::1]:5353"));
        assert_eq!(address(&server(&[1, 2, 3])), None);
    }

    #[test]
    fn a_server_on_this_machine_belongs_to_the_link_that_has_it() {
        let at = |address: &str| address.parse::<SocketAddr>().unwrap();
        let krteks = Servers {
            interface: 9,
            encryption: Encryption::No,
            addresses: vec![at("127.0.10.53:0")],
        };
        let servers = [
            (0, at("192.0.2.1:0")),
            (LOOPBACK, at("127.0.0.1:0")),
            (LOOPBACK, at("127.0.10.53:0")),
            (3, at("192.168.1.1:0")),
        ];
        let domains = [(0, ".".to_owned()), (9, "home.test".to_owned())];
        assert_eq!(interfaces(&servers, &domains), [3, 9]);
        let all = with_systems_servers(&servers, Encryption::Always, vec![krteks.clone()]);
        let of_system = |encryption, address| Servers {
            interface: 0,
            encryption,
            addresses: vec![at(address)],
        };
        let expected = [
            of_system(Encryption::Always, "192.0.2.1:0"),
            of_system(Encryption::IfPossible, "127.0.0.1:0"),
            krteks,
        ];
        assert_eq!(all, expected);
    }

    #[test]
    fn an_unknown_kind_of_encryption_leaves_both_ways_open() {
        for (mode, expected) in [
            ("no", Encryption::No),
            ("yes", Encryption::Always),
            ("opportunistic", Encryption::IfPossible),
            ("something new", Encryption::IfPossible),
        ] {
            assert_eq!(Encryption::of(mode), expected);
        }
    }
}
