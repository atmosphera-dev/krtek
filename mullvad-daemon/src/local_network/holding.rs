//! Keeps Krtek's own interface up while Mullvad is off.
use krtek_private_paths::Recovery;
use mullvad_types::settings::local_network_access::status::UnprotectedReason;
use std::time::{Duration, Instant};
use talpid_types::capture_network::{SetUpBlock, SetUpChanges};

/// Replacing or setting up the interface takes a moment. If it takes longer, or
/// Android never answers, the ranges are not held and the app must say so. More
/// than the two seconds that a set-up waits for Android's confirmation.
const TOLERATED: Duration = Duration::from_secs(5);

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
    /// Until then, it is normal that the interface asked for is not there yet.
    tolerated_until: Option<Instant>,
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
                self.tolerated_until = None;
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
                self.tolerated_until = None;
            }
            Interface::Absent | Interface::Pending => self.missing(now),
        }
    }

    /// The interface is asked for, but not there. Not even an error says so.
    fn missing(&mut self, now: Instant) {
        if self.tolerated_until.is_some_and(|until| until <= now) {
            self.tolerated_until = None;
            self.unprotected = true;
        }
    }

    /// Changes outside this app that can make another attempt succeed.
    pub fn outside(&mut self, changes: SetUpChanges, now: Instant) {
        let seen = std::mem::replace(&mut self.changes, changes);
        if changes.explained != seen.explained {
            self.recovery.explained(now);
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
        let failed_before = matches!(interface, Interface::Rejected | Interface::Gone);
        if external || retry || !failed_before {
            self.recovery.attempt(now);
        }
        self.attempted = true;
        self.tolerated_until = Some(now + TOLERATED);
        Some(external || retry)
    }

    /// There is nothing to hold.
    pub fn release(&mut self) {
        self.recovery.stop();
        self.held = false;
        self.attempted = false;
        self.unprotected = false;
        self.blocked = None;
        self.tolerated_until = None;
    }

    /// Mullvad owns the interface and sets it up. Only say whether it is there.
    pub fn leave_to_mullvad(&mut self, there: bool, now: Instant) {
        let unprotected = self.unprotected;
        let tolerated_until = self.tolerated_until;
        self.release();
        if !there {
            self.unprotected = unprotected;
            self.tolerated_until =
                (!unprotected).then(|| tolerated_until.unwrap_or(now + TOLERATED));
            self.missing(now);
        }
    }

    /// Why the ranges are not held, if they are not.
    pub fn unprotected(&self) -> Option<UnprotectedReason> {
        self.unprotected.then_some(match self.blocked {
            Some(SetUpBlock::OtherVpn) => UnprotectedReason::OtherVpn,
            Some(SetUpBlock::NoPermission) => UnprotectedReason::VpnPermissionMissing,
            None => UnprotectedReason::Interrupted,
        })
    }

    /// When to look again, even if nothing else happens.
    pub fn next(&self) -> Option<Instant> {
        self.recovery.next().or(self.tolerated_until)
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
        assert!(!holding.recovery.waiting(), "one attempt at a time");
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
        let now = now + Duration::from_secs(10);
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

    const LONGEST: Duration = Duration::from_secs(60);

    /// Held, but the next pause is the longest.
    fn held_after_many_failures(now: Instant) -> Holding {
        let mut holding = held(now);
        for _ in 0..5 {
            assert_eq!(admit(&mut holding, true, now), Some(true));
            holding.observe(Interface::Gone, now);
        }
        assert_eq!(admit(&mut holding, true, now), Some(true));
        holding.observe(Interface::Held, now);
        holding
    }

    fn explained(explained: u64) -> SetUpChanges {
        SetUpChanges {
            possible: 0,
            explained,
        }
    }

    #[test]
    fn an_explanation_grants_one_attempt_whether_it_comes_before_or_after_the_loss() {
        let now = Instant::now();
        let second = Duration::from_secs(1);
        for hint_first in [true, false] {
            let mut holding = held_after_many_failures(now);
            if hint_first {
                holding.outside(explained(1), now);
                assert_eq!(holding.next(), None);
                holding.observe(Interface::Gone, now + second);
            } else {
                holding.observe(Interface::Gone, now);
                holding.outside(explained(1), now + second);
            }
            // The same counter again is not another hint.
            holding.outside(explained(1), now + second);
            assert_eq!(admit(&mut holding, false, now + second), Some(true));
            holding.observe(Interface::Gone, now + 2 * second);
            assert_eq!(holding.next(), Some(now + 2 * second + LONGEST));
            assert_eq!(admit(&mut holding, false, now + 3 * second), None);
        }
    }

    #[test]
    fn hints_during_a_set_up_count_when_it_fails() {
        let now = Instant::now();
        let failed = now + Duration::from_secs(20);
        let possible = SetUpChanges {
            possible: 1,
            explained: 0,
        };
        for (hint, pause) in [(explained(1), Duration::ZERO), (possible, PAUSE)] {
            let mut holding = held_after_many_failures(now);
            holding.observe(Interface::Gone, now);
            assert_eq!(admit(&mut holding, true, now), Some(true));
            holding.observe(Interface::Pending, now);
            holding.outside(hint, now + PAUSE);
            holding.observe(Interface::Pending, now + PAUSE);
            holding.observe(Interface::Gone, failed);
            assert_eq!(holding.next(), Some(failed + pause));
        }
    }

    #[test]
    fn a_rejected_change_does_not_use_up_an_explanation() {
        let now = Instant::now();
        let mut holding = held_after_many_failures(now);
        assert_eq!(admit(&mut holding, true, now), Some(true));
        holding.observe(Interface::Rejected, now);
        holding.outside(explained(1), now);
        assert_eq!(
            holding.admit(Interface::Rejected, Cause::Internal, || None, now),
            Some(false)
        );
        holding.observe(Interface::Rejected, now);
        holding.observe(Interface::Gone, now + PAUSE / 2);
        assert_eq!(holding.next(), Some(now + PAUSE / 2));
    }

    #[test]
    fn a_returned_permission_is_used_at_once_in_either_order() {
        let now = Instant::now();
        let missing = || Some(SetUpBlock::NoPermission);
        for hint_first in [true, false] {
            let mut holding = held_after_many_failures(now);
            holding.observe(Interface::Gone, now);
            assert_eq!(
                holding.admit(Interface::Gone, Cause::Internal, missing, now),
                None
            );
            if hint_first {
                holding.outside(explained(1), now);
            }
            assert_eq!(admit(&mut holding, false, now), Some(true));
            holding.observe(Interface::Pending, now);
            if !hint_first {
                holding.outside(explained(1), now);
            }
            holding.observe(Interface::Held, now + PAUSE);
            assert_eq!(holding.next(), None);
        }
    }

    #[test]
    fn an_explained_loss_leaves_another_vpn_its_moment() {
        let now = Instant::now();
        let mut holding = held_after_many_failures(now);
        holding.outside(explained(1), now);
        holding.observe(Interface::Gone, now);
        let other = || Some(SetUpBlock::OtherVpn);
        assert_eq!(
            holding.admit(Interface::Gone, Cause::Internal, other, now),
            None
        );
        assert_eq!(holding.next(), Some(now + LONGEST));
        assert_eq!(admit(&mut holding, false, now), None, "may be reconnecting");
        assert_eq!(holding.next(), Some(now + PAUSE));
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
    fn a_set_up_without_an_answer_is_reported_after_a_moment() {
        let now = Instant::now();
        for interface in [Interface::Pending, Interface::Absent] {
            let mut holding = Holding::default();
            assert_eq!(admit(&mut holding, true, now), Some(true));
            holding.observe(interface, now);
            assert_eq!(holding.unprotected(), None, "that is normal");
            let late = holding.next().unwrap();
            assert_eq!(late, now + TOLERATED);
            holding.observe(interface, late);
            assert_eq!(holding.unprotected(), Some(UnprotectedReason::Interrupted));
            assert_eq!(holding.next(), None, "said once");
            // The answer still counts when it comes.
            holding.observe(Interface::Gone, late);
            assert_eq!(holding.next(), Some(late + PAUSE));
        }
    }

    #[test]
    fn mullvads_interface_is_missed_only_after_a_moment() {
        let now = Instant::now();
        let mut holding = held(now);
        holding.leave_to_mullvad(true, now);
        assert_eq!((holding.next(), holding.unprotected()), (None, None));
        holding.leave_to_mullvad(false, now);
        holding.leave_to_mullvad(false, now + TOLERATED / 2);
        assert_eq!(holding.next(), Some(now + TOLERATED));
        assert_eq!(holding.unprotected(), None);
        holding.leave_to_mullvad(false, now + TOLERATED);
        let reason = Some(UnprotectedReason::Interrupted);
        assert_eq!((holding.next(), holding.unprotected()), (None, reason));
        holding.leave_to_mullvad(true, now + TOLERATED);
        assert_eq!(holding.unprotected(), None);

        // Connecting does not hide a loss that is already known.
        let mut holding = held(now);
        holding.observe(Interface::Gone, now);
        holding.leave_to_mullvad(false, now);
        assert_eq!((holding.next(), holding.unprotected()), (None, reason));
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
