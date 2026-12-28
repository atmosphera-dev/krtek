//! What a connection does about a server that may be gone. [`Patience`] says when, as on Android.
//! Here a system can also lose its network or sleep, which says nothing about the server.

use std::time::Duration;

use talpid_time::Instant;

use crate::gotatun::home_carrier::{
    patience::{Patience, Step},
    requests::is_silent,
};

/// More than a timer can be late.
const SHORTEST_SLEEP: Duration = Duration::from_secs(2);

/// What a connection sees, once a second.
#[derive(Clone, Copy, Debug)]
pub(super) struct Seen {
    /// Time since the connection began, with the sleep of the system.
    pub now: Duration,
    /// How long a request has been without an answer.
    pub waiting: Option<Duration>,
    /// There was a new handshake.
    pub answered: bool,
    /// There is a network to send on.
    pub online: bool,
    /// The system has slept.
    pub slept: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Next {
    Wait,
    /// Ask whether the server is still there.
    Ask,
    /// Send nothing until an app does.
    BeQuiet,
    /// Look the server up again and connect, after this many searches in vain.
    StartOver(u32),
}

pub(super) struct Search {
    patience: Patience,
    quiet: bool,
    /// The network was away or the system asleep, so the silence may have had that reason.
    excused: bool,
    silent: bool,
}

impl Search {
    /// For a connection after `unanswered` searches.
    pub(super) fn after(unanswered: u32) -> Self {
        Self {
            patience: Patience::after(unanswered),
            quiet: false,
            excused: false,
            silent: false,
        }
    }

    pub(super) fn next(&mut self, seen: Seen) -> Next {
        if seen.answered {
            self.patience.answered(seen.now);
            self.quiet = false;
        }
        self.excused |= !seen.online || seen.slept;
        let silent = self.quiet || is_silent(seen.waiting);
        self.silent = silent || !seen.online;
        if !seen.online {
            return Next::Wait;
        }
        if self.excused && silent {
            return Next::StartOver(0);
        }
        // A request that is still waiting has been waiting for part of that time.
        self.excused &= seen.waiting.is_some();
        match self.patience.step(seen.now, seen.waiting) {
            Step::Wait => Next::Wait,
            Step::Ask => Next::Ask,
            Step::BeQuiet => {
                self.quiet = true;
                Next::BeQuiet
            }
            Step::StartOver => Next::StartOver(self.patience.unanswered()),
        }
    }

    /// Nothing is sent now unless an app sends something.
    pub(super) fn is_quiet(&self) -> bool {
        self.quiet
    }

    /// The server can't be reached, as far as anybody can tell.
    pub(super) fn is_silent(&self) -> bool {
        self.silent
    }
}

/// Notices that the system has slept. Only one of the two clocks goes on meanwhile.
pub(super) struct SleepWatch {
    all: Instant,
    awake: std::time::Instant,
}

impl SleepWatch {
    pub(super) fn start() -> Self {
        Self {
            all: Instant::now(),
            awake: std::time::Instant::now(),
        }
    }

