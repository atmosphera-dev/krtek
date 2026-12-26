//! What the firewall permits right now. The one place where it can become more or less.

use super::{
    Error, HookError, LocalGuard, Result, Status, local_table::LocalTable, neighbours, nft,
    permissions::Permissions,
};
use crate::{Openings, SystemPlan};
use std::{
    collections::HashSet,
    sync::{Mutex, MutexGuard, PoisonError},
};
use tokio::sync::{Notify, watch};

pub type SetOpenings = Box<dyn Fn(Openings) -> std::result::Result<(), HookError> + Send + Sync>;

/// One lock covers the decision and the kernel call, so that a plan that is being applied can't
/// open what a newer one has just taken away.
pub struct Firewall {
    state: Mutex<State>,
    set_openings: SetOpenings,
    status: watch::Sender<Status>,
    /// A change could not be made, so somebody has to try again.
    pub failed: Notify,
}

/// One call of `restrict`, `apply` or `clear`, in the order in which they were made. Work that is
/// done later knows by it whether it is still wanted: a removal that is late would open what a
/// newer plan has blocked.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Decision(u64);

#[derive(Default)]
struct State {
    /// The newest plan that was seen.
    revision: u64,
    /// The last one that was made.
    decision: Decision,
    /// What the table has to say. `None`: there should be no table.
    permissions: Option<Permissions>,
    /// Lets packets into the local networks that `permissions` permits. It ends with this process.
    local: LocalTable,
    /// What was last opened in Mullvad's table. `None`: not known.
    openings: Option<Openings>,
    /// This table or Mullvad's may say something else, because the last change failed.
    outdated: bool,
    /// Where this process made its changes from.
    ports: HashSet<u32>,
}

impl Firewall {
    pub fn new(set_openings: SetOpenings, status: watch::Sender<Status>) -> Self {
        Firewall {
            state: Mutex::default(),
            set_openings,
            status,
            failed: Notify::new(),
        }
    }

    /// Permit only what the current state and `plan` both permit, and block the ranges of both.
    pub fn restrict(&self, plan: &SystemPlan) -> Result<()> {
        self.restrict_locked(&mut self.lock(), plan)
    }

    /// The same as a decision of its own, which ends every removal from before.
    pub fn decide_to_restrict(&self, plan: &SystemPlan) -> Result<()> {
        let mut state = self.lock();
        state.decide_on(plan.revision);
        self.restrict_locked(&mut state, plan)
    }

    fn restrict_locked(&self, state: &mut State, plan: &SystemPlan) -> Result<()> {
        if plan.revision < state.revision {
            // A newer plan has restricted more already.
            return Ok(());
        }
        state.revision = plan.revision;
        let now = state.permissions.clone().unwrap_or_default();
        let restricted = now.restricted_to(&Permissions::of(plan));
        // Without private paths, before and after, there is no table.
        if now == restricted && !state.outdated {
            return Ok(());
        }
        self.status.send_replace(Status::NotApplied {
            revision: plan.revision,
            reason: None,
        });
        let openings = restricted.openings();
        // All, whatever happens to the first: each one blocks by itself.
        let local = state.write_local(&restricted);
        let table = state.write(restricted);
        let waiting = state.drop_waiting_packets();
        let mullvad = self.open_in_mullvad(state, openings);
        if state.outdated {
            self.failed.notify_one();
        }
        local.and(table).and(waiting).and(mullvad)
    }

    /// Permit everything that `plan` does, unless there is a newer one.
    pub fn permit(&self, plan: &SystemPlan) -> Result<()> {
        let mut state = self.lock();
        if plan.revision < state.revision {
            return Err(Error::Superseded);
        }
        let permissions = Permissions::of(plan);
        // Nothing passes before both agree, so this table is the last word.
        self.open_in_mullvad(&mut state, permissions.openings())?;
        if state.permissions.as_ref() == Some(&permissions) && !state.outdated {
            return Ok(());
        }
        state.write_all(permissions)
    }

    /// Write both tables again as they should be.
    pub fn restore(&self) -> Result<()> {
        let mut state = self.lock();
        let Some(permissions) = state.permissions.clone() else {
            return Ok(());
        };
        let openings = permissions.openings();
        // Mullvad's table may have been reset too. Forgotten first, so that whoever finishes this
        // after an error sets them again.
        state.openings = None;
        state.write_all(permissions)?;
        state.drop_waiting_packets()?;
        self.open_in_mullvad(&mut state, openings)
    }

    /// What guards the local networks that are open.
    pub fn local_guard(&self) -> LocalGuard {
        let state = self.lock();
        let permissions = state.permissions.as_ref();
        let connections = permissions.map(Permissions::connections);
        match connections.unwrap_or_default().is_empty() {
            true => LocalGuard::Closed,
            false => LocalGuard::BestEffort,
        }
    }

    /// There should be a table.
    pub fn has_table(&self) -> bool {
        self.lock().permissions.is_some()
    }

