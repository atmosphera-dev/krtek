//! The DNS forwarder and the redirection to it on a real kernel, in network namespaces of their own.
//! Needs root and the tools `ip`, `nft`, `sysctl` and `dig`.
//!
//!     cargo test -p krtek-native-paths --test dns -- --ignored --test-threads 1
#![cfg(target_os = "linux")]

use krtek_native_paths::{
    Carrier, ControlGroup, DnsForwarder, DnsPlan, DnsRedirect, Error, InterfaceIndex, Listed,
    NativePaths, Outlet, Path, ResolvedGate, SystemPlan, Tunnel, Upstream, Way, forget_dns,
    names::{
        DNS_ADDRESS, DNS_DIRECT_MARK, DNS_FIREWALL_TABLE, DNS_INTERFACE, DNS_REDIRECT_ADDRESS4,
        DNS_REDIRECT_ADDRESS6, DNS_REDIRECT_PORT, DNS_REDIRECT_TABLE, FIREWALL_TABLE,
    },
};
use mullvad_types::settings::local_network_access::split_dns::SuffixMatcher;
use std::{
    net::{IpAddr, SocketAddr},
    process::Command,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpStream, UdpSocket},
};

/// Asks for the address of `a.test`.
const QUESTION: &[u8] = b"\x12\x34\x01\x00\0\x01\0\0\0\0\0\0\x01a\x04test\0\0\x01\0\x01";
/// The same with the answer "server failure".
const SERVFAIL: &[u8] = b"\x12\x34\x81\x02\0\x01\0\0\0\0\0\0\x01a\x04test\0\0\x01\0\x01";

fn sh(command: &str) -> String {
    let done = Command::new("sh").args(["-c", command]).output().unwrap();
    let error = String::from_utf8_lossy(&done.stderr);
    assert!(done.status.success(), "{command}: {error}");
    String::from_utf8_lossy(&done.stdout).trim().to_owned()
}

/// Without an answer, `dig` ends with an error, which is no reason to stop.
fn dig(arguments: &str) -> String {
    sh(&format!("dig {arguments} a.test || true"))
}

fn in_namespace<F: Future<Output = ()>>(test: impl FnOnce() -> F) {
    // The namespace belongs to the thread, and a runtime on one thread stays in it.
    let flags = nix::sched::CloneFlags::CLONE_NEWNET;
    nix::sched::unshare(flags).expect("these tests need root");
    sh("ip link set lo up");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(test());
}

const SYSTEM: SocketAddr = SocketAddr::new(IpAddr::V4(DNS_ADDRESS), 53);

fn addresses() -> [SocketAddr; 3] {
    [
        SYSTEM,
        (DNS_REDIRECT_ADDRESS4, DNS_REDIRECT_PORT).into(),
        (DNS_REDIRECT_ADDRESS6, DNS_REDIRECT_PORT).into(),
    ]
}

/// One that the system can use.
async fn start_forwarder() -> DnsForwarder {
    let mut forwarder = DnsForwarder::start().await.unwrap();
    forwarder.serve_system().await.unwrap();
    forwarder
}

async fn ask_over_udp(server: SocketAddr) -> Vec<u8> {
    let any = if server.is_ipv4() {
        "0.0.0.0:0"
    } else {
        "[::]:0"
    };
    let socket = UdpSocket::bind(any).await.unwrap();
    socket.connect(server).await.unwrap();
    socket.send(QUESTION).await.unwrap();
    let mut answer = vec![0; 512];
    let received = tokio::time::timeout(Duration::from_secs(10), socket.recv(&mut answer));
    let length = received.await.expect("an answer").unwrap();
    answer.truncate(length);
    answer
}

