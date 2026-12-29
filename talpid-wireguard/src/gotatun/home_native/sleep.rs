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
/// How often the clocks are compared while somebody only waits for this.
const CHECK_INTERVAL: Duration = Duration::from_secs(1);

/// Tells whether the system has slept since the last time that somebody asked.
pub struct SleepWatch {
    start: Instant,
    all: Instant,
    awake: std::time::Instant,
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
            awake: std::time::Instant::now(),
            told,
            wakes: Wakes::default(),
        }
    }

    /// Since the last time that this was asked. Each sleep counts once.
    pub fn has_slept(&mut self) -> bool {
        let (all, awake) = (Instant::now(), std::time::Instant::now());
        let by_clocks = was_asleep(all.duration_since(self.all), awake - self.awake);
        (self.all, self.awake) = (all, awake);
        let is_told = self.told.has_changed().unwrap_or(false);
        self.told.mark_unchanged();
        self.wakes
            .is_new(all.duration_since(self.start), by_clocks || is_told)
    }

    /// Ends after the next sleep. For somebody who doesn't look regularly anyway.
    pub async fn woke(&mut self) {
        while !self.has_slept() {
            tokio::select! {
                Ok(()) = self.told.changed() => self.told.mark_changed(),
                () = tokio::time::sleep(CHECK_INTERVAL) => (),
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

    #[tokio::test(start_paused = true)]
    async fn whoever_waits_is_told_too() {
        let (system, told) = watch::channel(0);
        let mut sleep = SleepWatch::listening_to(told);
        let minute = Duration::from_secs(60);
        assert!(tokio::time::timeout(minute, sleep.woke()).await.is_err());
        system.send(1).unwrap();
        sleep.woke().await;
        drop(system);
        assert!(tokio::time::timeout(minute, sleep.woke()).await.is_err());
    }
}
