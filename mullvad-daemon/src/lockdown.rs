//! Whether the block of lockdown mode is really there, and trying again while it isn't.
//!
//! In the disconnected state, Mullvad's state machine says "locked down" because of the setting,
//! also if the system has refused the firewall. The one who writes the table knows better.

use crate::keep_trying::KeepTrying;
use mullvad_types::settings::local_network_access::status::MullvadTableProblem;
use talpid_core::private_paths::{SharedOpenings, TableStatus};
use tokio::{sync::watch, task::AbortHandle, time::Instant};

pub struct Firewall {
    table: SharedOpenings,
    status: watch::Receiver<TableStatus>,
    /// The disconnected state should block everything.
    lockdown: bool,
    trying: KeepTrying,
    /// Puts the table back when another program changes it.
    keeper: Option<AbortHandle>,
}

impl Drop for Firewall {
    fn drop(&mut self) {
        if let Some(keeper) = &self.keeper {
            keeper.abort();
        }
    }
}

impl Firewall {
    pub fn new(table: SharedOpenings, lockdown: bool) -> Self {
        let mut status = table.status();
        // It may have changed before anybody looked.
        status.mark_changed();
        let keeper = match table.keep() {
            Ok(keep) => Some(tokio::spawn(keep).abort_handle()),
            Err(error) => {
                log::error!("Changes to the firewall by others are not noticed: {error}");
                None
            }
        };
        Self {
            table,
            status,
            lockdown,
            trying: KeepTrying::default(),
            keeper,
        }
    }

    /// What the state machine says.
    pub fn set_lockdown(&mut self, lockdown: bool) {
        self.lockdown = lockdown;
    }

    /// Only true if there is a block.
    pub fn is_locked_down(&self) -> bool {
        self.lockdown && self.status.borrow().is_there
    }

    /// Something should be blocked, and nothing is.
    pub fn problem(&self) -> Option<MullvadTableProblem> {
        let status = *self.status.borrow();
        let problem = match status.is_taken {
            true => MullvadTableProblem::OwnedByAnother,
            false => MullvadTableProblem::Refused,
        };
        (status.is_behind && !status.is_there).then_some(problem)
    }

    /// The system refuses a change, which is tried again until it doesn't.
    pub fn is_refused(&self) -> bool {
        self.status.borrow().is_behind
    }

    /// One future for a change of the table, one for the time of the next try.
    pub fn changed_or_due(&mut self) -> (impl Future<Output = ()>, impl Future<Output = ()>) {
        let changed = async {
            if self.status.changed().await.is_err() {
                std::future::pending::<()>().await;
            }
        };
        (changed, self.trying.is_due())
    }

    /// To be called after each change.
    pub fn observe(&mut self, now: Instant) {
        let is_behind = self.status.borrow_and_update().is_behind;
        self.trying.while_unblocked(is_behind, now);
    }

    /// The last thing that happens to the table.
    pub fn let_go(&self) {
        if let Err(error) = self.table.let_go() {
            log::error!("The firewall is not let go: {error}");
        }
    }

    /// Its result is a change of the table.
    pub fn try_again(&mut self) {
        self.trying.pause_until_failure();
        let table = self.table.clone();
        // Blocks for as long as the kernel needs.
        tokio::task::spawn_blocking(move || {
            if let Err(error) = table.try_again() {
                log::error!("The firewall is still refused: {error}");
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn firewall(lockdown: bool) -> (Firewall, watch::Sender<TableStatus>) {
        let mut firewall = Firewall::new(SharedOpenings::default(), lockdown);
        let (sender, status) = watch::channel(TableStatus::default());
        firewall.status = status;
        (firewall, sender)
    }

    fn table(is_there: bool, is_behind: bool) -> TableStatus {
        TableStatus {
            is_there,
            is_behind,
            is_taken: false,
        }
    }

    #[tokio::test]
    async fn a_block_is_only_claimed_if_it_is_there() {
        use MullvadTableProblem::{OwnedByAnother, Refused};
        for (lockdown, status, is_locked_down, is_refused) in [
            (true, table(true, false), true, false),
            // Without the local ranges, or the one from before.
            (true, table(true, true), true, true),
            (true, table(false, true), false, true),
            (false, table(false, false), false, false),
            // Mullvad is on its way to disconnected.
            (false, table(true, false), false, false),
        ] {
            let (firewall, sender) = firewall(lockdown);
            sender.send(status).unwrap();
            assert_eq!(firewall.is_locked_down(), is_locked_down);
            assert_eq!(firewall.is_refused(), is_refused);
            let problem = (!status.is_there && status.is_behind).then_some(Refused);
            assert_eq!(firewall.problem(), problem);
            let is_taken = TableStatus {
                is_taken: true,
                ..status
            };
            sender.send(is_taken).unwrap();
            assert_eq!(firewall.problem(), problem.map(|_| OwnedByAnother));
        }
    }

    #[tokio::test(start_paused = true)]
    async fn it_is_tried_again_until_it_is_in_place() {
        let (mut firewall, sender) = firewall(true);
        sender.send(table(false, true)).unwrap();
        let mut pauses = vec![];
        for _ in 0..6 {
            firewall.changed_or_due().0.await;
            let start = Instant::now();
            firewall.observe(start);
            firewall.changed_or_due().1.await;
            pauses.push(start.elapsed().as_secs());
            firewall.trying.pause_until_failure();
            sender.send(table(false, true)).unwrap();
        }
        assert_eq!(pauses, [1, 2, 4, 5, 5, 5]);
        sender.send(table(true, false)).unwrap();
        firewall.observe(Instant::now());
        let long = std::time::Duration::from_secs(3600);
        let due = tokio::time::timeout(long, firewall.trying.is_due());
        assert!(due.await.is_err());
    }
}
