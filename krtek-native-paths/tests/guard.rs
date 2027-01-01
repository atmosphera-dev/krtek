//! The guard inside a real kernel, on cables in network namespaces of their own. Needs root, the
//! tools `ip` and `nft`, and Linux 6.6 with type information:
//!
//!     cargo test -p krtek-native-paths --test guard -- --ignored --test-threads 1
//!
//! Wi-Fi needs simulated radios. That is tested in the test network of `test/private-paths`.
#![cfg(target_os = "linux")]

use krtek_native_paths::{
    Confirmed, DnsRedirect, HomeServer, LocalGuard, LocalPath, MullvadState, NativePaths, Networks,
    Openings, Path, Status, SystemPlan, names::DNS_LISTED_MARK, watch_networks,
};
use nix::sys::socket::{setsockopt, sockopt};
use std::{
    ffi::OsString,
    net::UdpSocket,
    os::fd::AsRawFd,
    process::Command,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};
use tokio::sync::watch::Receiver;

const DEVICES: [&str; 2] = ["192.168.7.20", "fd07::20"];

fn sh(command: &str) -> String {
    let done = Command::new("sh").args(["-c", command]).output().unwrap();
    let errors = String::from_utf8_lossy(&done.stderr);
    assert!(done.status.success(), "{command}: {errors}");
    String::from_utf8_lossy(&done.stdout).trim().to_owned()
}

/// The other end of the cable, with two devices that answer.
struct Lan(String);

impl Lan {
    /// `lan` is this machine's end. A virtual LAN counts as a cable.
    fn new() -> Self {
        let name = format!("guard-{}", std::process::id());
        let _ = Command::new("ip").args(["netns", "del", &name]).output();
        sh(&format!(
            "ip netns add {name}
             ip link add wire type veth peer name wire netns {name}
             ip link add link wire name lan type vlan id 5
             ip -n {name} link add link wire name lan type vlan id 5
             ip netns exec {name} sysctl -qw net.ipv6.conf.all.keep_addr_on_down=1
             ip link set wire up; ip link set lan up
             ip -n {name} link set wire up; ip -n {name} link set lan up
             ip addr add 192.168.7.100/24 dev lan; ip addr add fd07::100/64 dev lan nodad
             ip -n {name} addr add 192.168.7.20/24 dev lan
             ip -n {name} addr add fd07::20/64 dev lan nodad"
        ));
        let lan = Lan(name);
        lan.sh("nft add table netdev wire");
        lan.sh(
            "nft 'add chain netdev wire in { type filter hook ingress device lan priority 0; }'",
        );
        for device in DEVICES {
            let family = if device.contains(':') { "ip6" } else { "ip" };
            lan.sh(&format!(
                "nft add rule netdev wire in {family} daddr {device} udp dport 7 counter"
            ));
        }
        lan
    }

    fn sh(&self, command: &str) -> String {
        sh(&format!("ip netns exec {} {command}", self.0))
    }

    /// Packets for the devices that have arrived here.
    fn received(&self) -> [u32; 2] {
        let table = self.sh("nft list table netdev wire");
        let mut counts = table.split("counter packets ").skip(1);
        let mut next = || {
            let count = counts.next().unwrap();
            count.split_whitespace().next().unwrap().parse().unwrap()
        };
        [next(), next()]
    }

