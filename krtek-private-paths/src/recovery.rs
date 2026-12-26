use std::time::{Duration, Instant};

/// After a loss, and again after every attempt that did not help. Another VPN app
/// can already be approved, but not connected yet: taking the VPN back at once
/// would break it, and Android does not tell. Every further loss waits longer.
const FIRST_PAUSE: Duration = Duration::from_secs(4);
const LONGEST_PAUSE: Duration = Duration::from_secs(60);
/// Held this long, the next loss is a new story.
const SETTLED: Duration = Duration::from_secs(5 * 60);
/// An explanation from Android's settings can arrive before the loss it explains:
/// Android takes up to two seconds to confirm a loss, and a slow phone longer.
const EXPLAINS: Duration = Duration::from_secs(4);

/// When to set the interface up again after it was lost.
///
/// A loss is not a failed configuration: it grants new attempts, but never
/// without a pause between them. Hints do not depend on whether they arrive before
/// or after the loss or failure that they concern.
#[derive(Debug, Default)]
pub struct Recovery {
    pauses: u32,
    held_since: Option<Instant>,
    waiting: Option<Waiting>,
    attempt_since: Option<Instant>,
    /// An explanation that no loss or attempt has used yet.
    explained_at: Option<Instant>,
    /// Something changed after the attempt began, so it may not have helped yet.
    changed: bool,
}

#[derive(Clone, Copy, Debug)]
struct Waiting {
    next: Instant,
    /// Until then, somebody else may be about to use the VPN.
    vacant_until: Instant,
}

impl Recovery {
    pub fn held(&mut self, now: Instant) {
        self.attempt_since = None;
        self.changed = false;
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
        let next = now + pause(self.pauses);
        self.wait(now, next);
    }

    /// An attempt did not bring the interface back, or could not be made.
    pub fn failed(&mut self, now: Instant) {
        self.held_since = None;
        // An attempt changes networks itself, so a change never skips the first pause.
        self.wait(now, now + FIRST_PAUSE);
    }

    fn wait(&mut self, now: Instant, vacant_until: Instant) {
        self.waiting = Some(Waiting {
            next: now + pause(self.pauses),
            vacant_until,
        });
        self.pauses = self.pauses.saturating_add(1);
        let attempt = self.attempt_since.take();
        if std::mem::take(&mut self.changed) {
            self.changed(now);
        }
        if self.explained_at.take().is_some_and(|at| {
            now.duration_since(at) <= EXPLAINS || attempt.is_some_and(|began| at > began)
        }) {
            self.try_now(now);
        }
    }

    /// The attempt is under way. Its result is reported with `held` or `failed`.
    pub fn attempt(&mut self, now: Instant) {
        self.waiting = None;
        self.attempt_since = Some(now);
        self.changed = false;
        if self.held_since.is_none() {
            // This attempt is what the explanation asked for.
            self.explained_at = None;
        }
    }

    /// Something changed that can help, without saying who has the VPN.
    pub fn changed(&mut self, now: Instant) {
        match &mut self.waiting {
            Some(waiting) => waiting.next = waiting.next.min(waiting.vacant_until.max(now)),
            None => self.changed = self.attempt_since.is_some(),
        }
    }

    /// Android's settings explain a loss: this one, or one not noticed yet.
    pub fn explained(&mut self, now: Instant) {
        if self.waiting.is_some() {
            self.try_now(now);
        } else {
            self.explained_at = Some(now);
        }
    }