/// The process that redirected has let go of everything, as after a kill.
async fn redirection_has_ended() {
    let table = format!("inet {DNS_REDIRECT_TABLE}");
    for _ in 0..500 {
        if !sh("nft list tables").contains(&table) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("the redirection is still there");
}

/// Two questions on one connection.
async fn ask_over_tcp(server: SocketAddr) -> [Vec<u8>; 2] {
    let mut stream = TcpStream::connect(server).await.unwrap();
    let mut answers = [vec![], vec![]];
    for answer in &mut answers {
        stream.write_u16(QUESTION.len() as u16).await.unwrap();
        stream.write_all(QUESTION).await.unwrap();
        answer.resize(stream.read_u16().await.unwrap().into(), 0);
        stream.read_exact(answer).await.unwrap();
    }
    answers
}

#[test]
#[ignore = "needs root in a disposable machine"]
fn it_answers_on_every_address_and_leaves_nothing() {
    in_namespace(async || {
        let before = sh("ip link; ip addr; ip -6 route show table all");
        let forwarder = start_forwarder().await;
        for address in addresses() {
            assert_eq!(ask_over_udp(address).await, SERVFAIL, "{address}");
            assert_eq!(ask_over_tcp(address).await, [SERVFAIL; 2], "{address}");
        }
        let link = sh(&format!("ip link show {DNS_INTERFACE}"));
        assert!(link.contains("UP") && !link.contains("MULTICAST"), "{link}");

        let second = DnsForwarder::start().await;
        assert!(matches!(second, Err(Error::DnsServer(_))));
        assert_eq!(
            ask_over_udp(SYSTEM).await,
            SERVFAIL,
            "the first one goes on"
        );

        // At once: its tasks still have to let go of their sockets.
        drop(forwarder);
        let another = start_forwarder().await;
        assert_eq!(ask_over_udp(SYSTEM).await, SERVFAIL);
        drop(another);
        assert_eq!(sh("ip link; ip addr; ip -6 route show table all"), before);
    });
}

#[test]
#[ignore = "needs root in a disposable machine"]
fn without_ipv6_it_answers_over_ipv4() {
    in_namespace(async || {
        sh("sysctl -w net.ipv6.conf.lo.disable_ipv6=1");
        let _forwarder = start_forwarder().await;
        for address in &addresses()[..2] {
            assert_eq!(ask_over_udp(*address).await, SERVFAIL);
        }
    });
}

/// Somebody has attached names to the link of one that was killed. They must not get lost.
#[test]
#[ignore = "needs root in a disposable machine"]
fn the_link_of_an_earlier_process_is_used_again() {
    in_namespace(async || {
        sh(&format!("ip link add {DNS_INTERFACE} type dummy"));
        let left = index_of(DNS_INTERFACE);
        let forwarder = start_forwarder().await;
        assert_eq!(index_of(DNS_INTERFACE), left);
        assert_eq!(ask_over_udp(SYSTEM).await, SERVFAIL);
        drop(forwarder);
        assert!(!sh("ip link").contains(DNS_INTERFACE));
    });
}

/// The server could be reached over the loopback link.
#[test]
#[ignore = "needs root in a disposable machine"]
fn a_server_is_not_asked_on_another_way() {
    in_namespace(async || {
        sh("ip addr add 192.0.2.1/32 dev lo");
        let server = UdpSocket::bind("192.0.2.1:53").await.unwrap();
        let forwarder = start_forwarder().await;
        let upstream = |interface: &str| Upstream {
            server: "192.0.2.1".parse().unwrap(),
            way: Way::Tunnel(interface.to_owned()),
        };
        let plan = |interface| DnsPlan {
            other_servers: vec![upstream(interface)],
            ..DnsPlan::default()
        };
        // Missing, and there without a route.
        sh("ip link add other type dummy && ip link set other up");
        for interface in ["missing", "other"] {
            forwarder.set_plan(plan(interface));
            assert_eq!(ask_over_udp(SYSTEM).await, SERVFAIL);
        }
        let mut buffer = [0; 512];
        assert!(server.try_recv(&mut buffer).is_err());

        // The right one, so the server does hear questions.
        forwarder.set_plan(plan("lo"));
        let answer = tokio::spawn(ask_over_udp(SYSTEM));
        let (length, client) = server.recv_from(&mut buffer).await.unwrap();
        assert_eq!(&buffer[..length], QUESTION);
        server.send_to(SERVFAIL, client).await.unwrap();
        assert_eq!(answer.await.unwrap(), SERVFAIL);
    });
}

/// systemd-resolved waits ten seconds for an answer that was lost.
#[test]
#[ignore = "needs root in a disposable machine"]
fn it_finishes_once_every_question_has_its_answer() {
    in_namespace(async || {
        sh("ip addr add 192.0.2.1/32 dev lo");
        let server = UdpSocket::bind("192.0.2.1:53").await.unwrap();
        let mut forwarder = start_forwarder().await;
        forwarder.set_plan(DnsPlan {
            other_servers: vec![Upstream {
                server: "192.0.2.1".parse().unwrap(),
                way: Way::Tunnel("lo".to_owned()),
            }],
            ..DnsPlan::default()
        });
        let asked = tokio::spawn(ask_over_udp(SYSTEM));
        let mut buffer = [0; 512];
        let (_, client) = server.recv_from(&mut buffer).await.unwrap();
        let soon = Duration::from_millis(50);
        let finished = tokio::time::timeout(soon, forwarder.finish()).await;
        assert!(finished.is_err(), "there is no answer yet");
        server.send_to(SERVFAIL, client).await.unwrap();
        forwarder.finish().await;
        forwarder.end().await;
        assert_eq!(asked.await.unwrap(), SERVFAIL);
    });
}

/// The kernel remembers for a while that the port was redirected, and would do the same again.
#[test]
#[ignore = "needs root in a disposable machine"]
fn the_forwarders_own_question_never_comes_back_to_it() {
    use socket2::{Domain, Socket, Type};
    in_namespace(async || {
        sh("ip addr add 192.0.2.1/32 dev lo");
        let _forwarder = start_forwarder().await;
        let paths = native_paths();
        let plan = |revision| {
            let mut plan = redirecting(revision, &[], LAN);
            plan.dns.as_mut().unwrap().advertised = vec!["192.0.2.1".parse().unwrap()];
            plan
        };
        let ask = |port: u16, mark: u32| {
            let socket = Socket::new(Domain::IPV4, Type::DGRAM, None).unwrap();
            socket.set_reuse_address(true).unwrap();
            socket.set_mark(mark).unwrap();
            let own: SocketAddr = ([192, 0, 2, 1], port).into();
            socket.bind(&own.into()).unwrap();
            let server: SocketAddr = ([192, 0, 2, 1], 53).into();
            socket.connect(&server.into()).unwrap();
            socket.send(QUESTION).map_err(|error| error.kind())
        };
        paths.apply(plan(1)).await.unwrap();
        for port in [4242, 4243] {
            assert!(ask(port, 0).is_ok(), "an app");
        }
        let refused = Err(std::io::ErrorKind::PermissionDenied);
        assert_eq!(ask(4242, DNS_DIRECT_MARK), refused);
        let mut last = plan(2);
        last.dns = last.dns.map(DnsRedirect::with_last_answers_only);
        paths.apply(last).await.unwrap();
        assert_eq!(ask(4243, DNS_DIRECT_MARK), refused);
        assert!(ask(4244, DNS_DIRECT_MARK).is_ok(), "from a free port");
    });
}

/// They were redirected right before that ended, and nobody has read them yet.
#[test]
#[ignore = "needs root in a disposable machine"]
fn it_answers_questions_that_have_arrived_before_it_finishes() {
    in_namespace(async || {
        let mut forwarder = start_forwarder().await;
        // Nothing else runs on this thread until the forwarder is told to finish.
        let asked: Vec<_> = (0..20)
            .map(|_| {
                let socket = std::net::UdpSocket::bind("0.0.0.0:0").unwrap();
                socket.connect(SYSTEM).unwrap();
                socket.send(QUESTION).unwrap();
                socket
            })
            .collect();
        forwarder.finish().await;
        for (index, socket) in asked.into_iter().enumerate() {
            let patience = Some(Duration::from_secs(1));
            socket.set_read_timeout(patience).unwrap();
            let mut answer = [0; 512];
            let length = socket.recv(&mut answer);
            let length = length.unwrap_or_else(|error| panic!("question {index}: {error}"));
            assert_eq!(&answer[..length], SERVFAIL);
        }
    });
}

/// Somebody asks faster than it can answer, and does not stop.
#[test]
#[ignore = "needs root in a disposable machine"]
fn it_finishes_while_somebody_goes_on_asking() {
    use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
    in_namespace(async || {
        let mut forwarder = start_forwarder().await;
        let is_over = Arc::new(AtomicBool::new(false));
        let asking = [(); 2].map(|()| {
            let ends = is_over.clone();
            std::thread::spawn(move || {
                let socket = std::net::UdpSocket::bind("0.0.0.0:0").unwrap();
                socket.connect(SYSTEM).unwrap();
                while !ends.load(SeqCst) {
                    let _ = socket.send(QUESTION);
                }
            })
        });
        tokio::time::sleep(Duration::from_millis(200)).await;
        let finished = tokio::time::timeout(Duration::from_secs(10), forwarder.finish()).await;
        is_over.store(true, SeqCst);
        for asking in asking {
            asking.join().unwrap();
        }
        assert!(finished.is_ok(), "it still takes questions");
    });
}

/// More questions wait than it works on at the same time.
#[test]
#[ignore = "needs root in a disposable machine"]
fn it_answers_only_what_was_there_when_it_was_told_to_finish() {
    in_namespace(async || {
        sh("ip addr add 192.0.2.1/32 dev lo");
        let server = UdpSocket::bind("192.0.2.1:53").await.unwrap();
        let mut forwarder = start_forwarder().await;
        forwarder.set_plan(DnsPlan {
            other_servers: vec![Upstream {
                server: "192.0.2.1".parse().unwrap(),
                way: Way::Tunnel("lo".to_owned()),
            }],
            ..DnsPlan::default()
        });
        let ask = || {
            let socket = std::net::UdpSocket::bind("0.0.0.0:0").unwrap();
            socket.connect(SYSTEM).unwrap();
            socket.send(QUESTION).unwrap();
            socket.set_nonblocking(true).unwrap();
            socket
        };
        let mut in_time = vec![];
        for _ in 0..6 {
            in_time.extend((0..50).map(|_| ask()));
            // All at once don't fit into its socket.
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let soon = Duration::from_millis(200);
        let finished = tokio::time::timeout(soon, forwarder.finish()).await;
        assert!(finished.is_err(), "there is no answer yet");
        let late = ask();
        let answers = async {
            let mut question = [0; 512];
            loop {
                let (_, client) = server.recv_from(&mut question).await.unwrap();
                server.send_to(SERVFAIL, client).await.unwrap();
            }
        };
        tokio::select! {
            () = forwarder.finish() => (),
            () = answers => (),
        }
        let is_answered = |socket: &std::net::UdpSocket| socket.recv(&mut [0; 512]).is_ok();
        assert_eq!(in_time.iter().filter(|one| is_answered(one)).count(), 300);
        assert!(!is_answered(&late), "it came later");
    });
}

/// Without that, nothing could tell the other side any more: systemd-resolved sends its questions of
/// the next ten seconds there.
#[test]
#[ignore = "needs root in a disposable machine"]
fn it_closes_its_connections_before_their_address_is_gone() {
    in_namespace(async || {
        let forwarder = start_forwarder().await;
        let mut connections = vec![];
        for address in addresses() {
            connections.push(TcpStream::connect(address).await.unwrap());
            // So that it has accepted the first one.
            assert_eq!(ask_over_tcp(address).await, [SERVFAIL; 2], "{address}");
        }
        forwarder.end().await;
        assert!(!sh("ip addr").contains(&DNS_REDIRECT_ADDRESS4.to_string()));
        for mut connection in connections {
            let end = connection.read_u8();
            let end = tokio::time::timeout(Duration::from_secs(10), end).await;
            assert!(end.expect("it is told").is_err());
        }
    });
}

/// The port belongs to another connection that the kernel still knows.
#[test]
#[ignore = "needs root in a disposable machine"]
fn what_the_firewall_refuses_is_asked_again_from_another_port() {
    in_namespace(async || {
        sh("ip addr add 192.0.2.1/32 dev lo");
        // The first of each three questions passes, and that is not where it begins.
        sh("nft add table inet ports
            nft 'add chain inet ports out { type filter hook output priority 0; }'
            nft 'add rule inet ports out ip daddr 192.0.2.1 udp dport 53 numgen inc mod 3 != 2 drop'");
        let server = UdpSocket::bind("192.0.2.1:53").await.unwrap();
        let forwarder = start_forwarder().await;
        let upstream = Upstream {
            server: "192.0.2.1".parse().unwrap(),
            way: Way::Tunnel("lo".to_owned()),
        };
        let listed = SuffixMatcher::compile(["test"]).unwrap();
        for plan in [
            DnsPlan {
                other_servers: vec![upstream.clone()],
                ..DnsPlan::default()
            },
            DnsPlan {
                listed: Arc::new(listed),
                listed_by: Listed::Only(vec![upstream]),
                ..DnsPlan::default()
            },
        ] {
            forwarder.set_plan(plan);
            let asked = tokio::spawn(ask_over_udp(SYSTEM));
            let mut buffer = [0; 512];
            let question =
                tokio::time::timeout(Duration::from_secs(10), server.recv_from(&mut buffer));
            let (length, client) = question.await.expect("it arrives").unwrap();
            // An answer that is none for a listed name would be a failure here, too.
            buffer[2..4].copy_from_slice(&[0x81, 0x83]);
            server.send_to(&buffer[..length], client).await.unwrap();
            assert_eq!(asked.await.unwrap()[3] & 0xf, 3, "no such name");
        }
    });
}

/// A tunnel is turned off, whose address the client has.
#[test]
#[ignore = "needs root in a disposable machine"]
fn it_closes_its_connections_when_a_change_begins() {
    in_namespace(async || {
        let forwarder = start_forwarder().await;
        let changing = |is_changing| DnsPlan {
            is_changing,
            ..DnsPlan::default()
        };
        let mut ask = [
            (QUESTION.len() as u16).to_be_bytes().to_vec(),
            QUESTION.to_vec(),
        ]
        .concat();
        let mut connection = TcpStream::connect(SYSTEM).await.unwrap();
        connection.write_all(&ask).await.unwrap();
        let length = connection.read_u16().await.unwrap();
        ask.resize(length.into(), 0);
        connection.read_exact(&mut ask).await.unwrap();
        forwarder.set_plan(changing(true));
        let end = tokio::time::timeout(Duration::from_secs(10), connection.read_u8()).await;
        assert!(end.expect("it is told").is_err());

        // One that comes during a change stays.
        let mut connection = TcpStream::connect(SYSTEM).await.unwrap();
        assert_eq!(ask_over_tcp(SYSTEM).await, [SERVFAIL; 2]);
        for is_changing in [true, false, false] {
            forwarder.set_plan(changing(is_changing));
            let end = tokio::time::timeout(Duration::from_millis(50), connection.read_u8()).await;
            assert!(end.is_err(), "it is open");
        }
    });
}

/// systemd-resolved keeps a connection to a server for its next questions.
#[test]
#[ignore = "needs root in a disposable machine"]
fn a_connection_from_before_the_redirection_ends_with_a_reset() {
    in_namespace(async || {
        join_network();
        sh(&format!("ip addr add {ROUTER}/32 dev lo"));
        // The kernel only remembers connections while somebody asks for them, as always beside Krtek.
        sh("nft add table inet tracking
            nft 'add chain inet tracking out { type filter hook output priority 0; }'
            nft 'add rule inet tracking out ct state new counter'");
        let [server, _] = routers();
        let listener = tokio::net::TcpListener::bind(server).await.unwrap();
        let mut client = TcpStream::connect(server).await.unwrap();
        let (mut connection, _) = listener.accept().await.unwrap();
        connection.write_u8(1).await.unwrap();
        assert_eq!(client.read_u8().await.unwrap(), 1);

        let _forwarder = start_forwarder().await;
        let paths = native_paths();
        let plan = redirecting(1, &["lan"], "10.99.0.0/16");
        paths.apply(plan).await.unwrap();
        // It may hear of it at once.
        let _ = client.write_all(QUESTION).await;
        let end = tokio::time::timeout(Duration::from_secs(10), client.read_u8()).await;
        let end = end.expect("it is told").unwrap_err();
        assert_eq!(end.kind(), std::io::ErrorKind::ConnectionReset);
    });
}

/// More questions than are handled at the same time, all for a server that never answers.
#[test]
#[ignore = "needs root in a disposable machine"]
fn many_open_questions_do_not_stop_it() {
    in_namespace(async || {
        sh("ip addr add 192.0.2.1/32 dev lo");
        let _silent = UdpSocket::bind("192.0.2.1:53").await.unwrap();
        let forwarder = start_forwarder().await;
        forwarder.set_plan(DnsPlan {
            other_servers: vec![Upstream {
                server: "192.0.2.1".parse().unwrap(),
                way: Way::Tunnel("lo".to_owned()),
            }],
            ..DnsPlan::default()
        });
        let app = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        for _ in 0..400 {
            app.send_to(QUESTION, (DNS_ADDRESS, 53)).await.unwrap();
            tokio::task::yield_now().await;
        }
        // A new plan ends them all.
        let started = Instant::now();
        forwarder.set_plan(DnsPlan::default());
        assert_eq!(ask_over_udp(SYSTEM).await, SERVFAIL);
        println!("answered after {:?}", started.elapsed());
    });
}

const ROUTER: &str = "192.168.1.1";
const ROUTER6: &str = "2001:db8:1::1";
const LAN: &str = "192.168.1.0/24";

fn routers() -> [SocketAddr; 2] {
    [ROUTER, ROUTER6].map(|server| SocketAddr::new(server.parse().unwrap(), 53))
}

/// On a network whose range is private, with a router that also is the DNS server.
fn join_network() {
    sh("ip link add lan type dummy && ip link set lan up");
    sh("ip addr add 192.168.1.100/24 dev lan && ip route add default via 192.168.1.1 dev lan");
    sh("ip -6 addr add 2001:db8:1::2/64 dev lan nodad");
    sh("ip -6 route add default via 2001:db8:1::1 dev lan");
}

fn index_of(interface: &str) -> InterfaceIndex {
    InterfaceIndex(nix::net::if_::if_nametoindex(interface).unwrap())
}

fn redirecting(revision: u64, networks: &[&str], range: &str) -> SystemPlan {
    let servers: Vec<IpAddr> = vec![ROUTER.parse().unwrap(), ROUTER6.parse().unwrap()];
    SystemPlan {
        paths: vec![(range.parse().unwrap(), Path::Blocked)],
        dns: Some(DnsRedirect {
            advertised: servers.clone(),
            direct: servers,
            asks_any: false,
            is_left: false,
            is_answered: true,
            resolved: None,
            tunnel_server: None,
            home_servers: vec![],
            networks: networks.iter().map(|name| index_of(name)).collect(),
            only_over: None,
        }),
        ..SystemPlan::off(revision)
    }
}

fn native_paths() -> NativePaths {
    NativePaths::new(|_| Ok(()), |_| async { Ok(()) }).unwrap()
}

fn tables() -> [bool; 2] {
    let tables = sh("nft list tables");
    let mut names = tables
        .lines()
        .map(|line| line.trim_start_matches("table inet "));
    let names: Vec<_> = names.by_ref().collect();
    [FIREWALL_TABLE, DNS_FIREWALL_TABLE].map(|table| names.contains(&table))
}

#[test]
#[ignore = "needs root in a disposable machine"]
fn a_question_for_the_networks_server_is_answered_here() {
    in_namespace(async || {
        join_network();
        let _forwarder = start_forwarder().await;
        let paths = native_paths();
        paths.apply(redirecting(1, &["lan"], LAN)).await.unwrap();
        assert_eq!(tables(), [true, true]);
        for server in routers() {
            assert_eq!(ask_over_udp(server).await, SERVFAIL, "{server}");
            assert_eq!(ask_over_tcp(server).await, [SERVFAIL; 2], "{server}");
        }
        // Only DNS. The rest of the range is blocked as before.
        let web = TcpStream::connect((ROUTER, 80)).await;
        assert!(web.is_err());

        // Listed names are gone from the plan.
        let without = SystemPlan {
            dns: None,
            ..redirecting(2, &[], LAN)
        };
        paths.apply(without).await.unwrap();
        assert_eq!(tables(), [true, false]);
        paths.clear().await.unwrap();
        assert_eq!(tables(), [false, false]);
    });
}

/// WireGuard pauses, for example. systemd-resolved would wait five seconds for the answer, and everybody who
/// asks for the same name with it.
#[test]
#[ignore = "needs root in a disposable machine"]
fn what_was_redirected_has_its_answer_after_the_redirection() {
    in_namespace(async || {
        join_network();
        sh("ip addr add 192.0.2.1/32 dev lo");
        let server = UdpSocket::bind("192.0.2.1:53").await.unwrap();
        let mut forwarder = start_forwarder().await;
        forwarder.set_plan(DnsPlan {
            other_servers: vec![Upstream {
                server: "192.0.2.1".parse().unwrap(),
                way: Way::Tunnel("lo".to_owned()),
            }],
            ..DnsPlan::default()
        });
        let paths = native_paths();
        for (router, revision) in routers().into_iter().zip([1, 3]) {
            let all = redirecting(revision, &["lan"], LAN);
            paths.apply(all).await.unwrap();
            let asked = tokio::spawn(ask_over_udp(router));
            let mut buffer = [0; 512];
            let (_, client) = server.recv_from(&mut buffer).await.unwrap();
            let mut plan = redirecting(revision + 1, &["lan"], LAN);
            plan.dns = plan.dns.map(DnsRedirect::with_last_answers_only);
            paths.apply(plan).await.unwrap();
            assert!(
                !sh("nft list ruleset").contains("dnat"),
                "nothing new comes"
            );
            server.send_to(SERVFAIL, client).await.unwrap();
            assert_eq!(asked.await.unwrap(), SERVFAIL, "{router}");
        }
        forwarder.finish().await;
        let without = SystemPlan {
            dns: None,
            ..redirecting(5, &[], LAN)
        };
        paths.apply(without).await.unwrap();
        assert_eq!(tables(), [true, false]);
        redirection_has_ended().await;
    });
}

/// Many routers have the same address of one link, so two networks can. The forwarder could not tell them
/// apart, but it never gets such a question: the kernel keeps it on its link.
#[test]
#[ignore = "needs root in a disposable machine"]
fn a_question_to_an_address_of_one_link_never_comes_to_the_forwarder() {
    in_namespace(async || {
        let links = ["one", "two"];
        for link in links {
            sh(&format!(
                "ip link add {link} type dummy && ip link set {link} up"
            ));
            sh(&format!("ip -6 addr add fe80::2/64 dev {link} nodad"));
        }
        sh("ip -6 addr add 2001:db8:1::2/64 dev one nodad");
        let _forwarder = start_forwarder().await;
        let paths = native_paths();
        let mut plan = redirecting(1, &links, LAN);
        plan.dns.as_mut().unwrap().advertised = ["fe80::1", "2001:db8:1::1"]
            .map(|server| server.parse().unwrap())
            .into();
        paths.apply(plan).await.unwrap();
        for (server, is_answered) in [
            ("2001:db8:1::1", true),
            ("fe80::1%one", false),
            ("fe80::1%two", false),
        ] {
            for protocol in ["+notcp", "+tcp"] {
                let asked = format!("{protocol} +time=1 +tries=1 @{server}");
                let asked = tokio::task::spawn_blocking(move || dig(&asked));
                let answer = asked.await.unwrap();
                let what = format!("{server} {protocol}: {answer}");
                assert_eq!(answer.contains("SERVFAIL"), is_answered, "{what}");
            }
        }
    });
}

/// Whoever has answered: the server itself or the forwarder.
#[test]
#[ignore = "needs root in a disposable machine"]
fn no_question_is_lost_while_the_redirection_comes_and_goes() {
    use std::{
        net::UdpSocket,
        sync::atomic::{AtomicBool, Ordering::SeqCst},
        thread,
    };
    in_namespace(async || {
        sh("ip addr add 192.0.2.1/32 dev lo");
        let server = UdpSocket::bind("192.0.2.1:53").unwrap();
        thread::spawn(move || {
            let mut question = [0; 512];
            while let Ok((_, client)) = server.recv_from(&mut question) {
                let _ = server.send_to(SERVFAIL, client);
            }
        });
        let _forwarder = start_forwarder().await;
        let is_over = Arc::new(AtomicBool::new(false));
        let ends = is_over.clone();
        // Each from another port: the kernel remembers for a while where a question from it went.
        let asking = thread::spawn(move || {
            let (mut count, mut lost) = (0, vec![]);
            while !ends.load(SeqCst) {
                let port = 30_000 + count % 30_000;
                let socket = UdpSocket::bind(("0.0.0.0", port)).unwrap();
                let patience = Some(Duration::from_secs(2));
                socket.set_read_timeout(patience).unwrap();
                socket.connect("192.0.2.1:53").unwrap();
                let asked = socket.send(QUESTION);
                let answered = asked.and_then(|_| socket.recv(&mut [0; 512]));
                lost.extend(answered.err());
                count += 1;
            }
            (count, lost)
        });
        let paths = native_paths();
        for revision in 1..=30 {
            let mut plan = redirecting(revision, &[], LAN);
            plan.dns.as_mut().unwrap().advertised = vec!["192.0.2.1".parse().unwrap()];
            match revision % 3 {
                1 => (),
                2 => plan.dns = plan.dns.map(DnsRedirect::with_last_answers_only),
                _ => plan.dns = None,
            }
            paths.apply(plan).await.unwrap();
        }
        is_over.store(true, SeqCst);
        // The forwarder runs on this thread, and the last question may still wait for it.
        let joined = tokio::task::spawn_blocking(|| asking.join()).await;
        let (count, lost) = joined.unwrap().unwrap();
        assert!(count > 500, "{count} questions");
        assert!(lost.is_empty(), "{} of {count}: {:?}", lost.len(), lost[0]);
    });
}

/// Counts the packets to `server` that leave on each of the two links.
struct Leaving(&'static str);

impl Leaving {
    fn count(server: &'static str) -> Self {
        let family = if server.contains(':') { "ip6" } else { "ip" };
        sh("nft add table inet leaving");
        sh("nft 'add chain inet leaving out { type filter hook postrouting priority 300; }'");
        for link in ["krtek-wg", "lan"] {
            sh(&format!(
                "nft add rule inet leaving out oifname {link} {family} daddr {server} counter"
            ));
        }
        Leaving(server)
    }

    /// Into the tunnel, and into the network, since the last time.
    fn since(&self) -> [bool; 2] {
        let rules = sh("nft list table inet leaving");
        sh("nft reset rules table inet leaving");
        ["krtek-wg", "lan"].map(|link| {
            let rule = rules.lines().find(|line| line.contains(link)).unwrap();
            !rule.contains("packets 0 ")
        })
    }

    async fn ask_as_an_app(&self) {
        let any = if self.0.contains(':') {
            "[::]:0"
        } else {
            "0.0.0.0:0"
        };
        let socket = UdpSocket::bind(any).await.unwrap();
        // The firewall may refuse it.
        let server: IpAddr = self.0.parse().unwrap();
        let _ = socket.send_to(QUESTION, (server, 53)).await;
        let _ = socket.send_to(b"hello", (server, 7)).await;
    }
}

/// The server for listed names is a public one, in no private range.
#[test]
#[ignore = "needs root in a disposable machine"]
fn only_the_forwarder_goes_to_its_server_through_the_tunnel_and_never_elsewhere() {
    for server in ["192.0.2.53", "2001:db8:80::53"] {
        in_namespace(async || {
            join_network();
            sh("ip link add krtek-wg type dummy && ip link set krtek-wg up");
            sh("ip addr add 10.50.0.2/32 dev krtek-wg");
            sh("ip addr add fd50:0:1::2/128 dev krtek-wg nodad");
            let leaving = Leaving::count(server);
            let address: IpAddr = server.parse().unwrap();
            let forwarder = start_forwarder().await;
            forwarder.set_plan(DnsPlan {
                listed: Arc::new(SuffixMatcher::compile(["test"]).unwrap()),
                listed_by: Listed::Only(vec![Upstream {
                    server: address,
                    way: Way::WireGuard("krtek-wg".to_owned()),
                }]),
                ..DnsPlan::default()
            });
            let paths = native_paths();
            let mut plan = redirecting(1, &["lan"], "10.99.0.0/16");
            plan.dns.as_mut().unwrap().tunnel_server = Some(address);
            plan.tunnel = Some(Tunnel {
                interface: "krtek-wg".to_owned(),
                addresses: vec!["10.50.0.2".parse().unwrap(), "fd50:0:1::2".parse().unwrap()],
                mtu: 1420,
                carrier: Carrier::Direct {
                    endpoint: "198.51.100.22:51820".parse().unwrap(),
                },
            });
            for is_up in [true, false] {
                if !is_up {
                    // Its interface is still there, and so is the forwarder's old plan.
                    plan = SystemPlan {
                        revision: 2,
                        tunnel: None,
                        ..plan
                    };
                }
                paths.apply(plan.clone()).await.unwrap();
                leaving.since();
                // Nobody answers.
                assert_eq!(ask_over_udp(SYSTEM).await, SERVFAIL);
                assert_eq!(leaving.since(), [is_up, false], "{server}, listed name");
                leaving.ask_as_an_app().await;
                assert_eq!(leaving.since(), [false, true], "{server}, another program");
            }
        });
    }
}

/// As dnsmasq has it, unless it is told otherwise.
#[test]
#[ignore = "needs root in a disposable machine"]
fn beside_another_dns_server_only_redirected_questions_are_answered() {
    in_namespace(async || {
        join_network();
        let other = UdpSocket::bind("0.0.0.0:53").await.unwrap();
        let mut forwarder = DnsForwarder::start().await.unwrap();
        for _ in 0..2 {
            let refused = forwarder.serve_system().await;
            assert!(matches!(refused, Err(Error::DnsServer(_))));
        }
        let paths = native_paths();
        paths.apply(redirecting(1, &["lan"], LAN)).await.unwrap();
        for server in routers() {
            assert_eq!(ask_over_udp(server).await, SERVFAIL, "{server}");
            assert_eq!(ask_over_tcp(server).await, [SERVFAIL; 2], "{server}");
        }
        drop(other);
        forwarder.serve_system().await.unwrap();
        assert_eq!(ask_over_udp(SYSTEM).await, SERVFAIL);
    });
}

/// Its server is another one than before. An app knows that sooner than Krtek does.
#[test]
#[ignore = "needs root in a disposable machine"]
fn beside_another_dns_server_nothing_is_asked_in_a_network_that_has_just_come() {
    in_namespace(async || {
        join_network();
        let _other = UdpSocket::bind("0.0.0.0:53").await.unwrap();
        let _forwarder = DnsForwarder::start().await.unwrap();
        let paths = native_paths();
        let mut plan = redirecting(1, &["lan"], LAN);
        let own = ["192.168.1.100", "2001:db8:1::2"].map(|own| Outlet {
            interface: index_of("lan"),
            source: Some(own.parse().unwrap()),
        });
        plan.dns.as_mut().unwrap().only_over = Some(own.to_vec());
        paths.apply(plan).await.unwrap();
        sh("nft add table inet counting");
        sh("nft 'add chain inet counting out { type filter hook postrouting priority 300; }'");
        sh("nft add rule inet counting out oifname lan th dport 53 counter");
        let left = || {
            let rules = sh("nft list table inet counting");
            sh("nft reset rules table inet counting");
            !rules.contains("packets 0 ")
        };
        let servers = ["192.0.2.53:53", "[2001:db8:80::53]:53"];
        let servers = servers.map(|server| server.parse::<SocketAddr>().unwrap());
        for server in servers {
            let any = if server.is_ipv4() {
                "0.0.0.0:0"
            } else {
                "[::]:0"
            };
            let socket = UdpSocket::bind(any).await.unwrap();
            socket.send_to(QUESTION, server).await.unwrap();
            assert!(left(), "{server} in the known network");
        }
        // Nobody has told Krtek about the change.
        sh("ip addr flush dev lan; ip addr add 192.168.1.101/24 dev lan");
        sh("ip addr add 2001:db8:1::3/64 dev lan nodad");
        sh("ip route replace default via 192.168.1.1 dev lan");
        sh("ip -6 route replace default via 2001:db8:1::1 dev lan");
        for server in servers {
            assert_eq!(ask_over_udp(server).await, SERVFAIL, "{server}");
            assert_eq!(ask_over_tcp(server).await, [SERVFAIL; 2], "{server}");
            assert!(!left(), "{server} in the new network");
        }
    });
}

/// Another VPN has the default route by its own rules, and a server on its own link.
#[test]
#[ignore = "needs root in a disposable machine"]
fn the_forwarder_asks_a_networks_server_the_way_of_any_app() {
    in_namespace(async || {
        join_network();
        sh(
            "ip link add vpn type dummy; ip link set vpn up; ip addr add 10.8.0.2/24 dev vpn
            nft add table inet counting
            nft 'add chain inet counting out { type filter hook postrouting priority 300; }'
            nft 'add rule inet counting out oifname lan th dport 53 counter'
            nft 'add rule inet counting out oifname vpn th dport 53 counter'",
        );
        // Whether any went into the network, and into the VPN.
        let left = || {
            let rules = sh("nft list table inet counting");
            sh("nft reset rules table inet counting");
            let counts = rules.lines().filter_map(|line| line.split_once("packets "));
            let counts = counts.map(|(_, rest)| !rest.starts_with("0 "));
            <[bool; 2]>::try_from(counts.collect::<Vec<_>>()).unwrap()
        };
        let forwarder = start_forwarder().await;
        let paths = native_paths();
        let mut redirect = redirecting(1, &["lan", "vpn"], "10.0.0.0/8");
        let asked = ["10.8.0.1", "192.0.2.53"].map(|server| server.parse::<IpAddr>().unwrap());
        redirect.dns.as_mut().unwrap().direct.extend(asked);
        paths.apply(redirect).await.unwrap();
        let ask = async |server: &str, interface: &str| {
            forwarder.set_plan(DnsPlan {
                other_servers: vec![Upstream {
                    server: server.parse().unwrap(),
                    way: Way::Network(index_of(interface)),
                }],
                ..DnsPlan::default()
            });
            // Nobody answers, and that takes long.
            let asking = ask_over_udp(SYSTEM);
            let _ = tokio::time::timeout(Duration::from_millis(500), asking).await;
            left()
        };
        assert_eq!(ask("192.0.2.53", "lan").await, [true, false]);
        assert_eq!(ask("10.8.0.1", "vpn").await, [false, true]);
        sh("ip route add default dev vpn table 51820
            ip rule add not fwmark 51820 table 51820
            ip rule add table main suppress_prefixlength 0");
        assert_eq!(ask("192.0.2.53", "lan").await, [false, true]);
        assert_eq!(ask("192.168.1.1", "lan").await, [true, false]);
        assert_eq!(ask("10.8.0.1", "vpn").await, [false, true]);
    });
}

/// `a.test` does not exist, or has an address.
const NO_SUCH_NAME: &[u8] = b"\x12\x34\x81\x83\0\x01\0\0\0\0\0\0\x01a\x04test\0\0\x01\0\x01";
const KNOWN_NAME: &[u8] = b"\x12\x34\x81\x80\0\x01\0\x01\0\0\0\0\x01a\x04test\0\0\x01\0\x01\
    \xc0\x0c\0\x01\0\x01\0\0\0\x3c\0\x04\xc0\0\x02\x07";

/// The other ends of two VPNs, in a network namespace of their own. Each has a DNS server, which gives
/// this answer after this time.
fn start_companies(answers: [(&'static [u8], Duration); 2]) {
    let (started, id) = std::sync::mpsc::channel();
    let (connected, is_connected) = std::sync::mpsc::channel::<()>();
    let (ready, is_ready) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        nix::sched::unshare(nix::sched::CloneFlags::CLONE_NEWNET).unwrap();
        started.send(nix::unistd::gettid()).unwrap();
        is_connected.recv().unwrap();
        for (number, (answer, pause)) in (1..).zip(answers) {
            sh(&format!(
                "ip addr add 10.8.{number}.1/24 dev far{number}; ip link set far{number} up"
            ));
            let server = std::net::UdpSocket::bind(format!("10.8.{number}.1:53")).unwrap();
            std::thread::spawn(move || {
                let mut question = [0; 512];
                loop {
                    let (_, client) = server.recv_from(&mut question).unwrap();
                    std::thread::sleep(pause);
                    let mut answer = answer.to_vec();
                    // The forwarder chooses a number of its own for some questions.
                    answer[..2].copy_from_slice(&question[..2]);
                    let _ = server.send_to(&answer, client);
                }
            });
        }
        ready.send(()).unwrap();
        // The namespace is there for as long as one of its threads.
        std::thread::park();
    });
    let id = id.recv().unwrap();
    for number in [1, 2] {
        sh(&format!(
            "ip link add vpn{number} type veth peer name far{number} netns {id}
            ip addr add 10.8.{number}.2/24 dev vpn{number}; ip link set vpn{number} up"
        ));
    }
    connected.send(()).unwrap();
    is_ready.recv().unwrap();
}

/// Two VPNs with a server each, in a range that is blocked for everybody but the forwarder. Which one
/// is asked for a name is up to the system. The plan does not even know the second one.
#[test]
#[ignore = "needs root in a disposable machine"]
fn a_redirected_question_ends_at_the_server_that_it_was_sent_to() {
    in_namespace(async || {
        join_network();
        start_companies([(NO_SUCH_NAME, Duration::ZERO), (KNOWN_NAME, Duration::ZERO)]);
        let [first, second] = ["10.8.1.1", "10.8.2.1"].map(|server| server.parse().unwrap());
        let forwarder = start_forwarder().await;
        let paths = native_paths();
        let mut redirect = redirecting(1, &["lan", "vpn1", "vpn2"], "10.8.1.0/24");
        let dns = redirect.dns.as_mut().unwrap();
        dns.advertised.extend([first, second]);
        dns.direct.push(first);
        dns.asks_any = true;
        paths.apply(redirect).await.unwrap();
        forwarder.set_plan(DnsPlan {
            system_chooses: true,
            known_servers: vec![Upstream {
                server: first,
                way: Way::Network(index_of("vpn1")),
            }],
            ..DnsPlan::default()
        });
        // As `wg-quick` protects the address of its link.
        sh("nft add table inet protection
            nft 'add chain inet protection raw { type filter hook prerouting priority raw; }'
            nft 'add rule inet protection raw iifname != vpn2 ip daddr 10.8.2.2 fib saddr type != local drop'");
        for (server, answer) in [(first, NO_SUCH_NAME), (second, KNOWN_NAME)] {
            let server = SocketAddr::new(server, 53);
            assert_eq!(ask_over_udp(server).await, answer, "{server}");
            // They only listen on UDP, so this fails, but at the right one.
            assert_eq!(ask_over_tcp(server).await, [SERVFAIL; 2], "{server}");
        }
        assert_eq!(ask_over_udp(SYSTEM).await, SERVFAIL, "nobody has chosen");
        let table = sh(&format!("nft list table inet {DNS_FIREWALL_TABLE}"));
        assert!(table.contains("10.8.2.1"), "{table}");
    });
}

/// A control group in which a program of some user sends something, as systemd does with a service.
struct Service(&'static str);

impl Service {
    const USER: u32 = 990;

    fn new(name: &'static str) -> Self {
        sh(&format!("mkdir -p /sys/fs/cgroup/{name}"));
        Service(name)
    }

    fn control_group(&self) -> ControlGroup {
        let number = sh(&format!("stat -c %i /sys/fs/cgroup/{}", self.0));
        ControlGroup {
            number: number.parse().unwrap(),
            level: 1,
        }
    }

    /// Whether the kernel has taken it.
    fn send(&self, user: u32, protocol: &str, server: &str) -> bool {
        let sent = sh(&format!(
            "echo $$ > /sys/fs/cgroup/{}/cgroup.procs
            timeout 0.3 setpriv --reuid {user} --clear-groups \\
                bash -c 'echo question > /dev/{protocol}/{server}' && echo sent || true",
            self.0
        ));
        sent == "sent"
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir(format!("/sys/fs/cgroup/{}", self.0));
    }
}

/// Only one run of it is known to ask Krtek for listed names, and only one server has no claim to them.
/// The other server is not even known.
#[test]
#[ignore = "needs root in a disposable machine"]
fn systemd_resolved_asks_only_where_no_listed_name_can_go() {
    in_namespace(async || {
        join_network();
        sh("nft add table inet counting
            nft 'add chain inet counting out { type filter hook postrouting priority 300; }'
            nft 'add rule inet counting out oifname lan th dport { 53, 853, 5300 } counter'");
        let has_left = || {
            let rules = sh("nft list table inet counting");
            sh("nft reset rules table inet counting");
            !rules.contains("packets 0 ")
        };
        let (known, next) = (Service::new("krtek-known"), Service::new("krtek-next"));
        let user = Service::USER;
        // The kernel redirects only the first packet of a connection, and remembers this one.
        sh("nft add table inet tracking
            nft 'add chain inet tracking out { type filter hook output priority 0; }'
            nft 'add rule inet tracking out ct state new accept'");
        let from_the_same_port = |port: u16| {
            sh(&format!(
                "echo $$ > /sys/fs/cgroup/{}/cgroup.procs
                setpriv --reuid {user} --clear-groups \\
                    dig +time=1 +tries=1 -b 192.168.1.100#4242 -p {port} @192.0.2.1 a.test || true",
                known.0
            ));
            has_left()
        };
        assert!(from_the_same_port(53) && from_the_same_port(5300));
        let forwarder = start_forwarder().await;
        let paths = native_paths();
        let mut plan = redirecting(1, &["lan"], LAN);
        plan.dns.as_mut().unwrap().resolved = Some(ResolvedGate {
            user,
            run: Some(known.control_group()),
            refuses: false,
            resets: false,
            open_to: [
                "192.0.2.1:853",
                "192.0.2.1:53",
                "192.0.2.1:5300",
                "[fe80::1]:53",
            ]
            .map(|server| server.parse().unwrap())
            .into(),
            closed_to: vec!["192.0.2.3:5300".parse().unwrap()],
            is_split: true,
            plain: vec!["192.0.2.1:5300".parse().unwrap()],
        });
        paths.apply(plan).await.unwrap();
        for port in ["853", "5300"] {
            for protocol in ["udp", "tcp"] {
                let left = |service: &Service, user, address| {
                    service.send(user, protocol, &format!("{address}/{port}"));
                    has_left()
                };
                // The forwarder gets what it can look into: all over UDP, and where nothing is encrypted.
                let goes_directly = (protocol, port) == ("tcp", "853");
                let what = format!("{protocol} {port}");
                assert_eq!(left(&known, user, "192.0.2.1"), goes_directly, "{what}");
                assert!(!left(&known, user, "192.0.2.2"), "{protocol} {port}");
                assert!(!left(&next, user, "192.0.2.1"), "{protocol} {port}");
                for service in [&known, &next] {
                    assert!(left(service, user + 1, "192.0.2.2"), "another program");
                }
            }
        }
        // Where it may not ask now, the forwarder gets it. It hears at once that a server is closed.
        for (service, server, is_redirected) in [
            (&known, "192.0.2.1/5300", true),
            (&next, "192.0.2.1/5300", true),
            (&known, "192.0.2.2/5300", true),
            (&known, "192.0.2.3/5300", false),
            (&next, "192.0.2.3/5300", false),
        ] {
            let is_sent = service.send(user, "udp", server);
            assert_eq!(is_sent, is_redirected, "{server}");
            assert!(!has_left(), "{server}");
        }
        assert!(!from_the_same_port(53) && !from_the_same_port(5300));
        // The forwarder gets every question on the usual port, also for a server that is not known.
        for service in [&known, &next] {
            for server in ["192.0.2.1/53", "192.0.2.2/53", "127.0.0.1/53"] {
                service.send(user, "udp", server);
                assert!(!has_left(), "{server}");
            }
        }
        // An address of one link is out of reach for the forwarder, so this is as with other ports.
        for (service, server, expected) in [
            (&known, "fe80::1%lan/53", true),
            (&next, "fe80::1%lan/53", false),
            (&known, "fe80::2%lan/53", false),
        ] {
            service.send(user, "udp", server);
            assert_eq!(has_left(), expected, "{server} in {}", service.0);
        }
        let table = sh("nft list ruleset");
        assert!(table.contains(&format!("inet {DNS_REDIRECT_TABLE}")));

        // It was killed.
        drop((paths, forwarder));
        redirection_has_ended().await;
        for (service, user, server, expected) in [
            (&known, user, "192.0.2.1/53", true),
            (&known, user, "192.0.2.1/853", true),
            (&known, user, "192.0.2.2/53", false),
            (&next, user, "192.0.2.1/53", false),
            (&next, user, "192.0.2.1/853", false),
            // An app that asks the network's server directly.
            (&known, user + 1, "192.168.1.1/53", false),
            (&known, user + 1, "192.0.2.1/853", true),
        ] {
            service.send(user, "udp", server);
            assert_eq!(has_left(), expected, "{server} by {user} in {}", service.0);
        }

        // The next process does not know yet what is going on.
        let left = || sh(&format!("nft list table inet {DNS_FIREWALL_TABLE}"));
        let before = left();
        let paths = native_paths();
        let mut plan = redirecting(2, &["lan"], LAN);
        plan.dns = Some(DnsRedirect {
            is_left: true,
            ..DnsRedirect::default()
        });
        paths.restrict(&plan).unwrap();
        paths.apply(plan).await.unwrap();
        assert_eq!(left(), before);
        known.send(user, "udp", "192.0.2.1/853");
        assert!(has_left());
        next.send(user, "udp", "192.0.2.1/853");
        assert!(!has_left());
        paths.apply(redirecting(3, &["lan"], LAN)).await.unwrap();
        assert_ne!(left(), before);
    });
}

/// An app has asked before anything was redirected, had no answer, and asks again on the same socket.
#[test]
#[ignore = "needs root in a disposable machine"]
fn a_question_that_is_repeated_does_not_go_on_to_the_old_server() {
    in_namespace(async || {
        join_network();
        sh("nft add table inet counting
            nft 'add chain inet counting out { type filter hook postrouting priority 300; }'
            nft 'add rule inet counting out ct state new oifname lan udp dport 53 counter'");
        let has_left = || {
            let rules = sh("nft list table inet counting");
            sh("nft reset rules table inet counting");
            !rules.contains("packets 0 ")
        };
        let server: SocketAddr = "192.0.2.1:53".parse().unwrap();
        let app = UdpSocket::bind("192.168.1.100:0").await.unwrap();
        app.connect(server).await.unwrap();
        app.send(QUESTION).await.unwrap();
        assert!(has_left());

        let forwarder = start_forwarder().await;
        let paths = native_paths();
        let mut plan = redirecting(1, &["lan"], "10.99.0.0/16");
        let advertised = &mut plan.dns.as_mut().unwrap().advertised;
        advertised.push(server.ip());
        paths.apply(plan).await.unwrap();
        for _ in 0..3 {
            // It may hear that the one before was refused.
            let _ = app.send(QUESTION).await;
            assert!(!has_left());
        }
        assert_eq!(ask_over_udp(server).await, SERVFAIL, "on a new socket");
        drop((paths, forwarder));
        redirection_has_ended().await;
        let _ = app.send(QUESTION).await;
        assert!(!has_left(), "after a kill");
    });
}

/// Any program can take the port of the forwarder first. It would get what apps ask, and could answer.
#[test]
#[ignore = "needs root in a disposable machine"]
fn nobody_else_on_the_port_gets_what_is_redirected() {
    in_namespace(async || {
        join_network();
        let port = format!("0.0.0.0:{DNS_REDIRECT_PORT}");
        let port6 = format!("[::]:{DNS_REDIRECT_PORT}");
        let other = std::net::UdpSocket::bind(&port).unwrap();
        other.set_nonblocking(true).unwrap();
        let listener = std::net::TcpListener::bind(&port6).unwrap();
        listener.set_nonblocking(true).unwrap();
        let paths = native_paths();
        paths.apply(redirecting(1, &["lan"], LAN)).await.unwrap();
        let asking = async {
            loop {
                for server in routers() {
                    let any = if server.is_ipv4() {
                        "0.0.0.0:0"
                    } else {
                        "[::]:0"
                    };
                    let socket = UdpSocket::bind(any).await.unwrap();
                    // There may be no way, which is as good.
                    let _ = socket.send_to(QUESTION, server).await;
                    let open = TcpStream::connect(server);
                    let _ = tokio::time::timeout(Duration::from_millis(20), open).await;
                }
            }
        };
        tokio::select! {
            started = DnsForwarder::start() => {
                assert!(matches!(started, Err(Error::DnsServer(_))));
            }
            () = asking => (),
        }
        assert!(other.recv(&mut [0; 512]).is_err(), "it got a question");
        assert!(listener.accept().is_err(), "it got a connection");
        drop((other, listener));
        let _forwarder = start_forwarder().await;
        paths.apply(redirecting(2, &["lan"], LAN)).await.unwrap();
        for server in routers() {
            assert_eq!(ask_over_udp(server).await, SERVFAIL, "{server}");
        }
    });
}

/// The user's own server. Apps get the forwarder instead, and only that one asks it.
#[test]
#[ignore = "needs root in a disposable machine"]
fn questions_to_a_server_on_this_machine_are_redirected_too() {
    in_namespace(async || {
        let forwarder = start_forwarder().await;
        let paths = native_paths();
        for (revision, server) in [(1, "127.0.0.1:53"), (2, "[::1]:53")] {
            let server: SocketAddr = server.parse().unwrap();
            let own = UdpSocket::bind(server).await.unwrap();
            forwarder.set_plan(DnsPlan::default());
            let mut plan = redirecting(revision, &[], LAN);
            plan.dns.as_mut().unwrap().advertised = vec![server.ip()];
            paths.apply(plan).await.unwrap();
            assert_eq!(ask_over_udp(server).await, SERVFAIL, "{server}");
            assert_eq!(ask_over_tcp(server).await, [SERVFAIL; 2], "{server}");
            let mut buffer = [0; 512];
            assert!(own.try_recv(&mut buffer).is_err(), "{server} was asked");

            forwarder.set_plan(DnsPlan {
                other_servers: vec![Upstream {
                    server: server.ip(),
                    way: Way::Tunnel("lo".to_owned()),
                }],
                ..DnsPlan::default()
            });
            let answer = tokio::spawn(ask_over_udp(server));
            let (length, client) = own.recv_from(&mut buffer).await.unwrap();
            assert_eq!(&buffer[..length], QUESTION);
            own.send_to(SERVFAIL, client).await.unwrap();
            assert_eq!(answer.await.unwrap(), SERVFAIL);
        }
    });
}

/// The switch is there on some machines, and must not keep the plan from being applied.
#[test]
#[ignore = "needs root in a disposable machine"]
fn servers_with_an_ipv6_address_are_no_problem_without_ipv6_here() {
    in_namespace(async || {
        join_network();
        sh("sysctl -w net.ipv6.conf.lo.disable_ipv6=1");
        let _forwarder = start_forwarder().await;
        let paths = native_paths();
        let mut plan = redirecting(1, &["lan"], LAN);
        let range6 = "2001:db8:1::/64".parse().unwrap();
        plan.paths.push((range6, Path::Blocked));
        paths.apply(plan).await.unwrap();
        assert_eq!(ask_over_udp(routers()[0]).await, SERVFAIL);
        let over_ipv6 = TcpStream::connect((ROUTER6, 53)).await;
        assert!(over_ipv6.is_err());
    });
}

/// The forwarder was killed, and split DNS is turned off or Krtek removed.
#[test]
#[ignore = "needs root in a disposable machine"]
fn after_a_crash_nothing_leaves_and_then_the_networks_server_is_free() {
    in_namespace(async || {
        join_network();
        let forwarder = start_forwarder().await;
        let paths = native_paths();
        paths.apply(redirecting(1, &["lan"], LAN)).await.unwrap();
        drop((forwarder, paths));
        // Nobody would have removed these.
        sh(&format!("ip link add {DNS_INTERFACE} type dummy"));
        sh("ip addr add 192.0.0.53/32 dev lo scope host");
        sh("ip addr add fd6b:7274:656b::53/128 dev lo nodad");
        redirection_has_ended().await;
        assert_eq!(tables(), [true, true]);
        let sent = || sh("ip -s link show lan | tail -1");
        let before = sent();
        for server in [ROUTER, ROUTER6] {
            dig(&format!("+time=1 +tries=2 @{server}"));
            dig(&format!("+tcp +time=1 +tries=1 @{server}"));
        }
        assert_eq!(sent(), before);

        assert!(sh("ip addr show lo").contains("192.0.0.53"));
        forget_dns().unwrap();
        assert_eq!(tables(), [true, false]);
        assert!(!sh("ip addr show lo").contains("192.0.0.53"));
        assert!(!sh("ip addr show lo").contains("7274"));
        assert!(!sh("ip link").contains(DNS_INTERFACE));
        dig(&format!("+time=1 +tries=2 @{ROUTER6}"));
        assert_ne!(sent(), before);
        forget_dns().unwrap();
    });
}

/// NetworkManager does this when it sets DNS on the link.
#[test]
#[ignore = "needs root in a disposable machine"]
fn redirected_queries_do_not_need_the_addresses_of_the_link() {
    in_namespace(async || {
        join_network();
        let _forwarder = start_forwarder().await;
        let paths = native_paths();
        paths.apply(redirecting(1, &["lan"], LAN)).await.unwrap();
        sh(&format!("ip addr flush dev {DNS_INTERFACE}"));
        // The way to a server in a blocked range is gone with them, and is put back.
        for _ in 0..50 {
            if sh(&format!("ip route show table all dev {DNS_INTERFACE}")).contains(ROUTER) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        for server in routers() {
            assert_eq!(ask_over_udp(server).await, SERVFAIL, "{server}");
        }
    });
}

/// Namespaces on two links: a container, and somebody on the same network.
struct Neighbors;

impl Neighbors {
    fn new() -> Self {
        sh("sysctl -w net.ipv4.ip_forward=1");
        for (name, range) in [("container", "172.30.0"), ("stranger", "192.168.1")] {
            for command in [
                format!("ip netns add dns-{name}"),
                format!("ip link add {name} type veth peer name eth0 netns dns-{name}"),
                format!("ip addr add {range}.200/24 dev {name} && ip link set {name} up"),
                format!("ip -n dns-{name} addr add {range}.2/24 dev eth0"),
                format!("ip -n dns-{name} link set eth0 up"),
                format!("ip -n dns-{name} route add default via {range}.200"),
            ] {
                sh(&command);
            }
        }
        // Asked directly, the forwarder's own address has a way here too.
        sh("ip -n dns-stranger route add 192.0.0.53 via 192.168.1.200");
        Neighbors
    }

    /// Whether the forwarder has answered. It needs this thread, so somebody else waits.
    async fn is_answered(&self, name: &str, server: &str) -> bool {
        let dig = format!("ip netns exec dns-{name} dig +time=1 +tries=2 @{server} a.test");
        let asking = std::thread::spawn(move || sh(&format!("{dig} || true")));
        while !asking.is_finished() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        asking.join().unwrap().contains("SERVFAIL")
    }
}

impl Drop for Neighbors {
    fn drop(&mut self) {
        sh("ip netns del dns-container; ip netns del dns-stranger");
    }
}

#[test]
#[ignore = "needs root in a disposable machine"]
fn containers_may_use_the_forwarder_and_others_on_the_network_may_not() {
    in_namespace(async || {
        let neighbors = Neighbors::new();
        let _forwarder = start_forwarder().await;
        let paths = native_paths();
        let plan = redirecting(1, &["stranger"], "10.99.0.0/16");
        paths.apply(plan).await.unwrap();
        let forwarder = format!("{DNS_REDIRECT_ADDRESS4} -p {DNS_REDIRECT_PORT}");
        assert!(neighbors.is_answered("container", ROUTER).await);
        assert!(!neighbors.is_answered("stranger", ROUTER).await);
        assert!(!neighbors.is_answered("stranger", &forwarder).await);

        // It is the rules that stop them. Nobody repairs the table any more.
        drop(paths);
        redirection_has_ended().await;
        sh(&format!("nft flush chain inet {FIREWALL_TABLE} arriving"));
        assert!(neighbors.is_answered("stranger", &forwarder).await);
        // That redirection has ended with the process.
        assert!(!neighbors.is_answered("container", ROUTER).await);
    });
}