    /// Too short for anybody to notice who is not the kernel.
    fn unplug_for_a_moment(&self) {
        sh(&format!(
            "ip -n {0} link set wire down; ip -n {0} link set wire up",
            self.0
        ));
        // Until the link has its carrier back. Nobody else has run meanwhile.
        while !sh("ip link show lan").contains("LOWER_UP") {
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

impl Drop for Lan {
    fn drop(&mut self) {
        let _ = Command::new("ip").args(["netns", "del", &self.0]).output();
    }
}

/// How many of three packets to each device arrive. Blocks the thread, so nothing in this process
/// can react to anything meanwhile.
fn arriving(lan: &Lan) -> [u32; 2] {
    let before = lan.received();
    for _ in 0..3 {
        for (device, any) in DEVICES.into_iter().zip(["0.0.0.0:0", "[::]:0"]) {
            // It may be refused, which is what some of these tests want.
            let _ = UdpSocket::bind(any).unwrap().send_to(b"test", (device, 7));
        }
        // Longer than it takes to ask for a hardware address.
        std::thread::sleep(Duration::from_millis(100));
    }
    let after = lan.received();
    [after[0] - before[0], after[1] - before[1]]
}

fn in_namespace<F: Future<Output = ()>>(test: impl FnOnce(Lan, NativePaths) -> F) {
    // The namespace belongs to the thread, and so to the threads that it starts.
    nix::sched::unshare(nix::sched::CloneFlags::CLONE_NEWNET).expect("these tests need root");
    sh("ip link set lo up");
    with_native_paths(|_| (), async |paths| test(Lan::new(), paths).await);
}

fn with_native_paths<F: Future<Output = ()>>(
    set_openings: impl Fn(Openings) + Send + Sync + 'static,
    test: impl FnOnce(NativePaths) -> F,
) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let set_openings = move |openings| {
            set_openings(openings);
            Ok(())
        };
        let paths = NativePaths::new(set_openings, |_| async { Ok(()) }).unwrap();
        paths.guard().set_needed(true);
        test(paths).await;
    });
}

/// The cable's connection that is not `last` any more, once the kernel can count. Nothing is opened
/// before that.
async fn confirmed(
    networks: &mut Receiver<Option<Networks>>,
    last: Option<Confirmed>,
) -> Confirmed {
    wait_for_connection(networks, last, true).await
}

/// The same while nobody needs the guard.
async fn confirmed_without_guard(
    networks: &mut Receiver<Option<Networks>>,
    last: Option<Confirmed>,
) -> Confirmed {
    wait_for_connection(networks, last, false).await
}

async fn wait_for_connection(
    networks: &mut Receiver<Option<Networks>>,
    last: Option<Confirmed>,
    with_counts: bool,
) -> Confirmed {
    let connection = |networks: &Option<Networks>| {
        let network = networks.as_ref()?.list.first()?;
        // Until IPv6 is ready too.
        let is_complete = network.addresses.iter().any(|one| one.is_ipv6());
        network.confirmed().filter(|_| is_complete)
    };
    let is_new = |networks: &Option<Networks>| {
        let connection = connection(networks);
        let is_ready = networks.as_ref().is_some_and(|all| all.with_counts) == with_counts;
        is_ready && connection.is_some() && connection != last
    };
    let found = networks.wait_for(is_new);
    let found = tokio::time::timeout(Duration::from_secs(5), found).await;
    connection(&found.expect("a connection").unwrap()).unwrap()
}

fn plan(revision: u64, connection: Option<Confirmed>) -> SystemPlan {
    let path = connection.map_or(Path::Blocked, |connection| {
        Path::Local(LocalPath {
            connection,
            gateway: None,
        })
    });
    let ranges = ["192.168.7.0/24", "fd07::/64"];
    SystemPlan {
        revision,
        paths: ranges.map(|range| (range.parse().unwrap(), path)).into(),
        tunnel: None,
        mullvad: MullvadState::Off,
        dns: None,
        excluded_apps: None,
    }
}

fn applied(revision: u64, local: LocalGuard) -> Status {
    Status::Applied {
        revision,
        tunnel_ready: false,
        local,
    }
}

