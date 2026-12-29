//! When to try Mullvad's tunnel again after its state machine has given up.
//!
//! The state machine stays in its error state until somebody tells it to connect. Many of the
//! causes go away by themselves: a DNS manager that restarts, or a program that has just changed
//! the firewall. The internet stays blocked meanwhile, since a try goes the same way as a click on
//! "Reconnect".

use mullvad_types::states::TunnelState;
use std::time::Duration;
use talpid_future::retry::ExponentialBackoff;
use talpid_types::tunnel::{ErrorState, ErrorStateCause};
use tokio::time::Instant;

/// The first and the longest pause.
type Range = (Duration, Duration);

const BLOCKED: Range = (Duration::from_secs(5), Duration::from_secs(5 * 60));
/// Traffic goes out directly, so this can't wait, however long it lasts.
const UNBLOCKED: Range = (Duration::from_secs(1), Duration::from_secs(5));

/// Holds the time of the next try. Nothing else has to be cancelled when that is taken back.
#[derive(Default)]
pub struct KeepTrying {
    pauses: Option<Pauses>,
    next: Option<Instant>,
}

struct Pauses {
    range: Range,
    following: ExponentialBackoff,
}

impl Pauses {
    fn new(range: Range) -> Self {
        let (first, longest) = range;
        Self {
            range,
            following: ExponentialBackoff::new(first, 2).max_delay(Some(longest)),
        }
    }
}

impl KeepTrying {
    pub fn observe(&mut self, state: &TunnelState, now: Instant) {
        self.next = None;
        match state {
            TunnelState::Connected { .. } | TunnelState::Disconnected { .. } => self.pauses = None,
            // Every try goes through these.
            TunnelState::Connecting { .. } | TunnelState::Disconnecting(_) => (),
            TunnelState::Error(error) => {
                if let Some(range) = pauses_for(error) {
                    self.wait(range, now);
                }
            }
        }
    }

    fn wait(&mut self, range: Range, now: Instant) {
        // Something else went wrong now, and that may be more urgent.
        self.pauses.take_if(|pauses| pauses.range != range);
        let pauses = self.pauses.get_or_insert_with(|| Pauses::new(range));
        self.next = pauses.following.next().map(|pause| now + pause);
    }

    /// For something else that is refused while it should block. Reports of more failures don't put
    /// the next try off.
    #[cfg(any(target_os = "linux", test))]
    pub fn while_unblocked(&mut self, is_needed: bool, now: Instant) {
        if !is_needed {
            self.stop();
        } else if self.next.is_none() {
            self.wait(UNBLOCKED, now);
        }
    }

    /// The settings or the network are not the same any more, or the system has slept, so the next
    /// try may help. It never
    /// comes later because of that.
    pub fn start_over(&mut self, now: Instant) {
        if let Some(pauses) = &mut self.pauses {
            let range = pauses.range;
            *pauses = Pauses::new(range);
            if let Some(next) = self.next {
                self.wait(range, now);
                self.next = self.next.min(Some(next));
            }
        }
    }

    /// The next try is under way, and only its failure plans another one.
    pub fn pause_until_failure(&mut self) {
        self.next = None;
    }

    /// The user has decided what happens now.
    pub fn stop(&mut self) {
        *self = Self::default();
    }

    /// A next try is planned.
    #[cfg(any(target_os = "linux", test))]
    pub fn is_waiting(&self) -> bool {
        self.next.is_some()
    }

    /// Ends when it is time for the next try, and never if there is none.
    pub async fn is_due(&self) {
        match self.next {
            Some(next) => tokio::time::sleep_until(next).await,
            None => std::future::pending().await,
        }
    }
}

/// Whether the firewall was refused, so that traffic goes out directly. A try that is refused, too,
/// goes from this state to the same one. In any other the firewall has been set again.
#[cfg(any(target_os = "linux", test))]
pub fn is_unblocked(state: &TunnelState) -> bool {
    matches!(state, TunnelState::Error(error) if !error.is_blocking())
}

