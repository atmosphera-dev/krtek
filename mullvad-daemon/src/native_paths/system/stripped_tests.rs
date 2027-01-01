//! Another program takes the tunnel's interface apart while it is connected, as "Disconnect" in a
//! network menu does. With a real WireGuard server.

use super::{
    lost_server_tests::{AT_ONCE, Client, Server, must, start, start_with},
    tests::{in_namespace, sh},
    *,
};
use mullvad_types::settings::local_network_access::home_tunnel::HomeTunnel;
use std::net::UdpSocket;

/// In the range of the tunnel: the server itself, and one that only a leak would reach.
const PRIVATE: [&str; 2] = ["10.50.0.1:9", "10.4.0.1:9"];

/// Counts what arrives from the range without being in the tunnel. The way there is open but for
/// Krtek.
fn count_plain_packets(server: &Server) {
    let namespace = &server.namespace;
    must(&format!(
        "ip route add default via 198.51.100.22 dev cable
         ip netns exec {namespace} nft 'add table netdev plain
             add counter netdev plain private
             add chain netdev plain seen {{ type filter hook ingress device far priority 0; }}
             add rule netdev plain seen ip daddr 10.0.0.0/8 counter name private'"
    ));
}

fn plain_packets(server: &Server) -> u64 {
    let namespace = &server.namespace;
    let counter = sh(&format!(
        "ip netns exec {namespace} nft list counter netdev plain private"
    ));
    let mut words = counter.split_whitespace();
    words.find(|word| *word == "packets").expect("a counter");
    words.next().unwrap().parse().unwrap()
}

/// As the kernel sends them, and from a socket that skips the routing rules.
fn send_to_the_range() {
    for is_bound in [false, true] {
        let socket = UdpSocket::bind("0.0.0.0:0").unwrap();
        if is_bound {
            let _ = socket2::SockRef::from(&socket).bind_device(Some(b"cable"));
        }
        for address in PRIVATE {
            let _ = socket.send_to(b"private", address);
        }
    }
}

async fn keep_sending() {
    loop {
        send_to_the_range();
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
}

#[test]
#[ignore = "needs root in a disposable machine"]
fn a_tunnel_that_was_taken_apart_ends_and_is_made_again_without_a_leak() {
    in_namespace(async || {
        let (server, mut client) = start().await;
        count_plain_packets(&server);
        let programs = tokio::spawn(keep_sending());
        for command in [
            "ip addr flush dev krtek-wg",
            "ip link set krtek-wg down",
            "ip link del krtek-wg",
        ] {
            must(command);
            client.becomes(false, AT_ONCE).await;
            let problem = client.status.borrow().wireguard_problem;
            assert_eq!(problem, Some(HomeTunnelProblem::SystemRefused), "{command}");
            client.becomes(true, AT_ONCE).await;
            let interface = sh("ip addr show up dev krtek-wg");
            assert!(interface.contains("inet 10.50.0.2/"), "{command}");
        }
        assert_eq!(plain_packets(&server), 0);
        programs.abort();
        let _ = programs.await;
        // Without Krtek they do arrive.
        client.stop().await;
        send_to_the_range();
        assert_ne!(plain_packets(&server), 0);
    });
}

/// Longer than two looks and the first pauses.
const A_WHILE: Duration = Duration::from_secs(15);

async fn stays_connected(client: &mut Client) {
    let ends = client
        .status
        .wait_for(|status| !matches!(status.wireguard, Some(HomeTunnelState::Connected { .. })));
    assert!(tokio::time::timeout(A_WHILE, ends).await.is_err());
}

fn add_ipv6(tunnel: &mut HomeTunnel) {
    tunnel.addresses.push("fd50::2/128".parse().unwrap());
}

fn has_ipv6() -> bool {
    sh("ip addr show dev krtek-wg").contains("inet6 fd50::2/")
}

/// The kernel takes the IPv6 address then. The new interface comes without one.
#[test]
#[ignore = "needs root in a disposable machine"]
fn turning_ipv6_off_costs_one_connection_and_not_more() {
    in_namespace(async || {
        let (_server, mut client) = start_with(add_ipv6).await;
        stays_connected(&mut client).await;
        assert!(has_ipv6());
        must("echo 1 > /proc/sys/net/ipv6/conf/all/disable_ipv6");
        assert!(!has_ipv6());
        client.becomes(false, AT_ONCE).await;
        client.becomes(true, AT_ONCE).await;
        stays_connected(&mut client).await;
        client.stop().await;
    });
}

/// Below 1280 the kernel has no IPv6 on an interface.
#[test]
#[ignore = "needs root in a disposable machine"]
fn a_small_mtu_is_no_loss_of_the_ipv6_address() {
    in_namespace(async || {
        let small = |tunnel: &mut HomeTunnel| {
            add_ipv6(tunnel);
            tunnel.mtu = Some(1200);
        };
        let (_server, mut client) = start_with(small).await;
        assert!(!has_ipv6());
        stays_connected(&mut client).await;
        client.stop().await;
    });
}