#[test]
#[ignore = "needs root in a disposable machine"]
fn the_kernel_closes_a_network_that_was_changed_in_a_moment() {
    in_namespace(async |lan, paths| {
        let mut networks = watch_networks(&paths.guard()).unwrap();
        let first = confirmed(&mut networks, None).await;
        assert!(first.count.is_some());
        paths.apply(plan(1, Some(first))).await.unwrap();
        assert_eq!(*paths.status().borrow(), applied(1, LocalGuard::Kernel));
        assert_eq!(arriving(&lan), [3, 3]);
        assert_eq!(paths.guard().dropped(first.interface), Some(0));

        lan.unplug_for_a_moment();
        assert_eq!(arriving(&lan), [0, 0]);
        // The firewall still permits them, so it was not the one.
        assert!(sh("nft list tables").contains("krtek-private-local"));
        assert!(paths.guard().dropped(first.interface).unwrap() > 0);

        // Krtek notices too, and closes the rest.
        let mut status = paths.status();
        let ended = applied(1, LocalGuard::Ended);
        status.wait_for(|status| *status == ended).await.unwrap();
        assert!(!sh("nft list tables").contains("krtek-private-local"));

        // The next look finds another connection.
        let second = confirmed(&mut networks, Some(first)).await;
        assert_ne!(second.count, first.count);
        paths.apply(plan(2, Some(second))).await.unwrap();
        assert_eq!(*paths.status().borrow(), applied(2, LocalGuard::Kernel));
        assert_eq!(arriving(&lan), [3, 3]);
    });
}

