//! Whether the tunnel's interface is still as the engine has made it. Another program can set it
//! down or take its addresses, and the handshakes go on without either.

use super::{
    retry_delay,
    underlay::{Underlay, Underlays},
};
use std::{
    net::IpAddr,
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

/// Longer than the longest pause, so that a program which does it again and again is not forgotten.
const FORGET_LOSSES: Duration = Duration::from_secs(5 * 60);

/// What the kernel says about the interface.
pub(super) enum Look {
    /// It has not answered. That says nothing about the interface.
    Unknown,
    Gone,
    There(Seen),
}

#[derive(Clone)]
pub(super) struct Seen {
    pub link: Underlay,
    pub is_up: bool,
    pub addresses: Vec<IpAddr>,
}

/// The interface of one connection.
pub(super) struct Own {
    /// As it was at the start. `None` until the kernel has said it once.
    made: Option<Underlay>,
    /// What the system had accepted, which can be less than what was asked for.
    addresses: Vec<IpAddr>,
    was_bad: bool,
}

impl Own {
    pub(super) fn new(made: Option<Underlay>, addresses: Vec<IpAddr>) -> Self {
        Self {
            made,
            addresses,
            was_bad: false,
        }
    }

    /// Whether it is lost for good, after one more look. One bad answer is not enough: an answer
    /// can be cut short while other programs change addresses.
    pub(super) fn is_lost(&mut self, look: &Look) -> bool {
        let is_bad = match look {
            Look::Unknown => return false,
            Look::Gone => true,
            Look::There(seen) => {
                let made = self.made.get_or_insert_with(|| seen.link.clone());
                !is_as_made(seen, made, &self.addresses)
            }
        };
        std::mem::replace(&mut self.was_bad, is_bad) && is_bad
    }
}

/// The same interface, up, and with every address that it was given. More of them do no harm.
fn is_as_made(seen: &Seen, made: &Underlay, given: &[IpAddr]) -> bool {
    let has = |address| seen.addresses.contains(address);
    seen.link == *made && seen.is_up && given.iter().all(has)
}

/// How often the interface was lost lately. A handshake doesn't reset it: every new connection has
/// one, also while some program takes each new interface apart.
pub(super) struct Losses {
    count: u32,
    last: Option<Instant>,
}

impl Losses {
    pub(super) const fn new() -> Self {
        Self {
            count: 0,
            last: None,
        }
    }

    /// How long to wait after one more loss.
    pub(super) fn pause_after(&mut self, now: Instant) -> Duration {
        let last = self.last.replace(now);
        if last.is_some_and(|last| now.duration_since(last) >= FORGET_LOSSES) {
            self.count = 0;
        }
        let pause = retry_delay(self.count);
        self.count = self.count.saturating_add(1);
        pause
    }
}

/// For Mullvad's tunnel. Its monitor only notices that nothing comes back, which takes more than two
/// minutes. Returns when the interface is lost, after a pause that grows with every loss: a new
/// connection asks Mullvad's servers.
///
/// `given` are the tunnel's addresses.
pub(crate) async fn until_lost(name: &str, given: &[IpAddr]) {
    static LOSSES: Mutex<Losses> = Mutex::new(Losses::new());
    watch(name, given).await;
    let pause = LOSSES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .pause_after(Instant::now());
    tokio::time::sleep(pause).await;
}

/// Returns as soon as the interface is lost.
async fn watch(name: &str, given: &[IpAddr]) {
    let Ok(underlays) = Underlays::new() else {
        return std::future::pending().await;
    };
    let mut own = mullvads(given);
    loop {
        let look = without_mtu(underlays.look(name).await);
        if own.is_lost(&look) {
            return;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}

/// Mullvad's interface, which has its IPv4 address from the start, or there would be no tunnel. So
/// one that is gone or empty at the first look is lost, too.
///
/// The IPv6 address doesn't count. It can go without anybody taking the tunnel apart: Krtek lowers
/// the MTU where large packets get lost, and below 1280 the kernel removes that address for good.
/// IPv4 goes on, and a new tunnel would only lose it again.
fn mullvads(given: &[IpAddr]) -> Own {
    let addresses = given.iter().filter(|address| address.is_ipv4());
    Own::new(None, addresses.copied().collect())
}

/// Mullvad's tunnel changes its MTU by itself once it has found the best one.
fn without_mtu(mut look: Look) -> Look {
    if let Look::There(seen) = &mut look {
        seen.link.mtu = None;
    }
    look
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ips(addresses: &[&str]) -> Vec<IpAddr> {
        addresses.iter().map(|ip| ip.parse().unwrap()).collect()
    }

    fn seen(addresses: &[&str]) -> Seen {
        let mut link = Underlay::default();
        link.mtu = Some(1420);
        Seen {
            link,
            is_up: true,
            addresses: ips(addresses),
        }
    }

    #[test]
    fn it_is_as_made_only_if_it_is_up_with_every_address_that_it_was_given() {
        const BOTH: &[&str] = &["10.50.0.2", "fd50::2"];
        let made = seen(BOTH);
        let down = Seen {
            is_up: false,
            ..seen(BOTH)
        };
        let mut smaller = seen(BOTH);
        smaller.link.mtu = Some(1280);
        for (now, given, expected) in [
            (seen(BOTH), BOTH, true),
            (seen(&["fe80::1", "10.50.0.2", "fd50::2"]), BOTH, true),
            (down, BOTH, false),
            (smaller, BOTH, false),
            (seen(&BOTH[..1]), BOTH, false),
            (seen(&BOTH[1..]), BOTH, false),
            (seen(&[]), BOTH, false),
            // Without IPv6 in the system, it has never had that one.
            (seen(&BOTH[..1]), &BOTH[..1], true),
        ] {
            let is_as_made = is_as_made(&now, &made.link, &ips(given));
            assert_eq!(is_as_made, expected, "{:?}, {given:?}", now.addresses);
        }
    }

    #[test]
    fn two_bad_answers_end_it_and_no_answer_never_does() {
        let good = || Look::There(seen(&["10.50.0.2"]));
        let stripped = || Look::There(seen(&[]));
        let is_lost = |looks: &[Look]| {
            let mut own = Own::new(Some(seen(&[]).link), ips(&["10.50.0.2"]));
            looks.iter().any(|look| own.is_lost(look))
        };
        assert!(is_lost(&[stripped(), stripped()]));
        assert!(is_lost(&[Look::Gone, Look::Gone]));
        assert!(is_lost(&[stripped(), Look::Unknown, stripped()]));
        assert!(!is_lost(&[stripped(), good(), stripped(), good()]));
        assert!(!is_lost(&[Look::Unknown, Look::Unknown, Look::Unknown]));
        assert!(!is_lost(&[stripped(), Look::Unknown, Look::Unknown]));
    }

    #[test]
    fn without_an_answer_at_the_start_the_first_one_is_what_was_made() {
        let mut own = Own::new(None, ips(&["10.50.0.2"]));
        let mut other = seen(&["10.50.0.2"]);
        assert!(!own.is_lost(&Look::Unknown));
        assert!(!own.is_lost(&Look::There(other.clone())));
        other.link.mtu = Some(1280);
        assert!(!own.is_lost(&Look::There(other.clone())));
        assert!(own.is_lost(&Look::There(other)));
    }

    #[test]
    fn it_can_be_lost_before_the_first_look() {
        for bad in [|| Look::Gone, || Look::There(seen(&[]))] {
            let given = ips(&["10.64.0.2"]);
            for mut own in [mullvads(&given), Own::new(None, given.clone())] {
                assert!(!own.is_lost(&bad()));
                assert!(!own.is_lost(&Look::Unknown));
                assert!(own.is_lost(&bad()));
            }
        }
    }

    #[test]
    fn the_pause_grows_until_nothing_was_lost_for_minutes() {
        let mut losses = Losses::new();
        let mut now = Instant::now();
        let mut lose_after = |seconds| {
            now += Duration::from_secs(seconds);
            losses.pause_after(now).as_secs()
        };
        let pauses = [0, 3, 4, 6, 10, 18, 32, 32].map(&mut lose_after);
        assert_eq!(pauses, [1, 2, 4, 8, 16, 30, 30, 30]);
        assert_eq!([299, 300, 3].map(lose_after), [30, 1, 2]);
    }

    #[test]
    fn only_the_ipv4_address_of_mullvads_tunnel_can_be_lost() {
        let given = ips(&["10.64.0.2", "fc00::2"]);
        let there = |addresses| Look::There(seen(addresses));
        let mut own = mullvads(&given);
        assert!(!own.is_lost(&there(&["10.64.0.2", "fc00::2"])));
        assert!(!own.is_lost(&there(&["10.64.0.2"])) && !own.is_lost(&there(&["10.64.0.2"])));
        assert!(!own.is_lost(&there(&["fc00::2"])) && own.is_lost(&there(&["fc00::2"])));
    }

    const NAME: &str = "krtek-test";
    /// Enough for the two looks that end it.
    const A_WHILE: Duration = Duration::from_secs(4);

    fn must(command: &str) {
        let done = std::process::Command::new("sh")
            .args(["-ec", command])
            .output()
            .unwrap();
        let error = String::from_utf8_lossy(&done.stderr);
        assert!(done.status.success(), "{command}: {error}");
    }

    /// Runs in a network of its own.
    fn in_namespace(test: impl AsyncFnOnce()) {
        nix::sched::unshare(nix::sched::CloneFlags::CLONE_NEWNET).expect("needs root");
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(test());
    }

    /// Mullvad's tunnel with both addresses, as the kernel and as GotaTun have it.
    async fn on_each_interface(test: impl AsyncFn(&[IpAddr])) {
        for add in [
            "link add krtek-test type wireguard",
            "tuntap add krtek-test mode tun",
        ] {
            must(&format!(
                "ip {add}; ip addr add 10.64.0.2/32 dev krtek-test
                 ip addr add fc00::2/128 dev krtek-test; ip link set krtek-test up"
            ));
            test(&ips(&["10.64.0.2", "fc00::2"])).await;
            must("ip link del krtek-test");
        }
    }

    async fn stays(lost: &mut std::pin::Pin<&mut impl Future<Output = ()>>) -> bool {
        tokio::time::timeout(A_WHILE, lost).await.is_err()
    }

    #[test]
    #[ignore = "needs root in a disposable machine"]
    fn mullvads_tunnel_is_lost_without_its_address_or_when_it_is_down() {
        in_namespace(async || {
            for command in [
                "ip addr flush dev krtek-test",
                "ip link set krtek-test down",
            ] {
                on_each_interface(async |given| {
                    let mut lost = std::pin::pin!(watch(NAME, given));
                    assert!(stays(&mut lost).await);
                    must(command);
                    let lost = tokio::time::timeout(A_WHILE, lost).await;
                    assert!(lost.is_ok(), "{command}");
                })
                .await;
            }
        });
    }

    /// Krtek lowers the MTU by itself after "Connected", and below 1280 the kernel takes the IPv6
    /// address. It doesn't come back with a larger one. Turning IPv6 off takes it, too.
    #[test]
    #[ignore = "needs root in a disposable machine"]
    fn mullvads_tunnel_stays_when_the_kernel_takes_its_ipv6_address() {
        in_namespace(async || {
            for (command, has_ipv6) in [
                ("ip link set krtek-test mtu 1300", true),
                ("ip link set krtek-test mtu 1200", false),
                (
                    "ip link set krtek-test mtu 1200; ip link set krtek-test mtu 1300",
                    false,
                ),
                (
                    "echo 1 > /proc/sys/net/ipv6/conf/krtek-test/disable_ipv6",
                    false,
                ),
            ] {
                on_each_interface(async |given| {
                    let mut lost = std::pin::pin!(watch(NAME, given));
                    assert!(stays(&mut lost).await);
                    must(command);
                    let Look::There(seen) = Underlays::new().unwrap().look(NAME).await else {
                        panic!("no interface");
                    };
                    assert!(seen.addresses.contains(&given[0]));
                    assert_eq!(seen.addresses.contains(&given[1]), has_ipv6, "{command}");
                    assert!(stays(&mut lost).await, "lost after: {command}");
                })
                .await;
            }
        });
    }

    #[test]
    #[ignore = "needs root in a disposable machine"]
    fn mullvads_tunnel_is_lost_when_it_was_taken_apart_before_the_first_look() {
        in_namespace(async || {
            for command in [
                "ip addr flush dev krtek-test",
                "ip link set krtek-test down",
                "ip link set krtek-test name other",
            ] {
                on_each_interface(async |given| {
                    must(command);
                    let lost = tokio::time::timeout(A_WHILE, watch(NAME, given));
                    assert!(lost.await.is_ok(), "{command}");
                    must("ip link show krtek-test || ip link set other name krtek-test");
                })
                .await;
            }
        });
    }
}
