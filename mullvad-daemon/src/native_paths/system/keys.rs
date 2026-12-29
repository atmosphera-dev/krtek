//! When to read the keys of the tunnel again. The file may be there and not be readable for a
//! moment, for example while its disk is slow to come back.

use std::time::Duration;
use tokio::time::Instant;

/// Until then nobody has to know.
const FIRST_PAUSES: [Duration; 3] = [
    Duration::from_secs(2),
    Duration::from_secs(3),
    Duration::from_secs(4),
];
const LONG_PAUSE: Duration = Duration::from_secs(5 * 60);

#[derive(Debug)]
pub struct KeyTries {
    failures: usize,
    next: Instant,
}

impl KeyTries {
    /// The keys could not be read for the first time.
    pub fn new(now: Instant) -> Self {
        Self {
            failures: 1,
            next: now + pause(1),
        }
    }

    /// They still can't be read. A try that something else has caused doesn't count.
    pub fn failed(&mut self, now: Instant) {
        if now >= self.next {
            self.failures = self.failures.saturating_add(1);
            self.next = now + pause(self.failures);
        }
    }

    pub fn next(&self) -> Instant {
        self.next
    }

    /// Long enough to tell the user.
    pub fn is_lasting(&self) -> bool {
        self.failures > FIRST_PAUSES.len()
    }
}

fn pause(failures: usize) -> Duration {
    FIRST_PAUSES
        .get(failures - 1)
        .copied()
        .unwrap_or(LONG_PAUSE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_more_tries_within_ten_seconds_and_then_every_five_minutes() {
        let start = Instant::now();
        let mut tries = KeyTries::new(start);
        let mut at = vec![];
        for lasting in [false, false, false, true, true] {
            assert_eq!(tries.is_lasting(), lasting);
            let next = tries.next();
            at.push((next - start).as_secs());
            tries.failed(next);
        }
        assert_eq!(at, [2, 5, 9, 309, 609]);
    }

    /// Many changes in a row must not use up the first tries, or put the next one off.
    #[test]
    fn a_try_because_of_a_change_leaves_the_others_as_they_are() {
        let start = Instant::now();
        let mut tries = KeyTries::new(start);
        let next = tries.next();
        for milliseconds in 0..1999 {
            tries.failed(start + Duration::from_millis(milliseconds));
        }
        assert_eq!(tries.next(), next);
        assert!(!tries.is_lasting());
    }
}
