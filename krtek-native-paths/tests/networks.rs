//! Watching the networks of a real kernel, in a network namespace of its own. Needs root and
//! the tool `ip`:
//!
//!     cargo test -p krtek-native-paths --test networks -- --ignored --test-threads 1
//!
//! Wi-Fi needs simulated radios. That is tested with `examples/networks.rs`.
#![cfg(target_os = "linux")]

use krtek_native_paths::{Guard, InterfaceIndex, Networks, RouteKind, Transport, watch_networks};
use std::{process::Command, time::Duration};
use tokio::sync::watch::Receiver;

fn sh(command: &str) -> String {
    let done = Command::new("sh").args(["-c", command]).output().unwrap();
    let errors = String::from_utf8_lossy(&done.stderr);
    assert!(done.status.success(), "{command}: {errors}");
    String::from_utf8_lossy(&done.stdout).trim().to_owned()
}

/// Runs `test` in a new network namespace.
fn in_namespace<F: Future<Output = ()>>(test: impl FnOnce(Receiver<Option<Networks>>) -> F) {
    // The namespace belongs to the thread, and so to the threads that it starts.
    nix::sched::unshare(nix::sched::CloneFlags::CLONE_NEWNET).expect("these tests need root");
    sh("ip link set lo up");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async { test(watch_networks(&Guard::default()).unwrap()).await });
}

/// A cable, plugged in. A virtual LAN counts as one, and the cable that carries it does not.
fn plug_in(name: &str, address: &str, gateway: &str, metric: u32) -> InterfaceIndex {
    sh(&format!(
        "ip link add {name}-a type veth peer name {name}-b
         ip link add link {name}-a name {name} type vlan id 5
         ip link set {name}-a up; ip link set {name}-b up; ip link set {name} up
         ip addr add {address}/24 dev {name}
         ip route add default via {gateway} dev {name} metric {metric}"
    ));
    number_of(name)
}

fn number_of(name: &str) -> InterfaceIndex {
    let number = sh(&format!("ip -o link show {name} | cut -d: -f1"));
    InterfaceIndex(number.parse().unwrap())
}

/// Waits until the networks are as wanted. A change has to be noticed by itself, long before the
/// regular look every 10 seconds.
async fn until(
    networks: &mut Receiver<Option<Networks>>,
    what: &str,
    wanted: impl Fn(&Networks) -> bool,
) -> Networks {
    let found = networks.wait_for(|networks| networks.as_ref().is_some_and(&wanted));
    let found = tokio::time::timeout(Duration::from_secs(5), found).await;
    let found = found.map(|found| found.unwrap().clone().unwrap());
    found.unwrap_or_else(|_| panic!("not noticed: {what}. {:?}", networks.borrow()))
}

fn selects(interface: InterfaceIndex) -> impl Fn(&Networks) -> bool {
    move |networks| networks.selected == Some(interface)
}

#[test]
#[ignore = "needs root"]
fn a_cable_is_noticed_with_its_address_and_routes() {
    in_namespace(async |mut networks| {
        let none = until(&mut networks, "nothing", |_| true).await;
        assert_eq!(none, Networks::default());

        let lan = plug_in("lan", "192.168.1.100", "192.168.1.1", 100);
        let found = until(&mut networks, "the cable", selects(lan)).await;
        let [network] = &found.list[..] else {
            panic!("only the cable is a network: {found:?}");
        };
        assert_eq!(network.transport, Transport::Cable);
        assert_eq!(network.addresses[0], "192.168.1.100/24".parse().unwrap());
        let default = "0.0.0.0/0".parse().unwrap();
        let route = network
            .routes
            .iter()
            .find(|route| route.destination == default);
        assert_eq!(route.unwrap().gateway, Some("192.168.1.1".parse().unwrap()));

        sh("ip link set lan-b down");
        until(&mut networks, "unplugged", |networks| {
            networks.list.is_empty()
        })
        .await;
        sh("ip link set lan-b up");
        // The kernel removes routes only when the interface itself goes down.
        until(&mut networks, "plugged in", selects(lan)).await;

        sh("ip addr replace 192.168.1.101/24 dev lan");
        let both = |networks: &Networks| networks.list[0].addresses.len() > network.addresses.len();
        until(&mut networks, "another address", both).await;
        sh("ip route del default");
        until(&mut networks, "no default route", |networks| {
            networks.selected.is_none()
        })
        .await;
    });
}