/// The ranges stay blocked, as if this was no home.
#[test]
#[ignore = "needs root in a disposable machine"]
fn only_questions_for_listed_names_reach_a_server_at_home_and_only_until_the_network_changes() {
    in_namespace(async |lan, paths| {
        lan.sh("nft flush chain netdev wire in");
        for device in DEVICES {
            let family = if device.contains(':') { "ip6" } else { "ip" };
            lan.sh(&format!(
                "nft add rule netdev wire in {family} daddr {device} udp dport '{{ 7, 53 }}' counter"
            ));
        }
        let arriving = |mark: u32, port: u16| {
            let before = lan.received();
            for _ in 0..3 {
                for (device, any) in DEVICES.into_iter().zip(["0.0.0.0:0", "[::]:0"]) {
                    let socket = UdpSocket::bind(any).unwrap();
                    setsockopt(&socket, sockopt::Mark, &mark).unwrap();
                    // As the forwarder does.
                    setsockopt(&socket, sockopt::BindToDevice, &OsString::from("lan")).unwrap();
                    let _ = socket.send_to(b"test", (device, port));
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            let after = lan.received();
            [after[0] - before[0], after[1] - before[1]]
        };
        let mut networks = watch_networks(&paths.guard()).unwrap();
        let connection = confirmed(&mut networks, None).await;
        let server = |device: &str| HomeServer {
            address: device.parse().unwrap(),
            local: LocalPath {
                connection,
                gateway: None,
            },
        };
        let mut at_home = plan(1, None);
        at_home.dns = Some(DnsRedirect {
            home_servers: DEVICES.map(server).into(),
            ..DnsRedirect::default()
        });
        paths.apply(at_home).await.unwrap();
        assert_eq!(*paths.status().borrow(), applied(1, LocalGuard::Kernel));
        assert_eq!(arriving(DNS_LISTED_MARK, 53), [3, 3]);
        assert_eq!(arriving(DNS_LISTED_MARK, 7), [0, 0]);
        assert_eq!(arriving(0, 53), [0, 0]);

        lan.unplug_for_a_moment();
        assert_eq!(arriving(DNS_LISTED_MARK, 53), [0, 0]);
        // Nobody else has closed it yet.
        assert!(paths.guard().dropped(connection.interface).unwrap() > 0);

        let mut status = paths.status();
        let ended = applied(1, LocalGuard::Ended);
        status.wait_for(|status| *status == ended).await.unwrap();
        paths.apply(plan(2, None)).await.unwrap();
        assert_eq!(arriving(DNS_LISTED_MARK, 53), [0, 0]);
    });
}

/// Between looking at the network and opening it, or later.
#[test]
#[ignore = "needs root in a disposable machine"]
fn an_outdated_look_opens_nothing() {
    in_namespace(async |lan, paths| {
        let mut networks = watch_networks(&paths.guard()).unwrap();
        let first = confirmed(&mut networks, None).await;
        lan.unplug_for_a_moment();
        paths.apply(plan(1, Some(first))).await.unwrap();
        assert_eq!(*paths.status().borrow(), applied(1, LocalGuard::Ended));
        assert_eq!(arriving(&lan), [0, 0]);
        // Not even for a moment.
        assert_eq!(paths.guard().dropped(first.interface), Some(0));
    });
}

/// The kernel then has the address and does not ask for it for some seconds, in which the device
/// would be blocked.
#[test]
#[ignore = "needs root in a disposable machine"]
fn a_device_that_asks_first_is_known_at_once() {
    in_namespace(async |lan, paths| {
        let mut networks = watch_networks(&paths.guard()).unwrap();
        let connection = confirmed(&mut networks, None).await;
        paths.apply(plan(1, Some(connection))).await.unwrap();
        assert!(!sh("ip neigh show dev lan").contains("192.168.7.20"));
        lan.sh("sh -c 'ip neigh flush dev lan; ping -c 1 -W 1 192.168.7.100 || true'");
        let known = sh("ip neigh show 192.168.7.20 dev lan");
        let has_asked = known.contains("REACHABLE");
        assert!(known.contains("lladdr") && !has_asked, "{known}");
        assert_eq!(arriving(&lan)[0], 3);
        assert_eq!(paths.guard().dropped(connection.interface), Some(0));
    });
}

/// An address from another network. Here somebody else tells the kernel, as if it was still known.
#[test]
#[ignore = "needs root in a disposable machine"]
fn only_devices_of_this_connection_are_reached() {
    in_namespace(async |lan, paths| {
        let mut networks = watch_networks(&paths.guard()).unwrap();
        let hardware = lan.sh("ip link show lan");
        let (_, address) = hardware.split_once("link/ether ").unwrap();
        let address = address.split_whitespace().next().unwrap().to_owned();
        let known = |state: &str| {
            for device in DEVICES {
                sh(&format!(
                    "ip neigh replace {device} lladdr {address} dev lan nud {state}"
                ));
            }
        };
        let first = confirmed(&mut networks, None).await;
        paths.apply(plan(1, Some(first))).await.unwrap();
        known("reachable");
        assert_eq!(arriving(&lan), [0, 0]);
        // A new connection asks for all of them again.
        lan.unplug_for_a_moment();
        let second = confirmed(&mut networks, Some(first)).await;
        known("reachable");
        paths.apply(plan(2, Some(second))).await.unwrap();
        assert_eq!(arriving(&lan), [3, 3]);
        // Set by hand on purpose, so nobody is asked.
        lan.unplug_for_a_moment();
        known("permanent");
        let third = confirmed(&mut networks, Some(second)).await;
        paths.apply(plan(3, Some(third))).await.unwrap();
        assert_eq!(arriving(&lan), [3, 3]);
    });
}

/// As wide as it can be, so that it has the addresses of groups too, with which this machine asks for
/// hardware addresses. IPv4 is none of its business.
#[test]
#[ignore = "needs root in a disposable machine"]
fn a_wide_range_can_be_reached_and_leaves_the_other_family_alone() {
    in_namespace(async |lan, paths| {
        let mut networks = watch_networks(&paths.guard()).unwrap();
        let connection = confirmed(&mut networks, None).await;
        let mut wide = plan(1, Some(connection));
        wide.paths = vec![("::/0".parse().unwrap(), wide.paths[0].1)];
        paths.apply(wide).await.unwrap();
        // The guard does not know this address, and must not ask for it here.
        let address = lan.sh("ip link show lan");
        let (_, address) = address.split_once("link/ether ").unwrap();
        let address = address.split_whitespace().next().unwrap();
        sh(&format!(
            "ip neigh replace 192.168.7.20 lladdr {address} dev lan nud permanent"
        ));
        assert_eq!(arriving(&lan), [3, 3]);
        assert_eq!(paths.guard().dropped(connection.interface), Some(0));
    });
}

#[test]
#[ignore = "needs root in a disposable machine"]
fn what_is_not_private_any_more_is_free_again() {
    in_namespace(async |lan, paths| {
        let mut networks = watch_networks(&paths.guard()).unwrap();
        let connection = confirmed(&mut networks, None).await;
        paths.apply(plan(1, Some(connection))).await.unwrap();
        paths.apply(plan(2, None)).await.unwrap();
        assert_eq!(*paths.status().borrow(), applied(2, LocalGuard::Closed));
        assert_eq!(arriving(&lan), [0, 0]);
        paths.apply(plan(3, Some(connection))).await.unwrap();
        let mut other = plan(4, None);
        other.paths = vec![("192.168.9.0/24".parse().unwrap(), Path::Blocked)];
        paths.apply(other).await.unwrap();
        assert_eq!(arriving(&lan), [3, 3]);
        paths.apply(plan(5, Some(connection))).await.unwrap();
        paths.clear().await.unwrap();
        lan.unplug_for_a_moment();
        assert_eq!(arriving(&lan), [3, 3]);

        // Nothing stays in the kernel without need.
        assert!(paths.guard().dropped(connection.interface).is_some());
        paths.guard().set_needed(false);
        assert_eq!(paths.guard().dropped(connection.interface), None);
        assert_eq!(arriving(&lan), [3, 3]);
        let uncounted = confirmed_without_guard(&mut networks, Some(connection)).await;
        assert_eq!(uncounted.count, None);
    });
}

/// The control: without the kernel's count, a change that nobody has noticed leaves it open.
#[test]
#[ignore = "needs root in a disposable machine"]
fn without_the_guard_a_quick_change_is_a_leak() {
    in_namespace(async |lan, paths| {
        paths.guard().set_needed(false);
        let mut networks = watch_networks(&paths.guard()).unwrap();
        let connection = confirmed_without_guard(&mut networks, None).await;
        assert_eq!(connection.count, None);
        paths.apply(plan(1, Some(connection))).await.unwrap();
        assert_eq!(*paths.status().borrow(), applied(1, LocalGuard::BestEffort));
        lan.unplug_for_a_moment();
        assert_eq!(arriving(&lan), [3, 3]);
        // But it is another connection for whoever makes the next plan.
        let next = confirmed_without_guard(&mut networks, Some(connection)).await;
        paths.restrict(&plan(2, Some(next))).unwrap();
        assert_eq!(arriving(&lan), [0, 0]);
    });
}

/// Whoever opens a network from a look without counts would leave it unguarded.
#[test]
#[ignore = "needs root"]
fn a_look_says_whether_the_kernel_was_asked_for_its_counts() {
    in_namespace(async |_lan, paths| {
        paths.guard().set_needed(false);
        let mut networks = watch_networks(&paths.guard()).unwrap();
        let _ = confirmed_without_guard(&mut networks, None).await;
        assert!(!networks.borrow().as_ref().unwrap().with_counts);
        paths.guard().set_needed(true);
        let is_counted = |networks: &Option<Networks>| {
            let networks = networks.as_ref();
            networks.is_some_and(|networks| networks.with_counts)
        };
        let found = networks.wait_for(is_counted);
        let found = tokio::time::timeout(Duration::from_secs(5), found).await;
        let found = found.expect("another look").unwrap();
        let network = &found.as_ref().unwrap().list[0];
        assert!(network.count.is_some(), "together with the count");
    });
}

/// Without the kernel's description of itself nobody counts, and Krtek learns the devices.
#[test]
#[ignore = "needs root in a disposable machine"]
fn a_kernel_that_does_not_describe_itself_gets_the_best_effort() {
    nix::sched::unshare(nix::sched::CloneFlags::CLONE_NEWNS).unwrap();
    sh("mount --make-rprivate / && mount -t tmpfs none /sys/kernel/btf");
    in_namespace(async |lan, paths| {
        let mut networks = watch_networks(&paths.guard()).unwrap();
        let first = confirmed(&mut networks, None).await;
        assert_eq!(first.count, None);
        paths.apply(plan(1, Some(first))).await.unwrap();
        assert_eq!(*paths.status().borrow(), applied(1, LocalGuard::BestEffort));
        // Nobody can have learned their addresses in this moment, so they are stopped.
        assert_eq!(arriving(&lan), [0, 0]);
        assert!(paths.guard().dropped(first.interface).unwrap() > 0);
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(arriving(&lan), [3, 3]);

        // Another connection starts from nothing.
        lan.unplug_for_a_moment();
        let second = confirmed(&mut networks, Some(first)).await;
        paths.apply(plan(2, Some(second))).await.unwrap();
        assert_eq!(arriving(&lan), [0, 0]);
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(arriving(&lan), [3, 3]);

        // It is over before the message about a device is read, so that one is not learned.
        lan.unplug_for_a_moment();
        let third = confirmed(&mut networks, Some(second)).await;
        paths.apply(plan(3, Some(third))).await.unwrap();
        assert_eq!(arriving(&lan), [0, 0]);
        lan.unplug_for_a_moment();
        let mut status = paths.status();
        let ended = applied(3, LocalGuard::Ended);
        let ended = status.wait_for(|status| *status == ended);
        let ended = tokio::time::timeout(Duration::from_secs(12), ended).await;
        ended.expect("it to be closed").unwrap();
        assert_eq!(arriving(&lan), [0, 0]);
    });
}

/// Two virtual LANs of one cable. Opening one does not take the other one away.
#[test]
#[ignore = "needs root in a disposable machine"]
fn uncounted_networks_on_one_cable_stay_open_beside_each_other() {
    nix::sched::unshare(nix::sched::CloneFlags::CLONE_NEWNS).unwrap();
    sh("mount --make-rprivate / && mount -t tmpfs none /sys/kernel/btf");
    in_namespace(async |lan, paths| {
        sh(
            "ip link add link wire name other type vlan id 6; ip link set other up
            ip addr add 192.168.8.100/24 dev other",
        );
        let mut networks = watch_networks(&paths.guard()).unwrap();
        let first = confirmed(&mut networks, None).await;
        let has_both =
            |networks: &Option<Networks>| networks.as_ref().is_some_and(|all| all.list.len() == 2);
        let both = networks.wait_for(has_both).await.unwrap().clone().unwrap();
        let second = both.list[1].confirmed().unwrap();
        assert_eq!((first.count, second.count), (None, None));
        paths.apply(plan(1, Some(first))).await.unwrap();
        let _ = arriving(&lan);
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(arriving(&lan), [3, 3]);
        let mut with_both = plan(2, Some(first));
        let local = LocalPath {
            connection: second,
            gateway: None,
        };
        let range = "192.168.8.0/24".parse().unwrap();
        with_both.paths.push((range, Path::Local(local)));
        paths.apply(with_both).await.unwrap();
        assert_eq!(arriving(&lan), [3, 3]);
        // Also after the next look at the networks.
        tokio::time::sleep(Duration::from_secs(11)).await;
        assert_eq!(arriving(&lan), [3, 3]);
    });
}

/// A thread that has much to do inside the kernel. While it lasts, kernels before 7.0 can take no
/// program off one of their functions, and those before 6.10 can't attach one either. Later ones
/// don't wait for it on every kind of machine. Needs a kernel that can interrupt itself, as most are.
struct BusyInKernel {
    is_to_end: Arc<AtomicBool>,
    /// `None` once it was waited for.
    thread: Option<JoinHandle<()>>,
}

impl BusyInKernel {
    /// Ends by itself at some time, so that whoever waits for it fails and does not hang.
    fn start() -> Self {
        let is_to_end = Arc::<AtomicBool>::default();
        let (has_begun, begun) = std::sync::mpsc::channel();
        let ends = is_to_end.clone();
        let thread = std::thread::spawn(move || {
            let random = std::fs::File::open("/dev/urandom").unwrap();
            let mut memory = vec![1u8; 2 << 20];
            let end = Instant::now() + Duration::from_secs(40);
            has_begun.send(()).unwrap();
            while Instant::now() < end && !ends.load(Ordering::Relaxed) {
                read_for_seconds(&random, &mut memory);
            }
        });
        begun.recv().unwrap();
        // So that it is in there.
        std::thread::sleep(Duration::from_millis(100));
        BusyInKernel {
            is_to_end,
            thread: Some(thread),
        }
    }

    fn lasts(&self) -> bool {
        let thread = self.thread.as_ref();
        thread.is_some_and(|thread| !thread.is_finished())
    }
}

/// Waits for it. Otherwise whatever comes next would still have to wait for the kernel.
impl Drop for BusyInKernel {
    fn drop(&mut self) {
        self.is_to_end.store(true, Ordering::Relaxed);
        let _ = self.thread.take().map(JoinHandle::join);
    }
}

/// In one call, because a thread can also pause when it leaves the kernel. Nothing in it waits for
/// anything, and it keeps nobody else from working.
fn read_for_seconds(random: &std::fs::File, memory: &mut [u8]) {
    let part = libc::iovec {
        iov_base: memory.as_mut_ptr().cast(),
        iov_len: memory.len(),
    };
    // As much as the kernel reads at once: two gigabytes, again and again into the same memory.
    let parts = [part; 1024];
    // SAFETY: The kernel writes only into `memory`, which nobody else uses during the call.
    let read = unsafe { libc::readv(random.as_raw_fd(), parts.as_ptr(), parts.len() as i32) };
    assert!(read > 0, "{}", std::io::Error::last_os_error());
}

/// The kernel can need minutes to attach programs or to take them off. Nobody waits for that, and what
/// it does not guard yet stays closed.
#[test]
#[ignore = "needs root in a disposable machine"]
fn nobody_waits_for_a_kernel_that_is_busy() {
    in_namespace(async |lan, paths| {
        let patience = Duration::from_secs(60);
        let is_busy = BusyInKernel::start();
        let mut networks = watch_networks(&paths.guard()).unwrap();
        let has_network = |networks: &Option<Networks>| {
            let networks = networks.as_ref();
            networks.is_some_and(|networks| !networks.list.is_empty())
        };
        let seen = tokio::time::timeout(patience, networks.wait_for(has_network)).await;
        let with_counts = seen.expect("a look").unwrap().as_ref().unwrap().with_counts;
        assert!(is_busy.lasts(), "the look at the networks has waited");
        paths.apply(plan(1, None)).await.unwrap();
        assert!(is_busy.lasts(), "the plan has waited");
        println!("the kernel could attach programs meanwhile: {with_counts}");
        assert_eq!(arriving(&lan), [0, 0]);
        drop(is_busy);

        let connection = confirmed(&mut networks, None).await;
        assert!(connection.count.is_some());
        paths.apply(plan(2, Some(connection))).await.unwrap();
        assert_eq!(*paths.status().borrow(), applied(2, LocalGuard::Kernel));
        assert_eq!(arriving(&lan), [3, 3]);

        let is_busy = BusyInKernel::start();
        paths.apply(plan(3, None)).await.unwrap();
        paths.guard().set_needed(false);
        assert!(
            is_busy.lasts(),
            "whoever does not need it any more has waited"
        );
        paths.guard().set_needed(true);
        let again = confirmed(&mut networks, Some(connection)).await;
        assert!(again.count.is_some());
        paths.apply(plan(4, Some(again))).await.unwrap();
        assert_eq!(arriving(&lan), [3, 3]);
        lan.unplug_for_a_moment();
        assert_eq!(arriving(&lan), [0, 0]);
        paths.clear().await.unwrap();
        drop((networks, paths));
        assert!(is_busy.lasts(), "the end has waited");
    });
}

const IS_TO_BE_KILLED: &str = "KRTEK_TEST_IS_TO_BE_KILLED";

/// The other process of the next test. Does nothing on its own. It is told which file to create when
/// it is ready.
#[test]
#[ignore = "needs root in a disposable machine"]
fn opens_a_network_until_it_is_killed() {
    let Some(is_ready) = std::env::var_os(IS_TO_BE_KILLED) else {
        return;
    };
    // Mullvad is told between the guard and the permission. So the guard's files have higher numbers
    // than those of the permission would get.
    let below = (0..50).map(|_| std::fs::File::open("/dev/null").unwrap());
    let below = Mutex::new(below.collect::<Vec<_>>());
    let free_low_numbers = move |openings: Openings| {
        if openings != Openings::default() {
            below.lock().unwrap().clear();
        }
    };
    with_native_paths(free_low_numbers, async |paths| {
        let mut networks = watch_networks(&paths.guard()).unwrap();
        let connection = confirmed(&mut networks, None).await;
        paths.apply(plan(1, Some(connection))).await.unwrap();
        assert_eq!(*paths.status().borrow(), applied(1, LocalGuard::Kernel));
        // It must not keep anything open.
        #[expect(clippy::zombie_processes, reason = "it outlives this process")]
        let _ = Command::new("sleep").arg("20").spawn().unwrap();
        std::fs::write(is_ready, "").unwrap();
        std::future::pending().await
    });
}

/// Otherwise the service could neither be stopped nor killed while the kernel is busy.
#[test]
#[ignore = "needs root in a disposable machine"]
fn a_killed_process_is_gone_even_if_the_kernel_is_busy() {
    in_namespace(async |lan, _| {
        let mut killed = other_process_with_an_open_network();
        let _ = arriving(&lan);
        assert_eq!(arriving(&lan), [3, 3]);
        let is_busy = BusyInKernel::start();
        killed.kill().unwrap();
        killed.wait().unwrap();
        assert!(is_busy.lasts(), "its end has waited");
        assert!(!sh("nft list tables").contains("krtek-private-local"));
        assert_eq!(arriving(&lan), [0, 0]);
    });
}

fn other_process_with_an_open_network() -> std::process::Child {
    let is_ready = std::env::temp_dir().join(format!("krtek-{}", std::process::id()));
    let mut process = Command::new(std::env::current_exe().unwrap())
        .args(["opens_a_network_until_it_is_killed", "--exact", "--ignored"])
        .env(IS_TO_BE_KILLED, &is_ready)
        .spawn()
        .unwrap();
    while !is_ready.exists() {
        assert!(process.try_wait().unwrap().is_none(), "it ended early");
        std::thread::sleep(Duration::from_millis(50));
    }
    std::fs::remove_file(&is_ready).unwrap();
    process
}

/// The kernel takes away the guard and the permission one after the other. In between, nothing may
/// get into another network.
#[test]
#[ignore = "needs root in a disposable machine"]
fn a_killed_process_leaves_no_network_open_without_its_guard() {
    in_namespace(async |lan, _| {
        let mut killed = other_process_with_an_open_network();
        let _ = arriving(&lan);
        assert_eq!(arriving(&lan), [3, 3]);
        // Otherwise this machine asks for them only once a second, which would hide a short gap.
        let address = lan.sh("cat /sys/class/net/lan/address");
        for device in DEVICES {
            sh(&format!(
                "ip neigh replace {device} lladdr {address} dev lan nud permanent"
            ));
        }
        sh(&format!("kill -STOP {}", killed.id()));
        lan.unplug_for_a_moment();
        let before = lan.received();
        // They are sent all the time, from before it dies until it is gone.
        let (is_gone, has_sent) = (AtomicBool::new(false), AtomicBool::new(false));
        std::thread::scope(|threads| {
            threads.spawn(|| {
                let sockets = ["0.0.0.0:0", "[::]:0"].map(|any| UdpSocket::bind(any).unwrap());
                while !is_gone.load(Ordering::Relaxed) {
                    for (socket, device) in sockets.iter().zip(DEVICES) {
                        let _ = socket.send_to(b"test", (device, 7));
                    }
                    has_sent.store(true, Ordering::Relaxed);
                }
            });
            while !has_sent.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(1));
            }
            killed.kill().unwrap();
            killed.wait().unwrap();
            is_gone.store(true, Ordering::Relaxed);
        });
        assert!(!sh("nft list tables").contains("krtek-private-local"));
        assert_eq!(arriving(&lan), [0, 0]);
        assert_eq!(lan.received(), before);
    });
}
