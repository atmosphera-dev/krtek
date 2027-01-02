//! Which DNS servers the system uses now. Only reads, whatever a [`crate::DnsMonitor`] does.

use super::{
    resolvconf::Resolvconf,
    resolved::{self, Resolved},
    static_resolv_conf,
};
use nix::net::if_::if_indextoname;
use resolv_conf::Config;
use std::{
    env,
    error::Error,
    fs, io,
    net::{IpAddr, Ipv4Addr},
    path::Path,
};
use talpid_dbus::{
    dbus,
    network_manager::{self, NetworkManager},
    systemd_resolved,
};
use talpid_error::ErrorExt;

/// Where the two implementations of resolvconf keep what each interface has given them.
const RESOLVCONF_RECORDS: [&str; 3] = [
    "/run/resolvconf/interface",
    "/run/resolvconf/interfaces",
    "/run/resolvconf/keys",
];

/// What `TALPID_DNS_MODULE` can choose.
const MODULES: [&str; 4] = ["systemd", "network-manager", "resolvconf", "static-file"];

/// Where systemd-resolved listens, and has its versions of `resolv.conf`.
const RESOLVED_STUBS: [Ipv4Addr; 2] = [Ipv4Addr::new(127, 0, 0, 53), Ipv4Addr::new(127, 0, 0, 54)];
const RESOLVED_FOLDER: &str = "/run/systemd/resolve";

/// What a call over D-Bus ends with when the other side is there, but does not answer.
const NO_ANSWER: [&str; 4] = [
    "org.freedesktop.DBus.Error.NoReply",
    "org.freedesktop.DBus.Error.Timeout",
    "org.freedesktop.DBus.Error.TimedOut",
    "org.freedesktop.DBus.Error.Disconnected",
];

/// The servers are not known. That is something else than a system that has none.
#[derive(Debug, thiserror::Error)]
#[error("The program that manages DNS has not told its servers")]
pub struct NoAnswer;