/// Until then its DNS servers may be others than those that are known.
#[test]
#[ignore = "needs root"]
fn a_network_settles_a_moment_after_its_last_change() {
    in_namespace(async |mut networks| {
        let lan = plug_in("lan", "192.168.1.100", "192.168.1.1", 100);
        let has = |networks: &Networks, address: &str| {
            let outlets = networks.settled_outlets();
            outlets.iter().any(|outlet| {
                outlet.interface == lan && outlet.source == Some(address.parse().unwrap())
            })
        };
        let is_unsettled = |networks: &Networks| networks.unsettled == [lan];
        let is_settled = |networks: &Networks| networks.unsettled.is_empty();
        let found = until(&mut networks, "the cable", is_unsettled).await;
        assert!(!has(&found, "192.168.1.100"));
        let found = until(&mut networks, "settled", is_settled).await;
        assert!(has(&found, "192.168.1.100"));

        sh("ip addr add 192.168.1.101/24 dev lan");
        until(&mut networks, "another address", is_unsettled).await;
        let found = until(&mut networks, "settled again", is_settled).await;
        assert!(has(&found, "192.168.1.101"));

        // As a DNS manager does it. The kernel has nothing to tell.
        let file = "/etc/resolv.conf.krtek-test";
        sh(&format!("touch {file}"));
        until(&mut networks, "a file", is_unsettled).await;
        sh(&format!("rm {file}"));
        until(&mut networks, "settled at last", is_settled).await;
    });
}

#[test]
#[ignore = "needs root"]
fn the_better_cable_is_selected_and_a_tunnel_never() {
    in_namespace(async |mut networks| {
        let slow = plug_in("slow", "192.168.1.100", "192.168.1.1", 600);
        until(&mut networks, "one cable", selects(slow)).await;
        let fast = plug_in("fast", "192.168.2.100", "192.168.2.1", 100);
        until(&mut networks, "a better cable", selects(fast)).await;

        // As another VPN does it, with a cable that comes after it to show that it was seen.
        sh(
            "ip link add vpn type wireguard; ip addr add 10.9.0.2/24 dev vpn; ip link set vpn up
            ip route add default dev vpn metric 1",
        );
        let third = plug_in("third", "192.168.3.100", "192.168.3.1", 700);
        let has_third = |networks: &Networks| {
            let third = networks.get(third);
            third.is_some_and(|network| !network.routes.is_empty())
        };
        let found = until(&mut networks, "a third cable", has_third).await;
        assert_eq!(found.selected, Some(fast));
        assert_eq!(found.get(number_of("vpn")), None);
        assert_eq!(found.list.len(), 3);

        sh("ip link set fast-b down");
        until(&mut networks, "the better one unplugged", selects(slow)).await;
    });
}

