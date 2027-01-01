//! With the real NetworkManager, which manages this machine's network.
#![cfg(all(target_os = "linux", feature = "libdbus"))]

use std::{collections::BTreeMap, process::Command, time::Duration};
use talpid_dbus::network_manager::{
    DNS_CONNECTION_UUID, DeviceConfig, NetworkManager, RefArg, Variant, VariantMap,
};

const NAME: &str = "krtek-test-dns";

fn sh(command: &str) -> String {
    let done = Command::new("sh").args(["-c", command]).output().unwrap();
    let error = String::from_utf8_lossy(&done.stderr);
    assert!(done.status.success(), "{command}: {error}");
    String::from_utf8_lossy(&done.stdout).trim().to_owned()
}

/// UUID to name.
fn connections() -> BTreeMap<String, String> {
    let listed = sh("nmcli -t -f UUID,NAME connection show");
    let one = |line: &str| {
        let (uuid, name) = line.split_once(':').unwrap();
        (uuid.to_owned(), name.to_owned())
    };
    listed.lines().map(one).collect()
}

fn config() -> DeviceConfig {
    let text = |value: &str| Variant(Box::new(value.to_owned()) as Box<dyn RefArg>);
    let connection = VariantMap::from([
        ("type".to_owned(), text("dummy")),
        ("id".to_owned(), text(NAME)),
        ("interface-name".to_owned(), text(NAME)),
    ]);
    let off = || VariantMap::from([("method".to_owned(), text("disabled"))]);
    DeviceConfig::from([
        ("connection".to_owned(), connection),
        ("ipv4".to_owned(), off()),
        ("ipv6".to_owned(), off()),
    ])
}

fn restart_network_manager() {
    // systemd refuses too many of them in a short time.
    sh("systemctl reset-failed NetworkManager; systemctl restart NetworkManager");
    for _ in 0..100 {
        if Command::new("nmcli")
            .arg("general")
            .output()
            .unwrap()
            .status
            .success()
        {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("NetworkManager does not answer");
}

/// A restart gives each connection another path. What was Krtek's path can be somebody else's then.
#[test]
#[ignore = "needs NetworkManager in a disposable machine"]
fn only_its_own_connection_goes_also_after_a_restart() {
    let add = |name: &str| {
        sh(&format!(
            "nmcli connection add type dummy con-name {name} ifname {name} connection.autoconnect no"
        ))
    };
    for number in 0..4 {
        add(&format!("other{number}"));
    }
    // As Mullvad's own app does it: the same name, and another UUID.
    sh(&format!(
        "nmcli connection add type dummy con-name {NAME} ifname other4 connection.autoconnect no"
    ));
    let others = connections();
    let manager = NetworkManager::new().unwrap();
    assert!(!manager.remove_dns_device().unwrap(), "there was none");
    assert_eq!(connections(), others);

    for restarts in 0..3 {
        manager.create_dns_device(NAME, config()).unwrap();
        assert!(connections().contains_key(DNS_CONNECTION_UUID));
        for _ in 0..restarts {
            restart_network_manager();
        }
        // One that was left is no reason to fail.
        manager.create_dns_device(NAME, config()).unwrap();
        assert_eq!(connections().len(), others.len() + 1);
        for _ in 0..restarts {
            restart_network_manager();
        }
        assert!(manager.remove_dns_device().unwrap());
        assert_eq!(connections(), others, "after {restarts} restarts");
    }

    // Nobody is started for it.
    sh("systemctl stop NetworkManager");
    assert!(!manager.remove_dns_device().unwrap());
    assert_eq!(sh("systemctl is-active NetworkManager || true"), "inactive");
}
