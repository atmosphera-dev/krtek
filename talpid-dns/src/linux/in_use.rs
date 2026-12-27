//! Which DNS servers the system uses now. Only reads, whatever a [`crate::DnsMonitor`] does.

use super::{resolvconf::Resolvconf, static_resolv_conf};
use nix::net::if_::if_indextoname;
use resolv_conf::Config;
use std::{env, fs, net::IpAddr, path::Path};
use talpid_dbus::{network_manager::NetworkManager, systemd_resolved};

/// Where the two implementations of resolvconf keep what each interface has given them.
const RESOLVCONF_RECORDS: [&str; 3] = [
    "/run/resolvconf/interface",
    "/run/resolvconf/interfaces",
    "/run/resolvconf/keys",
];

/// What `TALPID_DNS_MODULE` can choose.
const MODULES: [&str; 4] = ["systemd", "network-manager", "resolvconf", "static-file"];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DnsServersInUse {
    /// The number of the interface, and a server that its network advertises.
    pub of_interfaces: Vec<(u32, IpAddr)>,
    /// Those that are not known to belong to an interface.
    pub of_system: Vec<IpAddr>,
}

/// The servers that `interfaces` have, and those of the whole system. Asks the same program that
/// Mullvad would use to set DNS.
///
/// It can take a few seconds if that program does not answer.
pub fn dns_servers_in_use(interfaces: &[u32]) -> DnsServersInUse {
    // Without it nobody can look up a name, and there is no way to tell who manages DNS.
    if !Path::new(static_resolv_conf::RESOLV_CONF_PATH).exists() {
        return DnsServersInUse::default();
    }
    let module = env::var("TALPID_DNS_MODULE").unwrap_or_default();
    let is_chosen = MODULES.contains(&module.as_str());
    let may_use = |name: &str| !is_chosen || module == name;
    let interfaces: Vec<_> = interfaces
        .iter()
        .filter_map(|index| Some((*index, if_indextoname(*index).ok()?.into_string().ok()?)))
        .collect();

    let systemd_resolved = || of_systemd_resolved(&interfaces);
    let network_manager = || of_network_manager(&interfaces);
    let resolvconf = || of_resolvconf(&interfaces);
    may_use("systemd")
        .then(systemd_resolved)
        .flatten()
        .or_else(|| may_use("network-manager").then(network_manager)?)
        .or_else(|| may_use("resolvconf").then(resolvconf)?)
        .unwrap_or_else(of_file)
}

fn of_systemd_resolved(interfaces: &[(u32, String)]) -> Option<DnsServersInUse> {
    let mut found = DnsServersInUse::default();
    for (index, server) in systemd_resolved::servers_in_use().ok()? {
        if index == 0 {
            found.of_system.push(server);
        } else if interfaces.iter().any(|(wanted, _)| *wanted == index) {
            found.of_interfaces.push((index, server));
        }
    }
    Some(found)
}

fn of_network_manager(interfaces: &[(u32, String)]) -> Option<DnsServersInUse> {
    let manager = NetworkManager::new_connection().ok()?;
    manager.ensure_can_be_used_to_manage_dns().ok()?;
    let mut found = DnsServersInUse::default();
    for (index, name) in interfaces {
        // It does not manage every interface.
        let servers = manager.get_dns(name).unwrap_or_default();
        let servers = servers.into_iter().map(|server| (*index, server));
        found.of_interfaces.extend(servers);
    }
    Some(found)
}

fn of_resolvconf(interfaces: &[(u32, String)]) -> Option<DnsServersInUse> {
    Resolvconf::new().ok()?;
    let mut found = DnsServersInUse::default();
    let folders = RESOLVCONF_RECORDS
        .iter()
        .filter_map(|path| fs::read_dir(path).ok());
    for record in folders.flatten().filter_map(Result::ok) {
        let Ok(name) = record.file_name().into_string() else {
            continue;
        };
        let servers = fs::read(record.path()).map(servers_of).unwrap_or_default();
        match owner_of_record(&name, interfaces) {
            Some(index) => {
                let servers = servers.into_iter().map(|server| (index, server));
                found.of_interfaces.extend(servers);
            }
            // NetworkManager has one record for all interfaces.
            None if name == "NetworkManager" => found.of_system.extend(servers),
            None => (),
        }
    }
    Some(found)
}

/// Whether resolvconf has a record with this name that contains `server`.
pub fn is_in_record(name: &str, server: IpAddr) -> bool {
    let folders = RESOLVCONF_RECORDS.iter().map(Path::new);
    let records = folders.filter_map(|folder| fs::read(folder.join(name)).ok());
    records
        .map(servers_of)
        .any(|servers| servers.contains(&server))
}

/// While Mullvad has changed the file, what was in it before.
fn of_file() -> DnsServersInUse {
    let paths = [
        static_resolv_conf::RESOLV_CONF_BACKUP_PATH,
        static_resolv_conf::RESOLV_CONF_PATH,
    ];
    let contents = paths.iter().find_map(|path| fs::read(path).ok());
    DnsServersInUse {
        of_interfaces: vec![],
        of_system: contents.map(servers_of).unwrap_or_default(),
    }
}

/// A record has the name of its interface, often followed by the program that made it, as in
/// `eth0.dhcp`. The name can contain dots itself.
fn owner_of_record(record: &str, interfaces: &[(u32, String)]) -> Option<u32> {
    let is_owner = |name: &str| {
        let rest = record.strip_prefix(name);
        rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
    };
    let owners = interfaces.iter().filter(|(_, name)| is_owner(name));
    let (index, _) = owners.max_by_key(|(_, name)| name.len())?;
    Some(*index)
}

fn servers_of(contents: Vec<u8>) -> Vec<IpAddr> {
    let config = Config::parse(contents).unwrap_or_default();
    config.nameservers.iter().map(IpAddr::from).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_belongs_to_the_interface_with_the_longest_fitting_name() {
        let interfaces = [(2, "eth0"), (3, "eth0.5"), (4, "wlan0")];
        let interfaces = interfaces.map(|(index, name)| (index, name.to_owned()));
        for (record, owner) in [
            ("eth0", Some(2)),
            ("eth0.dhcp", Some(2)),
            ("eth0.5", Some(3)),
            ("eth0.5.dhcp", Some(3)),
            ("eth0.50.dhcp", Some(2)),
            ("wlan0.ra", Some(4)),
            ("wlan01", None),
            ("wg0-mullvad.mullvad", None),
            ("NetworkManager", None),
        ] {
            assert_eq!(owner_of_record(record, &interfaces), owner, "{record}");
        }
    }

    #[test]
    fn servers_are_read_from_a_file() {
        let contents = b"# comment\nsearch lan\nnameserver 192.168.1.1\nnameserver fe80::1%eth0\n";
        let expected: Vec<IpAddr> =
            vec!["192.168.1.1".parse().unwrap(), "fe80::1".parse().unwrap()];
        assert_eq!(servers_of(contents.to_vec()), expected);
        assert!(servers_of(b"nameserver nonsense".to_vec()).is_empty());
    }
}