    /// Since the last time that this was asked.
    pub(super) fn has_slept(&mut self) -> bool {
        let last = std::mem::replace(self, Self::start());
        let all = self.all.duration_since(last.all);
        was_asleep(all, self.awake.duration_since(last.awake))
    }
}

fn was_asleep(all: Duration, awake: Duration) -> bool {
    all.saturating_sub(awake) >= SHORTEST_SLEEP
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seconds(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    /// Online and awake, with a request that has been waiting for so long.
    fn seen(now: u64, waiting: Option<u64>) -> Seen {
        Seen {
            now: seconds(now),
            waiting: waiting.map(seconds),
            answered: false,
            online: true,
            slept: false,
        }
    }

    /// A connection whose server was there, and then has not answered for the first 90 seconds.
    fn quiet() -> Search {
        let mut search = Search::after(0);
        let first = Seen {
            answered: true,
            ..seen(1, None)
        };
        assert_eq!(search.next(first), Next::Wait);
        assert!(!search.is_silent());
        assert_eq!(search.next(seen(22, Some(12))), Next::Wait);
        assert!(search.is_silent() && !search.is_quiet());
        assert_eq!(search.next(seen(100, Some(90))), Next::BeQuiet);
        assert!(search.is_silent() && search.is_quiet());
        search
    }

    #[test]
    fn a_pause_ends_with_the_next_attempt() {
        let mut search = quiet();
        assert_eq!(search.next(seen(159, None)), Next::Wait);
        assert!(search.is_silent());
        assert_eq!(search.next(seen(160, None)), Next::StartOver(1));
        // The next search is shorter, and the pause after it longer.
        let mut search = Search::after(1);
        assert_eq!(search.next(seen(11, Some(11))), Next::Wait);
        assert_eq!(search.next(seen(12, Some(12))), Next::BeQuiet);
        assert_eq!(search.next(seen(131, None)), Next::Wait);
        assert_eq!(search.next(seen(132, None)), Next::StartOver(2));
    }

    #[test]
    fn an_answer_to_an_app_ends_the_pause() {
        let mut search = quiet();
        // The engine asks for the app, and this connection lets it.
        assert_eq!(search.next(seen(120, Some(1))), Next::Wait);
        let answer = Seen {
            answered: true,
            ..seen(121, None)
        };
        assert_eq!(search.next(answer), Next::Wait);
        assert!(!search.is_quiet() && !search.is_silent());
        assert_eq!(search.next(seen(500, None)), Next::Wait);
    }

    #[test]
    fn after_sleep_or_a_lost_network_a_pause_is_over_at_once() {
        let slept = |now| Seen {
            slept: true,
            ..seen(now, None)
        };
        let offline = |now| Seen {
            online: false,
            ..seen(now, None)
        };
        assert_eq!(quiet().next(slept(101)), Next::StartOver(0));

        let mut search = quiet();
        assert_eq!(search.next(offline(101)), Next::Wait);
        // However long that takes.
        assert_eq!(search.next(offline(5000)), Next::Wait);
        assert_eq!(search.next(seen(5001, None)), Next::StartOver(0));

        // The network often comes a moment after the system.
        let mut search = quiet();
        let both = Seen {
            online: false,
            ..slept(101)
        };
        assert_eq!(search.next(both), Next::Wait);
        assert_eq!(search.next(seen(102, None)), Next::StartOver(0));
    }

    #[test]
    fn time_without_a_network_or_awake_does_not_count_against_the_server() {
        for lost in [
            Seen {
                online: false,
                ..seen(200, Some(100))
            },
            Seen {
                online: false,
                slept: true,
                ..seen(200, Some(100))
            },
        ] {
            let mut search = Search::after(0);
            assert_eq!(search.next(lost), Next::Wait);
            assert!(search.is_silent());
            assert_eq!(search.next(seen(201, Some(101))), Next::StartOver(0));
        }
        let mut search = Search::after(0);
        let slept = Seen {
            slept: true,
            ..seen(200, Some(100))
        };
        assert_eq!(search.next(slept), Next::StartOver(0));
    }

    #[test]
    fn a_short_sleep_does_not_count_against_the_server_either() {
        let slept = Seen {
            slept: true,
            ..seen(11, Some(11))
        };
        let mut search = Search::after(4);
        assert_eq!(search.next(slept), Next::Wait);
        assert_eq!(search.next(seen(12, Some(12))), Next::StartOver(0));

        // The server has answered that request, so the next one counts in full.
        let mut search = Search::after(4);
        assert_eq!(search.next(slept), Next::Wait);
        let answer = Seen {
            answered: true,
            ..seen(12, None)
        };
        assert_eq!(search.next(answer), Next::Wait);
        assert_eq!(search.next(seen(112, Some(89))), Next::Wait);
        assert_eq!(search.next(seen(113, Some(90))), Next::BeQuiet);
    }

    #[test]
    fn a_connection_that_works_outlives_sleep_and_a_lost_network() {
        let mut search = Search::after(0);
        let mut now = seen(1, None);
        now.answered = true;
        assert_eq!(search.next(now), Next::Wait);
        for (online, slept) in [(false, false), (true, false), (true, true)] {
            let now = Seen {
                online,
                slept,
                ..seen(60, Some(3))
            };
            assert_eq!(search.next(now), Next::Wait);
            assert_eq!(search.is_silent(), !online);
        }
        // It was long ago, so the server is asked. That does not end the connection.
        let later = Seen {
            slept: true,
            ..seen(5000, None)
        };
        assert_eq!(search.next(later), Next::Ask);
        assert!(!search.is_silent());
    }

    #[test]
    fn an_unused_tunnel_asks_every_15_minutes() {
        let mut search = Search::after(0);
        let first = Seen {
            answered: true,
            ..seen(1, None)
        };
        assert_eq!(search.next(first), Next::Wait);
        assert_eq!(search.next(seen(900, None)), Next::Wait);
        assert_eq!(search.next(seen(901, None)), Next::Ask);
        assert_eq!(search.next(seen(902, Some(1))), Next::Wait);
        // The search begins with that request.
        assert_eq!(search.next(seen(991, Some(90))), Next::BeQuiet);
    }

    #[test]
    fn only_a_clock_that_stood_still_means_sleep() {
        assert!(!was_asleep(seconds(1), seconds(1)));
        assert!(!was_asleep(seconds(60), seconds(60)), "only late");
        assert!(!was_asleep(seconds(1), seconds(2)));
        assert!(was_asleep(seconds(3), seconds(1)));
        assert!(!SleepWatch::start().has_slept());
    }
}
