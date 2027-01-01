//! What the firewall permits right now. The one place where it can become more or less.

use super::{
    Error, HookError, LocalGuard, Result, Status,
    guard::Guard,
    neighbours, networks, nft,
    owned_table::OwnedTable,
    permissions::{Action, Permissions, Rule, either},
    reverse_path,
};
use crate::{Confirmed, InterfaceIndex, Openings, SystemPlan};
use ipnetwork::IpNetwork;
use krtek_netfilter::Owner;
use std::{
    collections::HashSet,
    io,
    sync::{Mutex, MutexGuard, PoisonError},
};
use talpid_types::net::ipnetwork_sub::IpNetworkSub;
use tokio::sync::{Notify, watch};

pub type SetOpenings = Box<dyn Fn(Openings) -> std::result::Result<(), HookError> + Send + Sync>;

/// One lock covers the decision and the kernel call, so that a plan that is being applied can't
/// open what a newer one has just taken away.
pub struct Firewall {
    state: Mutex<State>,
    set_openings: SetOpenings,
    guard: Guard,
    status: watch::Sender<Status>,
    /// A change could not be made, so somebody has to try again.
    pub failed: Notify,
}

/// One call of `restrict`, `apply` or `clear`, in the order in which they were made. Work that is
/// done later knows by it whether it is still wanted: a removal that is late would open what a
/// newer plan has blocked.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Decision(u64);

struct State {
    /// The newest plan that was seen.
    revision: u64,
    /// The last one that was made.
    decision: Decision,
    /// What the table has to say. `None`: there should be no table.
    permissions: Option<Permissions>,
    /// The table belongs to it.
    owner: Owner,
    /// Lets packets into the local networks that `permissions` permits. It ends with this process.
    local: OwnedTable,
    /// Sends questions to the DNS forwarder. It ends with this process.
    redirect: OwnedTable,
    /// How the local networks are guarded that the last plan wanted.
    local_guard: LocalGuard,
    /// What was last opened in Mullvad's table. `None`: not known.
    openings: Option<Openings>,
    /// This table or Mullvad's may say something else, because the last change failed.
    outdated: bool,
    /// The private ranges in the table that was last written. A change that fails leaves it as it
    /// is.
    held: Vec<IpNetwork>,
    /// Somebody else changed the table since, so `held` may be gone.
    is_touched: bool,
    /// It is said once.
    has_arp_failed: bool,
    /// Where this process made its changes from.
    ports: HashSet<u32>,
}

