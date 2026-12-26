//! The DNS forwarder's link and sockets on a real kernel, in a network namespace of its own.
//!
//!     cargo test -p krtek-native-paths --test dns -- --ignored --test-threads 1
#![cfg(target_os = "linux")]

use krtek_native_paths::{
    DnsForwarder, DnsPlan, Error, Upstream, Way,
    names::{DNS_ADDRESS, DNS_INTERFACE, DNS_REDIRECT_ADDRESS4, DNS_REDIRECT_ADDRESS6},
};
use std::{
    net::IpAddr,
    process::Command,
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
    String::from_utf8_lossy(&done.stdout).trim().to_owned()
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

fn addresses() -> [IpAddr; 3] {
    [
        DNS_ADDRESS.into(),
        DNS_REDIRECT_ADDRESS4.into(),
        DNS_REDIRECT_ADDRESS6.into(),
    ]
}

async fn ask_over_udp(server: IpAddr) -> Vec<u8> {
    let any = if server.is_ipv4() {
        "0.0.0.0:0"
    } else {
        "[::]:0"
    };
    let socket = UdpSocket::bind(any).await.unwrap();
    socket.connect((server, 53)).await.unwrap();
    socket.send(QUESTION).await.unwrap();
    let mut answer = vec![0; 512];
    let received = tokio::time::timeout(Duration::from_secs(10), socket.recv(&mut answer));
    let length = received.await.expect("an answer").unwrap();
    answer.truncate(length);
    answer
}

/// Two questions on one connection.
async fn ask_over_tcp(server: IpAddr) -> [Vec<u8>; 2] {
    let mut stream = TcpStream::connect((server, 53)).await.unwrap();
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
        let forwarder = DnsForwarder::start().await.unwrap();
        for address in addresses() {
            assert_eq!(ask_over_udp(address).await, SERVFAIL, "{address}");
            assert_eq!(ask_over_tcp(address).await, [SERVFAIL; 2], "{address}");
        }
        let link = sh(&format!("ip link show {DNS_INTERFACE}"));
        assert!(link.contains("UP") && !link.contains("MULTICAST"), "{link}");

        let second = DnsForwarder::start().await;
        assert!(matches!(second, Err(Error::DnsLink(_))));

        drop(forwarder);
        tokio::task::yield_now().await;
        assert_eq!(sh("ip link; ip addr; ip -6 route show table all"), before);
        drop(DnsForwarder::start().await.unwrap());
    });
}

#[test]
#[ignore = "needs root in a disposable machine"]
fn without_ipv6_it_answers_over_ipv4() {
    in_namespace(async || {
        sh("sysctl -w net.ipv6.conf.default.disable_ipv6=1");
        let _forwarder = DnsForwarder::start().await.unwrap();
        for address in &addresses()[..2] {
            assert_eq!(ask_over_udp(*address).await, SERVFAIL);
        }
    });
}

/// The server could be reached over the loopback link.
#[test]
#[ignore = "needs root in a disposable machine"]
fn a_server_is_not_asked_on_another_way() {
    in_namespace(async || {
        sh("ip addr add 192.0.2.1/32 dev lo");
        let server = UdpSocket::bind("192.0.2.1:53").await.unwrap();
        let forwarder = DnsForwarder::start().await.unwrap();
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
            assert_eq!(ask_over_udp(DNS_ADDRESS.into()).await, SERVFAIL);
        }
        let mut buffer = [0; 512];
        assert!(server.try_recv(&mut buffer).is_err());

        // The right one, so the server does hear questions.
        forwarder.set_plan(plan("lo"));
        let answer = tokio::spawn(ask_over_udp(DNS_ADDRESS.into()));
        let (length, client) = server.recv_from(&mut buffer).await.unwrap();
        assert_eq!(&buffer[..length], QUESTION);
        server.send_to(SERVFAIL, client).await.unwrap();
        assert_eq!(answer.await.unwrap(), SERVFAIL);
    });
}

/// More questions than are handled at the same time, all for a server that never answers.
#[test]
#[ignore = "needs root in a disposable machine"]
fn many_open_questions_do_not_stop_it() {
    in_namespace(async || {
        sh("ip addr add 192.0.2.1/32 dev lo");
        let _silent = UdpSocket::bind("192.0.2.1:53").await.unwrap();
        let forwarder = DnsForwarder::start().await.unwrap();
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
        assert_eq!(ask_over_udp(DNS_ADDRESS.into()).await, SERVFAIL);
        println!("answered after {:?}", started.elapsed());
    });
}
