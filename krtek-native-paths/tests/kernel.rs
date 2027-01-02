//! The crate against a real kernel, in a network namespace of its own.
//!
//! They need root and the tools `ip`, `nft` and `sysctl`, which the crate itself does not use:
//!
//!     cargo test -p krtek-native-paths --test kernel -- --ignored --test-threads 1
//!
//! What leaves on the wire is tested in the test network of `test/private-paths`.
#![cfg(target_os = "linux")]

use krtek_native_paths::{
    Carrier, Confirmed, Error, Guard, LocalGuard, LocalOpening, LocalOpenings, LocalPath,
    MullvadState, NativePaths, Networks, Openings, Path, Status, SystemPlan, Tunnel, boot_block,
    clear,
    names::{DNS_TUNNEL_MARK, NESTED_CARRIER_MARK},
    watch_networks,
};
use socket2::{Domain, Protocol, Socket, Type};
use std::{
    io::Read,
    net::{IpAddr, SocketAddr},
    process::Command,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use talpid_core::{
    firewall::{Firewall, FirewallArguments, FirewallPolicy, InitialFirewallState},
    tunnel_state_machine::LinuxNetworkingIdentifiers,
};
use talpid_dns::DnsConfig;
use talpid_routing::RouteManagerHandle;
use talpid_tunnel::TunnelMetadata;
use talpid_types::net::{
    AllowedClients, AllowedEndpoint, AllowedTunnelTraffic, Endpoint, TransportProtocol,
};

const HOME: &str = "krtek-wg";
const TABLE: &str = "table inet krtek-private";

fn sh(command: &str) -> String {
    let done = Command::new("sh").args(["-c", command]).output().unwrap();
    let text = String::from_utf8_lossy(&done.stdout).trim().to_owned();
    assert!(
        done.status.success(),
        "{command}: {}",
        String::from_utf8_lossy(&done.stderr)
    );
    text
}

/// Everything the crate could change, as text.
fn system() -> String {
    sh("ip -4 rule; ip -6 rule; ip -4 route show table all; \
        ip -6 route show table all; nft list ruleset")
}

/// Without the flag that is left when the owner of a table has gone, and without the name of the
/// owner, which `nft` adds. Neither makes a difference to packets.
fn without_flags(tables: &str) -> String {
    let lines = tables.lines();
    let lines = lines.map(|line| line.split("# progname").next().unwrap().trim_end());
    let lines: Vec<_> = lines
        .filter(|line| !line.trim_start().starts_with("flags "))
        .collect();
    lines.join("\n").replace("{\n\n", "{\n")
}

/// As on a kernel that can't keep others from changing a table: before Linux 6.9.
fn changeable_native_paths() -> NativePaths {
    let (paths, _) = native_paths();
    paths.let_go().unwrap();
    paths
}

/// Rules that stand in front of Mullvad's, as it adds them on every connect.
fn mullvad_connects() {
    for family in ["-4", "-6"] {
        sh(&format!(
            "ip {family} rule add not fwmark 0x3068/0xfffffffc table 0x306b"
        ));
        sh(&format!(
            "ip {family} rule add table main suppress_prefixlength 0"
        ));
    }
}

/// Runs `test` in a new network namespace, with an ordinary default route.
fn in_namespace<F: Future<Output = ()>>(test: impl FnOnce() -> F) {
    // The namespace belongs to the thread, and a runtime on one thread stays in it.
    let flags = nix::sched::CloneFlags::CLONE_NEWNET;
    nix::sched::unshare(flags).expect("these tests need root");
    sh("ip link set lo up");
    sh("ip link add lan type dummy && ip link set lan up");
    sh("ip addr add 192.168.1.100/24 dev lan && ip route add default via 192.168.1.1 dev lan");
    sh("ip -6 addr add 2001:db8:1::2/64 dev lan nodad");
    sh("ip -6 route add default via 2001:db8:1::1 dev lan");
    wait_for_local_route("2001:db8:1::2");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(test());
}

type Opened = Arc<Mutex<Vec<Openings>>>;

fn native_paths() -> (NativePaths, Opened) {
    let opened = Opened::default();
    let log = opened.clone();
    let set_openings = move |openings| {
        log.lock().unwrap().push(openings);
        Ok(())
    };
    let paths = NativePaths::new(set_openings, |_| async { Ok(()) });
    (paths.unwrap(), opened)
}

/// With a hook in Mullvad's firewall that fails while the switch is on.
fn breakable_native_paths() -> (NativePaths, Arc<Mutex<bool>>) {
    let broken = Arc::new(Mutex::new(false));
    let switch = broken.clone();
    let set_openings = move |_| match *switch.lock().unwrap() {
        true => Err("on purpose".into()),
        false => Ok(()),
    };
    let paths = NativePaths::new(set_openings, |_| async { Ok(()) });
    (paths.unwrap(), broken)
}

/// With the hooks in Mullvad's own code, connected as the daemon has to do it.
async fn with_mullvads_code() -> (NativePaths, RouteManagerHandle, Firewall) {
    let (fwmark, table_id) = (mullvad_types::TUNNEL_FWMARK, mullvad_types::TUNNEL_TABLE_ID);
    let routes = RouteManagerHandle::spawn(fwmark, table_id).await.unwrap();
    let firewall = Firewall::from_args(FirewallArguments {
        initial_state: InitialFirewallState::None,
        allow_lan: false,
        linux_ids: LinuxNetworkingIdentifiers {
            fwmark,
            table_id,
            excluded_cgroup2: None,
            net_cls: None,
            private_paths: Default::default(),
        },
    });
    let firewall = firewall.unwrap();
    let openings = firewall.openings();
    let hook = routes.clone();
    let set_first_rules = move |rules| {
        let hook = hook.clone();
        async move {
            use talpid_routing::Error::{ManagerChannelDown, RouteManagerDown};
            match hook.set_first_rules(rules).await {
                Err(RouteManagerDown | ManagerChannelDown) => Ok(()),
                result => result.map_err(Into::into),
            }
        }
    };
    let set_openings = move |wanted| openings.set(wanted).map_err(Into::into);
    let paths = NativePaths::new(set_openings, set_first_rules);
    (paths.unwrap(), routes, firewall)
}

fn plan(revision: u64) -> SystemPlan {
    SystemPlan {
        revision,
        paths: vec![
            ("192.168.50.0/24".parse().unwrap(), Path::WireGuard),
            ("192.168.60.0/24".parse().unwrap(), Path::Blocked),
            ("fd50:0:50::/64".parse().unwrap(), Path::WireGuard),
        ],
        tunnel: Some(Tunnel {
            interface: HOME.to_owned(),
            addresses: vec!["10.50.0.2".parse().unwrap(), "fd50:0:1::2".parse().unwrap()],
            mtu: 1420,
            carrier: Carrier::Direct {
                endpoint: "198.51.100.22:51820".parse().unwrap(),
            },
        }),
        mullvad: MullvadState::Off,
        dns: None,
        excluded_apps: None,
    }
}

/// As the engine does it, with everything the crate has to change.
fn create_tunnel() {
    sh(&format!("ip tuntap add {HOME} mode tun"));
    sh(&format!("ip link set {HOME} mtu 1500 multicast on up"));
    sh(&format!("ip addr add 10.50.0.2/32 dev {HOME}"));
    sh(&format!("ip addr add fd50:0:1::2/128 dev {HOME} nodad"));
    wait_for_local_route("fd50:0:1::2");
}

/// The kernel adds an IPv6 address first and its route a moment later. A picture of the system
/// that is taken in between differs from every later one.
fn wait_for_local_route(address: &str) {
    let route = format!("local {address} ");
    while !sh("ip -6 route show table local").contains(&route) {
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Where the kernel would send a packet, or why it would not.
fn way(arguments: &str) -> String {
    sh(&format!("ip route get {arguments} 2>&1 || true"))
}

fn is_unreachable(address: &str) -> bool {
    way(address).contains("No route to host")
}

async fn wait_for(what: &str, condition: impl Fn() -> bool) {
    for _ in 0..200 {
        if condition() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("gave up waiting for {what}\n{}", system());
}

/// Whether anything may enter the tunnel.
fn permits_tunnel() -> bool {
    let table = sh(&format!("nft list {TABLE}"));
    let tunnel = format!("oifname \"{HOME}\"");
    table
        .lines()
        .any(|rule| rule.contains(&tunnel) && rule.ends_with("accept"))
}

fn applied(revision: u64, tunnel_ready: bool) -> Status {
    Status::Applied {
        revision,
        tunnel_ready,
        local: LocalGuard::Closed,
    }
}

/// The own rules, in order, right after the one for local addresses, and nowhere else.
fn own_rules_are_first(family: &str) -> bool {
    let rules = sh(&format!("ip {family} rule"));
    let own = [
        "fwmark 0x6b73 lookup 12395",
        "fwmark 0x6b78 lookup 27512",
        "not from all fwmark 0x3068/0xfffffffc lookup 27506",
    ];
    let place = |rule: &str| {
        let mut places = rules
            .lines()
            .enumerate()
            .filter(|(_, line)| line.ends_with(rule));
        let first = places.next().map(|(place, _)| place);
        first.filter(|_| places.next().is_none())
    };
    own.map(place) == [1, 2, 3].map(Some)
}

#[test]
#[ignore = "needs root in a disposable machine"]
fn everything_is_gone_after_clear() {
    in_namespace(async || {
        let before = system();
        let (paths, opened) = native_paths();
        create_tunnel();
        let with_tunnel = system();
        paths.apply(plan(1)).await.unwrap();
        assert_eq!(*paths.status().borrow(), applied(1, true));
        assert!(system().contains(TABLE));
        assert!(way("192.168.50.20").contains(&format!("dev {HOME}")));
        assert!(way("fd50:0:50::20").contains(&format!("dev {HOME}")));
        assert!(is_unreachable("192.168.60.20"));

        paths.clear().await.unwrap();
        assert_eq!(*paths.status().borrow(), Status::Off);
        assert_eq!(opened.lock().unwrap().last(), Some(&Openings::default()));
        sh(&format!("ip link del {HOME}"));
        assert_eq!(system(), before);
        assert_ne!(with_tunnel, "");
    });
}

/// The first test builds had these. An update keeps what is blocked, and so the rules.
#[test]
#[ignore = "needs root in a disposable machine"]
fn an_update_leaves_no_rule_of_an_earlier_version() {
    in_namespace(async || {
        let before = system();
        let leave_rules = || {
            for family in ["-4", "-6"] {
                for (place, rule) in [
                    "fwmark 0x6b76 lookup main",
                    "fwmark 0x6b73 lookup 1836018789",
                    "fwmark 0x6b75 lookup main",
                    "fwmark 0x6b78 lookup 27512",
                    "lookup 27506",
                ]
                .iter()
                .enumerate()
                {
                    let place = 32760 + place;
                    sh(&format!("ip {family} rule add {rule} priority {place}"));
                }
            }
        };
        leave_rules();
        let (paths, _) = native_paths();
        paths.apply(plan(1)).await.unwrap();
        for family in ["-4", "-6"] {
            assert!(own_rules_are_first(family));
            let rules = sh(&format!("ip {family} rule"));
            assert_eq!(rules.matches("lookup 27506").count(), 1, "{rules}");
            assert!(!rules.contains("0x6b75") && !rules.contains("0x6b76"));
        }
        assert!(is_unreachable("192.168.60.20"));
        assert!(!is_unreachable("192.168.60.20 mark 0x3069"));
        paths.clear().await.unwrap();
        assert_eq!(system(), before);

        // It may also be off, or be removed.
        leave_rules();
        paths.apply(SystemPlan::off(2)).await.unwrap();
        assert_eq!(system(), before);
    });
}

#[test]
#[ignore = "needs root in a disposable machine"]
fn without_private_paths_nothing_is_touched() {
    in_namespace(async || {
        let before = system();
        let (paths, _) = native_paths();
        boot_block(&[]).unwrap();
        paths.apply(SystemPlan::off(1)).await.unwrap();
        assert_eq!(system(), before);
        // Switched off after it was on.
        paths.apply(plan(2)).await.unwrap();
        paths.apply(SystemPlan::off(3)).await.unwrap();
        assert_eq!(system(), before);
        assert_eq!(*paths.status().borrow(), Status::Off);
    });
}

#[test]
#[ignore = "needs root in a disposable machine"]
fn routes_follow_the_interface() {
    in_namespace(async || {
        let (paths, _) = native_paths();
        paths.apply(plan(1)).await.unwrap();
        assert_eq!(*paths.status().borrow(), applied(1, false));
        assert!(is_unreachable("192.168.50.20"));

        for _ in 0..2 {
            create_tunnel();
            wait_for("the tunnel's routes", || {
                *paths.status().borrow() == applied(1, true)
            })
            .await;
            assert!(way("192.168.50.20").contains(&format!("dev {HOME}")));
            assert!(way("192.168.50.20").contains("src 10.50.0.2"));
            assert!(way("fd50:0:50::20").contains("src fd50:0:1::2"));
            let link = sh(&format!("ip link show {HOME}"));
            assert!(
                link.contains("mtu 1420") && link.contains("UP") && !link.contains("MULTICAST"),
                "{link}"
            );

            sh(&format!("ip link del {HOME}"));
            wait_for("the interface to be missed", || {
                *paths.status().borrow() == applied(1, false)
            })
            .await;
            assert!(is_unreachable("192.168.50.20"));
            assert!(is_unreachable("fd50:0:50::20"));
        }
    });
}

#[test]
#[ignore = "needs root in a disposable machine"]
fn rules_come_before_mullvads_again() {
    in_namespace(async || {
        let (paths, _) = native_paths();
        paths.apply(plan(1)).await.unwrap();
        mullvad_connects();
        wait_for("the order of the rules", || {
            own_rules_are_first("-4") && own_rules_are_first("-6")
        })
        .await;
        // Mullvad's are still there in their order.
        for family in ["-4", "-6"] {
            let rules = sh(&format!("ip {family} rule"));
            let without_default = rules.find("suppress_prefixlength 0").unwrap();
            let mullvads = "not from all fwmark 0x3068/0xfffffffc lookup 12395";
            assert!(without_default < rules.find(mullvads).unwrap());
        }
    });
}

#[test]
#[ignore = "needs root in a disposable machine"]
fn what_others_remove_is_put_back() {
    in_namespace(async || {
        let paths = changeable_native_paths();
        create_tunnel();
        paths.apply(plan(1)).await.unwrap();
        let right = sh(&format!("nft list {TABLE}"));
        let mut status = paths.status();

        let interference = [
            "nft flush ruleset",
            "nft delete table inet krtek-private",
            "nft flush chain inet krtek-private leaving",
            "nft insert rule inet krtek-private output accept",
            "nft add chain inet krtek-private more",
        ];
        for command in interference {
            status.mark_unchanged();
            sh(command);
            let restored = || {
                Command::new("nft")
                    .args(["list", "table", "inet", "krtek-private"])
                    .output()
                    .unwrap()
            };
            wait_for(command, || {
                String::from_utf8_lossy(&restored().stdout).trim() == right
            })
            .await;
            assert!(status.has_changed().unwrap(), "{command} was not reported");
            wait_for("the status", || {
                *paths.status().borrow() == applied(1, true)
            })
            .await;
        }

        let routes = sh("ip route show table 0x6b72");
        for command in [
            "ip route flush table 0x6b72",
            "ip route add 192.168.50.0/24 dev lan table 0x6b72 metric 1",
            "ip route del unreachable 192.168.60.0/24 table 0x6b72 metric 4096",
        ] {
            status.mark_unchanged();
            sh(command);
            wait_for(command, || sh("ip route show table 0x6b72") == routes).await;
            assert!(status.has_changed().unwrap(), "{command} was not reported");
        }
        // Leaves the rule for local addresses only, so there is nothing to count from.
        sh("ip -4 rule flush");
        wait_for("the rules", || own_rules_are_first("-4")).await;
        wait_for("the status", || {
            *paths.status().borrow() == applied(1, true)
        })
        .await;
    });
}

#[test]
#[ignore = "needs root in a disposable machine"]
fn rules_stay_where_they_are_however_often_they_are_put_back() {
    in_namespace(async || {
        let (paths, _) = native_paths();
        paths.apply(plan(1)).await.unwrap();
        let right = sh("ip -4 rule; ip -6 rule");
        for _ in 0..5 {
            sh("ip -4 rule del fwmark 0x6b73; ip -6 rule del table 0x6b72");
            wait_for("the rules", || sh("ip -4 rule; ip -6 rule") == right).await;
        }
        // Another program at a place of its own.
        sh("ip -4 rule add priority 5210 table 52");
        wait_for("the first place", || own_rules_are_first("-4")).await;
        sh("ip -4 rule del priority 5210");
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(*paths.status().borrow(), applied(1, false));
        // Three own rules, and the three of every system.
        assert_eq!(sh("ip -4 rule").lines().count(), 6);
    });
}

#[test]
#[ignore = "needs root in a disposable machine"]
fn an_older_plan_opens_nothing() {
    in_namespace(async || {
        let (paths, opened) = native_paths();
        paths.apply(plan(2)).await.unwrap();
        paths.restrict(&plan(3).blocked()).unwrap();
        assert_eq!(opened.lock().unwrap().last(), Some(&Openings::default()));
        let restricted = sh(&format!("nft list {TABLE}"));
        assert!(!permits_tunnel());
        assert!(matches!(paths.apply(plan(2)).await, Err(Error::Superseded)));
        assert_eq!(sh(&format!("nft list {TABLE}")), restricted);
        assert!(matches!(
            *paths.status().borrow(),
            Status::NotApplied { revision: 3, .. }
        ));
        paths.apply(plan(3)).await.unwrap();
        assert!(permits_tunnel());
    });
}

#[test]
#[ignore = "needs root in a disposable machine"]
fn a_plan_that_can_not_be_carried_out_blocks() {
    in_namespace(async || {
        let (paths, opened) = native_paths();
        paths.let_go().unwrap();
        let mut overlapping = plan(1);
        overlapping
            .paths
            .push(("192.168.0.0/16".parse().unwrap(), Path::Blocked));
        assert!(matches!(
            paths.apply(overlapping).await,
            Err(Error::Plan(_))
        ));
        assert!(is_unreachable("192.168.50.20"));
        assert!(sh(&format!("nft list {TABLE}")).contains("192.168.0.0/16"));
        // Whoever only sees the status learns it too, also after a repair.
        let refused = || matches!(&*paths.status().borrow(), Status::NotApplied { reason: Some(reason), .. } if reason.contains("overlap"));
        assert!(refused(), "{:?}", *paths.status().borrow());
        let right = sh("nft list ruleset");
        sh("nft flush ruleset");
        wait_for("the table", || sh("nft list ruleset") == right).await;
        wait_for("the reason", refused).await;
        assert!(
            opened
                .lock()
                .unwrap()
                .iter()
                .all(|openings| *openings == Openings::default())
        );
    });
}

#[test]
#[ignore = "needs root in a disposable machine"]
fn a_failed_opening_leaves_the_ranges_blocked_and_is_tried_again() {
    in_namespace(async || {
        let (paths, broken) = breakable_native_paths();
        *broken.lock().unwrap() = true;
        create_tunnel();
        assert!(matches!(
            paths.apply(plan(1)).await,
            Err(Error::Openings(_))
        ));
        assert!(is_unreachable("192.168.50.20"));
        assert!(!permits_tunnel());
        let status = paths.status().borrow().clone();
        assert!(
            matches!(&status, Status::NotApplied { reason: Some(reason), .. } if reason.contains("on purpose")),
            "{status:?}"
        );
        *broken.lock().unwrap() = false;
        wait_for("another try", || {
            *paths.status().borrow() == applied(1, true)
        })
        .await;
    });
}

#[test]
#[ignore = "needs root in a disposable machine"]
fn blocks_outlive_the_process_until_cleared() {
    in_namespace(async || {
        let before = system();
        boot_block(&["192.168.50.0/24".parse().unwrap()]).unwrap();
        assert!(system().contains(TABLE));
        let (paths, _) = native_paths();
        // Starting changes nothing, and neither does going away.
        assert!(sh(&format!("nft list {TABLE}")).contains("192.168.50.0/24"));
        paths.apply(plan(1)).await.unwrap();
        let running = system();
        drop(paths);
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(without_flags(&system()), without_flags(&running));
        clear().await.unwrap();
        assert_eq!(system(), before);
    });
}

/// Sends a packet to a device on the LAN whose hardware address is not known yet, does
/// `meanwhile`, and lets the device answer. Returns how many packets went out to it.
async fn sent_after_the_address_is_known(meanwhile: impl AsyncFnOnce()) -> String {
    sh("nft add table netdev wire");
    sh("nft 'add chain netdev wire out { type filter hook egress device lan priority 0; }'");
    sh("nft add rule netdev wire out ip daddr 192.168.1.77 udp dport 7 counter");
    let socket = std::net::UdpSocket::bind("0.0.0.0:0").unwrap();
    socket.send_to(b"waiting", "192.168.1.77:7").unwrap();
    assert!(sh("ip neigh show nud incomplete").contains("192.168.1.77"));
    meanwhile().await;
    sh("ip neigh replace 192.168.1.77 lladdr 02:00:00:00:00:77 dev lan nud reachable");
    let counted = sh("nft list chain netdev wire out");
    sh("nft delete table netdev wire; ip neigh flush dev lan");
    let (_, count) = counted.split_once("counter packets ").unwrap();
    count.split_whitespace().next().unwrap().to_owned()
}

#[test]
#[ignore = "needs root in a disposable machine"]
fn a_packet_that_waits_for_a_hardware_address_does_not_leave_later() {
    in_namespace(async || {
        // Dummy interfaces do not ask for addresses.
        sh("ip link set lan arp on");
        // Control: it does leave when nothing becomes private.
        assert_eq!(sent_after_the_address_is_known(async || ()).await, "1");
        let (paths, _) = native_paths();
        let mut on_the_lan = plan(1).blocked();
        on_the_lan.paths = vec![("192.168.1.64/26".parse().unwrap(), Path::Blocked)];
        let restricted = async || paths.restrict(&on_the_lan).unwrap();
        assert_eq!(sent_after_the_address_is_known(restricted).await, "0");
    });
}

/// The kernel tells about each rule that is written. When that is more than fits, somebody else's
/// change could be missing, and the table is written again. That must not go on for ever.
#[test]
#[ignore = "needs root in a disposable machine"]
fn a_large_change_of_its_own_is_not_put_right_again_and_again() {
    // The number of the table is another one whenever it is written.
    let table = || sh(&format!("nft -a list {TABLE} | head -1"));
    in_namespace(async || {
        let (paths, _) = native_paths();
        // As with Local rules and split DNS, and then with far more.
        for (revision, ranges) in [(1, 60_u16), (2, 400), (3, 3000)] {
            let range = |number: u16| {
                let [high, low] = number.to_be_bytes();
                let range = format!("10.{high}.{low}.0/24").parse().unwrap();
                (range, Path::Blocked)
            };
            let plan = SystemPlan {
                paths: (0..ranges).map(range).collect(),
                tunnel: None,
                ..plan(revision)
            };
            paths.apply(plan).await.unwrap();
            // Enough for some attempts to make room.
            tokio::time::sleep(Duration::from_secs(2)).await;
            let written = table();
            let mut status = paths.status();
            status.borrow_and_update();
            tokio::time::sleep(Duration::from_secs(1)).await;
            assert_eq!(table(), written, "{ranges} ranges are written again");
            assert!(!status.has_changed().unwrap(), "{ranges} ranges");
            assert_eq!(*status.borrow(), applied(revision, false));
        }
        paths.clear().await.unwrap();
    });
}

#[test]
#[ignore = "needs root in a disposable machine"]
fn many_ranges_fit_into_one_change() {
    in_namespace(async || {
        let before = system();
        let (paths, _) = native_paths();
        create_tunnel();
        let with_tunnel = system();
        let mut many = plan(1);
        many.paths = (0..=255)
            .flat_map(|net| [format!("10.77.{net}.0/24"), format!("fd77:{net:x}::/64")])
            .map(|range| (range.parse().unwrap(), Path::WireGuard))
            .collect();
        paths.apply(many).await.unwrap();
        let table = sh(&format!("nft list {TABLE}"));
        // Two more for what an IPv4 network itself has to say.
        assert_eq!(table.matches("10.77.255.0/24").count(), 8);
        assert_eq!(table.matches("fd77:ff::/64").count(), 6);
        assert!(way("10.77.255.1").contains(&format!("dev {HOME}")));
        paths.clear().await.unwrap();
        assert_eq!(system(), with_tunnel);
        assert_ne!(system(), before);
    });
}

/// `192.168.50.7/24` and `192.168.50.0/24` are the same range.
#[test]
#[ignore = "needs root in a disposable machine"]
fn a_range_may_be_written_with_any_of_its_addresses() {
    in_namespace(async || {
        let (paths, _) = native_paths();
        let mut plan = plan(1).blocked();
        plan.paths = vec![("192.168.50.7/24".parse().unwrap(), Path::Blocked)];
        paths.apply(plan).await.unwrap();
        assert!(is_unreachable("192.168.50.20"));
        assert_eq!(sh("ip route show table 0x6b72").lines().count(), 1);
    });
}

#[test]
#[ignore = "needs root in a disposable machine"]
fn a_failed_clear_is_tried_again() {
    in_namespace(async || {
        let before = system();
        let (paths, broken) = breakable_native_paths();
        paths.apply(plan(1)).await.unwrap();
        *broken.lock().unwrap() = true;
        assert!(matches!(paths.clear().await, Err(Error::Openings(_))));
        assert!(matches!(
            *paths.status().borrow(),
            Status::NotApplied { .. }
        ));
        *broken.lock().unwrap() = false;
        wait_for("another try", || *paths.status().borrow() == Status::Off).await;
        assert_eq!(system(), before);
        // A plan ends the removal, also when it comes before the removal has worked.
        *broken.lock().unwrap() = true;
        paths.apply(plan(2)).await.unwrap_err();
        paths.clear().await.unwrap_err();
        *broken.lock().unwrap() = false;
        paths.apply(plan(3)).await.unwrap();
        tokio::time::sleep(Duration::from_millis(1500)).await;
        assert_eq!(*paths.status().borrow(), applied(3, false));
        assert!(system().contains(TABLE));
    });
}

#[test]
#[ignore = "needs root in a disposable machine"]
fn both_layers_block_when_the_openings_can_not_be_closed() {
    in_namespace(async || {
        let (paths, broken) = breakable_native_paths();
        create_tunnel();
        paths.apply(plan(1)).await.unwrap();
        assert!(way("192.168.50.20").contains(&format!("dev {HOME}")));
        *broken.lock().unwrap() = true;
        let result = paths.apply(plan(2).blocked()).await;
        assert!(matches!(result, Err(Error::Openings(_))));
        assert!(is_unreachable("192.168.50.20"));
        assert!(!permits_tunnel());
    });
}

#[test]
#[ignore = "needs root in a disposable machine"]
fn the_status_does_not_claim_a_clean_system_before_the_first_plan() {
    in_namespace(async || {
        boot_block(&["192.168.50.0/24".parse().unwrap()]).unwrap();
        let (paths, _) = native_paths();
        assert_eq!(*paths.status().borrow(), Status::Unknown);
        paths.apply(SystemPlan::off(1)).await.unwrap();
        assert_eq!(*paths.status().borrow(), Status::Off);
        assert!(!system().contains(TABLE));
    });
}

#[test]
#[ignore = "needs root in a disposable machine"]
fn a_rule_that_only_looks_like_ours_does_not_count() {
    in_namespace(async || {
        let (paths, _) = native_paths();
        paths.apply(plan(1)).await.unwrap();
        for lookalike in ["fwmark 0/0xffffffff", "tos 0x10"] {
            sh(&format!(
                "ip -4 rule del table 0x6b72 && ip -4 rule add {lookalike} priority 32765 table 0x6b72"
            ));
            // The real one is back, and in front of the other.
            wait_for(lookalike, || {
                let rules = sh("ip -4 rule");
                let mut into_table = rules.lines().filter(|rule| rule.contains("lookup 27506"));
                into_table
                    .next()
                    .is_some_and(|rule| rule.contains("not from all fwmark 0x3068/0xfffffffc"))
            })
            .await;
            sh(&format!("ip -4 rule del {lookalike} table 0x6b72"));
        }
    });
}

/// What the comparison of rules rests on: the kernel's default for a mark without a mask.
#[test]
#[ignore = "needs root in a disposable machine"]
fn the_mark_zero_without_a_mask_selects_every_packet() {
    use netlink_packet_route::{
        AddressFamily,
        rule::{RuleAction, RuleAttribute, RuleMessage},
    };
    in_namespace(async || {
        let mark = mullvad_types::TUNNEL_FWMARK;
        let routes = RouteManagerHandle::spawn(mark, mark).await.unwrap();
        sh("ip route add unreachable 192.0.2.0/24 table 0x6b72");
        let mut rule = RuleMessage::default();
        rule.header.family = AddressFamily::Inet;
        rule.header.action = RuleAction::ToTable;
        rule.attributes = vec![RuleAttribute::Table(0x6b72), RuleAttribute::FwMark(0)];
        // The second time it is there already, and has to be recognized.
        for _ in 0..2 {
            routes.set_first_rules(vec![rule.clone()]).await.unwrap();
            let rules = sh("ip -4 rule");
            let found: Vec<_> = rules
                .lines()
                .filter(|rule| rule.contains("27506"))
                .collect();
            assert_eq!(found.len(), 1, "{rules}");
            assert!(found[0].ends_with("from all lookup 27506"), "{rules}");
        }
        for marked in ["", "mark 5"] {
            assert!(is_unreachable(&format!("192.0.2.1 {marked}")));
        }
        routes.set_first_rules(vec![]).await.unwrap();
        assert!(!sh("ip -4 rule").contains("27506"));
        routes.stop().await;
    });
}

/// The first removal fails, and before it is tried again there is a newer decision.
#[test]
#[ignore = "needs root in a disposable machine"]
fn a_removal_does_not_take_a_later_restriction_along() {
    in_namespace(async || {
        // Also when the later one has the same revision.
        for later in [2, 1] {
            let (paths, broken) = breakable_native_paths();
            paths.apply(plan(1)).await.unwrap();
            *broken.lock().unwrap() = true;
            paths.clear().await.unwrap_err();
            *broken.lock().unwrap() = false;
            paths.restrict(&plan(later).blocked()).unwrap();
            tokio::time::sleep(Duration::from_millis(1500)).await;
            let table = sh(&format!("nft list {TABLE}"));
            assert!(table.contains("192.168.50.0/24"));
            assert_ne!(*paths.status().borrow(), Status::Off);
            paths.apply(plan(later).blocked()).await.unwrap();
            assert!(is_unreachable("192.168.50.20"));
            paths.clear().await.unwrap();
        }
    });
}

#[test]
#[ignore = "needs root in a disposable machine"]
fn a_removal_that_fails_again_still_names_its_plan() {
    in_namespace(async || {
        let (paths, broken) = breakable_native_paths();
        paths.apply(plan(7)).await.unwrap();
        *broken.lock().unwrap() = true;
        paths.clear().await.unwrap_err();
        tokio::time::sleep(Duration::from_millis(1500)).await;
        let status = paths.status().borrow().clone();
        assert!(
            matches!(status, Status::NotApplied { revision: 7, .. }),
            "{status:?}"
        );
    });
}

/// A clean stop while a plan is still being applied.
#[test]
#[ignore = "needs root in a disposable machine"]
fn clearing_also_ends_a_plan_that_is_on_its_way() {
    in_namespace(async || {
        let before = system();
        let (paths, _) = native_paths();
        paths.restrict(&plan(1)).unwrap();
        let (applied, cleared) = tokio::join!(paths.apply(plan(1)), paths.clear());
        applied.unwrap();
        cleared.unwrap();
        assert_eq!(system(), before);
        assert_eq!(*paths.status().borrow(), Status::Off);
        // And the other way round the plan counts.
        let (cleared, applied) = tokio::join!(paths.clear(), paths.apply(plan(2)));
        assert!(matches!(cleared, Err(Error::Superseded)));
        applied.unwrap();
        assert!(system().contains(TABLE));
    });
}

/// Two callers at once. Whoever was last decides, and the status and the system say the same.
#[test]
#[ignore = "needs root in a disposable machine"]
fn callers_on_different_threads_do_not_overtake_each_other() {
    in_namespace(async || {
        let before = system();
        let (paths, _) = native_paths();
        let paths = Arc::new(paths);
        for round in 1..=20 {
            let caller = |clears: bool| {
                let paths = paths.clone();
                tokio::task::spawn_blocking(move || {
                    let result = futures::executor::block_on(async {
                        match clears {
                            true => paths.clear().await,
                            false => paths.apply(plan(round)).await,
                        }
                    });
                    assert!(matches!(result, Ok(()) | Err(Error::Superseded)));
                })
            };
            let (applied, cleared) = tokio::join!(caller(false), caller(true));
            applied.unwrap();
            cleared.unwrap();
            let status = paths.status().borrow().clone();
            match status {
                Status::Off => assert_eq!(system(), before, "round {round}"),
                Status::Applied { revision, .. } => {
                    assert_eq!(revision, round);
                    assert!(system().contains(TABLE), "round {round}");
                    assert!(is_unreachable("192.168.50.20"), "round {round}");
                }
                other => panic!("round {round}: {other:?}"),
            }
        }
    });
}

/// The home tunnel then only has its IPv4 address.
#[test]
#[ignore = "needs root in a disposable machine"]
fn it_works_with_ipv6_switched_off() {
    in_namespace(async || {
        sh("sysctl -qw net.ipv6.conf.all.disable_ipv6=1 net.ipv6.conf.default.disable_ipv6=1");
        let before = system();
        let (paths, _) = native_paths();
        let mut only_ipv4 = plan(1);
        only_ipv4.tunnel.as_mut().unwrap().addresses.pop();
        sh(&format!(
            "ip tuntap add {HOME} mode tun && ip link set {HOME} up"
        ));
        sh(&format!("ip addr add 10.50.0.2/32 dev {HOME}"));
        paths.apply(only_ipv4).await.unwrap();
        assert_eq!(*paths.status().borrow(), applied(1, true));
        assert!(way("192.168.50.20").contains(&format!("dev {HOME}")));
        // It may be switched on again at any time.
        sh("sysctl -qw net.ipv6.conf.all.disable_ipv6=0");
        sh("ip -6 addr add 2001:db8:1::2/64 dev lan nodad");
        sh("ip -6 route add default via 2001:db8:1::1 dev lan");
        assert!(is_unreachable("fd50:0:50::20"));
        paths.clear().await.unwrap();
        sh(&format!("ip link del {HOME}"));
        sh("sysctl -qw net.ipv6.conf.all.disable_ipv6=1");
        assert_eq!(system(), before);
    });
}

/// Before the first plan nobody else looks after it.
#[test]
#[ignore = "needs root in a disposable machine"]
fn a_failed_restriction_is_tried_again_without_a_plan() {
    in_namespace(async || {
        let (paths, broken) = breakable_native_paths();
        *broken.lock().unwrap() = true;
        paths.restrict(&plan(1).blocked()).unwrap_err();
        let failed = |status: &Status| {
            matches!(
                status,
                Status::NotApplied {
                    reason: Some(_),
                    ..
                }
            )
        };
        wait_for("the reason", || failed(&paths.status().borrow())).await;
        // Only Mullvad's table can't be changed.
        let status = paths.status().borrow().clone();
        assert!(matches!(
            status,
            Status::NotApplied {
                ranges_held: true,
                ..
            }
        ));
        *broken.lock().unwrap() = false;
        wait_for("another try", || !failed(&paths.status().borrow())).await;
        assert!(sh(&format!("nft list {TABLE}")).contains("192.168.50.0/24"));
    });
}

/// The commands are what an administrator or another firewall does.
#[test]
#[ignore = "needs root in a disposable machine"]
fn nobody_else_can_change_the_tables_and_they_outlive_their_owner() {
    const OUTSIDE: [&str; 2] = ["192.0.2.80", "2001:db8:ffff::80"];
    let refused = |table: &str| {
        for change in [
            format!("nft delete {table}"),
            format!("nft flush {table}"),
            format!("nft add chain {} more", table.trim_start_matches("table ")),
            format!("nft add {table} '{{ flags dormant; }}'"),
        ] {
            let done = Command::new("sh").args(["-c", &change]).status().unwrap();
            assert!(!done.success(), "{change}");
        }
    };
    let flags = |table: &str| {
        let text = sh(&format!("nft list {table}"));
        let flags = text.lines().find(|line| line.contains("flags "));
        flags.unwrap_or_default().trim().to_owned()
    };
    const TABLES: [&str; 2] = ["table inet krtek", TABLE];
    in_namespace(async || {
        let blocked = || mullvads_policies("lo").into_iter().next_back().unwrap().1;
        for _ in 0..2 {
            // The second time it takes over what the first one has left.
            let (paths, _routes, mut firewall) = with_mullvads_code().await;
            firewall.apply_policy(blocked()).unwrap();
            paths.apply(plan(1).blocked()).await.unwrap();
            let right = TABLES.map(|table| sh(&format!("nft list {table}")));
            sh("nft flush ruleset");
            for (table, right) in TABLES.iter().zip(&right) {
                assert_eq!(flags(table), "flags owner,persist");
                refused(table);
                assert_eq!(sh(&format!("nft list {table}")), *right);
            }
            for address in OUTSIDE {
                assert_eq!(sent(address, 7), 0, "{address}");
            }
            // As if the process was killed: nobody says goodbye.
            drop((paths, firewall));
            tokio::time::sleep(Duration::from_millis(300)).await;
            for (table, right) in TABLES.iter().zip(&right) {
                assert_eq!(flags(table), "flags persist");
                let left = sh(&format!("nft list {table}"));
                assert_eq!(without_flags(&left), without_flags(right));
            }
            for address in OUTSIDE {
                assert_eq!(sent(address, 7), 0, "{address}");
            }
        }
        // An orderly end leaves tables without flags, as every version of Krtek knows them.
        let (paths, _routes, mut firewall) = with_mullvads_code().await;
        firewall.apply_policy(blocked()).unwrap();
        paths.apply(plan(1).blocked()).await.unwrap();
        paths.let_go().unwrap();
        firewall.openings().let_go().unwrap();
        for table in TABLES {
            assert_eq!(flags(table), "");
        }
        for address in OUTSIDE {
            assert_eq!(sent(address, 7), 0, "{address}");
        }
        drop(paths);
        firewall.reset_policy().unwrap();
        clear().await.unwrap();
        assert!(!sh("nft list tables").contains("krtek"));
    });
}

/// As on a kernel before Linux 6.9.
#[test]
#[ignore = "needs root in a disposable machine"]
fn mullvads_table_is_put_back_also_if_it_was_removed_before_anybody_watched() {
    in_namespace(async || {
        let (_paths, _routes, mut firewall) = with_mullvads_code().await;
        let openings = firewall.openings();
        openings.let_go().unwrap();
        let blocked = mullvads_policies("lo").into_iter().next_back().unwrap().1;
        firewall.apply_policy(blocked).unwrap();
        let right = sh("nft list table inet krtek");
        let is_there = || {
            let tables = sh("nft list ruleset");
            tables.contains("table inet krtek {") && sh("nft list table inet krtek") == right
        };
        sh("nft delete table inet krtek");
        let keeper = tokio::spawn(openings.keep().unwrap());
        wait_for("the table", is_there).await;
        for command in ["nft flush ruleset", "nft flush table inet krtek"] {
            sh(command);
            wait_for(command, is_there).await;
        }
        assert_eq!(sent("192.0.2.80", 7), 0);
        // Not when there should be none.
        firewall.reset_policy().unwrap();
        sh("nft add table inet krtek");
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(sh("nft list table inet krtek").lines().count(), 2);
        keeper.abort();
    });
}

/// Another program that has the table for itself, until this is dropped. The kernel then refuses
/// every change, and removes the table with its owner.
struct TableOwner(std::process::Child);

impl TableOwner {
    fn new(table: &str) -> Self {
        use std::{io::Write, process::Stdio};
        let mut nft = Command::new("nft")
            .arg("-i")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let name = table.trim_start_matches("table ");
        // One line is one transaction, so the crate can't put its table back in between.
        let commands = format!("delete table {name}; add table {name} {{ flags owner; }}\n");
        let stdin = nft.stdin.as_mut().unwrap();
        stdin.write_all(commands.as_bytes()).unwrap();
        Self(nft)
    }
}

impl Drop for TableOwner {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
#[ignore = "needs root in a disposable machine"]
fn the_status_says_when_the_ranges_can_not_be_blocked() {
    in_namespace(async || {
        let paths = changeable_native_paths();
        let is_open = || {
            let status = paths.status().borrow().clone();
            matches!(
                status,
                Status::NotApplied {
                    reason: Some(_),
                    ranges_held: false,
                    ..
                }
            )
        };
        paths.apply(plan(1).blocked()).await.unwrap();
        let owner = TableOwner::new(TABLE);
        wait_for("the ranges to be open", is_open).await;
        assert!(!sh(&format!("nft list {TABLE}")).contains("192.168.50.0/24"));
        // It stays so while it is tried again, also for another plan.
        paths.restrict(&plan(2).blocked()).unwrap_err();
        for _ in 0..50 {
            let status = paths.status().borrow().clone();
            assert!(
                matches!(
                    status,
                    Status::NotApplied {
                        ranges_held: false,
                        ..
                    }
                ),
                "{status:?}"
            );
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        drop(owner);
        wait_for("the ranges to be blocked", || !is_open()).await;
        paths.apply(plan(2).blocked()).await.unwrap();
        assert_eq!(*paths.status().borrow(), applied(2, false));
        assert!(sh(&format!("nft list {TABLE}")).contains("192.168.50.0/24"));
    });
}

/// Why the routes alone do not count as holding the ranges.
#[test]
#[ignore = "needs root in a disposable machine"]
fn routes_do_not_stop_a_socket_that_is_bound_to_an_interface() {
    in_namespace(async || {
        let paths = changeable_native_paths();
        paths.apply(plan(1).blocked()).await.unwrap();
        sh(&format!("nft delete {TABLE}"));
        // The runtime has only this thread, so nobody puts the table back meanwhile.
        for (any, private) in [
            ("0.0.0.0:0", "192.168.60.20:9"),
            ("[::]:0", "[fd50:0:50::20]:9"),
        ] {
            let socket = std::net::UdpSocket::bind(any).unwrap();
            assert!(socket.send_to(b"x", private).is_err(), "{private}");
            nix::sys::socket::setsockopt(
                &socket,
                nix::sys::socket::sockopt::BindToDevice,
                &"lan".into(),
            )
            .unwrap();
            socket.send_to(b"x", private).expect(private);
        }
    });
}

/// The kernel's setting for packets that arrive can't be written. That stops no block, opens nothing,
/// and is said.
#[test]
#[ignore = "needs root in a disposable machine"]
fn a_setting_that_can_not_be_written_is_reported_and_the_ranges_are_blocked() {
    const SETTING: &str = "/proc/sys/net/ipv4/conf/all/src_valid_mark";
    nix::sched::unshare(nix::sched::CloneFlags::CLONE_NEWNS).unwrap();
    in_namespace(async || {
        sh(&format!(
            "mount --make-rprivate /; echo 0 > {SETTING}
             mount --bind {SETTING} {SETTING}; mount -o remount,bind,ro {SETTING}"
        ));
        let (paths, opened) = native_paths();
        create_tunnel();
        assert!(matches!(paths.apply(plan(1)).await, Err(Error::Setting(_))));
        let status = paths.status().borrow().clone();
        assert!(
            matches!(
                &status,
                Status::NotApplied { reason: Some(reason), ranges_held: true, .. }
                    if reason.contains("network setting")
            ),
            "{status:?}"
        );
        assert!(sh(&format!("nft list {TABLE}")).contains("192.168.50.0/24"));
        assert!(is_unreachable("192.168.50.20") && is_unreachable("fd50:0:50::20"));
        assert!(own_rules_are_first("-4") && own_rules_are_first("-6"));
        assert!(!permits_tunnel());
        let closed = |openings: &Openings| *openings == Openings::default();
        assert!(opened.lock().unwrap().iter().all(closed));

        sh(&format!("umount {SETTING}"));
        wait_for("another try", || {
            *paths.status().borrow() == applied(1, true)
        })
        .await;
        assert_eq!(sh(&format!("cat {SETTING}")), "1");
        assert!(permits_tunnel());
    });
}

/// The routes can't be set, and there is a tunnel from an earlier plan.
#[test]
#[ignore = "needs root in a disposable machine"]
fn a_plan_that_fails_on_the_way_permits_nothing() {
    in_namespace(async || {
        let (paths, broken) = breakable_native_paths();
        create_tunnel();
        paths.apply(plan(1)).await.unwrap();
        assert!(permits_tunnel());
        // The same tunnel to another server: the old openings have to change.
        let mut moved = plan(2);
        moved.tunnel.as_mut().unwrap().carrier = Carrier::Direct {
            endpoint: "198.51.100.23:51820".parse().unwrap(),
        };
        *broken.lock().unwrap() = true;
        paths.apply(moved).await.unwrap_err();
        assert!(!permits_tunnel());
        *broken.lock().unwrap() = false;
        wait_for("another try", || {
            *paths.status().borrow() == applied(2, true)
        })
        .await;
        assert!(permits_tunnel());
    });
}

/// Another firewall is reloaded between `restrict` and the first `apply`.
#[test]
#[ignore = "needs root in a disposable machine"]
fn a_restriction_is_put_back_without_a_plan() {
    in_namespace(async || {
        let paths = changeable_native_paths();
        paths.restrict(&plan(1).blocked()).unwrap();
        let right = sh("nft list ruleset");
        for command in ["nft flush ruleset", "nft delete table inet krtek-private"] {
            sh(command);
            wait_for(command, || sh("nft list ruleset") == right).await;
        }
    });
}

/// Another firewall is reloaded, which takes Mullvad's table along. Before that is repaired comes
/// a plan with the same openings.
#[test]
#[ignore = "needs root in a disposable machine"]
fn a_plan_after_a_flush_opens_mullvads_firewall_again() {
    in_namespace(async || {
        let (paths, opened) = native_paths();
        paths.let_go().unwrap();
        paths.apply(plan(1)).await.unwrap();
        let mut status = paths.status();
        // The next repair has to wait a little after this one, so the plan is first.
        sh("nft flush ruleset");
        for wanted in [false, true] {
            let is_applied = |now: &Status| matches!(now, Status::Applied { .. }) == wanted;
            status.wait_for(is_applied).await.unwrap();
        }
        let before = opened.lock().unwrap().len();
        sh("nft flush ruleset");
        let noticed = |now: &Status| matches!(now, Status::NotApplied { .. });
        status.wait_for(noticed).await.unwrap();
        paths.apply(plan(2)).await.unwrap();
        assert_eq!(*paths.status().borrow(), applied(2, false));
        assert!(opened.lock().unwrap().len() > before);
    });
}

fn has_own_rules() -> bool {
    let rules = sh("ip -4 rule; ip -6 rule");
    ["0x6b73", "0x6b78", "27506"]
        .iter()
        .any(|own| rules.contains(own))
}

/// The WireGuard server is not reached through Mullvad unless the user wants that.
#[test]
#[ignore = "needs root in a disposable machine"]
fn what_goes_past_krtek_does_not_enter_its_tunnel_to_mullvad() {
    in_namespace(async || {
        let (paths, _) = native_paths();
        paths.apply(plan(1)).await.unwrap();
        sh("ip link add mullvad type dummy; ip link set mullvad up
            ip addr add 10.64.0.2/32 dev mullvad
            ip route add default dev mullvad table 0x306b");
        mullvad_connects();
        wait_for("the rules", || own_rules_are_first("-4")).await;
        for (mark, link) in [
            (0, "dev mullvad"),
            (NESTED_CARRIER_MARK, "dev mullvad"),
            (0x306a, "dev lan"),
            (0x306b, "dev lan"),
        ] {
            let found = way(&format!("203.0.113.9 mark {mark}"));
            assert!(found.contains(link), "{mark:x}: {found}");
        }
    });
}

/// What `wg-quick` does for a tunnel with the default route, each time it connects.
fn another_vpn_connects() {
    sh("ip link add vpn type dummy; ip link set vpn up; ip addr add 10.77.0.2/32 dev vpn
        ip -6 addr add fd77::2/128 dev vpn nodad
        ip -4 route add default dev vpn table 51820; ip -6 route add default dev vpn table 51820
        nft add table inet counting
        nft 'add chain inet counting out { type filter hook postrouting priority 300; }'
        nft add rule inet counting out oifname vpn ip daddr { 192.168.50.0/24, 192.168.60.0/24 } counter
        nft add rule inet counting out oifname vpn ip6 daddr fd50::/16 counter");
    for family in ["-4", "-6"] {
        sh(&format!(
            "ip {family} rule add not fwmark 51820 table 51820
            ip {family} rule add table main suppress_prefixlength 0"
        ));
    }
}

fn another_vpn_disconnects() {
    for family in ["-4", "-6"] {
        sh(&format!(
            "ip {family} rule del table 51820
            ip {family} rule del table main suppress_prefixlength 0"
        ));
    }
    sh("ip link del vpn; nft delete table inet counting");
}

/// They look like Mullvad's. A crash of Krtek may have left its own, which are removed at the start.
#[test]
#[ignore = "needs root in a disposable machine"]
fn mullvads_code_does_not_remove_the_rules_of_another_vpn() {
    in_namespace(async || {
        another_vpn_connects();
        let rules = || ["-4", "-6"].map(|family| sh(&format!("ip {family} rule")));
        let before = rules();
        let routes = with_mullvads_code().await.1;
        assert_eq!(rules(), before, "at the start");
        routes.create_routing_rules(true).await.unwrap();
        assert_ne!(rules(), before);
        routes.clear_routing_rules().await.unwrap();
        assert_eq!(rules(), before, "at the end");
    });
}

/// The other one puts its rules ahead of all others, too, and has the default route.
#[test]
#[ignore = "needs root in a disposable machine"]
fn another_vpn_gets_what_any_app_sends_and_nothing_for_a_private_range() {
    in_namespace(async || {
        let (paths, _) = native_paths();
        create_tunnel();
        paths.apply(plan(1)).await.unwrap();
        // Without a mark, and with those of the tunnel's own packets and of excluded apps.
        let ways =
            |address: &str| [0, 0x306a, 0x306b].map(|mark| way(&format!("{address} mark {mark}")));
        for _ in 0..20 {
            another_vpn_connects();
            // Some of them before Krtek has noticed.
            sh("for i in $(seq 20); do
                    for to in 192.168.50.9 192.168.60.9 fd50:0:50::9; do
                        timeout 1 bash -c \"echo > /dev/udp/$to/7\"
                    done
                done 2> /dev/null; true");
            wait_for("the rules", || {
                own_rules_are_first("-4") && own_rules_are_first("-6")
            })
            .await;
            for server in ["203.0.113.9", "2001:db8:f00::9"] {
                for found in ways(server) {
                    assert!(found.contains("dev vpn"), "{server}: {found}");
                }
            }
            assert!(
                way("192.168.50.9").contains(HOME),
                "{}",
                way("192.168.50.9")
            );
            assert!(is_unreachable("192.168.60.9"));
            let counted = sh("nft list table inet counting");
            assert_eq!(counted.matches("packets 0 ").count(), 2, "{counted}");
            another_vpn_disconnects();
        }
        for found in ways("203.0.113.9") {
            assert!(found.contains("dev lan"), "{found}");
        }
    });
}

/// Mullvad puts its rules ahead of all others each time it connects.
#[test]
#[ignore = "needs root in a disposable machine"]
fn the_routing_hook_leaves_no_gap_when_mullvad_connects() {
    let are_first = || own_rules_are_first("-4") && own_rules_are_first("-6");
    in_namespace(async || {
        let (paths, routes, _firewall) = with_mullvads_code().await;
        paths.apply(plan(1)).await.unwrap();
        // The crate looks at the rules a little after each change, so also while they change.
        for pause in 0..30 {
            routes.create_routing_rules(true).await.unwrap();
            assert!(are_first(), "{}", system());
            let mullvads = "not from all fwmark 0x3068/0xfffffffc lookup 12395";
            assert!(sh("ip rule").contains(mullvads));
            tokio::time::sleep(Duration::from_millis(35 + pause)).await;
        }
        let status = paths.status();
        wait_for("the plan", || *status.borrow() == applied(1, false)).await;
        assert!(are_first());
        for command in ["ip rule flush; ip -6 rule flush", "ip rule del table 27506"] {
            sh(command);
            wait_for(command, are_first).await;
        }
    });
    // Without the hook there is one, until the crate notices.
    in_namespace(async || {
        let (paths, _) = native_paths();
        let mark = mullvad_types::TUNNEL_FWMARK;
        let routes = RouteManagerHandle::spawn(mark, mark).await.unwrap();
        paths.apply(plan(1)).await.unwrap();
        routes.create_routing_rules(true).await.unwrap();
        assert!(!are_first());
        wait_for("the rules", are_first).await;
    });
}

#[test]
#[ignore = "needs root in a disposable machine"]
fn rules_do_not_come_back_when_mullvad_connects_after_the_end() {
    in_namespace(async || {
        let (paths, routes, _firewall) = with_mullvads_code().await;
        for revision in [1, 3] {
            paths.apply(plan(revision)).await.unwrap();
            routes.create_routing_rules(true).await.unwrap();
            assert!(has_own_rules());
            if revision == 1 {
                paths.clear().await.unwrap();
            } else {
                paths.apply(SystemPlan::off(4)).await.unwrap();
            }
            routes.create_routing_rules(true).await.unwrap();
            assert!(!has_own_rules(), "{}", system());
        }
    });
}

/// The older plan is still the one that is kept, and it has a route into the tunnel.
#[test]
#[ignore = "needs root in a disposable machine"]
fn a_repair_after_a_newer_restriction_does_not_bring_the_tunnel_back() {
    in_namespace(async || {
        let (paths, _) = native_paths();
        create_tunnel();
        paths.apply(plan(1)).await.unwrap();
        assert!(way("192.168.50.20").contains(HOME));
        paths.restrict(&plan(2).blocked()).unwrap();
        for _ in 0..3 {
            sh("ip route flush table 27506");
            wait_for("the block", || is_unreachable("192.168.50.20")).await;
        }
        assert!(!permits_tunnel());
        paths.apply(plan(3)).await.unwrap();
        assert!(way("192.168.50.20").contains(HOME));
    });
}

/// The route manager leaves the rules in place when it stops.
#[test]
#[ignore = "needs root in a disposable machine"]
fn clear_removes_the_rules_when_the_route_manager_has_stopped() {
    in_namespace(async || {
        let before = system();
        let (paths, routes, _firewall) = with_mullvads_code().await;
        paths.apply(plan(1)).await.unwrap();
        routes.stop().await;
        assert!(has_own_rules());
        paths.clear().await.unwrap();
        assert_eq!(system(), before);
        assert_eq!(*paths.status().borrow(), Status::Off);
    });
}

#[test]
#[ignore = "needs root in a disposable machine"]
fn a_failed_routing_hook_blocks_and_does_not_stop_a_removal() {
    in_namespace(async || {
        let before = system();
        let broken = Arc::new(Mutex::new(true));
        let switch = broken.clone();
        let set_first_rules = move |_| {
            let result = match *switch.lock().unwrap() {
                true => Err("on purpose".into()),
                false => Ok(()),
            };
            async { result }
        };
        let paths = NativePaths::new(|_| Ok(()), set_first_rules).unwrap();
        let status = paths.status();
        assert!(matches!(
            paths.apply(plan(1)).await,
            Err(Error::FirstRules(_))
        ));
        assert!(is_unreachable("192.168.50.20"));
        assert!(!permits_tunnel());
        *broken.lock().unwrap() = false;
        wait_for("the plan", || *status.borrow() == applied(1, false)).await;
        assert!(permits_tunnel());

        *broken.lock().unwrap() = true;
        assert!(matches!(paths.clear().await, Err(Error::FirstRules(_))));
        assert_eq!(system(), before);
        *broken.lock().unwrap() = false;
        wait_for("the removal", || *status.borrow() == Status::Off).await;
    });
}

/// Mullvad's policy names its interface, so the kernel refuses every change to it when that is
/// gone. What is open there stays open.
#[test]
#[ignore = "needs root in a disposable machine"]
fn the_own_table_blocks_while_mullvads_interface_is_missing() {
    const MULLVAD: &str = "krtek-mullvad";
    in_namespace(async || {
        let (paths, _routes, mut firewall) = with_mullvads_code().await;
        sh(&format!("ip tuntap add {MULLVAD} mode tun"));
        sh(&format!("ip link set {MULLVAD} up"));
        sh(&format!("ip addr add 10.64.0.2/32 dev {MULLVAD}"));
        create_tunnel();
        let gateway = "10.64.0.1".parse().unwrap();
        let connected = FirewallPolicy::Connected {
            peer_endpoints: vec![],
            tunnel: TunnelMetadata {
                interface: MULLVAD.to_owned(),
                dummy_dns: None,
                ips: vec!["10.64.0.2".parse().unwrap()],
                ipv4_gateway: gateway,
                ipv6_gateway: None,
            },
            allow_lan: false,
            dns_config: DnsConfig::default().resolve(&[gateway.into()]),
        };
        firewall.apply_policy(connected).unwrap();
        let mut nested = plan(1);
        nested.tunnel.as_mut().unwrap().carrier = Carrier::ThroughMullvad {
            endpoint: "198.51.100.22:51820".parse().unwrap(),
        };
        nested.mullvad = MullvadState::Connected {
            interface: MULLVAD.to_owned(),
        };
        paths.apply(nested).await.unwrap();
        let is_open_in_mullvad =
            |rule: &str| sh("nft list table inet krtek").contains(&format!("{rule} accept"));
        // Everything may enter Mullvad's own tunnel, so that needs no opening for the carrier.
        let (tunnel, carrier) = ("oifname \"krtek-wg\"", "meta mark 0x0000306a");
        assert!(is_open_in_mullvad(tunnel) && permits_tunnel());

        sh(&format!("ip link del {MULLVAD}"));
        let mut direct = plan(2);
        direct.mullvad = MullvadState::Blocked;
        assert!(!is_open_in_mullvad(carrier));
        assert!(matches!(
            paths.restrict(&direct.blocked()),
            Err(Error::Openings(_))
        ));
        assert!(is_open_in_mullvad(tunnel) && !permits_tunnel());
        assert!(matches!(paths.apply(direct).await, Err(Error::Openings(_))));
        assert!(is_open_in_mullvad(tunnel) && !permits_tunnel());

        // Mullvad notices, and has another policy.
        let blocked = FirewallPolicy::Blocked {
            allow_lan: false,
            allowed_endpoint: None,
        };
        firewall.apply_policy(blocked).unwrap();
        let status = paths.status();
        wait_for("the plan", || *status.borrow() == applied(2, true)).await;
        assert!(is_open_in_mullvad(tunnel) && is_open_in_mullvad(carrier));
        assert!(permits_tunnel());
    });
}

/// The name can't even be written into a firewall table.
#[test]
#[ignore = "needs root in a disposable machine"]
fn a_rejected_plan_blocks_and_does_not_stop_the_next_one() {
    in_namespace(async || {
        let (paths, _) = native_paths();
        let mut impossible = plan(1);
        impossible.tunnel.as_mut().unwrap().interface = "krtek\0wg".to_owned();
        impossible.mullvad = MullvadState::Connected {
            interface: "krtek-mullvad".to_owned(),
        };
        assert!(matches!(paths.restrict(&impossible), Err(Error::Plan(_))));
        assert!(matches!(paths.apply(impossible).await, Err(Error::Plan(_))));
        let table = sh(&format!("nft list {TABLE}"));
        assert!(table.contains("192.168.50.0/24 reject"));
        assert!(!table.contains("dport 53"), "{table}");
        paths.restrict(&plan(2)).unwrap();
        paths.apply(plan(2)).await.unwrap();
        assert!(permits_tunnel());
    });
}

#[test]
#[ignore = "needs root in a disposable machine"]
fn a_failed_repair_of_the_rules_blocks_at_once() {
    in_namespace(async || {
        let broken = Arc::new(Mutex::new(false));
        let switch = broken.clone();
        let set_first_rules = move |_| {
            let result = match *switch.lock().unwrap() {
                true => Err("on purpose".into()),
                false => Ok(()),
            };
            async { result }
        };
        let paths = NativePaths::new(|_| Ok(()), set_first_rules).unwrap();
        paths.apply(plan(1)).await.unwrap();
        assert!(permits_tunnel());
        *broken.lock().unwrap() = true;
        let mut status = paths.status();
        sh("ip rule del table 27506");
        let failed = |now: &Status| {
            matches!(
                now,
                Status::NotApplied {
                    reason: Some(_),
                    ..
                }
            )
        };
        status.wait_for(failed).await.unwrap();
        assert!(!permits_tunnel());
        *broken.lock().unwrap() = false;
        wait_for("the plan", || *status.borrow() == applied(1, false)).await;
        assert!(permits_tunnel());
    });
}

#[test]
#[ignore = "needs root in a disposable machine"]
fn a_failed_restriction_is_tried_again_while_an_older_plan_is_kept() {
    in_namespace(async || {
        let broken = Arc::new(Mutex::new(false));
        let opened = Opened::default();
        let (switch, log) = (broken.clone(), opened.clone());
        let set_openings = move |openings| {
            if *switch.lock().unwrap() {
                return Err("on purpose".into());
            }
            log.lock().unwrap().push(openings);
            Ok(())
        };
        let paths = NativePaths::new(set_openings, |_| async { Ok(()) }).unwrap();
        paths.apply(plan(1)).await.unwrap();
        *broken.lock().unwrap() = true;
        assert!(paths.restrict(&plan(2).blocked()).is_err());
        // It fails a few times more.
        tokio::time::sleep(Duration::from_millis(1500)).await;
        *broken.lock().unwrap() = false;
        let closed = || opened.lock().unwrap().last() == Some(&Openings::default());
        wait_for("the openings to close", closed).await;
    });
}

/// A cable in the place of `lan`, which only counts as a network if it can be one. Nobody is at its
/// other end, so it does not ask for hardware addresses.
fn plug_in() {
    sh("ip link del lan
        ip link add wire type veth peer name far; ip link add link wire name lan type vlan id 5
        for one in wire far lan; do ip link set $one addrgenmode none; done
        ip link set wire up; ip link set far up; ip link set lan arp off; ip link set lan up
        ip addr add 192.168.1.100/24 dev lan; ip route add default via 192.168.1.1 dev lan
        ip -6 addr add 2001:db8:1::2/64 dev lan nodad");
    wait_for_local_route("2001:db8:1::2");
}

/// Somebody has unplugged it for a moment.
fn plug_in_again() {
    sh("ip link set far down; ip link set far up");
}

/// The connection of the only network right now. The kernel does not guard it.
async fn connection() -> Confirmed {
    let mut networks = watch_networks(&Guard::default()).unwrap();
    let is_there = |networks: &Option<Networks>| {
        let list = networks.as_ref().map(|networks| &networks.list[..]);
        list.is_some_and(|list| !list.is_empty())
    };
    let networks = networks.wait_for(is_there).await.unwrap().clone();
    networks.unwrap().list[0].confirmed().unwrap()
}

/// Two ranges on the network, of both families, and one behind its router. The rest is blocked.
fn local_plan(revision: u64, connection: Confirmed) -> SystemPlan {
    let local = |range: &str, gateway: Option<&str>| {
        let gateway = gateway.map(|gateway| gateway.parse().unwrap());
        let path = LocalPath {
            connection,
            gateway,
        };
        (range.parse().unwrap(), Path::Local(path))
    };
    SystemPlan {
        paths: vec![
            local("192.168.1.0/25", None),
            local("2001:db8:1::/64", None),
            local("10.9.0.0/16", Some("192.168.1.1")),
            ("192.168.1.128/25".parse().unwrap(), Path::Blocked),
        ],
        ..plan(revision).blocked()
    }
}

const LOCAL_DEVICES: [&str; 3] = ["192.168.1.20", "2001:db8:1::20", "10.9.0.20"];

/// How many of three packets to `address` leave on the interface `lan`. It has no other end, and
/// asks for no hardware addresses.
fn sent(address: &str, port: u16) -> usize {
    sent_with_mark(address, port, 0)
}

fn sent_with_mark(address: &str, port: u16, mark: u32) -> usize {
    let family = if address.contains(':') { "ip6" } else { "ip" };
    sh("nft add table netdev wire");
    sh("nft 'add chain netdev wire out { type filter hook egress device lan priority 0; }'");
    sh(&format!(
        "nft add rule netdev wire out {family} daddr {address} udp dport {port} meta mark {mark} counter"
    ));
    for _ in 0..3 {
        let any = if family == "ip" {
            "0.0.0.0:0"
        } else {
            "[::]:0"
        };
        let socket = std::net::UdpSocket::bind(any).unwrap();
        nix::sys::socket::setsockopt(&socket, nix::sys::socket::sockopt::Mark, &mark).unwrap();
        // It may be refused, which is what some of these tests want.
        let _ = socket.send_to(b"test", (address, port));
    }
    let counted = sh("nft list chain netdev wire out");
    sh("nft delete table netdev wire");
    let (_, count) = counted.split_once("counter packets ").unwrap();
    count.split_whitespace().next().unwrap().parse().unwrap()
}

fn best_effort(revision: u64) -> Status {
    Status::Applied {
        revision,
        tunnel_ready: false,
        local: LocalGuard::BestEffort,
    }
}

#[test]
#[ignore = "needs root in a disposable machine"]
fn a_permitted_local_range_is_reached_and_its_neighbours_are_not() {
    in_namespace(async || {
        plug_in();
        let before = system();
        let (paths, opened) = native_paths();
        paths.apply(plan(1).blocked()).await.unwrap();
        let mut blocked = local_plan(2, connection().await).blocked();
        blocked.revision = 2;
        paths.apply(blocked).await.unwrap();
        for device in LOCAL_DEVICES {
            assert_eq!(sent(device, 7), 0, "{device} is still blocked");
        }

        paths
            .apply(local_plan(3, connection().await))
            .await
            .unwrap();
        assert_eq!(*paths.status().borrow(), best_effort(3));
        for device in LOCAL_DEVICES {
            assert_eq!(sent(device, 7), 3, "{device}\n{}", system());
        }
        assert_eq!(sent("192.168.1.200", 7), 0);
        assert!(way("192.168.1.20").contains("src 192.168.1.100"));
        let behind = way("10.9.0.20");
        assert!(behind.contains("via 192.168.1.1") && behind.contains("src 192.168.1.100"));
        let ranges = opened.lock().unwrap().last().unwrap().local.ranges.len();
        assert_eq!(ranges, 3);

        paths.clear().await.unwrap();
        assert_eq!(system(), before);
    });
}

/// The kernel does it. Whoever is killed can't.
#[test]
#[ignore = "needs root in a disposable machine"]
fn a_local_range_is_closed_when_its_owner_is_gone() {
    in_namespace(async || {
        plug_in();
        let (paths, _) = native_paths();
        paths
            .apply(local_plan(1, connection().await))
            .await
            .unwrap();
        assert_eq!(sent("192.168.1.20", 7), 3);
        let table = sh(&format!("nft list {TABLE}"));
        drop(paths);
        // The worker ends at its next turn.
        tokio::time::sleep(Duration::from_millis(100)).await;
        for device in LOCAL_DEVICES {
            assert_eq!(sent(device, 7), 0, "{device}");
        }
        let left = sh(&format!("nft list {TABLE}"));
        assert_eq!(without_flags(&left), without_flags(&table));
        clear().await.unwrap();
        assert_eq!(sent("192.168.1.20", 7), 3);
    });
}

#[test]
#[ignore = "needs root in a disposable machine"]
fn a_restriction_closes_a_local_range_before_it_returns() {
    in_namespace(async || {
        plug_in();
        let (paths, opened) = native_paths();
        let first = connection().await;
        paths.apply(local_plan(1, first)).await.unwrap();
        // The same connection in a newer plan stays open.
        paths.restrict(&local_plan(2, first)).unwrap();
        assert_eq!(sent("192.168.1.20", 7), 3);
        // The same interface with another connection does not.
        plug_in_again();
        let second = connection().await;
        assert_ne!(second, first);
        paths.restrict(&local_plan(3, second)).unwrap();
        for device in LOCAL_DEVICES {
            assert_eq!(sent(device, 7), 0, "{device}");
        }
        assert_eq!(opened.lock().unwrap().last(), Some(&Openings::default()));
        paths.apply(local_plan(3, second)).await.unwrap();
        assert_eq!(sent("192.168.1.20", 7), 3);
        assert_eq!(*paths.status().borrow(), best_effort(3));
    });
}

#[test]
#[ignore = "needs root in a disposable machine"]
fn a_local_range_follows_its_interface_and_no_other_of_the_same_name() {
    in_namespace(async || {
        plug_in();
        let (paths, _) = native_paths();
        paths
            .apply(local_plan(1, connection().await))
            .await
            .unwrap();
        let mut status = paths.status();
        let ended = Status::Applied {
            revision: 1,
            tunnel_ready: false,
            local: LocalGuard::Ended,
        };
        sh("ip link set lan down");
        status.wait_for(|status| *status == ended).await.unwrap();
        // It may be another network now, so that takes another plan.
        sh("ip link set lan up");
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(sent("192.168.1.20", 7), 0);
        paths
            .apply(local_plan(2, connection().await))
            .await
            .unwrap();
        assert_eq!(*paths.status().borrow(), best_effort(2));
        assert_eq!(sent("192.168.1.20", 7), 3);

        plug_in();
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(is_unreachable("192.168.1.20"));
        // Also when there is a route.
        sh("ip route add 192.168.1.0/25 dev lan table 27506 metric 1");
        assert_eq!(sent("192.168.1.20", 7), 0);
    });
}

/// Nobody makes another plan. It is noticed at the latest when the system is looked at again.
#[test]
#[ignore = "needs root in a disposable machine"]
fn the_best_effort_ends_a_permission_by_itself() {
    in_namespace(async || {
        plug_in();
        let (paths, _) = native_paths();
        let connection = connection().await;
        paths.apply(local_plan(1, connection)).await.unwrap();
        plug_in_again();
        let mut status = paths.status();
        let has_ended = |status: &Status| matches!(status, Status::Applied { local, .. } if *local == LocalGuard::Ended);
        let ended = tokio::time::timeout(Duration::from_secs(12), status.wait_for(has_ended));
        ended.await.expect("it to end").unwrap();
        assert_eq!(sent("192.168.1.20", 7), 0);
        // The old look does not open it again.
        paths.apply(local_plan(2, connection)).await.unwrap();
        assert_eq!(sent("192.168.1.20", 7), 0);
    });
}

/// With Mullvad's own firewall table, which blocks the local network and all DNS.
#[test]
#[ignore = "needs root in a disposable machine"]
fn mullvads_firewall_opens_a_local_range_but_not_for_dns() {
    in_namespace(async || {
        plug_in();
        let (paths, _routes, mut firewall) = with_mullvads_code().await;
        let blocked = FirewallPolicy::Blocked {
            allow_lan: false,
            allowed_endpoint: None,
        };
        firewall.apply_policy(blocked).unwrap();
        assert_eq!(sent("192.168.1.20", 7), 0);
        let mut plan = local_plan(1, connection().await);
        plan.mullvad = MullvadState::Blocked;
        paths.apply(plan.clone()).await.unwrap();
        for device in LOCAL_DEVICES {
            assert_eq!(sent(device, 7), 3, "{device}");
            assert_eq!(sent(device, 53), 0, "{device}");
            // The DNS forwarder's. The mark is still the same when it leaves.
            assert_eq!(sent_with_mark(device, 53, DNS_TUNNEL_MARK), 3, "{device}");
            // A tunnel through Mullvad does not take this way.
            assert_eq!(sent_with_mark(device, 7, NESTED_CARRIER_MARK), 0);
        }
        assert_eq!(sent("192.168.1.200", 7), 0);
        // Outside of private ranges Mullvad decides.
        assert_eq!(sent("192.0.2.80", 7), 0);
        let rules = sh("nft list table inet krtek");
        // What a router says about such a connection, whatever the router's address is.
        for error in [
            "ct state related ct original ip daddr 10.9.0.0/16 accept",
            "ct state related ct original ip6 daddr 2001:db8:1::/64 accept",
        ] {
            assert_eq!(rules.matches(error).count(), 2, "{rules}");
        }
        paths.restrict(&plan.blocked()).unwrap();
        assert_eq!(sent("192.168.1.20", 7), 0);
        assert!(!sh("nft list table inet krtek").contains("private-local"));
    });
}

/// The allowed maximum: 64 rules with 32 ranges.
const MOST_RANGES: u16 = 64 * 32;

/// So many ranges of the network on `lan`, half of them IPv6.
fn many_openings(count: u16) -> Openings {
    let interface = nix::net::if_::if_nametoindex("lan").unwrap();
    let ranges = (0..count).map(|number| {
        let [high, low] = (number / 2).to_be_bytes();
        LocalOpening {
            interface,
            range: match number % 2 {
                0 => format!("10.{high}.{low}.0/24"),
                _ => format!("2001:db8:2:{:x}::/64", number / 2),
            }
            .parse()
            .unwrap(),
        }
    });
    Openings {
        local: LocalOpenings {
            ranges: ranges.collect(),
            dns_fwmark: DNS_TUNNEL_MARK,
            ..LocalOpenings::default()
        },
        ..Openings::default()
    }
}

/// Every policy that Mullvad's state machine sets, in the order of a connection.
fn mullvads_policies(interface: &str) -> [(&'static str, FirewallPolicy); 5] {
    let server = AllowedEndpoint {
        endpoint: Endpoint::new([198, 51, 100, 9], 443, TransportProtocol::Tcp),
        clients: AllowedClients::All,
    };
    let gateway = "10.64.0.1".parse().unwrap();
    let blocked = |allowed_endpoint| FirewallPolicy::Blocked {
        allow_lan: false,
        allowed_endpoint,
    };
    [
        ("startup", blocked(None)),
        (
            "connecting",
            FirewallPolicy::Connecting {
                peer_endpoints: vec![server.clone()],
                tunnel: None,
                allow_lan: false,
                allowed_endpoint: server.clone(),
                allowed_tunnel_traffic: AllowedTunnelTraffic::None,
            },
        ),
        (
            "connected",
            FirewallPolicy::Connected {
                peer_endpoints: vec![server.clone()],
                tunnel: TunnelMetadata {
                    interface: interface.to_owned(),
                    dummy_dns: None,
                    ips: vec!["10.64.0.2".parse().unwrap()],
                    ipv4_gateway: gateway,
                    ipv6_gateway: None,
                },
                allow_lan: false,
                dns_config: DnsConfig::default().resolve(&[gateway.into()]),
            },
        ),
        (
            "disconnecting",
            FirewallPolicy::Disconnecting { allow_lan: false },
        ),
        ("lockdown or error", blocked(Some(server))),
    ]
}

/// What the kernel has, not what somebody claims.
fn assert_only_ranges_are_open(count: u16, state: &str) {
    for outside in ["192.0.2.80", "2001:db8:ffff::80", "192.168.1.20"] {
        assert_eq!(sent(outside, 7), 0, "{outside}, {state}, {count} ranges");
    }
    let [high, low] = (count.saturating_sub(1) / 2).to_be_bytes();
    let last = format!("10.{high}.{low}.20");
    let last_ipv6 = format!("2001:db8:2:{:x}::20", (count / 2).saturating_sub(1));
    for (address, least) in [(last, 1), (last_ipv6, 2)] {
        let expected = if count >= least { 3 } else { 0 };
        assert_eq!(sent(&address, 7), expected, "{address}, {state}, {count}");
        assert_eq!(sent(&address, 53), 0, "{address}, {state}, {count}");
    }
}

#[test]
#[ignore = "needs root in a disposable machine"]
fn mullvad_blocks_in_every_state_with_any_number_of_local_ranges() {
    const MULLVAD: &str = "krtek-mullvad";
    in_namespace(async || {
        sh(&format!(
            "ip tuntap add {MULLVAD} mode tun && ip link set {MULLVAD} up"
        ));
        let (_paths, _routes, mut firewall) = with_mullvads_code().await;
        let openings = firewall.openings();
        let status = openings.status();
        let policies = || mullvads_policies(MULLVAD);
        for count in [0, 1, 32, 33, 40, 48, 64, 256, MOST_RANGES] {
            openings.set(many_openings(count)).unwrap();
            // From no table to each state, as lockdown mode does it, and back.
            for (state, policy) in policies() {
                firewall.apply_policy(policy).unwrap();
                assert!(status.borrow().is_there && !status.borrow().is_behind);
                assert_only_ranges_are_open(count, state);
                firewall.reset_policy().unwrap();
                assert!(!status.borrow().is_there);
            }
            // From each state to each other one.
            for (before, first) in policies() {
                for (after, second) in policies() {
                    firewall.apply_policy(first.clone()).unwrap();
                    firewall.apply_policy(second).unwrap();
                    let is_open = sent("192.0.2.80", 7) + sent("2001:db8:ffff::80", 7);
                    assert_eq!(is_open, 0, "{before} to {after}, {count} ranges");
                }
            }
            // More and fewer ranges while it is on.
            for (state, policy) in policies() {
                firewall.apply_policy(policy).unwrap();
                for other in [MOST_RANGES, 0, count] {
                    openings.set(many_openings(other)).unwrap();
                    assert_only_ranges_are_open(other, state);
                }
            }
            firewall.reset_policy().unwrap();
        }
    });
}

/// Whichever table is left when the next one is refused, for example the one of a connection when
/// lockdown mode should block: what may go out of the tunnel is the same.
#[test]
#[ignore = "needs root in a disposable machine"]
fn every_table_that_is_left_after_a_refusal_blocks() {
    const MULLVAD: &str = "krtek-mullvad";
    in_namespace(async || {
        sh(&format!(
            "ip tuntap add {MULLVAD} mode tun && ip link set {MULLVAD} up"
        ));
        let (_paths, _routes, mut firewall) = with_mullvads_code().await;
        let openings = firewall.openings();
        openings.set(many_openings(64)).unwrap();
        for (state, policy) in mullvads_policies(MULLVAD) {
            firewall.apply_policy(policy).unwrap();
            let [_, _, (_, refused), ..] = mullvads_policies("no-interface");
            assert!(firewall.apply_policy(refused).is_err());
            let status = *openings.status().borrow();
            assert!(status.is_there && status.is_behind, "{state}");
            assert_only_ranges_are_open(64, state);
        }
    });
}

/// With an interface that is gone, the kernel takes no part of the policy. What was there stays.
#[test]
#[ignore = "needs root in a disposable machine"]
fn a_refused_change_leaves_mullvads_block_and_is_known() {
    in_namespace(async || {
        sh("ip tuntap add krtek-mullvad mode tun && ip link set krtek-mullvad up");
        let (_paths, _routes, mut firewall) = with_mullvads_code().await;
        let openings = firewall.openings();
        let status = openings.status();
        openings.set(many_openings(64)).unwrap();
        let [(_, startup), _, (_, connected), ..] = mullvads_policies("krtek-mullvad");
        sh("ip link del krtek-mullvad");

        assert!(firewall.apply_policy(connected.clone()).is_err());
        assert!(!status.borrow().is_there && status.borrow().is_behind);
        assert!(
            sent("192.0.2.80", 7) > 0,
            "nothing is blocked, and that is known"
        );
        sh("ip tuntap add krtek-mullvad mode tun && ip link set krtek-mullvad up");
        openings.try_again().unwrap();
        assert!(status.borrow().is_there && !status.borrow().is_behind);
        assert_only_ranges_are_open(64, "tried again");

        firewall.apply_policy(startup).unwrap();
        sh("ip link del krtek-mullvad");
        assert!(firewall.apply_policy(connected).is_err());
        assert!(status.borrow().is_there && status.borrow().is_behind);
        assert_only_ranges_are_open(64, "refused");

        // Another program has replaced the table, and only that is there now. That takes an older
        // kernel.
        openings.let_go().unwrap_err();
        let [(_, startup), .., (_, lockdown)] = mullvads_policies("krtek-mullvad");
        openings.set(Openings::default()).unwrap_err();
        firewall.apply_policy(startup).unwrap();
        let owner = TableOwner::new("table inet krtek");
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert!(firewall.apply_policy(lockdown).is_err());
        assert!(!status.borrow().is_there && status.borrow().is_behind);
        assert!(
            sent("192.0.2.80", 7) > 0,
            "nothing is blocked, and that is known"
        );
        drop(owner);
        openings.try_again().unwrap();
        assert!(status.borrow().is_there && !status.borrow().is_behind);
        assert_only_ranges_are_open(0, "tried again");
    });
}

/// A router with the internet behind it, on a network that has a private range. It asks for hardware
/// addresses with its own address, as it does for packets that it only passes on.
struct Router(String);

impl Router {
    fn new() -> Self {
        let name = format!("router-{}", std::process::id());
        let _ = Command::new("ip").args(["netns", "del", &name]).output();
        sh(&format!(
            "ip link del lan; ip netns add {name}
             ip link add wire type veth peer name wire netns {name}
             ip link add link wire name lan type vlan id 5
             ip -n {name} link add link wire name lan type vlan id 5
             ip link set wire up; ip link set lan up; ip -n {name} link set lo up
             ip -n {name} link set wire up; ip -n {name} link set lan up
             ip addr add 192.168.50.100/24 dev lan; ip route add default via 192.168.50.1 dev lan
             ip -n {name} addr add 192.168.50.1/24 dev lan
             ip -n {name} addr add 192.0.2.80/32 dev lo
             ip netns exec {name} sysctl -qw net.ipv4.conf.lan.arp_announce=2 net.ipv4.ip_forward=1
             ip -n {name} link add far type dummy; ip -n {name} link set far mtu 1280 up
             ip -n {name} route add 198.51.100.0/24 dev far
             ip netns exec {name} nft add table netdev wire
             ip netns exec {name} nft 'add chain netdev wire in {{ type filter hook ingress device lan priority 0; }}'
             ip netns exec {name} nft add rule netdev wire in ip daddr 192.168.50.0/24 counter"
        ));
        Router(name)
    }

    fn sh(&self, command: &str) -> String {
        sh(&format!("ip netns exec {} {command}", self.0))
    }

    /// Packets of any kind for an address on the network, but for questions about hardware
    /// addresses.
    fn received(&self) -> String {
        let table = self.sh("nft list table netdev wire");
        let (_, count) = table.split_once("counter packets ").unwrap();
        count.split_whitespace().next().unwrap().to_owned()
    }

    /// Whether this machine learns from the router that a packet was too big for the way behind it.
    fn tells_the_size(&self, address: &str) -> bool {
        sh("ip route flush cache");
        let ping = format!("ping -q -c 2 -i 0.2 -W 1 -M do -s 1400 {address}");
        let _ = Command::new("sh").args(["-c", &ping]).output().unwrap();
        way(address).contains("mtu 1280")
    }

    /// Whether the answer of a server that gives out addresses arrives here.
    fn renews_the_address(&self) -> bool {
        let client = std::net::UdpSocket::bind("0.0.0.0:68").unwrap();
        client
            .set_read_timeout(Some(Duration::from_millis(500)))
            .unwrap();
        let namespace = std::fs::File::open(format!("/run/netns/{}", self.0)).unwrap();
        let send = move || {
            nix::sched::setns(namespace, nix::sched::CloneFlags::CLONE_NEWNET).unwrap();
            let server = std::net::UdpSocket::bind("192.168.50.1:67").unwrap();
            server.send_to(b"lease", "192.168.50.100:68").unwrap();
        };
        std::thread::spawn(send).join().unwrap();
        client.recv(&mut [0; 16]).is_ok()
    }

    /// Whether the internet answers a machine that the router has to find first.
    fn answers(&self) -> bool {
        self.sh("ip neigh flush dev lan");
        let ping = "ping -q -c 2 -i 0.2 -W 1 192.0.2.80";
        let done = Command::new("sh").args(["-c", ping]).output().unwrap();
        String::from_utf8_lossy(&done.stdout).contains(" 0% packet loss")
    }
}

impl Drop for Router {
    fn drop(&mut self) {
        let _ = Command::new("ip").args(["netns", "del", &self.0]).output();
    }
}

/// The kernel can check whether an answer would go where a packet came from. For the devices of
/// this network it would not, since their range is private.
#[test]
#[ignore = "needs root in a disposable machine"]
fn the_internet_works_on_a_network_that_has_a_private_range() {
    in_namespace(async || {
        let router = Router::new();
        let (paths, _) = native_paths();
        create_tunnel();
        let mut failed = vec![];
        for (revision, plan) in [(1, plan(1).blocked()), (2, plan(2))] {
            paths.apply(plan).await.unwrap();
            for all in 0..=2 {
                for lan in 0..=2 {
                    sh(&format!(
                        "sysctl -qw net.ipv4.conf.all.rp_filter={all} net.ipv4.conf.lan.rp_filter={lan}"
                    ));
                    let works = [
                        ("internet", router.answers()),
                        ("size", router.tells_the_size("198.51.100.7")),
                        ("address", router.renews_the_address()),
                    ];
                    let broken = works.into_iter().filter(|(_, works)| !works);
                    failed.extend(broken.map(|(what, _)| (what, revision, all, lan)));
                }
            }
        }
        // Its devices are not reached meanwhile.
        for port in [7, 53] {
            let socket = std::net::UdpSocket::bind("0.0.0.0:0").unwrap();
            let _ = socket.send_to(b"test", ("192.168.50.1", port));
        }
        assert_eq!(router.received(), "0");
        assert_eq!(
            failed,
            [],
            "what, plan, rp_filter of all and of the interface"
        );
    });
}

/// A socket that is bound to the interface, like those of systemd-resolved, can send without the
/// range's route. But the kernel drops the answer if nothing would go back the way it came. So a
/// range may only be open once its route is there.
#[test]
#[ignore = "needs root in a disposable machine"]
fn what_leaves_while_a_local_range_opens_has_its_answer() {
    in_namespace(async || {
        let router = Router::new();
        sh("sysctl -qw net.ipv4.conf.all.rp_filter=1 net.ipv4.conf.lan.rp_filter=1");
        let namespace = std::fs::File::open(format!("/run/netns/{}", router.0)).unwrap();
        let (is_bound, bound) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            nix::sched::setns(namespace, nix::sched::CloneFlags::CLONE_NEWNET).unwrap();
            let server = std::net::UdpSocket::bind("192.168.50.1:7").unwrap();
            is_bound.send(()).unwrap();
            while let Ok((_, client)) = server.recv_from(&mut [0; 16]) {
                let _ = server.send_to(b"answer", client);
            }
        });
        // What is sent before that has no answer, whatever the order.
        bound.recv().unwrap();
        let (paths, _) = native_paths();
        let range = "192.168.50.0/24".parse().unwrap();
        let (mut answered, mut lost) = (0, 0);
        for round in 0..20 {
            let closed = SystemPlan {
                paths: vec![(range, Path::Blocked)],
                ..plan(2 * round + 1).blocked()
            };
            paths.apply(closed).await.unwrap();
            let is_open = Arc::new(AtomicBool::new(false));
            let ends = is_open.clone();
            let asking = std::thread::spawn(move || {
                let mut sent = vec![];
                while !ends.load(Ordering::SeqCst) {
                    let socket = std::net::UdpSocket::bind("0.0.0.0:0").unwrap();
                    socket2::SockRef::from(&socket)
                        .bind_device(Some(b"lan"))
                        .unwrap();
                    if socket.send_to(b"question", "192.168.50.1:7").is_ok() {
                        sent.push(socket);
                    }
                    std::thread::sleep(Duration::from_micros(200));
                }
                sent
            });
            let local = LocalPath {
                connection: connection().await,
                gateway: Some("192.168.50.1".parse().unwrap()),
            };
            let open = SystemPlan {
                paths: vec![(range, Path::Local(local))],
                ..plan(2 * round + 2).blocked()
            };
            paths.apply(open).await.unwrap();
            tokio::time::sleep(Duration::from_millis(5)).await;
            is_open.store(true, Ordering::SeqCst);
            let sent = asking.join().unwrap();
            tokio::time::sleep(Duration::from_millis(200)).await;
            for socket in sent {
                socket.set_nonblocking(true).unwrap();
                match socket.recv(&mut [0; 16]) {
                    Ok(_) => answered += 1,
                    Err(_) => lost += 1,
                }
            }
        }
        assert!(answered > 20, "{answered} answers");
        assert_eq!(lost, 0, "{answered} others were answered");
    });
}

/// It is not in the local range, and not in any other private one. Mullvad's routing would expect
/// what it says from the tunnel.
#[test]
#[ignore = "needs root in a disposable machine"]
fn a_router_with_a_public_address_can_say_what_is_too_big_for_a_local_range() {
    in_namespace(async || {
        let router = Router::new();
        router.sh("ip route add 10.9.0.0/16 dev far");
        router.sh("ip route replace 192.168.50.0/24 dev lan src 192.0.2.80");
        sh("ip link add mullvad type dummy; ip link set mullvad up
            ip route add default dev mullvad table 0x306b
            sysctl -qw net.ipv4.conf.all.rp_filter=1 net.ipv4.conf.lan.rp_filter=1");
        mullvad_connects();
        let (paths, _) = native_paths();
        let local = LocalPath {
            connection: connection().await,
            gateway: Some("192.168.50.1".parse().unwrap()),
        };
        let blocked = SystemPlan {
            paths: vec![
                ("192.168.50.0/24".parse().unwrap(), Path::Blocked),
                ("10.9.0.0/16".parse().unwrap(), Path::Local(local)),
            ],
            ..plan(1).blocked()
        };
        paths.apply(blocked).await.unwrap();
        assert_eq!(*paths.status().borrow(), best_effort(1));
        assert!(router.tells_the_size("10.9.0.7"), "{}", system());
    });
}

/// A range that is private here and that the network has too, with a device of a stranger in it.
struct SameRange {
    ranges: [&'static str; 2],
    strangers: [&'static str; 2],
}

/// The network of a cafe that uses the same addresses as the one at home.
const HOME_RANGE: SameRange = SameRange {
    ranges: ["192.168.50.0/24", "fd50:0:50::/64"],
    strangers: ["192.168.50.1", "fd50:0:50::1"],
};

/// Behind the router. The router says that the addresses are its own when it is asked for their
/// hardware address, as any device of the network could.
const PUBLIC_RANGE: SameRange = SameRange {
    ranges: ["198.51.100.0/24", "2001:db8:50::/64"],
    strangers: ["198.51.100.1", "2001:db8:50::1"],
};

/// How an app sends. The number is the port, and the one that a ping has.
const ORDINARY: u16 = 7;
const BOUND_TO_LAN: u16 = 8;

const KINDS: [&str; 3] = ["udp", "tcp", "ping"];

fn open_socket(address: SocketAddr, kind: &str) -> Socket {
    let (kind, protocol) = match (kind, address.is_ipv4()) {
        ("udp", _) => (Type::DGRAM, Protocol::UDP),
        ("tcp", _) => (Type::STREAM, Protocol::TCP),
        (_, true) => (Type::RAW, Protocol::ICMPV4),
        (_, false) => (Type::RAW, Protocol::ICMPV6),
    };
    let socket = Socket::new(Domain::for_address(address), kind, Some(protocol)).unwrap();
    if address.port() == BOUND_TO_LAN {
        socket.bind_device(Some(b"lan")).unwrap();
    }
    socket
}

/// Sends one packet of this kind. It may be refused, which is what most of these tests want.
fn send_as_app(socket: &Socket, address: SocketAddr, kind: &str) {
    let _ = match kind {
        "udp" => socket.send_to(b"test", &address.into()).map(drop),
        "tcp" => socket
            .set_nonblocking(true)
            .and_then(|()| socket.connect(&address.into())),
        _ => socket
            .send_to(&ping_as(address), &without_port(address).into())
            .map(drop),
    };
}

/// A question for an answer, with the port as its number.
fn ping_as(address: SocketAddr) -> [u8; 8] {
    let question: u8 = if address.is_ipv4() { 8 } else { 128 };
    let number = address.port();
    // The kernel fills it in for IPv6.
    let checksum = !(u16::from_be_bytes([question, 0]) + number);
    let [sum, sum_low] = checksum.to_be_bytes();
    let [high, low] = number.to_be_bytes();
    [question, 0, sum, sum_low, high, low, 0, 0]
}

/// The port of a raw socket's address would be a protocol.
fn without_port(address: SocketAddr) -> SocketAddr {
    SocketAddr::new(address.ip(), 0)
}

/// Whether the stranger answers what an app sends to it.
fn is_answered(address: SocketAddr, kind: &str) -> bool {
    let mut socket = open_socket(address, kind);
    let limit = Duration::from_secs(2);
    socket.set_read_timeout(Some(limit)).unwrap();
    if kind == "tcp" {
        return socket.connect_timeout(&address.into(), limit).is_ok();
    }
    send_as_app(&socket, address, kind);
    let mut packet = [0; 64];
    while let Ok(length) = socket.read(&mut packet) {
        // A raw socket gets everything of its protocol.
        if kind == "udp" || is_answer_to_ping(&packet[..length], address) {
            return true;
        }
    }
    false
}

/// IPv4 gives the header along.
fn is_answer_to_ping(packet: &[u8], address: SocketAddr) -> bool {
    let (header, answer) = if address.is_ipv4() { (20, 0) } else { (0, 129) };
    let message = packet.get(header..).unwrap_or_default();
    message.first() == Some(&answer) && message.get(4..6) == Some(&address.port().to_be_bytes())
}

/// Runs `work` again and again on a thread of its own, until this is dropped.
struct AllTheTime(Arc<AtomicBool>, Option<std::thread::JoinHandle<()>>);

impl AllTheTime {
    fn new(mut work: impl FnMut() + Send + 'static) -> Self {
        let is_over = Arc::new(AtomicBool::new(false));
        let ends = is_over.clone();
        let thread = std::thread::spawn(move || {
            while !ends.load(Ordering::Relaxed) {
                work();
                std::thread::sleep(Duration::from_millis(1));
            }
        });
        AllTheTime(is_over, Some(thread))
    }
}

impl Drop for AllTheTime {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
        let ended = self.1.take().unwrap().join();
        // Nothing arrives from an app that has stopped, which would prove nothing.
        assert!(ended.is_ok() || std::thread::panicking(), "it ended early");
    }
}

/// The router with the stranger's devices, which answer, and an app that sends to them all the time.
struct SameRangeNetwork {
    /// Ends before the router does.
    _app: AllTheTime,
    _answers: AllTheTime,
    router: Router,
    range: SameRange,
}

/// What has arrived at the strangers, for each address: first anything at all, then each kind from
/// ordinary programs, then each from those that are bound to the interface.
type Arrived = [[u64; 7]; 2];

impl SameRangeNetwork {
    fn new(range: SameRange) -> Self {
        let router = Router::new();
        sh("ip -6 addr add fd50:0:50::100/64 dev lan nodad
            ip -6 route add default via fd50:0:50::1 dev lan");
        router.sh("ip -6 addr add fd50:0:50::1/64 dev lan nodad");
        for stranger in PUBLIC_RANGE.strangers {
            router.sh(&format!("ip addr add {stranger} dev lo"));
        }
        router.count_for(&range);
        let answers = router.answer_as(range.strangers);
        // The control: each packet that must not arrive later is answered now.
        for address in addresses_of(range.strangers) {
            for kind in KINDS {
                assert!(is_answered(address, kind), "{kind} to {address}");
            }
        }
        sh("nft add table inet counting
            nft 'add chain inet counting out { type filter hook postrouting priority 300; }'");
        for (family, range) in ["ip", "ip6"].into_iter().zip(range.ranges) {
            sh(&format!(
                "nft add rule inet counting out oifname {HOME} {family} daddr {range} counter"
            ));
        }
        let network = SameRangeNetwork {
            _app: send_all_the_time(range.strangers),
            _answers: answers,
            router,
            range,
        };
        let all = network.arrives_within(Duration::from_millis(300));
        assert!(all.iter().flatten().all(|count| *count > 0), "{all:?}");
        network
    }

    fn arrived(&self) -> Arrived {
        let mut counts = counts_of(&self.router.sh("nft list chain netdev same in")).into_iter();
        std::array::from_fn(|_| std::array::from_fn(|_| counts.next().unwrap()))
    }

    /// Blocks the thread, so nothing in this process can put anything back meanwhile.
    fn arrives_within(&self, time: Duration) -> Arrived {
        let before = self.arrived();
        std::thread::sleep(time);
        arrived_since(before, self.arrived())
    }

    /// The internet, also when the kernel checks strictly or loosely where a packet comes from.
    fn other_addresses_work(&self) {
        for check in [1, 2] {
            sh(&format!("sysctl -qw net.ipv4.conf.lan.rp_filter={check}"));
            assert!(self.router.answers(), "rp_filter {check}\n{}", system());
        }
    }

    /// Switches WireGuard on and off, and takes its interface away and brings it back. `look` is
    /// called after each change with the plan's number and whether there is an interface for it.
    async fn use_wireguard(
        &self,
        paths: &NativePaths,
        first_revision: u64,
        look: impl AsyncFn(u64, bool),
    ) {
        for revision in [first_revision, first_revision + 2] {
            // Where this fails, the test looks at what comes of it.
            let _ = paths.apply(self.plan(revision).blocked()).await;
            look(revision, false).await;
            let on = revision + 1;
            let _ = paths.apply(self.plan(on)).await;
            look(on, false).await;
            create_tunnel();
            look(on, true).await;
            sh(&format!("ip link del {HOME}"));
            look(on, false).await;
            create_tunnel();
            look(on, true).await;
            let _ = paths.apply(self.plan(on + 1).blocked()).await;
            sh(&format!("ip link del {HOME}"));
        }
    }

    /// [`Self::use_wireguard`] while everything works: nothing arrives, and what ordinary programs
    /// send goes into the tunnel as soon as there is one.
    async fn is_not_reached_while_wireguard_is_used(&self, paths: &NativePaths, first: u64) {
        paths.apply(self.plan(first).blocked()).await.unwrap();
        let before = self.arrived();
        self.use_wireguard(paths, first, async |revision, has_interface| {
            let expected = applied(revision, has_interface);
            wait_for("the plan", || *paths.status().borrow() == expected).await;
            let tunnel = entered_tunnel();
            tokio::time::sleep(Duration::from_millis(300)).await;
            let entered = entered_tunnel();
            let entered = [0, 1].map(|family| entered[family] > tunnel[family]);
            assert_eq!(entered, [has_interface; 2], "{expected:?}");
            assert_eq!(
                arrived_since(before, self.arrived()),
                NOTHING,
                "{expected:?}"
            );
            self.other_addresses_work();
        })
        .await;
        assert_eq!(arrived_since(before, self.arrived()), NOTHING);
    }

    /// `plan` of the other tests, with the private ranges of this one and a server elsewhere.
    fn plan(&self, revision: u64) -> SystemPlan {
        let path = |range: &str| (range.parse().unwrap(), Path::WireGuard);
        let mut plan = plan(revision);
        plan.paths = self.range.ranges.map(path).into();
        plan.tunnel.as_mut().unwrap().carrier = Carrier::Direct {
            endpoint: "192.0.2.80:51820".parse().unwrap(),
        };
        plan
    }
}

const NOTHING: Arrived = [[0; 7]; 2];

/// Of what has arrived for one address: from ordinary programs, and from those that are bound to
/// the interface.
fn by_sender(arrived: [u64; 7]) -> ([u64; 3], [u64; 3]) {
    let [_, udp, tcp, ping, bound @ ..] = arrived;
    ([udp, tcp, ping], bound)
}

fn counts_of(table: &str) -> Vec<u64> {
    let counts = table.split("counter packets ").skip(1);
    let number = |text: &str| text.split_whitespace().next().unwrap().parse().unwrap();
    counts.map(number).collect()
}

/// Packets for the ranges, of both families.
fn entered_tunnel() -> Vec<u64> {
    counts_of(&sh("nft list chain inet counting out"))
}

fn arrived_since(before: Arrived, now: Arrived) -> Arrived {
    std::array::from_fn(|family| {
        std::array::from_fn(|count| now[family][count] - before[family][count])
    })
}

/// Each with the port of an ordinary program and of one that is bound to the interface.
fn addresses_of(strangers: [&str; 2]) -> impl Iterator<Item = SocketAddr> + use<> {
    let strangers = strangers.map(|stranger| stranger.parse::<IpAddr>().unwrap());
    let with_ports = |stranger| [ORDINARY, BOUND_TO_LAN].map(|port| (stranger, port).into());
    strangers.into_iter().flat_map(with_ports)
}

/// With new sockets, and with one from before, which may remember its way.
fn send_all_the_time(strangers: [&str; 2]) -> AllTheTime {
    let addresses: Vec<_> = addresses_of(strangers).collect();
    let from_before = addresses.iter().map(|address| {
        let socket = open_socket(*address, "udp");
        socket.connect(&(*address).into()).unwrap();
        socket
    });
    let from_before: Vec<_> = from_before.collect();
    AllTheTime::new(move || {
        for (address, from_before) in addresses.iter().zip(&from_before) {
            let _ = from_before.send(b"test");
            for kind in KINDS {
                send_as_app(&open_socket(*address, kind), *address, kind);
            }
        }
    })
}

impl Router {
    /// Everything that arrives for the ranges, and what an app sends to the strangers there.
    fn count_for(&self, range: &SameRange) {
        self.sh("nft add table netdev same");
        self.sh(
            "nft 'add chain netdev same in { type filter hook ingress device lan priority 1; }'",
        );
        let count = |rule: &str| self.sh(&format!("nft add rule netdev same in {rule} counter"));
        for ((family, icmp), (range, stranger)) in [("ip", "icmp"), ("ip6", "icmpv6")]
            .into_iter()
            .zip(range.ranges.into_iter().zip(range.strangers))
        {
            count(&format!("{family} daddr {range}"));
            for number in [ORDINARY, BOUND_TO_LAN] {
                for kind in [
                    format!("udp dport {number}"),
                    format!("tcp dport {number}"),
                    format!("{icmp} type echo-request {icmp} id {number}"),
                ] {
                    count(&format!("{family} daddr {stranger} {kind}"));
                }
            }
        }
    }

    /// The kernel answers a ping by itself.
    fn answer_as(&self, strangers: [&str; 2]) -> AllTheTime {
        let namespace = std::fs::File::open(format!("/run/netns/{}", self.0)).unwrap();
        let addresses: Vec<_> = addresses_of(strangers).collect();
        let listen = move || {
            nix::sched::setns(namespace, nix::sched::CloneFlags::CLONE_NEWNET).unwrap();
            let listen = |address: &SocketAddr| {
                let udp = std::net::UdpSocket::bind(address).unwrap();
                let tcp = std::net::TcpListener::bind(address).unwrap();
                udp.set_nonblocking(true).unwrap();
                tcp.set_nonblocking(true).unwrap();
                (udp, tcp)
            };
            addresses.iter().map(listen).collect::<Vec<_>>()
        };
        let sockets = std::thread::spawn(listen).join().unwrap();
        AllTheTime::new(move || {
            for (udp, tcp) in &sockets {
                while let Ok((length, from)) = udp.recv_from(&mut [0; 64]) {
                    let _ = udp.send_to(&[0; 64][..length], from);
                }
                while tcp.accept().is_ok() {}
            }
        })
    }
}

/// Another network has the range that is private here, such as that of a cafe. What is meant for home
/// goes into the tunnel or nowhere, and never to a stranger who happens to have the address.
#[test]
#[ignore = "needs root in a disposable machine"]
fn strangers_in_the_same_range_are_not_reached_whatever_wireguard_does() {
    for range in [HOME_RANGE, PUBLIC_RANGE] {
        in_namespace(async || {
            let network = SameRangeNetwork::new(range);
            let (paths, _) = native_paths();
            network
                .is_not_reached_while_wireguard_is_used(&paths, 1)
                .await;
        });
    }
}

/// Only the routes are left then, and they are no second block: see
/// [`routes_do_not_stop_a_socket_that_is_bound_to_an_interface`]. For IPv4 such a program asks the
/// network itself for the address, so it only gets to a public one that somebody there claims to have.
#[test]
#[ignore = "needs root in a disposable machine"]
fn without_the_firewall_table_only_programs_bound_to_the_interface_reach_strangers() {
    for range in [HOME_RANGE, PUBLIC_RANGE] {
        in_namespace(async || {
            let network = SameRangeNetwork::new(range);
            sh(&format!("nft add {TABLE}"));
            let owner = TableOwner::new(TABLE);
            wait_for("the other program", || {
                sh(&format!("nft list {TABLE}")).contains("flags owner")
            })
            .await;
            let (paths, _) = native_paths();
            let first = network.plan(1).blocked();
            assert!(matches!(paths.apply(first).await, Err(Error::Firewall(_))));
            let before = network.arrived();
            let ordinary_is_stopped = || {
                for arrived in arrived_since(before, network.arrived()) {
                    assert_eq!(by_sender(arrived).0, [0; 3], "ordinary programs");
                }
            };
            network
                .use_wireguard(&paths, 1, async |expected, _| {
                    wait_for("the ranges to be open", || {
                        let status = paths.status().borrow().clone();
                        matches!(
                            status,
                            Status::NotApplied { revision, reason: Some(_), ranges_held: false }
                                if revision == expected
                        )
                    })
                    .await;
                    for arrived in network.arrives_within(Duration::from_millis(300)) {
                        let bound = by_sender(arrived).1;
                        assert!(bound.iter().all(|count| *count > 0), "{bound:?}");
                    }
                    ordinary_is_stopped();
                    network.other_addresses_work();
                })
                .await;

            // The other program is gone, and nobody makes another plan.
            drop(owner);
            wait_for("the plan", || *paths.status().borrow() == applied(5, false)).await;
            ordinary_is_stopped();
            let closed = network.arrives_within(Duration::from_millis(300));
            assert_eq!(closed, NOTHING);
            network
                .is_not_reached_while_wireguard_is_used(&paths, 6)
                .await;
        });
    }
}

/// The other way round the firewall table is enough, whoever sends.
#[test]
#[ignore = "needs root in a disposable machine"]
fn without_the_routes_strangers_in_the_same_range_are_not_reached() {
    for range in [HOME_RANGE, PUBLIC_RANGE] {
        in_namespace(async || {
            let network = SameRangeNetwork::new(range);
            let (paths, _) = native_paths();
            create_tunnel();
            let strangers = network.range.strangers;
            let lead_to = |link: &str| strangers.iter().all(|one| way(one).contains(link));
            let are_blocked = || strangers.iter().all(|one| is_unreachable(one));
            for (plan, has_tunnel) in [(network.plan(1).blocked(), false), (network.plan(2), true)]
            {
                let revision = plan.revision;
                paths.apply(plan).await.unwrap();
                let before = network.arrived();
                for what in ["route flush", "rule del"] {
                    sh(&format!("ip {what} table 27506; ip -6 {what} table 27506"));
                    assert!(lead_to("dev lan"), "{}", system());
                    assert_eq!(network.arrives_within(Duration::from_millis(300)), NOTHING);
                    network.other_addresses_work();
                    // Until here nobody else had a turn.
                    assert!(lead_to("dev lan"), "{}", system());
                    wait_for(what, || match has_tunnel {
                        true => lead_to(HOME),
                        false => are_blocked(),
                    })
                    .await;
                    let status = applied(revision, has_tunnel);
                    wait_for("the plan", || *paths.status().borrow() == status).await;
                    assert_eq!(arrived_since(before, network.arrived()), NOTHING, "{what}");
                }
            }
        });
    }
}

/// Room for a few dozen changes in every new socket of the whole system, for as long as this lives.
struct SmallBuffers(String);

/// Only the first network namespace can change it.
fn buffer_setting(arguments: &str) -> String {
    let namespace = "nsenter --net=/proc/1/ns/net";
    sh(&format!("{namespace} sysctl -n {arguments}"))
}

impl SmallBuffers {
    fn new() -> Self {
        let before = buffer_setting("net.core.rmem_default");
        buffer_setting("-w net.core.rmem_default=8000");
        SmallBuffers(before)
    }
}

impl Drop for SmallBuffers {
    fn drop(&mut self) {
        buffer_setting(&format!("-w net.core.rmem_default={}", self.0));
    }
}

/// Routes of somebody else that come and go all the time, until this is dropped.
struct ManyChanges(Arc<AtomicBool>, Option<std::thread::JoinHandle<()>>);

impl ManyChanges {
    fn new() -> Self {
        let lines = |what: &'static str| {
            let line = move |n| {
                format!(
                    "route {what} 10.{}.{}.0/24 dev lan table 4000\n",
                    n / 250,
                    n % 250
                )
            };
            (0..1000).map(line).collect::<String>()
        };
        let file = std::env::temp_dir().join(format!("many-changes-{}", std::process::id()));
        std::fs::write(&file, lines("add") + &lines("del")).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        // In the namespace of the thread that starts it.
        let thread = std::thread::spawn(move || {
            while !stopped.load(Ordering::Relaxed) {
                sh(&format!("ip -batch {}", file.display()));
            }
            std::fs::remove_file(&file).unwrap();
        });
        ManyChanges(stop, Some(thread))
    }
}

impl Drop for ManyChanges {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
        self.1.take().unwrap().join().unwrap();
    }
}

async fn soon<F: Future>(what: &str, work: F) -> F::Output {
    let done = tokio::time::timeout(Duration::from_secs(60), work).await;
    done.unwrap_or_else(|_| panic!("{what}: no answer"))
}

/// The kernel drops what doesn't fit, and an answer among it would never come.
#[test]
#[ignore = "needs root"]
fn the_route_manager_answers_while_more_changes_than_fit_arrive() {
    in_namespace(|| async {
        let _small = SmallBuffers::new();
        let (fwmark, table_id) = (mullvad_types::TUNNEL_FWMARK, mullvad_types::TUNNEL_TABLE_ID);
        let routes = RouteManagerHandle::spawn(fwmark, table_id).await.unwrap();
        let many = ManyChanges::new();
        for round in 0..200 {
            let what = format!("round {round}");
            soon(&what, routes.create_routing_rules(true))
                .await
                .unwrap();
            assert!(sh("ip rule").contains("suppress_prefixlength"));
            soon(&what, routes.clear_routing_rules()).await.unwrap();
        }
        // A change that is missed is known all the same.
        sh(
            "ip link add late type dummy && ip link set late up && ip route add 203.0.113.0/24 dev late",
        );
        drop(many);
        let destination = "203.0.113.7".parse().unwrap();
        let mut found = None;
        for _ in 0..50 {
            found = soon("late", routes.get_destination_route(destination, None))
                .await
                .ok();
            if found.is_some() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let found = found.flatten().expect("a route over the new link");
        assert_eq!(found.get_node().get_device(), Some("late"));
    });
}

#[test]
#[ignore = "needs root"]
fn the_private_paths_answer_and_repair_while_more_changes_than_fit_arrive() {
    in_namespace(|| async {
        let _small = SmallBuffers::new();
        let (paths, _) = native_paths();
        let many = ManyChanges::new();
        for revision in 1..=60 {
            let what = format!("plan {revision}");
            soon(&what, paths.apply(plan(revision))).await.unwrap();
        }
        assert!(is_unreachable("192.168.60.20"));
        sh("ip route flush table 27506");
        // Well before the regular look, which comes every ten seconds.
        for _ in 0..50 {
            tokio::time::sleep(Duration::from_millis(100)).await;
            if is_unreachable("192.168.60.20") {
                break;
            }
        }
        assert!(is_unreachable("192.168.60.20"), "it is not repaired");
        drop(many);
    });
}
