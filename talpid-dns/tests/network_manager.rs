//! With the real NetworkManager, which manages this machine's DNS.
#![cfg(target_os = "linux")]

use std::{
    net::IpAddr,
    process::Command,
    sync::{Mutex, MutexGuard},
    time::Duration,
};
use talpid_dbus::network_manager::{DeviceConfig, NetworkManager, RefArg, Variant, VariantMap};
use talpid_dns::{DnsConfig, DnsMonitor, ResolvedDnsConfig};

const NAME: &str = "krtek-test-dns";
/// Of the network that this machine is in.
const NETWORKS_SERVER: [u8; 4] = [192, 0, 2, 53];

fn sh(command: &str) {
    let done = Command::new("sh").args(["-c", command]).output().unwrap();
    let error = String::from_utf8_lossy(&done.stderr);
    assert!(done.status.success(), "{command}: {error}");
}

fn value(value: impl RefArg + 'static) -> Variant<Box<dyn RefArg>> {
    Variant(Box::new(value))
}

/// As `talpid-wireguard` makes it: without a DNS server.
fn config() -> DeviceConfig {
    let text = |text: &str| value(text.to_owned());
    let address = NetworkManager::convert_address_to_dbus(&[10, 99, 0, 2].into());
    let connection = [
        ("type", text("dummy")),
        ("id", text(NAME)),
        ("interface-name", text(NAME)),
        ("autoconnect", value(true)),
    ];
    let ipv4 = [
        ("method", text("manual")),
        ("address-data", value(vec![address])),
        ("never-default", value(true)),
    ];
    let named = |values: Vec<(&str, Variant<Box<dyn RefArg>>)>| -> VariantMap {
        let values = values.into_iter();
        values.map(|(key, one)| (key.to_owned(), one)).collect()
    };
    DeviceConfig::from([
        ("connection".to_owned(), named(connection.into())),
        ("ipv4".to_owned(), named(ipv4.into())),
    ])
}

/// What programs ask, within a few seconds.
fn system_asks(server: IpAddr) -> bool {
    let line = format!("nameserver {server}");
    (0..100).any(|_| {
        std::thread::sleep(Duration::from_millis(100));
        let contents = std::fs::read_to_string("/etc/resolv.conf").unwrap_or_default();
        contents.lines().any(|one| one == line)
    })
}

/// Of the run of NetworkManager that there is now. Zero while there is none.
fn process() -> u32 {
    let show = ["show", "--property=MainPID", "--value", "NetworkManager"];
    let shown = Command::new("systemctl").args(show).output().unwrap();
    String::from_utf8(shown.stdout)
        .unwrap()
        .trim()
        .parse()
        .unwrap()
}

fn answers() -> bool {
    let asked = Command::new("nmcli").arg("general").output();
    asked.unwrap().status.success()
}

/// `command` ends this run of NetworkManager. Waits for the next one.
fn another_run_after(command: &str) {
    let before = process();
    assert_ne!(before, 0, "it runs");
    // systemd refuses too many of them in a short time.
    sh(&format!(
        "systemctl reset-failed NetworkManager && {command}"
    ));
    let is_another = || {
        std::thread::sleep(Duration::from_millis(100));
        ![0, before].contains(&process()) && answers()
    };
    assert!(
        (0..200).any(|_| is_another()),
        "no other run after {command}"
    );
    // What is in the file may still be from before.
    std::thread::sleep(Duration::from_secs(3));
}

const RESTART: &str = "systemctl restart NetworkManager";
const CRASH: &str = "systemctl kill --signal=KILL NetworkManager";

fn config_of(server: IpAddr) -> ResolvedDnsConfig {
    DnsConfig::from_addresses(&[server], &[]).resolve(&[])
}

/// This machine is in a network with a DNS server, and has Krtek's link.
struct Machine {
    runtime: tokio::runtime::Runtime,
    manager: NetworkManager,
    /// There is only one NetworkManager, and one connection of Krtek's.
    _alone: MutexGuard<'static, ()>,
}

static ALONE: Mutex<()> = Mutex::new(());

impl Machine {
    fn new() -> Self {
        let alone = ALONE.lock().unwrap();
        sh(
            "nmcli connection add type dummy con-name krtek-test-net ifname krtek-test-net \
            ipv4.method manual ipv4.addresses 192.0.2.2/24 ipv4.dns 192.0.2.53",
        );
        assert!(system_asks(NETWORKS_SERVER.into()));
        let manager = NetworkManager::new().unwrap();
        manager.create_dns_device(NAME, config()).unwrap();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        Machine {
            runtime,
            manager,
            _alone: alone,
        }
    }

    fn monitor(&self) -> DnsMonitor {
        DnsMonitor::new(self.runtime.handle().clone()).unwrap()
    }

    fn end(self) {
        assert!(self.manager.remove_dns_device().unwrap());
        sh("nmcli connection delete krtek-test-net");
    }
}

/// A new run of NetworkManager only knows what is in the connection.
#[test]
#[ignore = "needs NetworkManager, which manages DNS, in a disposable machine"]
fn a_restart_or_a_crash_of_network_manager_keeps_the_servers() {
    let [first, second] = [[10, 64, 0, 1], [10, 64, 0, 7]].map(IpAddr::from);
    let machine = Machine::new();
    let mut monitor = machine.monitor();
    // The second one replaces the first one within the same connection.
    for server in [first, second] {
        monitor.set(NAME, config_of(server)).unwrap();
        for event in [RESTART, CRASH] {
            assert!(system_asks(server), "{server}");
            another_run_after(event);
            assert!(system_asks(server), "{server} after {event}");
        }
    }
    monitor.reset().unwrap();
    for _ in 0..2 {
        assert!(system_asks(NETWORKS_SERVER.into()));
        another_run_after(RESTART);
    }
    machine.end();
}

/// As when NetworkManager restarts after the servers were written into the connection, and before they are
/// applied: what is applied then has them already.
#[test]
#[ignore = "needs NetworkManager, which manages DNS, in a disposable machine"]
fn a_restart_while_the_servers_are_set_does_not_make_them_stay() {
    let server = IpAddr::from([10, 64, 0, 1]);
    let machine = Machine::new();
    machine.manager.keep_dns(NAME, &[server]).unwrap();
    another_run_after(RESTART);
    assert!(system_asks(server));
    let mut monitor = machine.monitor();
    monitor.set(NAME, config_of(server)).unwrap();
    assert!(system_asks(server));
    monitor.reset().unwrap();
    assert!(system_asks(NETWORKS_SERVER.into()));
    machine.end();
}
