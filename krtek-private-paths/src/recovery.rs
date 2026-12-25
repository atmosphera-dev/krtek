use std::time::{Duration, Instant};

/// After a loss, and again after every attempt that did not help. Another VPN app
/// can already be approved, but not connected yet: taking the VPN back at once
/// would break it, and Android does not tell. Every further loss waits longer.
const FIRST_PAUSE: Duration = Duration::from_secs(4);
const LONGEST_PAUSE: Duration = Duration::from_secs(60);
/// Held this long, the next loss is a new story.
const SETTLED: Duration = Duration::from_secs(5 * 60);

/// When to set the interface up again after it was lost.
///
/// A loss is not a failed configuration: it grants new attempts, but never
/// without a pause between them.
#[derive(Debug, Default)]
pub struct Recovery {
    pauses: u32,
    held_since: Option<Instant>,
    waiting: Option<Waiting>,
}

#[derive(Clone, Copy, Debug)]
struct Waiting {
    next: Instant,
    /// Until then, somebody else may be about to use the VPN.
    vacant_until: Instant,
}

impl Recovery {
    pub fn held(&mut self, now: Instant) {
        if self.waiting.take().is_some() || self.held_since.is_none() {
            self.held_since = Some(now);
        }
    }

    /// The interface is gone. The same loss reported twice changes nothing.
    pub fn lost(&mut self, now: Instant) {
        if self.waiting.is_some() {
            return;
        }
        if self
            .held_since
            .take()
            .is_none_or(|since| now.duration_since(since) >= SETTLED)
        {
            self.pauses = 0;
        }
        self.wait(now, None);
    }

    /// An attempt did not bring the interface back, or could not be made.
    pub fn failed(&mut self, now: Instant) {
        self.held_since = None;
        self.wait(now, Some(now));
    }

    fn wait(&mut self, now: Instant, vacant_until: Option<Instant>) {
        let next = now + pause(self.pauses);
        self.pauses = self.pauses.saturating_add(1);
        self.waiting = Some(Waiting {
            next,
            vacant_until: vacant_until.unwrap_or(next),
        });
    }

    /// The attempt is under way. Its result is reported with `held` or `failed`.
    pub fn attempt(&mut self) {
        self.waiting = None;
    }

    /// Something changed that can help, without saying who has the VPN.
    pub fn changed(&mut self, now: Instant) {
        if let Some(waiting) = &mut self.waiting {
            waiting.next = waiting.next.min(waiting.vacant_until.max(now));
        }
    }

    /// The user is in this app, or Android's settings explain the loss.
    pub fn try_now(&mut self, now: Instant) {
        if let Some(waiting) = &mut self.waiting {
            waiting.next = now;
        }
    }

    /// The other VPN is gone. Its app may only be reconnecting.
    pub fn vacated(&mut self, now: Instant) {
        if self.waiting.is_some() {
            let next = now + FIRST_PAUSE;
            self.waiting = Some(Waiting {
                next,
                vacant_until: next,
            });
        }
    }

    /// Nothing to hold any more, or Mullvad has the interface.
    pub fn stop(&mut self) {
        self.waiting = None;
        self.held_since = None;
    }

    pub fn waiting(&self) -> bool {
        self.waiting.is_some()
    }

    pub fn due(&self, now: Instant) -> bool {
        self.waiting.is_some_and(|waiting| waiting.next <= now)
    }

    pub fn next(&self) -> Option<Instant> {
        self.waiting.map(|waiting| waiting.next)
    }
}

fn pause(earlier: u32) -> Duration {
    FIRST_PAUSE
        .saturating_mul(2u32.saturating_pow(earlier))
        .min(LONGEST_PAUSE)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: Duration = Duration::from_secs(1);

    fn pauses(recovery: &mut Recovery, now: &mut Instant, attempts: usize) -> Vec<u64> {
        (0..attempts)
            .map(|_| {
                let next = recovery.next().unwrap();
                let pause = next.duration_since(*now).as_secs();
                assert!(!recovery.due(next - SECOND) || pause == 0);
                assert!(recovery.due(next));
                *now = next;
                recovery.attempt();
                assert_eq!(recovery.next(), None, "one attempt at a time");
                recovery.failed(*now);
                pause
            })
            .collect()
    }

    #[test]
    fn pauses_grow_up_to_the_longest_and_never_vanish() {
        let mut now = Instant::now();
        let mut recovery = Recovery::default();
        assert!(!recovery.due(now));
        recovery.held(now);
        recovery.lost(now);
        assert_eq!(
            pauses(&mut recovery, &mut now, 7),
            [4, 8, 16, 32, 60, 60, 60]
        );
        assert_eq!(pause(u32::MAX), LONGEST_PAUSE);
    }

    #[test]
    fn the_same_loss_reported_twice_does_not_move_the_attempt() {
        let now = Instant::now();
        let mut recovery = Recovery::default();
        recovery.held(now);
        recovery.lost(now);
        let next = recovery.next();
        recovery.lost(now + SECOND);
        assert_eq!(recovery.next(), next);
    }

    #[test]
    fn a_loss_soon_after_the_last_one_waits_longer() {
        let start = Instant::now();
        let mut recovery = Recovery::default();
        recovery.held(start);
        recovery.lost(start);
        recovery.attempt();
        recovery.held(start + 4 * SECOND);
        // Reports that nothing changed must not make it look newly held.
        recovery.held(start + 9 * SECOND);
        let again = start + 10 * SECOND;
        recovery.lost(again);
        assert_eq!(recovery.next(), Some(again + 2 * FIRST_PAUSE));

        let mut settled = Recovery::default();
        settled.held(start);
        settled.lost(start);
        settled.held(start + 4 * SECOND);
        let later = start + 4 * SECOND + SETTLED;
        settled.lost(later);
        assert_eq!(settled.next(), Some(later + FIRST_PAUSE));
    }

    #[test]
    fn only_an_explained_change_skips_the_pause_after_a_loss() {
        let now = Instant::now();
        let mut recovery = Recovery::default();
        recovery.changed(now);
        recovery.try_now(now);
        recovery.vacated(now);
        assert!(!recovery.waiting(), "a change is not a loss");

        recovery.held(now);
        recovery.lost(now);
        recovery.changed(now + SECOND);
        assert_eq!(recovery.next(), Some(now + FIRST_PAUSE));
        recovery.try_now(now + SECOND);
        assert!(recovery.due(now + SECOND));
    }

    #[test]
    fn a_change_shortens_a_long_pause_but_a_vacated_vpn_gets_its_moment() {
        let mut now = Instant::now();
        let mut recovery = Recovery::default();
        recovery.lost(now);
        pauses(&mut recovery, &mut now, 5);
        recovery.changed(now + SECOND);
        assert!(recovery.due(now + SECOND));
        recovery.vacated(now);
        assert_eq!(recovery.next(), Some(now + FIRST_PAUSE));
        recovery.changed(now + SECOND);
        assert_eq!(recovery.next(), Some(now + FIRST_PAUSE));
    }

    #[test]
    fn stopping_while_waiting_leaves_nothing_to_do() {
        let now = Instant::now();
        let mut recovery = Recovery::default();
        recovery.held(now);
        recovery.lost(now);
        recovery.stop();
        assert!(!recovery.waiting());
        assert!(!recovery.due(now + SETTLED));
        assert_eq!(recovery.next(), None);
    }
}
