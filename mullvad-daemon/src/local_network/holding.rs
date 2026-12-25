//! Keeps Krtek's own interface up while Mullvad is off.
use krtek_private_paths::Recovery;
use std::time::Instant;
use talpid_types::capture_network::SetUpChanges;

/// What became of the interface for the configuration that is wanted now.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Interface {
    /// Not set up yet.
    Absent,
    /// Being set up or changed.
    Pending,
    /// Up, but still with an earlier configuration.
    Earlier,
    Held,
    /// Lost, or it could not be set up.
    Gone,
}

#[derive(Debug, Default)]
pub struct Holding {
    recovery: Recovery,
    held: bool,
    attempted: bool,
    changes: SetUpChanges,
}

impl Holding {
    /// Take note of a loss or of the result of the last attempt. Reports that
    /// say the same again change nothing.
    pub fn observe(&mut self, interface: Interface, now: Instant) {
        match interface {
            Interface::Held | Interface::Earlier => {
                self.recovery.held(now);
                self.held = true;
                self.attempted = false;
            }
            Interface::Gone => {
                if std::mem::take(&mut self.held) {
                    self.recovery.lost(now);
                } else if self.attempted {
                    self.recovery.failed(now);
                }
                self.attempted = false;
            }
            Interface::Absent | Interface::Pending => {}
        }
    }

    /// Changes outside this app that can make another attempt succeed.
    pub fn outside(&mut self, changes: SetUpChanges, now: Instant) {
        let seen = std::mem::replace(&mut self.changes, changes);
        if changes.explained != seen.explained {
            self.recovery.try_now(now);
        } else if changes.possible != seen.possible {
            self.recovery.changed(now);
        }
    }

    /// May the interface be set up in this pass? If so, tell whether it is a new
    /// attempt, rather than a repetition of one that failed.
    pub fn admit(&mut self, external: bool, now: Instant) -> Option<bool> {
        if external {
            self.recovery.try_now(now);
        }
        let retry = self.recovery.waiting();
        if retry && !self.recovery.due(now) {
            return None;
        }
        self.recovery.attempt();
        self.attempted = true;
        Some(external || retry)
    }

    /// There is nothing to hold, or Mullvad has the interface.
    pub fn release(&mut self) {
        self.recovery.stop();
        self.held = false;
        self.attempted = false;
    }

    /// Wait for the next attempt that is due.
    pub fn next(&self) -> Option<Instant> {
        self.recovery.next()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const PAUSE: Duration = Duration::from_secs(4);

    fn held(now: Instant) -> Holding {
        let mut holding = Holding::default();
        assert_eq!(holding.admit(true, now), Some(true));
        holding.observe(Interface::Pending, now);
        holding.observe(Interface::Held, now);
        assert_eq!(holding.next(), None);
        holding
    }

    #[test]
    fn a_loss_grants_one_attempt_after_the_pause() {
        let now = Instant::now();
        let mut holding = held(now);
        holding.observe(Interface::Gone, now);
        holding.observe(Interface::Gone, now + PAUSE / 2);
        assert_eq!(holding.next(), Some(now + PAUSE));
        assert_eq!(holding.admit(false, now + PAUSE / 2), None);
        assert_eq!(holding.admit(false, now + PAUSE), Some(true));
        holding.observe(Interface::Pending, now + PAUSE);
        assert_eq!(holding.next(), None, "no timer while it is being set up");
        holding.observe(Interface::Held, now + PAUSE);
        assert_eq!(holding.next(), None);
        assert_eq!(holding.admit(false, now + PAUSE), Some(false));
    }

    #[test]
    fn a_failed_first_set_up_is_tried_again_but_a_rejected_change_is_not() {
        let now = Instant::now();
        let mut holding = Holding::default();
        assert_eq!(holding.admit(true, now), Some(true));
        holding.observe(Interface::Gone, now);
        assert_eq!(holding.next(), Some(now + PAUSE));

        let mut holding = held(now);
        assert_eq!(holding.admit(true, now), Some(true));
        holding.observe(Interface::Earlier, now);
        assert_eq!(holding.next(), None, "the earlier interface is still up");
        assert_eq!(holding.admit(false, now), Some(false));
    }

    #[test]
    fn only_new_outside_changes_count() {
        let now = Instant::now();
        let mut holding = held(now);
        holding.outside(
            SetUpChanges {
                possible: 3,
                explained: 3,
            },
            now,
        );
        holding.observe(Interface::Gone, now);
        let mut changes = SetUpChanges {
            possible: 3,
            explained: 3,
        };
        holding.outside(changes, now);
        assert_eq!(holding.next(), Some(now + PAUSE));
        changes.possible += 1;
        holding.outside(changes, now);
        assert_eq!(holding.next(), Some(now + PAUSE), "may be another VPN app");
        changes.explained += 1;
        holding.outside(changes, now);
        assert_eq!(holding.next(), Some(now));
    }

    #[test]
    fn releasing_while_waiting_ends_it() {
        let now = Instant::now();
        let mut holding = held(now);
        holding.observe(Interface::Gone, now);
        holding.release();
        assert_eq!(holding.next(), None);
        holding.observe(Interface::Gone, now);
        assert_eq!(holding.next(), None, "a late report of the old loss");
    }
}
