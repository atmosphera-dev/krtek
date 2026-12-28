//! When to ask a server that may be gone.
//!
//! The engine asks for 90 seconds and then never again until an app sends something. A phone
//! must come back by itself, but every packet costs battery, also at night with the server off.

use std::time::Duration;

const MINUTE: Duration = Duration::from_secs(60);
/// The first search is the engine's own. A server that restarts is back within it.
const FIRST_SEARCH: Duration = Duration::from_secs(90);
/// Three requests are enough to find a server that is back.
const LATER_SEARCH: Duration = Duration::from_secs(12);
const PAUSES: [Duration; 5] = [
    MINUTE,
    MINUTE.saturating_mul(2),
    MINUTE.saturating_mul(4),
    MINUTE.saturating_mul(8),
    LONGEST_PAUSE,
];
const LONGEST_PAUSE: Duration = MINUTE.saturating_mul(15);
/// A tunnel without traffic and keepalives never asks. This is how old "Connected" can be.
const CHECK_AFTER: Duration = LONGEST_PAUSE;
/// Without a persistent keepalive the engine sends nothing by itself, not even the request for
/// the first handshake. It gets this one, in seconds, until the server has answered.
const KEEPALIVE_UNTIL_ANSWERED: u16 = 25;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::gotatun) enum Step {
    Wait,
    /// Ask whether the server is still there.
    Ask,
    /// Nobody answers. Send nothing until an app does.
    BeQuiet,
    /// Look the server up again and connect.
    StartOver,
}

/// Times count from the beginning of the connection.
#[derive(Debug, Default)]
pub(in crate::gotatun) struct Patience {
    unanswered: u32,
    answered_at: Duration,
    quiet_since: Option<Duration>,
}

impl Patience {
    /// For another connection after `unanswered` searches.
    pub(in crate::gotatun) fn after(unanswered: u32) -> Self {
        Self {
            unanswered,
            ..Default::default()
        }
    }

    /// There is no connection to ask with.
    #[cfg(any(target_os = "android", test))]
    pub(in crate::gotatun) fn without_connection(unanswered: u32) -> Self {
        Self {
            unanswered: unanswered.saturating_add(1),
            quiet_since: Some(Duration::ZERO),
            ..Default::default()
        }
    }

    pub(in crate::gotatun) fn unanswered(&self) -> u32 {
        self.unanswered
    }

    pub(in crate::gotatun) fn answered(&mut self, now: Duration) {
        *self = Self {
            answered_at: now,
            ..Default::default()
        };
    }

    /// `waiting` tells how long a request has been without an answer.
    pub(in crate::gotatun) fn step(&mut self, now: Duration, waiting: Option<Duration>) -> Step {
        if let Some(since) = self.quiet_since {
            return if now.saturating_sub(since) >= pause(self.unanswered) {
                Step::StartOver
            } else {
                Step::Wait
            };
        }
        match waiting {
            Some(waiting) if waiting >= self.search() => {
                self.unanswered = self.unanswered.saturating_add(1);
                self.quiet_since = Some(now);
                Step::BeQuiet
            }
            Some(_) => Step::Wait,
            None if now.saturating_sub(self.answered_at) >= CHECK_AFTER => {
                self.answered_at = now;
                Step::Ask
            }
            None => Step::Wait,
        }
    }

    fn search(&self) -> Duration {
        match self.unanswered {
            0 => FIRST_SEARCH,
            _ => LATER_SEARCH,
        }
    }
}

fn pause(unanswered: u32) -> Duration {
    let index = usize::try_from(unanswered.saturating_sub(1)).unwrap_or(usize::MAX);
    PAUSES.get(index).copied().unwrap_or(LONGEST_PAUSE)
}

/// What the profile asks for once the server has answered.
pub(in crate::gotatun) fn own_keepalive(configured: Option<u16>) -> Option<u16> {
    configured.filter(|seconds| *seconds != 0)
}