    /// Somebody else changed it, and perhaps Mullvad's table too.
    pub fn mark_outdated(&self) {
        let mut state = self.lock();
        state.outdated = true;
        state.openings = None;
    }

    pub fn is_outdated(&self) -> bool {
        self.lock().outdated
    }

    pub fn has_newer_than(&self, revision: u64) -> bool {
        self.lock().revision > revision
    }

    /// Make a decision, and let `queue` hand on the work that follows from it. Both happen under
    /// one lock, so the work is done in the order of the decisions, whoever makes them.
    pub fn decide_to_apply<T>(&self, revision: u64, queue: impl FnOnce(Decision) -> T) -> T {
        let mut state = self.lock();
        state.decide_on(revision);
        queue(state.decision)
    }

    pub fn decide_to_remove<T>(&self, queue: impl FnOnce(Decision) -> T) -> T {
        let mut state = self.lock();
        state.decision.0 += 1;
        queue(state.decision)
    }

    pub fn is_the_last(&self, decision: Decision) -> bool {
        self.lock().decision == decision
    }

    pub fn revision(&self) -> u64 {
        self.lock().revision
    }

    /// Close Mullvad's table and permit nothing, but keep the ranges blocked.
    pub fn close(&self) -> Result<()> {
        let mut state = self.lock();
        let mullvad = self.open_in_mullvad(&mut state, Openings::default());
        let blocked = state
            .permissions
            .clone()
            .map(|now| now.restricted_to(&Permissions::default()));
        let local = state.write_local(&Permissions::default());
        let table = blocked.map_or(Ok(()), |blocked| state.write(blocked));
        // Writing this table says nothing about Mullvad's.
        state.outdated |= mullvad.is_err();
        local.and(table).and(mullvad)
    }

    /// The same for a plan that failed after it had permitted something.
    pub fn roll_back(&self) -> Result<()> {
        let closed = self.close();
        let waiting = self.lock().drop_waiting_packets();
        closed.and(waiting)
    }

    /// Remove the table, unless something else was decided since.
    pub fn delete(&self, decision: Decision) -> Result<()> {
        let mut state = self.lock();
        if state.decision != decision {
            return Err(Error::Superseded);
        }
        state.write_local(&Permissions::default())?;
        let port = nft::delete_table().map_err(Error::Firewall)?;
        state.ports.insert(port);
        state.permissions = None;
        state.outdated = false;
        Ok(())
    }

    /// Whether a change that was made from `ports` is somebody else's, and matters.
    pub fn is_foreign(&self, ports: &[u32]) -> bool {
        let state = self.lock();
        state.permissions.is_some() && ports.iter().any(|port| !state.ports.contains(port))
    }

    /// Say how far `plan` is, unless there is a newer one.
    pub fn report(&self, revision: u64, status: Status) {
        let state = self.lock();
        if revision >= state.revision {
            self.publish(status);
        }
    }

    /// Say how far a removal is, unless something else was decided since.
    pub fn report_removal(&self, decision: Decision, status: Status) {
        let state = self.lock();
        if state.decision == decision {
            self.publish(status);
        }
    }

    fn publish(&self, status: Status) {
        self.status.send_if_modified(|current| {
            let changed = *current != status;
            *current = status;
            changed
        });
    }

    fn open_in_mullvad(&self, state: &mut State, openings: Openings) -> Result<()> {
        if state.openings.as_ref() == Some(&openings) {
            return Ok(());
        }
        let result = (self.set_openings)(openings.clone());
        state.openings = result.is_ok().then_some(openings);
        result.map_err(|error| {
            state.outdated = true;
            Error::Openings(error)
        })
    }

    /// The state is always a complete one, so a panic elsewhere is no reason to stop blocking.
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl State {
    /// An older plan decides nothing.
    fn decide_on(&mut self, revision: u64) {
        if revision >= self.revision {
            self.decision.0 += 1;
        }
    }

    fn drop_waiting_packets(&mut self) -> Result<()> {
        neighbours::drop_waiting_packets().map_err(|error| {
            self.outdated = true;
            Error::WaitingPackets(error)
        })
    }

    /// The table that opens local networks comes last.
    fn write_all(&mut self, permissions: Permissions) -> Result<()> {
        self.write(permissions.clone())?;
        self.write_local(&permissions)
    }

    fn write_local(&mut self, permissions: &Permissions) -> Result<()> {
        self.local.set(&permissions.local_marks()).map_err(|error| {
            self.outdated = true;
            Error::LocalFirewall(error)
        })
    }

    fn write(&mut self, permissions: Permissions) -> Result<()> {
        let rules = permissions.rules();
        self.permissions = Some(permissions);
        self.outdated = true;
        let port = nft::replace_table(&rules).map_err(Error::Firewall)?;
        self.ports.insert(port);
        self.outdated = false;
        Ok(())
    }
}
