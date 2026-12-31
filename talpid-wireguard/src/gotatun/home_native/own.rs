//! Whether the tunnel's interface is still as the engine has made it. Another program can set it
//! down or take its addresses, and the handshakes go on without either.

use super::{retry_delay, underlay::Underlay};
use std::{
    net::IpAddr,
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
#[derive(Default)]
pub(super) struct Losses {
    count: u32,
    last: Option<Instant>,
}

impl Losses {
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
        let mut losses = Losses::default();
        let mut now = Instant::now();
        let mut lose_after = |seconds| {
            now += Duration::from_secs(seconds);
            losses.pause_after(now).as_secs()
        };
        let pauses = [0, 3, 4, 6, 10, 18, 32, 32].map(&mut lose_after);
        assert_eq!(pauses, [1, 2, 4, 8, 16, 30, 30, 30]);
        assert_eq!([299, 300, 3].map(lose_after), [30, 1, 2]);
    }
}
