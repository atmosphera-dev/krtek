//! Keeps Krtek's own interface up while Mullvad is off.
use krtek_private_paths::Recovery;
use mullvad_types::settings::local_network_access::status::UnprotectedReason;
use std::time::Instant;
use talpid_types::capture_network::{SetUpBlock, SetUpChanges};

/// What became of the interface for the configuration that is wanted now.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Interface {
    /// Not set up yet.
    Absent,
    /// Being set up or changed.
    Pending,
    /// Up, but still with an earlier configuration.
    Earlier,
    /// Up with an earlier configuration, because the wanted one failed.
    Rejected,
    Held,
    /// Lost, or it could not be set up.
    Gone,
}

/// Why the interface is looked at again.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Cause {
    Internal,
    /// The app's settings or Mullvad's state changed.
    External,
    /// The user switched something on that needs the interface.
    SwitchedOn,
}

#[derive(Debug, Default)]
pub struct Holding {
    recovery: Recovery,
    held: bool,
    attempted: bool,
    /// Stays until the ranges are held again, also during another attempt.
    unprotected: bool,
    blocked: Option<SetUpBlock>,
    changes: SetUpChanges,
}

impl Holding {
    /// Take note of a loss or of the result of the last attempt. Reports that
    /// say the same again change nothing.
    pub fn observe(&mut self, interface: Interface, now: Instant) {
        match interface {
            Interface::Held | Interface::Earlier | Interface::Rejected => {
                self.recovery.held(now);
                self.held = true;
                self.attempted = false;
                match interface {
                    Interface::Held => {
                        self.unprotected = false;
                        self.blocked = None;
                    }
                    Interface::Rejected => self.unprotected = true,
                    _ => {}
                }
            }
            Interface::Gone => {
                if std::mem::take(&mut self.held) {
                    self.recovery.lost(now);
                    self.unprotected = true;
                } else if self.attempted {
                    self.recovery.failed(now);
                    self.unprotected = true;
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
    pub fn admit(
        &mut self,
        interface: Interface,
        cause: Cause,
        block: impl FnOnce() -> Option<SetUpBlock>,
        now: Instant,
    ) -> Option<bool> {
        let external = cause != Cause::Internal;
        if matches!(interface, Interface::Held | Interface::Pending) {
            return Some(external);
        }
        let block = block().filter(|block| {
            // Asking Android without the permission would end what is still up.
            *block == SetUpBlock::NoPermission || cause != Cause::SwitchedOn
        });
        let before = std::mem::replace(&mut self.blocked, block);
        if block.is_some() {
            self.unprotected = true;
            // Ask again later: Android does not report every change.
            if !self.recovery.waiting() || self.recovery.due(now) {
                self.recovery.failed(now);
            }
            return None;
        }
        if external || before == Some(SetUpBlock::NoPermission) {
            self.recovery.try_now(now);
        } else if before == Some(SetUpBlock::OtherVpn) {
            self.recovery.vacated(now);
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
        self.unprotected = false;
        self.blocked = None;
    }

    /// Why the ranges are not held, if they are not.
    pub fn unprotected(&self) -> Option<UnprotectedReason> {
        self.unprotected.then_some(match self.blocked {
            Some(SetUpBlock::OtherVpn) => UnprotectedReason::OtherVpn,
            Some(SetUpBlock::NoPermission) => UnprotectedReason::VpnPermissionMissing,
            None => UnprotectedReason::Interrupted,
        })
    }

    /// Wait for the next attempt that is due.
    pub fn next(&self) -> Option<Instant> {
        self.recovery.next()
    }
}

/// Whether Android must keep the app able to act. When Mullvad takes over, that
/// is `settled` only once its interface is up: the service must not leave the
/// foreground in the middle of connecting.
pub fn still_waiting(before: bool, unprotected: bool, settled: bool) -> bool {
    unprotected || (before && !settled)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const PAUSE: Duration = Duration::from_secs(4);

    fn admit(holding: &mut Holding, external: bool, now: Instant) -> Option<bool> {
        let cause = if external {
            Cause::External
        } else {
            Cause::Internal
        };
        holding.admit(Interface::Gone, cause, || None, now)
    }

    fn held(now: Instant) -> Holding {
        let mut holding = Holding::default();
        assert_eq!(admit(&mut holding, true, now), Some(true));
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
        assert_eq!(admit(&mut holding, false, now + PAUSE / 2), None);
        assert_eq!(admit(&mut holding, false, now + PAUSE), Some(true));
        holding.observe(Interface::Pending, now + PAUSE);
        assert_eq!(holding.next(), None, "no timer while it is being set up");
        holding.observe(Interface::Held, now + PAUSE);
        assert_eq!(holding.next(), None);
        assert_eq!(admit(&mut holding, false, now + PAUSE), Some(false));
    }

    #[test]
    fn a_failed_first_set_up_is_tried_again_but_a_rejected_change_is_not() {
        let now = Instant::now();
        let mut holding = Holding::default();
        assert_eq!(admit(&mut holding, true, now), Some(true));
        holding.observe(Interface::Gone, now);
        assert_eq!(holding.next(), Some(now + PAUSE));

        let mut holding = held(now);
        assert_eq!(admit(&mut holding, true, now), Some(true));
        holding.observe(Interface::Rejected, now);
        assert_eq!(holding.next(), None, "the earlier interface is still up");
        assert_eq!(holding.unprotected(), Some(UnprotectedReason::Interrupted));
        assert_eq!(admit(&mut holding, false, now), Some(false));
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

    #[test]
    fn another_vpn_is_left_alone_until_it_is_gone() {
        let now = Instant::now();
        let mut holding = held(now);
        holding.observe(Interface::Gone, now);
        let other = || Some(SetUpBlock::OtherVpn);
        for (cause, time) in [
            (Cause::Internal, now),
            (Cause::Internal, now + PAUSE),
            (Cause::External, now + 2 * PAUSE),
        ] {
            assert_eq!(holding.admit(Interface::Gone, cause, other, time), None);
            assert!(holding.next().unwrap() > time, "asks again, with a pause");
        }
        let gone = now + 10 * PAUSE;
        assert_eq!(
            admit(&mut holding, false, gone),
            None,
            "may be reconnecting"
        );
        assert_eq!(holding.next(), Some(gone + PAUSE));
        assert_eq!(admit(&mut holding, false, gone + PAUSE), Some(true));
    }

    #[test]
    fn the_reason_stays_until_the_ranges_are_held_again() {
        let now = Instant::now();
        let mut holding = held(now);
        assert_eq!(holding.unprotected(), None);
        holding.observe(Interface::Gone, now);
        assert_eq!(holding.unprotected(), Some(UnprotectedReason::Interrupted));
        for (block, reason) in [
            (SetUpBlock::OtherVpn, UnprotectedReason::OtherVpn),
            (
                SetUpBlock::NoPermission,
                UnprotectedReason::VpnPermissionMissing,
            ),
        ] {
            holding.admit(Interface::Gone, Cause::Internal, || Some(block), now);
            assert_eq!(holding.unprotected(), Some(reason));
        }
        assert_eq!(admit(&mut holding, true, now), Some(true));
        for interface in [Interface::Pending, Interface::Earlier] {
            holding.observe(interface, now);
            assert_eq!(holding.unprotected(), Some(UnprotectedReason::Interrupted));
        }
        holding.observe(Interface::Held, now);
        assert_eq!(holding.unprotected(), None);

        holding.observe(Interface::Gone, now);
        holding.release();
        assert_eq!(holding.unprotected(), None, "nothing to hold");
    }

    #[test]
    fn waiting_ends_with_the_reason_or_with_mullvads_interface() {
        for (before, unprotected, settled, expected) in [
            (false, false, true, false),
            (false, true, true, true),
            (true, false, true, false),
            (true, false, false, true),
            (false, false, false, false),
        ] {
            assert_eq!(still_waiting(before, unprotected, settled), expected);
        }
    }

    #[test]
    fn switching_something_on_takes_the_vpn_but_never_without_permission() {
        let now = Instant::now();
        let mut holding = Holding::default();
        let mut switch_on =
            |block| holding.admit(Interface::Absent, Cause::SwitchedOn, || Some(block), now);
        assert_eq!(switch_on(SetUpBlock::NoPermission), None);
        assert_eq!(switch_on(SetUpBlock::OtherVpn), Some(true));
    }

    #[test]
    fn a_granted_permission_is_used_at_once() {
        let now = Instant::now();
        let mut holding = held(now);
        // The interface is still up with the earlier ranges.
        holding.observe(Interface::Earlier, now);
        let missing = || Some(SetUpBlock::NoPermission);
        assert_eq!(
            holding.admit(Interface::Earlier, Cause::External, missing, now),
            None
        );
        assert_eq!(
            holding.admit(Interface::Earlier, Cause::Internal, || None, now),
            Some(true)
        );
    }
}