/// The system refuses a part of the network's range. IPv6 names an interface for such a route.
#[test]
#[ignore = "needs root"]
fn a_route_that_refuses_a_part_belongs_to_every_network() {
    in_namespace(async |mut networks| {
        let lan = plug_in("lan", "192.168.1.100", "192.168.1.1", 100);
        sh("ip -6 addr add fd01::100/64 dev lan nodad
            ip route add unreachable 192.168.1.64/26
            ip route add blackhole 192.168.1.128/26
            ip route add prohibit 192.168.1.192/26
            ip route add throw 192.168.1.32/27
            ip -6 route add unreachable fd01::8000:0:0:0/65");
        let kind_of = |networks: &Networks, range: &str| {
            let range = range.parse().unwrap();
            let mut routes = networks.get(lan)?.routes.iter();
            routes
                .find(|route| route.destination == range)
                .map(|route| route.kind)
        };
        let last = "fd01::8000:0:0:0/65";
        let is_read = |networks: &Networks| kind_of(networks, last).is_some();
        let found = until(&mut networks, "the routes", is_read).await;
        for (range, kind) in [
            ("192.168.1.0/24", RouteKind::Unicast),
            ("192.168.1.64/26", RouteKind::Unreachable),
            ("192.168.1.128/26", RouteKind::Unreachable),
            ("192.168.1.192/26", RouteKind::Unreachable),
            ("192.168.1.32/27", RouteKind::Throw),
            (last, RouteKind::Unreachable),
        ] {
            assert_eq!(kind_of(&found, range), Some(kind), "{range}");
        }
        assert_eq!(found.selected, Some(lan));
    });
}

/// As on a computer with virtual machines: the addresses are on the bridge, and the cable is one of
/// its ports.
#[test]
#[ignore = "needs root"]
fn a_bridge_is_a_network_while_a_cable_is_plugged_into_it() {
    in_namespace(async |mut networks| {
        sh("ip link add br0 type bridge; ip link set br0 up
            ip link add vm-a type veth peer name vm-b; ip link set vm-a master br0 up
            ip link set vm-b up; ip addr add 192.168.1.100/24 dev br0
            ip route add default via 192.168.1.1 dev br0
            ip link add lan-a type veth peer name lan-b; ip link set lan-a up; ip link set lan-b up
            ip link add link lan-a name lan type vlan id 5");
        let bridge = number_of("br0");
        // Another one shows that it was looked at.
        let other = plug_in("other", "192.168.2.100", "192.168.2.1", 600);
        let has_other = |networks: &Networks| networks.get(other).is_some();
        let found = until(&mut networks, "the other cable", has_other).await;
        assert_eq!(found.get(bridge), None, "only a virtual machine is on it");
        assert_eq!(found.selected, None);

        sh("ip link set lan master br0 up");
        let found = until(&mut networks, "a cable in the bridge", selects(bridge)).await;
        let network = found.get(bridge).unwrap();
        assert_eq!(network.transport, Transport::Cable);
        assert_eq!(network.addresses[0], "192.168.1.100/24".parse().unwrap());
        assert_eq!(found.list.len(), 2, "the port is only a part of it");

        // The virtual machine keeps the bridge itself up.
        sh("ip link set lan-b down");
        let is_gone = |networks: &Networks| networks.get(bridge).is_none();
        let found = until(&mut networks, "unplugged", is_gone).await;
        assert_eq!(found.selected, None);
        sh("ip link set lan-b up");
        until(&mut networks, "plugged in again", selects(bridge)).await;
    });
}

#[test]
#[ignore = "needs root"]
fn an_interface_made_again_under_the_same_name_is_another_network() {
    in_namespace(async |mut networks| {
        let first = plug_in("lan", "192.168.1.100", "192.168.1.1", 100);
        until(&mut networks, "the cable", selects(first)).await;
        sh("ip link del lan-a");
        let second = plug_in("lan", "192.168.1.100", "192.168.1.1", 100);
        assert_ne!(first, second);
        let found = until(&mut networks, "the new cable", selects(second)).await;
        assert_eq!(found.get(first), None);
    });
}

/// `wg-quick` adds its rules last. The regular look comes only after 10 seconds.
#[test]
#[ignore = "needs root"]
fn another_vpn_is_noticed_and_when_it_gets_the_default_route() {
    in_namespace(async |mut networks| {
        plug_in("lan", "192.168.1.100", "192.168.1.1", 100);
        sh(
            "ip link add vpn type dummy; ip link set vpn up; ip addr add 10.8.0.2/24 dev vpn
            ip route add default dev vpn table 51820",
        );
        let vpn = number_of("vpn");
        let has = |default| {
            move |networks: &Networks| {
                let mut vpns = networks.vpns.iter();
                vpns.any(|one| one.interface == vpn && one.has_default_route == default)
            }
        };
        let is_open = |networks: &Networks| {
            let mut outlets = networks.outlets_except_new_vpns().into_iter();
            outlets.any(|outlet| outlet.interface == vpn)
        };
        let found = until(&mut networks, "the VPN", has(false)).await;
        assert!(!is_open(&found), "nobody has read its DNS servers yet");
        until(&mut networks, "its DNS servers", is_open).await;
        // Until nothing else changes.
        tokio::time::sleep(Duration::from_secs(2)).await;
        sh("ip rule add not fwmark 51820 table 51820");
        until(&mut networks, "its rule", has(true)).await;
        sh("ip rule del table 51820");
        until(&mut networks, "no rule", has(false)).await;
        sh("ip link del vpn");
        until(&mut networks, "no VPN", |networks| networks.vpns.is_empty()).await;
    });
}

#[test]
#[ignore = "needs root"]
fn what_changes_nothing_is_not_reported() {
    in_namespace(async |mut networks| {
        let lan = plug_in("lan", "192.168.1.100", "192.168.1.1", 100);
        until(&mut networks, "the cable", selects(lan)).await;
        // Until IPv6 has settled.
        while let Ok(change) =
            tokio::time::timeout(Duration::from_secs(3), networks.changed()).await
        {
            change.unwrap();
        }
        let before = networks.borrow().clone().unwrap();
        sh("ip link set lan alias something");
        let change = tokio::time::timeout(Duration::from_secs(1), networks.changed());
        assert!(change.await.is_err(), "{:?}", networks.borrow());

        // Containers are no networks, only somewhere else to go.
        sh(
            "ip link add br0 type bridge; ip link set br0 up; ip addr add 172.17.0.1/16 dev br0
            ip link add c1 type veth peer name c2; ip link set c1 master br0; ip link set c1 up",
        );
        let bridge = number_of("br0");
        let has_bridge = |networks: &Networks| {
            let mut others = networks.other_outlets.iter();
            others.any(|outlet| outlet.interface == bridge)
        };
        let found = until(&mut networks, "the bridge", has_bridge).await;
        let found = Networks {
            other_outlets: before.other_outlets.clone(),
            unread_links: before.unread_links.clone(),
            ..found
        };
        assert_eq!(found, before);
    });
}
