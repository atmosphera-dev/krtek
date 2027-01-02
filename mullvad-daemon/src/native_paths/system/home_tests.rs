//! The network where WireGuard pauses, in the kernel: its range goes directly there, and nowhere
//! else. Packets are counted at the other end of the cable.

use super::{
    tests::{in_namespace, sh},
    *,
};
use crate::{
    native_paths::{
        LocalNetworkRuntime,
        fixtures::{condition, home_policy},
    },
    settings::file_vault::FileVault,
};
use mullvad_types::{settings::local_network_access::LocalNetworkAccess, states::TargetState};
use std::net::UdpSocket;

const RANGE: &str = "10.4.0.0/16";
/// The DNS server on the cable, and a device behind the router.
const AT_HOME: [&str; 2] = ["10.4.10.53", "10.4.20.5"];
const NOTICED: Duration = Duration::from_secs(5);

/// The other end of the cable. Every address is there, so whatever the gate lets out arrives.
struct Cable {
    namespace: String,
}

impl Cable {
    fn new() -> Self {
        let cable = Self {
            namespace: format!("krtek-home-{}", uuid::Uuid::new_v4().simple()),
        };
        let namespace = &cable.namespace;
        // A veth itself counts as the link of a container, and a virtual LAN on it as a network.
        sh(&format!(
            "ip link set lo up
             ip netns add {namespace}
             ip link add wire type veth peer name far netns {namespace}
             ip link add link wire name lan type vlan id 5
             ip link set wire up; ip link set lan up
             far='ip -n {namespace}'
             $far link add link far name wan type vlan id 5
             $far link set far up; $far link set wan up
             for address in 10.4.10.1/24 10.4.10.53/24 192.168.77.1/24; do
                 $far addr add $address dev wan
             done
             ip netns exec {namespace} nft 'add table netdev count
                 add counter netdev count private
                 add chain netdev count seen {{ type filter hook ingress device wan priority 0; }}
                 add rule netdev count seen ip daddr {RANGE} counter name private'"
        ));
        cable
    }

    fn move_to(&self, address: &str, router: &str) {
        sh(&format!(
            "ip addr flush dev lan; ip addr add {address} dev lan
             ip route replace default via {router} dev lan"
        ));
    }

    /// The computer notices nothing but that its cable was unplugged for a moment.
    fn replug(&self) {
        let namespace = &self.namespace;
        sh(&format!(
            "ip -n {namespace} link set far down; ip -n {namespace} link set far up"
        ));
    }

    fn private_packets(&self) -> u64 {
        let namespace = &self.namespace;
        let counter = sh(&format!(
            "ip netns exec {namespace} nft list counter netdev count private"
        ));
        let mut words = counter.split_whitespace();
        words.find(|word| *word == "packets").expect("a counter");
        words.next().unwrap().parse().unwrap()
    }

    /// How many packets for the range arrive while programs try hard for this long.
    async fn arrive(&self, time: Duration) -> u64 {
        let before = self.private_packets();
        let end = Instant::now() + time;
        while Instant::now() < end {
            for is_bound in [false, true] {
                for address in AT_HOME {
                    send(address, is_bound);
                }
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        self.private_packets() - before
    }
}

impl Drop for Cable {
    fn drop(&mut self) {
        sh(&format!(
            "ip netns del {}; ip link del wire",
            self.namespace
        ));
    }
}

/// `is_bound`: from a socket that skips the routing rules.
fn send(address: &str, is_bound: bool) {
    let socket = UdpSocket::bind("0.0.0.0:0").unwrap();
    if is_bound {
        let _ = socket2::SockRef::from(&socket).bind_device(Some(b"lan"));
    }
    let _ = socket.send_to(b"private", (address, 9));
}

/// Does what the daemon does whenever it is told to, until the ranges go directly or no longer.
async fn becomes_direct(
    runtime: &mut LocalNetworkRuntime,
    saved: &LocalNetworkAccess,
    expected: bool,
) {
    let (target, phase) = (TargetState::Unsecured, TunnelPhase::Disconnected);
    let changed = async {
        while runtime.status().ranges_direct != expected {
            let pause = Duration::from_millis(20);
            if tokio::time::timeout(pause, runtime.notifications().0)
                .await
                .is_ok()
            {
                runtime.internal_update(saved, target, phase).await;
            }
        }
    };
    let changed = tokio::time::timeout(NOTICED, changed).await;
    assert!(changed.is_ok(), "never became {expected}");
}

#[test]
#[ignore = "needs root in a disposable machine"]
fn the_range_goes_directly_at_home_and_nowhere_else_whether_or_not_the_tunnel_is_on() {
    const MOMENT: Duration = Duration::from_millis(500);
    in_namespace(async || {
        let cable = Cable::new();
        for enabled in [true, false] {
            let mut saved = home_policy(&[RANGE]);
            saved.home_tunnels[0].enabled = enabled;
            saved.home_tunnels[0].conditions = condition(RANGE);
            let vault = Arc::new(FileVault::new(std::env::temp_dir()));
            let mut runtime = LocalNetworkRuntime::new(&saved, vault).unwrap();
            cable.move_to("10.4.10.104/24", "10.4.10.1");
            runtime.block().await;
            assert_eq!(cable.arrive(MOMENT).await, 0, "nobody has looked yet");
            runtime.observe_networks();
            for _ in 0..2 {
                becomes_direct(&mut runtime, &saved, true).await;
                assert!(cable.arrive(MOMENT).await > 0, "at home, on: {enabled}");

                // Still with the address of home. The daemon hears of nothing: the kernel closes it.
                cable.replug();
                assert_eq!(cable.arrive(MOMENT).await, 0, "another network");
                cable.move_to("192.168.77.20/24", "192.168.77.1");
                becomes_direct(&mut runtime, &saved, false).await;
                assert_eq!(cable.arrive(MOMENT).await, 0, "in the cafe, on: {enabled}");
                cable.move_to("10.4.10.104/24", "10.4.10.1");
            }
            becomes_direct(&mut runtime, &saved, true).await;
            runtime.shutdown().await.unwrap();
        }
    });
}