impl NoAnswer {
    fn because(error: &impl Error) -> Self {
        log::debug!(
            "{}",
            error.display_chain_with_msg("Failed to read the DNS servers")
        );
        NoAnswer
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DnsServersInUse {
    /// The number of the interface, and a server that its network advertises.
    pub of_interfaces: Vec<(u32, IpAddr)>,
    /// Those that are not known to belong to an interface.
    pub of_system: Vec<IpAddr>,
    /// systemd-resolved decides whom to ask, and whom it can ask. Those of `resolved.conf` are only
    /// there.
    pub resolved: Option<Resolved>,
    /// The system asks systemd-resolved, and that is not there. It may be starting again.
    pub is_resolved_gone: bool,
}

/// The servers that `interfaces` have, and those of the whole system. Asks the same program that
/// Mullvad would use to set DNS.
///
/// It can take a few seconds if that program does not answer.
pub fn dns_servers_in_use(interfaces: &[u32]) -> Result<DnsServersInUse, NoAnswer> {
    // Without it there is no way to tell who manages DNS. It may only be missing for a moment.
    if let Err(error) = fs::metadata(static_resolv_conf::RESOLV_CONF_PATH) {
        return Err(NoAnswer::because(&error));
    }
    let module = env::var("TALPID_DNS_MODULE").unwrap_or_default();
    let may_use = |name: &str| may_use(&module, name);
    let interfaces: Vec<_> = interfaces
        .iter()
        .filter_map(|index| Some((*index, if_indextoname(*index).ok()?.into_string().ok()?)))
        .collect();

    let managers: [(&str, Reader); 3] = [
        ("systemd", of_systemd_resolved),
        ("network-manager", of_network_manager),
        ("resolvconf", of_resolvconf),
    ];
    for (name, read) in managers {
        if may_use(name)
            && let Some(found) = read(&interfaces)?
        {
            return Ok(found);
        }
    }
    Ok(DnsServersInUse {
        is_resolved_gone: may_use("systemd") && system_asks_resolved(),
        ..of_file()?
    })
}

/// Whether `name` is what `TALPID_DNS_MODULE` says, if that chooses anything.
fn may_use(module: &str, name: &str) -> bool {
    !MODULES.contains(&module) || module == name
}

/// Whether systemd-resolved manages DNS here, and Mullvad's code uses it for that.
pub fn is_managed_by_resolved() -> bool {
    let module = env::var("TALPID_DNS_MODULE").unwrap_or_default();
    may_use(&module, "systemd") && systemd_resolved::servers_in_use().is_ok()
}

/// Whom apps ask that don't use a DNS server of their own.
pub fn dns_server_of_apps() -> Option<IpAddr> {
    let contents = fs::read(static_resolv_conf::RESOLV_CONF_PATH).ok()?;
    servers_of(contents).first().copied()
}

/// `None`: the system does not use this program.
type Reader = fn(&[(u32, String)]) -> Result<Option<DnsServersInUse>, NoAnswer>;

fn of_systemd_resolved(interfaces: &[(u32, String)]) -> Result<Option<DnsServersInUse>, NoAnswer> {
    let servers = match systemd_resolved::servers_in_use() {
        Ok(servers) => servers,
        Err(error) if is_silent(&error) && system_asks_resolved() => {
            return Err(NoAnswer::because(&error));
        }
        Err(_) => return Ok(None),
    };
    let resolved = resolved::read().map_err(|error| NoAnswer::because(&error))?;
    let mut found = DnsServersInUse {
        resolved: Some(resolved),
        ..DnsServersInUse::default()
    };
    for (index, server) in servers {
        if interfaces.iter().any(|(wanted, _)| *wanted == index) {
            found.of_interfaces.push((index, server));
        }
    }
    Ok(Some(found))
}

/// Its folder alone says nothing about whether it runs: others write through an old link into it.
fn system_asks_resolved() -> bool {
    let path = Path::new(static_resolv_conf::RESOLV_CONF_PATH);
    let is_its_file = path
        .canonicalize()
        .is_ok_and(|path| path.starts_with(RESOLVED_FOLDER));
    is_its_file || fs::read(path).is_ok_and(|contents| names_resolved(&servers_of(contents)))
}

fn names_resolved(servers: &[IpAddr]) -> bool {
    let mut stubs = RESOLVED_STUBS.into_iter().map(IpAddr::from);
    stubs.any(|stub| servers.contains(&stub))
}

fn of_network_manager(interfaces: &[(u32, String)]) -> Result<Option<DnsServersInUse>, NoAnswer> {
    let Ok(manager) = NetworkManager::new_connection() else {
        return Ok(None);
    };
    match manager.ensure_can_be_used_to_manage_dns() {
        Ok(()) => (),
        // It has answered another question just before.
        Err(error @ network_manager::Error::NetworkManagerNotDetected) => {
            return Err(NoAnswer::because(&error));
        }
        Err(error) if is_silent(&error) => return Err(NoAnswer::because(&error)),
        Err(_) => return Ok(None),
    }
    let mut found = DnsServersInUse::default();
    for (index, name) in interfaces {
        let servers = match manager.get_dns(name) {
            Ok(servers) => servers,
            // It does not know every interface.
            Err(network_manager::Error::DeviceNotFound) => vec![],
            Err(error) => return Err(NoAnswer::because(&error)),
        };
        let servers = servers.into_iter().map(|server| (*index, server));
        found.of_interfaces.extend(servers);
    }
    Ok(Some(found))
}

/// Whether the program is there, but does not answer. Without it, the error is another one.
fn is_silent(error: &(dyn Error + 'static)) -> bool {
    let mut cause = Some(error);
    while let Some(error) = cause {
        if let Some(on_the_bus) = error.downcast_ref::<dbus::Error>() {
            let name = on_the_bus.name();
            return name.is_some_and(|name| NO_ANSWER.contains(&name));
        }
        cause = error.source();
    }
    false
}

fn of_resolvconf(interfaces: &[(u32, String)]) -> Result<Option<DnsServersInUse>, NoAnswer> {
    if Resolvconf::new().is_err() {
        return Ok(None);
    }
    let mut found = DnsServersInUse::default();
    let folders = RESOLVCONF_RECORDS
        .iter()
        .filter_map(|path| fs::read_dir(path).ok());
    for record in folders.flatten().filter_map(Result::ok) {
        let Ok(name) = record.file_name().into_string() else {
            continue;
        };
        let servers = read_if_there(&record.path())?.map(servers_of);
        let servers = servers.unwrap_or_default();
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
    Ok(Some(found))
}

fn read_if_there(path: &Path) -> Result<Option<Vec<u8>>, NoAnswer> {
    match fs::read(path) {
        Ok(contents) => Ok(Some(contents)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(NoAnswer::because(&error)),
    }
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
fn of_file() -> Result<DnsServersInUse, NoAnswer> {
    let backup = read_if_there(Path::new(static_resolv_conf::RESOLV_CONF_BACKUP_PATH))?;
    let contents = match backup {
        Some(contents) => Some(contents),
        None => read_if_there(Path::new(static_resolv_conf::RESOLV_CONF_PATH))?,
    };
    Ok(DnsServersInUse {
        of_interfaces: vec![],
        of_system: contents.map(servers_of).unwrap_or_default(),
        ..DnsServersInUse::default()
    })
}

/// A record has the name of its interface, often followed by the program that made it, as in
/// `eth0.dhcp`. The name can contain dots itself. `wg-quick` writes something in front of it, as in
/// `tun.wg0`.
fn owner_of_record(record: &str, interfaces: &[(u32, String)]) -> Option<u32> {
    let is_owner = |name: &str| {
        let rest = record.strip_prefix(name);
        rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
    };
    let owners = interfaces.iter().filter(|(_, name)| is_owner(name));
    match owners.max_by_key(|(_, name)| name.len()) {
        Some((index, _)) => Some(*index),
        None => owner_of_record(record.split_once('.')?.1, interfaces),
    }
}

fn servers_of(contents: Vec<u8>) -> Vec<IpAddr> {
    let config = Config::parse(contents).unwrap_or_default();
    config.nameservers.iter().map(IpAddr::from).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_variable_chooses_one_module_or_none() {
        assert!(may_use("systemd", "systemd") && !may_use("static-file", "systemd"));
        for nothing in ["", "something-else"] {
            assert!(may_use(nothing, "systemd") && may_use(nothing, "resolvconf"));
        }
    }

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
            ("tun.wlan0", Some(4)),
            ("lo.eth0.5", Some(3)),
            ("wg0-mullvad.mullvad", None),
            ("krtek-mullvad.krtek", None),
            ("NetworkManager", None),
        ] {
            assert_eq!(owner_of_record(record, &interfaces), owner, "{record}");
        }
    }

    #[derive(Debug, thiserror::Error)]
    #[error("Something else failed")]
    struct Because(#[source] network_manager::Error);

    #[test]
    fn a_manager_that_does_not_answer_is_not_one_that_is_not_there() {
        let on_the_bus = |name| dbus::Error::new_custom(name, "from a test");
        let error = |name| network_manager::Error::Dbus(on_the_bus(name));
        for name in NO_ANSWER {
            assert!(is_silent(&error(name)), "{name}");
            assert!(is_silent(&Because(error(name))), "{name}");
        }
        for name in [
            "org.freedesktop.DBus.Error.ServiceUnknown",
            "org.freedesktop.DBus.Error.NameHasNoOwner",
            "org.freedesktop.systemd1.NoSuchUnit",
        ] {
            assert!(!is_silent(&error(name)), "{name}");
        }
        assert!(!is_silent(
            &network_manager::Error::NetworkManagerNotManagingDns
        ));

        let servers = |contents: &str| servers_of(contents.as_bytes().to_vec());
        assert!(names_resolved(&servers(
            "nameserver 127.0.0.53\noptions edns0\n"
        )));
        assert!(!names_resolved(&servers("nameserver 127.0.0.1\n")));
        assert!(!names_resolved(&servers("nameserver 192.168.1.1\n")));
    }

    #[test]
    fn a_file_that_can_not_be_read_is_not_an_empty_one() {
        let read = |path: &str| read_if_there(Path::new(path));
        assert!(matches!(read("/proc/self/no-such-file"), Ok(None)));
        assert!(matches!(read("/proc/self/status"), Ok(Some(_))));
        // A folder is there, and has no contents.
        assert!(matches!(read("/proc/self"), Err(NoAnswer)));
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
