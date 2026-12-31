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
/// `given` are the tunnel's addresses. Those that are not there at the first look don't count.
pub(crate) async fn until_lost(name: &str, given: &[IpAddr]) {
    static LOSSES: Mutex<Losses> = Mutex::new(Losses::new());
    let Ok(underlays) = Underlays::new() else {
        return std::future::pending().await;
    };
    let mut own = None;
    loop {
        let look = without_mtu(underlays.look(name).await);
        if own.is_none() {
            own = accepted(&look, given);
        }
        if own.as_mut().is_some_and(|own| own.is_lost(&look)) {
            break;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    let pause = LOSSES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .pause_after(Instant::now());
    tokio::time::sleep(pause).await;
}

/// The interface as it is at the first look. `None` if there is no answer.
fn accepted(look: &Look, given: &[IpAddr]) -> Option<Own> {
    let Look::There(seen) = look else {
        return None;
    };
    let is_there = |address: &&IpAddr| seen.addresses.contains(address);
    let addresses = given.iter().filter(is_there).copied().collect();
    Some(Own::new(Some(seen.link.clone()), addresses))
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
    fn only_addresses_that_were_there_at_first_can_be_lost() {
        let given = ips(&["10.64.0.2", "fc00::2"]);
        let there = |addresses| Look::There(seen(addresses));
        let mut own = accepted(&there(&["10.64.0.2"]), &given).unwrap();
        assert_eq!(own.addresses, given[..1]);
        assert!(!own.is_lost(&there(&["10.64.0.2"])) && !own.is_lost(&there(&["10.64.0.2"])));
        assert!(!own.is_lost(&there(&[])) && own.is_lost(&there(&[])));
        for look in [Look::Unknown, Look::Gone] {
            assert!(accepted(&look, &given).is_none());
        }
    }

    fn ip(arguments: &str) {
        let done = std::process::Command::new("ip")
            .args(arguments.split(' '))
            .status();
        assert!(done.unwrap().success(), "ip {arguments}");
    }

    #[test]
    #[ignore = "needs root in a disposable machine"]
    fn an_interface_of_mullvad_is_lost_without_its_address_or_when_it_is_down_not_with_another_mtu()
    {
        const NAME: &str = "krtek-test";
        const A_WHILE: Duration = Duration::from_secs(4);
        nix::sched::unshare(nix::sched::CloneFlags::CLONE_NEWNET).expect("needs root");
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            for command in ["addr flush dev krtek-test", "link set krtek-test down"] {
                ip("link add krtek-test type dummy");
                ip("addr add 10.64.0.2/32 dev krtek-test");
                ip("link set krtek-test up");
                let given = ips(&["10.64.0.2", "fc00::2"]);
                let lost = until_lost(NAME, &given);
                tokio::pin!(lost);
                assert!(tokio::time::timeout(A_WHILE, &mut lost).await.is_err());
                ip("link set krtek-test mtu 1300");
                assert!(tokio::time::timeout(A_WHILE, &mut lost).await.is_err());
                ip(command);
                let lost = tokio::time::timeout(Duration::from_secs(20), lost).await;
                assert!(lost.is_ok(), "ip {command}");
                ip("link del krtek-test");
            }
        });
    }
}