/// `None` for what only the user can change, and for what is tried again elsewhere.
fn pauses_for(error: &ErrorState) -> Option<Range> {
    if !error.is_blocking() {
        // Whatever the cause is, the next try also tries to block.
        return Some(UNBLOCKED);
    }
    match error.cause() {
        ErrorStateCause::SetFirewallPolicyError(_)
        | ErrorStateCause::SetDnsError
        | ErrorStateCause::StartTunnelError => Some(BLOCKED),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use talpid_types::tunnel::{
        ActionAfterDisconnect, FirewallPolicyError, ParameterGenerationError,
    };

    fn blocked(cause: ErrorStateCause) -> TunnelState {
        TunnelState::Error(ErrorState::new(cause, None))
    }

    fn unblocked(cause: ErrorStateCause) -> TunnelState {
        let failure = Some(FirewallPolicyError::Generic);
        TunnelState::Error(ErrorState::new(cause, failure))
    }

    fn disconnected() -> TunnelState {
        TunnelState::Disconnected {
            location: None,
            #[cfg(not(target_os = "android"))]
            locked_down: false,
        }
    }

    /// How long until the next try, if `state` comes after another try.
    fn pause(trying: &mut KeepTrying, state: &TunnelState, now: Instant) -> Option<u64> {
        trying.observe(
            &TunnelState::Disconnecting(ActionAfterDisconnect::Block),
            now,
        );
        assert_eq!(trying.next, None, "a try is under way");
        trying.observe(state, now);
        trying.next.map(|next| (next - now).as_secs())
    }

    #[test]
    fn only_what_can_go_away_by_itself_is_tried_again() {
        let now = Instant::now();
        let of = |state: &TunnelState| pause(&mut KeepTrying::default(), state, now);
        let passing = || {
            [
                ErrorStateCause::SetFirewallPolicyError(FirewallPolicyError::Generic),
                ErrorStateCause::SetDnsError,
                ErrorStateCause::StartTunnelError,
            ]
        };
        let lasting = || {
            [
                ErrorStateCause::AuthFailed(None),
                ErrorStateCause::Ipv6Unavailable,
                ErrorStateCause::IsOffline,
                ErrorStateCause::TunnelParameterError(ParameterGenerationError::NoMatchingRelay),
            ]
        };
        for cause in passing() {
            assert_eq!(of(&blocked(cause)), Some(5));
        }
        for cause in lasting() {
            assert_eq!(of(&blocked(cause)), None);
        }
        for cause in passing().into_iter().chain(lasting()) {
            assert_eq!(of(&unblocked(cause)), Some(1), "nothing is blocked");
        }
        assert_eq!(of(&disconnected()), None);
    }

    #[test]
    fn the_pauses_grow_until_something_changes() {
        let now = Instant::now();
        let failed = blocked(ErrorStateCause::StartTunnelError);
        let mut trying = KeepTrying::default();
        let pauses = |trying: &mut KeepTrying, count| -> Vec<u64> {
            (0..count)
                .map(|_| pause(trying, &failed, now).unwrap())
                .collect()
        };
        assert_eq!(
            pauses(&mut trying, 9),
            [5, 10, 20, 40, 80, 160, 300, 300, 300]
        );
        // Before the next try, and while one is under way.
        trying.start_over(now);
        assert_eq!(trying.next, Some(now + BLOCKED.0));
        assert_eq!(pauses(&mut trying, 2), [10, 20]);
        trying.observe(
            &TunnelState::Disconnecting(ActionAfterDisconnect::Block),
            now,
        );
        trying.start_over(now);
        assert_eq!(trying.next, None);
        assert_eq!(pauses(&mut trying, 2), [5, 10]);
        // A connection that worked, and a click.
        trying.observe(&disconnected(), now);
        assert_eq!(pauses(&mut trying, 2), [5, 10]);
        trying.stop();
        assert_eq!(trying.next, None);
        assert_eq!(pauses(&mut trying, 2), [5, 10]);
        // Now it is more urgent, and then less.
        let leaking = unblocked(ErrorStateCause::StartTunnelError);
        assert_eq!(pause(&mut trying, &leaking, now), Some(1));
        assert_eq!(pause(&mut trying, &leaking, now), Some(2));
        assert_eq!(pauses(&mut trying, 2), [5, 10]);
    }

    #[test]
    fn a_refused_block_is_tried_every_five_seconds_however_often_it_is_reported() {
        let now = Instant::now();
        let mut trying = KeepTrying::default();
        let pauses: Vec<_> = (0..100)
            .map(|_| {
                trying.pause_until_failure();
                trying.while_unblocked(true, now);
                let next = trying.next.unwrap();
                trying.while_unblocked(true, now + Duration::from_millis(500));
                assert_eq!(trying.next, Some(next));
                (next - now).as_secs()
            })
            .collect();
        assert_eq!(pauses[..5], [1, 2, 4, 5, 5]);
        assert!(pauses[5..].iter().all(|pause| *pause == 5));
        trying.while_unblocked(false, now);
        assert_eq!(trying.next, None);
        trying.while_unblocked(true, now);
        assert_eq!(trying.next, Some(now + UNBLOCKED.0));
    }

    #[test]
    fn only_a_refused_firewall_leaves_traffic_unblocked() {
        assert!(is_unblocked(&unblocked(ErrorStateCause::SetDnsError)));
        for state in [
            blocked(ErrorStateCause::SetDnsError),
            disconnected(),
            TunnelState::Disconnecting(ActionAfterDisconnect::Block),
        ] {
            assert!(!is_unblocked(&state));
        }
    }

    /// Every pause is time in which traffic goes out directly.
    #[test]
    fn while_nothing_is_blocked_no_pause_is_longer_than_five_seconds() {
        let now = Instant::now();
        let leaking = unblocked(ErrorStateCause::SetFirewallPolicyError(
            FirewallPolicyError::Generic,
        ));
        let mut trying = KeepTrying::default();
        let pauses: Vec<_> = (0..1000)
            .map(|_| pause(&mut trying, &leaking, now).unwrap())
            .collect();
        assert_eq!(pauses[..5], [1, 2, 4, 5, 5]);
        assert!(pauses[5..].iter().all(|pause| *pause == 5));
    }

    /// Otherwise somebody who changes things all the time would never be connected.
    #[test]
    fn a_change_never_makes_the_next_try_later() {
        let now = Instant::now();
        let mut trying = KeepTrying::default();
        trying.observe(&blocked(ErrorStateCause::SetDnsError), now);
        for seconds in 1..5 {
            trying.start_over(now + Duration::from_secs(seconds));
            assert_eq!(trying.next, Some(now + BLOCKED.0));
        }
        let mut idle = KeepTrying::default();
        idle.start_over(now);
        assert_eq!(idle.next, None);
    }

    #[tokio::test(start_paused = true)]
    async fn a_try_is_due_after_the_pause_and_never_once_stopped() {
        let mut trying = KeepTrying::default();
        let failed = blocked(ErrorStateCause::SetDnsError);
        let start = Instant::now();
        trying.observe(&failed, start);
        trying.is_due().await;
        assert_eq!(start.elapsed(), BLOCKED.0);

        trying.observe(&failed, Instant::now());
        trying.stop();
        let long = Duration::from_secs(24 * 60 * 60);
        assert!(tokio::time::timeout(long, trying.is_due()).await.is_err());
    }
}