pub(in crate::gotatun) fn keepalive_until_answered(configured: Option<u16>) -> Option<u16> {
    own_keepalive(configured).or(Some(KEEPALIVE_UNTIL_ANSWERED))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: Duration = Duration::from_secs(1);

    /// Requests per hour, and when the searches began, with a server that never answers.
    fn search_in_vain(hours: u32) -> (Vec<usize>, Vec<u64>) {
        let (mut sent, mut begins) = (vec![0; hours as usize], vec![]);
        let (mut unanswered, mut start) = (0, Duration::ZERO);
        while start < 60 * MINUTE * hours {
            begins.push(start.as_secs());
            let mut patience = Patience::after(unanswered);
            let mut asks = true;
            for second in 0.. {
                let now = second * SECOND;
                let hour = (start + now).as_secs() / 3600;
                // The engine sends a request every five seconds.
                if asks
                    && second % 5 == 0
                    && let Some(sent) = sent.get_mut(hour as usize)
                {
                    *sent += 1;
                }
                match patience.step(now, Some(now)) {
                    Step::BeQuiet => asks = false,
                    Step::StartOver => {
                        unanswered = patience.unanswered();
                        start += now;
                        break;
                    }
                    step => assert_eq!(step, Step::Wait),
                }
            }
        }
        (sent, begins)
    }

    #[test]
    fn a_server_that_stays_away_costs_little() {
        let (sent, begins) = search_in_vain(8);
        assert_eq!(&begins[..6], [0, 150, 282, 534, 1026, 1938]);
        assert!(begins[6..].windows(2).all(|w| w[1] - w[0] == 912));
        assert_eq!(sent[0], 19 + 6 * 3);
        assert!(sent[1..].iter().all(|sent| *sent <= 12), "{sent:?}");
    }

    #[test]
    fn a_quiet_tunnel_is_checked_now_and_then() {
        let mut patience = Patience::default();
        patience.answered(SECOND);
        let mut checks = vec![];
        for second in 1..=3600 {
            let now = second * SECOND;
            match patience.step(now, None) {
                Step::Ask => {
                    checks.push(second);
                    patience.answered(now);
                }
                step => assert_eq!(step, Step::Wait),
            }
        }
        assert_eq!(checks, [901, 1801, 2701]);
    }

    #[test]
    fn an_answer_ends_the_search_at_any_time() {
        let mut patience = Patience::after(4);
        assert_eq!(patience.step(5 * SECOND, Some(5 * SECOND)), Step::Wait);
        assert_eq!(patience.step(12 * SECOND, Some(12 * SECOND)), Step::BeQuiet);
        assert_eq!(patience.unanswered(), 5);
        // An app has sent something, and the server is back.
        patience.answered(20 * SECOND);
        assert_eq!(patience.unanswered(), 0);
        assert_eq!(patience.step(21 * SECOND, None), Step::Wait);
        let gone = 100 * SECOND;
        assert_eq!(patience.step(gone, Some(89 * SECOND)), Step::Wait);
        assert_eq!(patience.step(gone, Some(FIRST_SEARCH)), Step::BeQuiet);
    }

    #[test]
    fn a_failed_connection_is_tried_again_after_a_pause() {
        let mut patience = Patience::without_connection(0);
        assert_eq!(patience.step(59 * SECOND, None), Step::Wait);
        assert_eq!(patience.step(MINUTE, None), Step::StartOver);
        assert_eq!(patience.unanswered(), 1);
        assert_eq!(pause(u32::MAX), LONGEST_PAUSE);
    }

    #[test]
    fn every_tunnel_asks_the_server_by_itself_until_it_answers() {
        for none in [None, Some(0)] {
            assert_eq!(keepalive_until_answered(none), Some(25));
            assert_eq!(own_keepalive(none), None);
        }
        assert_eq!(keepalive_until_answered(Some(7)), Some(7));
        assert_eq!(own_keepalive(Some(7)), Some(7));
    }
}
