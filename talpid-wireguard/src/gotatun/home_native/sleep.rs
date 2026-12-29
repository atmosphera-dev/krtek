//! Notices that the system has slept.
//!
//! Two clocks tell it: only one of them goes on meanwhile. In a light sleep both can go on. But
//! systemd-logind tells about every sleep that it starts, if there is one.

use std::time::Duration;
use talpid_time::Instant;
use tokio::sync::watch;

/// More than a timer can be late.
const SHORTEST_SLEEP: Duration = Duration::from_secs(2);
/// The clocks and systemd-logind don't tell at the same moment. Within this time it is the same sleep.
const SAME_WAKE: Duration = Duration::from_secs(10);
/// How often the clocks are compared for somebody who only waits, and has something to do then.
const CHECK_INTERVAL: Duration = Duration::from_secs(1);
/// The same for somebody who has nothing to do. An old sleep must not count as a new one later.
const IDLE_CHECK_INTERVAL: Duration = Duration::from_secs(60);

/// Tells whether the system has slept since the last time that somebody asked.
pub struct SleepWatch {
    start: Instant,
    all: Instant,
    /// Tokio's clock, so that both go on together in tests that move it.
    awake: tokio::time::Instant,
    /// Changes with every wake that systemd-logind tells.
    told: watch::Receiver<u64>,
    wakes: Wakes,
}

impl SleepWatch {
    /// Only what comes after this counts.
    pub fn start() -> Self {
        Self::listening_to(talpid_dbus::logind::wakes())
    }

    fn listening_to(told: watch::Receiver<u64>) -> Self {
        Self {
            start: Instant::now(),
            all: Instant::now(),
            awake: tokio::time::Instant::now(),
            told,
            wakes: Wakes::default(),
        }
    }

    /// Since the last time that this was asked. Each sleep counts once.
    pub fn has_slept(&mut self) -> bool {
        let (all, awake) = (Instant::now(), tokio::time::Instant::now());
        let by_clocks = was_asleep(all.duration_since(self.all), awake - self.awake);
        (self.all, self.awake) = (all, awake);
        // In one step, or what comes in between would be lost.
        let is_told = self.told.borrow_and_update().has_changed();
        self.wakes
            .is_new(all.duration_since(self.start), by_clocks || is_told)
    }

    /// What has been until now doesn't count any more. Whoever still tells the last sleep doesn't
    /// make it a new one.
    pub(super) fn forget(&mut self) {
        let _ = self.has_slept();
    }

    /// Ends after the next sleep. For somebody who doesn't look regularly anyway.
    pub async fn woke(&mut self, has_to_do: bool) {
        let interval = match has_to_do {
            true => CHECK_INTERVAL,
            false => IDLE_CHECK_INTERVAL,
        };
        while !self.has_slept() {
            tokio::select! {
                Ok(()) = self.told.changed() => self.told.mark_changed(),
                () = tokio::time::sleep(interval) => (),
            }
        }
    }
}

fn was_asleep(all: Duration, awake: Duration) -> bool {
    all.saturating_sub(awake) >= SHORTEST_SLEEP
}

#[derive(Default)]
struct Wakes {
    /// Time since the start.
    last: Option<Duration>,
}

impl Wakes {
    /// Whether somebody has told a sleep that did not count yet.
    fn is_new(&mut self, now: Duration, is_told: bool) -> bool {
        let is_same = self.last.is_some_and(|last| now < last + SAME_WAKE);
        let is_new = is_told && !is_same;
        if is_new {
            self.last = Some(now);
        }
        is_new
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_clock_that_stood_still_means_sleep() {
        let seconds = Duration::from_secs;
        assert!(!was_asleep(seconds(1), seconds(1)));
        assert!(!was_asleep(seconds(60), seconds(60)), "only late");
        assert!(!was_asleep(seconds(1), seconds(2)));
        assert!(was_asleep(seconds(3), seconds(1)));
        assert!(!SleepWatch::start().has_slept());
    }

    #[test]
    fn a_wake_counts_once_whoever_tells_it_first() {
        let mut wakes = Wakes::default();
        let mut is_new = |now, is_told| wakes.is_new(Duration::from_secs(now), is_told);
        assert!(!is_new(1, false));
        assert!(is_new(100, true));
        // The other one tells it a moment later.
        assert!(!is_new(101, true));
        assert!(!is_new(102, false));
        // The next sleep, which these seconds are a part of.
        assert!(is_new(110, true));
        assert!(!is_new(500, false));
    }

    #[test]
    fn a_light_sleep_is_told_by_the_system() {
        let (system, told) = watch::channel(5);
        let mut sleep = SleepWatch::listening_to(told);
        assert!(!sleep.has_slept(), "nothing since the start");
        system.send(6).unwrap();
        assert!(sleep.has_slept());
        assert!(!sleep.has_slept());
        system.send(7).unwrap();
        assert!(!sleep.has_slept(), "the same moment");
        drop(system);
        assert!(
            !sleep.has_slept(),
            "without the system, only the clocks count"
        );
    }

    #[test]
    fn a_sleep_that_is_told_again_after_a_new_connection_is_the_same() {
        let (system, told) = watch::channel(0);
        let mut sleep = SleepWatch::listening_to(told);
        // As if the clocks had told it.
        assert!(sleep.wakes.is_new(Duration::from_millis(1), true));
        sleep.forget();
        system.send(1).unwrap();
        assert!(!sleep.has_slept());

        let (system, told) = watch::channel(0);
        let mut sleep = SleepWatch::listening_to(told);
        system.send(1).unwrap();
        sleep.forget();
        assert!(!sleep.has_slept(), "it was before the connection");
    }

    #[tokio::test(start_paused = true)]
    async fn whoever_waits_is_told_too() {
        let (system, told) = watch::channel(0);
        let mut sleep = SleepWatch::listening_to(told);
        let minute = Duration::from_secs(60);
        let nothing = async |sleep: &mut SleepWatch, has_to_do| {
            let woke = sleep.woke(has_to_do);
            assert!(tokio::time::timeout(minute, woke).await.is_err());
        };
        nothing(&mut sleep, true).await;
        system.send(1).unwrap();
        sleep.woke(false).await;
        nothing(&mut sleep, false).await;
        drop(system);
        nothing(&mut sleep, true).await;
    }
}