    /// The user is in this app, or the permission is back.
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
        self.attempt_since = None;
        self.changed = false;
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
                recovery.attempt(*now);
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
        recovery.attempt(start + 4 * SECOND);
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
        assert_eq!(recovery.next(), Some(now + FIRST_PAUSE));
        recovery.changed(now + 9 * SECOND);
        assert!(recovery.due(now + 9 * SECOND));
        recovery.vacated(now);
        assert_eq!(recovery.next(), Some(now + FIRST_PAUSE));
        recovery.changed(now + SECOND);
        assert_eq!(recovery.next(), Some(now + FIRST_PAUSE));
    }

    /// Held for a moment, after so many losses that the next pause is the longest.
    fn held_after_many_losses(now: Instant) -> Recovery {
        let mut recovery = Recovery::default();
        for second in 0..5 {
            recovery.held(now + second * SECOND);
            recovery.lost(now + second * SECOND);
        }
        recovery.held(now + 5 * SECOND);
        recovery
    }

    #[test]
    fn an_explanation_counts_for_a_loss_in_either_order() {
        let start = Instant::now();
        let now = start + 10 * SECOND;
        for (hint, loss) in [(3, 0), (0, 0), (0, 1), (0, 4)] {
            let (hint, loss) = (now + hint * SECOND, now + loss * SECOND);
            let mut recovery = held_after_many_losses(start);
            if hint < loss {
                recovery.explained(hint);
                // Reports that it is still held change nothing.
                recovery.held(hint);
                assert!(!recovery.waiting(), "an explanation is not a loss");
                recovery.lost(loss);
            } else {
                recovery.lost(loss);
                recovery.explained(hint);
            }
            assert_eq!(recovery.next(), Some(hint.max(loss)));
        }
    }

    #[test]
    fn an_old_explanation_does_not_count() {
        let start = Instant::now();
        let mut recovery = held_after_many_losses(start);
        let hint = start + 10 * SECOND;
        recovery.explained(hint);
        let loss = hint + EXPLAINS + SECOND;
        recovery.lost(loss);
        assert_eq!(recovery.next(), Some(loss + LONGEST_PAUSE));
    }

    #[test]
    fn an_explanation_counts_once() {
        let start = Instant::now();
        let now = start + 10 * SECOND;
        for hint_first in [true, false] {
            let mut recovery = held_after_many_losses(start);
            if hint_first {
                recovery.explained(now);
                recovery.lost(now);
            } else {
                recovery.lost(now);
                recovery.explained(now);
            }
            assert!(recovery.due(now));
            recovery.attempt(now);
            recovery.failed(now + SECOND);
            assert_eq!(recovery.next(), Some(now + SECOND + LONGEST_PAUSE));

            recovery.attempt(now + SECOND);
            recovery.held(now + SECOND);
            recovery.lost(now + 2 * SECOND);
            assert_eq!(recovery.next(), Some(now + 2 * SECOND + LONGEST_PAUSE));
        }
    }

    #[test]
    fn hints_during_an_attempt_count_for_its_result() {
        let start = Instant::now();
        let began = start + 10 * SECOND;
        // Android can take its time to answer, longer than an explanation counts.
        let answer = began + 30 * SECOND;
        let attempt = || {
            let mut recovery = held_after_many_losses(start);
            recovery.lost(start + 6 * SECOND);
            recovery.attempt(began);
            recovery
        };
        let mut recovery = attempt();
        recovery.failed(answer);
        assert_eq!(recovery.next(), Some(answer + LONGEST_PAUSE), "no hint");

        let mut recovery = attempt();
        recovery.explained(began + SECOND);
        recovery.failed(answer);
        assert_eq!(recovery.next(), Some(answer));

        // The attempt causes such changes too: they must not make a loop.
        for before in [true, false] {
            let mut recovery = attempt();
            if before {
                recovery.changed(began + SECOND);
            }
            recovery.failed(answer);
            if !before {
                recovery.changed(answer);
            }
            assert_eq!(recovery.next(), Some(answer + FIRST_PAUSE));
        }

        let mut recovery = attempt();
        recovery.changed(began + SECOND);
        recovery.held(answer);
        recovery.lost(answer + SECOND);
        let next = answer + SECOND + LONGEST_PAUSE;
        assert_eq!(recovery.next(), Some(next), "the attempt has helped");
    }

    #[test]
    fn a_change_never_shortens_the_pause_after_a_loss() {
        let start = Instant::now();
        let loss = start + 10 * SECOND;
        for hint in [loss - SECOND, loss, loss + SECOND] {
            let mut recovery = held_after_many_losses(start);
            if hint < loss {
                recovery.changed(hint);
            }
            recovery.lost(loss);
            if hint >= loss {
                recovery.changed(hint);
            }
            assert_eq!(recovery.next(), Some(loss + LONGEST_PAUSE));
        }
    }

    #[test]
    fn replacing_a_held_interface_does_not_use_up_the_explanation() {
        let start = Instant::now();
        let now = start + 10 * SECOND;
        for (answer, pause) in [(2 * SECOND, Duration::ZERO), (9 * SECOND, LONGEST_PAUSE)] {
            let mut recovery = held_after_many_losses(start);
            recovery.explained(now);
            recovery.attempt(now + SECOND);
            recovery.lost(now + answer);
            assert_eq!(recovery.next(), Some(now + answer + pause));
        }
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