impl Firewall {
    pub fn new(set_openings: SetOpenings, guard: Guard, status: watch::Sender<Status>) -> Self {
        Firewall {
            state: Mutex::new(State {
                revision: 0,
                decision: Decision::default(),
                permissions: None,
                owner: Owner::default(),
                local: OwnedTable::for_local_networks(),
                redirect: OwnedTable::for_dns(),
                local_guard: LocalGuard::default(),
                openings: None,
                outdated: false,
                held: vec![],
                is_touched: false,
                has_arp_failed: false,
                ports: HashSet::new(),
            }),
            set_openings,
            guard,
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
        self.status.send_modify(|status| {
            let ranges_held = !matches!(
                status,
                Status::NotApplied {
                    ranges_held: false,
                    ..
                }
            );
            *status = Status::NotApplied {
                revision: plan.revision,
                reason: None,
                ranges_held,
            };
        });
        let openings = restricted.openings();
        self.guard.close_all_but(&restricted.connections());
        let table = self.take_away(state, restricted);
        let mullvad = self.open_in_mullvad(state, openings);
        if state.outdated {
            self.failed.notify_one();
        }
        table.and(mullvad)
    }

    /// Permit everything that `plan` does, unless there is a newer one.
    pub fn permit(&self, plan: &SystemPlan) -> Result<()> {
        let mut state = self.lock();
        if plan.revision < state.revision {
            return Err(Error::Superseded);
        }
        let wanted = Permissions::of(plan);
        let connections = wanted.connections();
        // What has ended meanwhile is not even tried.
        let (ended, checked) = self.ended(&connections);
        checked?;
        let permissions = wanted.only_with(|connection| !ended.contains(connection));
        let is_guarded = self.open_in_kernel(&mut state, &permissions)?;
        // Nothing passes before both agree, so this table is the last word.
        self.open_in_mullvad(&mut state, permissions.openings())?;
        if state.permissions.as_ref() != Some(&permissions) || state.outdated {
            state.write_all(permissions.clone())?;
        }
        state.local_guard = match is_guarded {
            _ if connections.is_empty() => LocalGuard::Closed,
            true => LocalGuard::Kernel,
            false => LocalGuard::BestEffort,
        };
        // Each connection was looked at before this. Only what has not changed since is meant.
        self.close_ended_locked(&mut state, plan)?;
        self.guard.release_all_but(&ranges_of(&state));
        Ok(())
    }

    /// Close the local networks of `plan` whose connection has ended. The kernel stops their
    /// packets by itself already.
    pub fn close_ended(&self, plan: &SystemPlan) -> Result<()> {
        self.close_ended_locked(&mut self.lock(), plan)
    }

    /// Which of these connections are over. Each is asked for once, so that all ranges of one get the
    /// same answer.
    ///
    /// Without a count, the kernel is asked what it is connected to now. If it can't say, there is an
    /// error besides, and the connection counts as over: nothing stays open until it works again.
    fn ended(&self, connections: &[Confirmed]) -> (Vec<Confirmed>, Result<()>) {
        let mut checked = Ok(());
        let mut is_current = |connection: &Confirmed| match connection.count {
            Some(_) => self.guard.is_current(connection),
            None => networks::still_has(connection).unwrap_or_else(|error| {
                checked = Err(Error::Watch(error));
                false
            }),
        };
        let connections = connections.iter().copied();
        let ended = connections.filter(|one| !is_current(one)).collect();
        (ended, checked)
    }

    fn close_ended_locked(&self, state: &mut State, plan: &SystemPlan) -> Result<()> {
        let wanted = Permissions::of(plan).connections();
        let open = state.permissions.as_ref().map(Permissions::connections);
        let (ended, checked) = self.ended(&either(&wanted, &open.unwrap_or_default()));
        let closed = self.close_locked(state, &ended);
        if wanted.iter().any(|connection| ended.contains(connection)) {
            state.local_guard = LocalGuard::Ended;
        }
        closed.and(checked)
    }

    /// Close the local networks of the connections that have ended.
    fn close_locked(&self, state: &mut State, ended: &[Confirmed]) -> Result<()> {
        let now = state.permissions.clone().unwrap_or_default();
        if !now.connections().iter().any(|one| ended.contains(one)) {
            return Ok(());
        }
        let left = now.only_with(|connection| !ended.contains(connection));
        self.guard.close_all_but(&left.connections());
        let openings = left.openings();
        let table = self.take_away(state, left);
        state.local_guard = LocalGuard::Ended;
        table.and(self.open_in_mullvad(state, openings))
    }

    /// A device has told its hardware address. For kernels that don't tell the guard by themselves.
    ///
    /// The message can be late, and the device in the next network. So the connection has to be the
    /// permitted one before and after.
    pub fn learn(&self, interface: InterfaceIndex, address: [u8; 6]) -> Result<()> {
        if !self.guard.has_to_be_told() {
            return Ok(());
        }
        let mut state = self.lock();
        let permissions = state.permissions.as_ref();
        let connections = permissions.map(Permissions::connections);
        let mut connections = connections.unwrap_or_default().into_iter();
        let Some(connection) = connections.find(|one| one.interface == interface) else {
            return Ok(());
        };
        let mut is_current = networks::still_has(&connection);
        if let Ok(true) = is_current {
            self.guard.learn(interface, address);
            is_current = networks::still_has(&connection);
        }
        if let Ok(true) = is_current {
            return Ok(());
        }
        let closed = self.close_locked(&mut state, &[connection]);
        if is_current.is_err() {
            // It may have been the right one, so it is opened again as soon as that can be said.
            state.outdated = true;
            self.failed.notify_one();
        }
        is_current.map_err(Error::Watch).and(closed)
    }

    /// What devices have told may have been missed. Asked again, they tell it to [`Self::learn`].
    pub fn ask_devices_again(&self) -> Result<()> {
        if !self.guard.has_to_be_told() {
            return Ok(());
        }
        let state = self.lock();
        let permissions = state.permissions.as_ref();
        let connections = permissions.map(Permissions::connections);
        let asked = connections.unwrap_or_default().into_iter().map(|one| {
            neighbours::forget_unknown_devices(one.interface, &self.guard)
                .map_err(Error::WaitingPackets)
        });
        // One that fails is no reason to leave out the others.
        asked.fold(Ok(()), Result::and)
    }

    /// Approve the local networks, before anything lets packets through to where that is asked.
    /// Returns whether the kernel guards them.
    fn open_in_kernel(&self, state: &mut State, permissions: &Permissions) -> Result<bool> {
        let is_guarded = self.guard.open(&permissions.local_ranges());
        let is_guarded = is_guarded.map_err(Error::Guard)?;
        let open = state.permissions.as_ref().map(Permissions::connections);
        let open = open.unwrap_or_default();
        for connection in permissions.connections() {
            if !open.contains(&connection) {
                neighbours::forget_unknown_devices(connection.interface, &self.guard)
                    .map_err(Error::WaitingPackets)?;
            }
        }
        Ok(is_guarded)
    }

    /// Write permissions that permit nothing new, and drop what has passed the old ones and is
    /// still here. Only then the guard does not have to stop it any more.
    fn take_away(&self, state: &mut State, permissions: Permissions) -> Result<()> {
        if permissions.connections().is_empty() {
            state.local_guard = LocalGuard::Closed;
        }
        // All, whatever happens to the first: each one takes something away by itself.
        let tables = state.write_less(permissions);
        let waiting = state.drop_waiting_packets();
        let result = tables.and(waiting);
        if result.is_ok() {
            self.guard.release_all_but(&ranges_of(state));
        }
        result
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

    /// This process is ending. What it leaves can be changed by everybody, like the table of the
    /// startup.
    pub fn let_go(&self) -> Result<()> {
        let mut state = self.lock();
        state.owner.let_go();
        let permissions = state.permissions.clone();
        permissions.map_or(Ok(()), |permissions| state.write(permissions))
    }

    pub fn local_guard(&self) -> LocalGuard {
        self.lock().local_guard
    }

    /// There should be a table.
    pub fn has_table(&self) -> bool {
        self.lock().permissions.is_some()
    }

    /// Somebody else changed it, and perhaps Mullvad's table too.
    pub fn mark_outdated(&self) {
        let mut state = self.lock();
        state.outdated = true;
        state.is_touched = true;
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
        self.guard.close_all_but(&[]);
        let table = blocked.map_or(Ok(()), |blocked| state.write_less(blocked));
        // Writing this table says nothing about Mullvad's.
        state.outdated |= mullvad.is_err();
        table.and(mullvad)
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
        self.guard.close_all_but(&[]);
        state.write_local(&Permissions::default())?;
        state.answer_arp(&[]);
        let port = nft::delete_table(&mut state.owner).map_err(Error::Firewall)?;
        state.ports.insert(port);
        state.redirect.set(&[]).map_err(Error::Firewall)?;
        state.permissions = None;
        state.outdated = false;
        state.held.clear();
        state.local_guard = LocalGuard::Closed;
        self.guard.release_all_but(&[]);
        Ok(())
    }

    /// Whether a change that was made from `ports` is somebody else's, and matters.
    pub fn is_foreign(&self, ports: &[u32]) -> bool {
        let state = self.lock();
        state.permissions.is_some() && ports.iter().any(|port| !state.ports.contains(port))
    }

    /// The status for something that is not in place.
    pub fn problem(&self, revision: u64, reason: Option<String>) -> Status {
        Status::NotApplied {
            revision,
            reason,
            ranges_held: self.lock().holds_ranges(),
        }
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

fn ranges_of(state: &State) -> Vec<(InterfaceIndex, IpNetwork)> {
    let permissions = state.permissions.as_ref();
    let ranges = permissions.map(Permissions::local_ranges);
    let ranges = ranges.unwrap_or_default().into_iter();
    ranges
        .map(|(connection, range)| (connection.interface, range))
        .collect()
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

    /// Without it a network with a private range may lose the internet, but nothing gets out.
    fn answer_arp(&mut self, private: &[IpNetwork]) {
        match reverse_path::answer_arp(private) {
            Ok(port) => {
                self.ports.insert(port);
                self.has_arp_failed = false;
            }
            Err(error) => {
                if !std::mem::replace(&mut self.has_arp_failed, true) {
                    log::warn!("Networks with a private range may lose the internet: {error}");
                }
            }
        }
    }

    /// The table that opens local networks comes last.
    fn write_all(&mut self, permissions: Permissions) -> Result<()> {
        self.write(permissions.clone())?;
        self.write_local(&permissions)
    }

    /// The table that opens local networks comes first. If it fails, writing the other one does not
    /// make up for that.
    fn write_less(&mut self, permissions: Permissions) -> Result<()> {
        let local = self.write_local(&permissions);
        let table = self.write(permissions);
        self.outdated |= local.is_err();
        local.and(table)
    }

    fn write_local(&mut self, permissions: &Permissions) -> Result<()> {
        self.local.set(&permissions.local_marks()).map_err(|error| {
            self.outdated = true;
            Error::LocalFirewall(error)
        })
    }

    fn write(&mut self, permissions: Permissions) -> Result<()> {
        let (rules, dns_rules) = (permissions.rules(), permissions.dns_rules());
        let redirect_rules = permissions.redirect_rules();
        self.answer_arp(permissions.private_ranges());
        self.permissions = Some(permissions);
        self.outdated = true;
        let port = self.write_tables(&rules, dns_rules.as_deref(), &redirect_rules);
        let port = port.map_err(|error| {
            if self.is_touched {
                self.held.clear();
            }
            Error::Firewall(error)
        })?;
        self.ports.insert(port);
        self.outdated = false;
        self.held = self.private_ranges().to_vec();
        self.is_touched = false;
        Ok(())
    }

    /// What is refused must have somewhere to go by then. So the redirection is there first, and goes
    /// last. Who asks in between would have no answer.
    fn write_tables(
        &mut self,
        rules: &[Rule],
        dns_rules: Option<&[Rule]>,
        redirect_rules: &[Rule],
    ) -> io::Result<u32> {
        let is_first = redirects_questions(redirect_rules);
        if is_first {
            self.redirect.set(redirect_rules)?;
        }
        let port = nft::replace_table(&mut self.owner, rules, dns_rules)?;
        if !is_first {
            self.redirect.set(redirect_rules)?;
        }
        Ok(port)
    }

    fn private_ranges(&self) -> &[IpNetwork] {
        let permissions = self.permissions.as_ref();
        permissions.map_or(&[], Permissions::private_ranges)
    }

    /// The unreachable routes are not enough: they don't stop a program that has bound its socket to
    /// an interface.
    fn holds_ranges(&self) -> bool {
        covers(&self.held, self.private_ranges())
    }
}

/// Whether new questions go to the forwarder, and not only the answers to earlier ones come from it.
fn redirects_questions(redirect_rules: &[Rule]) -> bool {
    let mut rules = redirect_rules.iter();
    rules.any(|rule| matches!(rule.action, Action::Redirect(_)))
}

/// Whether every address of `wanted` is in one of the ranges that are `held`.
fn covers(held: &[IpNetwork], wanted: &[IpNetwork]) -> bool {
    wanted.iter().all(|range| {
        let same_family = held.iter().filter(|held| held.is_ipv4() == range.is_ipv4());
        let mut left = range.sub_all(same_family.copied());
        left.next().is_none()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DnsRedirect;

    #[test]
    fn the_redirection_is_written_first_only_while_it_gets_questions() {
        let rules = |dns| {
            let plan = SystemPlan {
                dns: Some(dns),
                ..SystemPlan::off(1)
            };
            Permissions::of(&plan).redirect_rules()
        };
        let all = DnsRedirect {
            advertised: vec!["192.0.2.1".parse().unwrap()],
            is_answered: true,
            ..DnsRedirect::default()
        };
        assert!(redirects_questions(&rules(all.clone())));
        let last = rules(all.with_last_answers_only());
        assert!(!last.is_empty() && !redirects_questions(&last));
        assert!(!redirects_questions(&[]));
    }

    #[test]
    fn ranges_are_held_only_if_every_address_is() {
        let ranges = |list: &[&str]| -> Vec<IpNetwork> {
            list.iter().map(|range| range.parse().unwrap()).collect()
        };
        let held = ranges(&["10.0.0.0/9", "10.128.0.0/9", "fd50::/64"]);
        for covered in [&[][..], &["10.0.0.0/8"], &["10.1.0.0/16", "fd50::7/128"]] {
            assert!(covers(&held, &ranges(covered)), "{covered:?}");
        }
        for open in ["192.168.1.0/24", "8.0.0.0/6", "fd50::/63"] {
            assert!(!covers(&held, &ranges(&["10.0.0.0/8", open])), "{open}");
        }
        assert!(!covers(&[], &ranges(&["10.0.0.0/8"])));
    }
}
