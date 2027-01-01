//! Applies one plan after the other, and puts back what others change in between.

use super::{
    Error, HookError, Result, Status, clear_system,
    firewall::{Decision, Firewall},
    neighbours::told_address,
    reverse_path,
    routing::{self, Interface, LocalInterface, Routing},
};
use crate::{
    SystemPlan,
    names::{DNS_FIREWALL_TABLE, FIREWALL_TABLE},
};
use futures::{StreamExt, future::BoxFuture};
use krtek_netfilter::{REPAIR_PAUSE, Watcher};
use krtek_netlink::{Change, Changes};
use netlink_packet_route::{RouteNetlinkMessage, rule::RuleMessage};
use rtnetlink::MulticastGroup;
use std::{error::Error as _, sync::Arc, time::Duration};
use tokio::{
    sync::{mpsc, oneshot},
    time::{Instant, sleep_until},
};

const GROUPS: [MulticastGroup; 8] = [
    MulticastGroup::Link,
    MulticastGroup::Neigh,
    MulticastGroup::Ipv4Ifaddr,
    MulticastGroup::Ipv6Ifaddr,
    MulticastGroup::Ipv4Route,
    MulticastGroup::Ipv6Route,
    MulticastGroup::Ipv4Rule,
    MulticastGroup::Ipv6Rule,
];

/// After a change to the routing rules. The hook in Mullvad's code takes them away and puts them
/// back each time Mullvad connects, which is no reason to report anything. The firewall blocks
/// meanwhile.
const HOOK_PAUSE: Duration = Duration::from_millis(50);
/// After something failed.
const RETRY_PAUSE: Duration = Duration::from_secs(1);
/// Look also when nobody has told about a change.
const CHECK_INTERVAL: Duration = Duration::from_secs(10);

pub type SetFirstRules = Box<
    dyn Fn(Vec<RuleMessage>) -> BoxFuture<'static, std::result::Result<(), HookError>>
        + Send
        + Sync,
>;

pub enum Command {
    Apply(Box<SystemPlan>, Decision, oneshot::Sender<Result<()>>),
    Clear(Decision, oneshot::Sender<Result<()>>),
}

/// What the system is kept at.
#[derive(Clone)]
enum Target {
    /// Whatever it is. There was no plan yet, or everything has been removed.
    Any,
    Plan(SystemPlan),
    /// Nothing of the private paths, which has not worked yet.
    Removal(Decision),
}

pub struct Worker {
    firewall: Arc<Firewall>,
    routing: Routing,
    set_first_rules: SetFirstRules,
    commands: mpsc::UnboundedReceiver<Command>,
    changes: Changes,
    table_changes: Watcher,
    target: Target,
    /// Whether every step for the plan worked.
    complete: bool,
    /// Why the plan could not be used. The system is then kept at one that only blocks.
    rejected: Option<String>,
    /// The tunnel's interface as it was when the routes were last looked at.
    interface: Option<Interface>,
    /// The same for the interfaces of the local networks.
    local: Vec<LocalInterface>,
    next_check: Instant,
    last_repair: Option<Instant>,
    /// What devices have told may have been missed, and they were not asked again yet.
    ask_devices: bool,
}

impl Worker {
    pub fn new(
        firewall: Arc<Firewall>,
        set_first_rules: SetFirstRules,
        commands: mpsc::UnboundedReceiver<Command>,
    ) -> Result<Self> {
        let handle = krtek_netlink::connection_for_requests().map_err(Error::Watch)?;
        let changes = krtek_netlink::changes(&GROUPS).map_err(Error::Watch)?;
        let table_changes =
            Watcher::new(&[FIREWALL_TABLE, DNS_FIREWALL_TABLE]).map_err(Error::Watch)?;
        Ok(Worker {
            firewall,
            routing: Routing::new(handle),
            set_first_rules,
            commands,
            changes,
            table_changes,
            target: Target::Any,
            complete: true,
            rejected: None,
            interface: None,
            local: vec![],
            next_check: Instant::now() + CHECK_INTERVAL,
            last_repair: None,
            ask_devices: false,
        })
    }

    pub async fn run(mut self) {
        loop {
            tokio::select! {
                command = self.commands.recv() => match command {
                    Some(Command::Apply(plan, decision, done)) => {
                        let result = self.apply(*plan, decision).await;
                        let _ = done.send(result);
                    }
                    Some(Command::Clear(decision, done)) => {
                        let result = self.clear(decision).await;
                        let _ = done.send(result);
                    }
                    None => return,
                },
                Some(change) = self.changes.next() => match change {
                    Change::To(change) => self.network_changed(&change),
                    Change::Missed => self.changes_missed(),
                },
                ports = self.table_changes.changed_from() => self.table_changed(ports),
                () = self.firewall.failed.notified() => self.check_soon(),
                () = sleep_until(self.next_check) => self.repair().await,
            }
        }
    }

    /// Everything is compared with the plan, and devices are asked again for what they may have told.
    fn changes_missed(&mut self) {
        self.ask_devices = true;
        self.check_soon();
    }

    fn ask_devices_again(&mut self) {
        let asked = self.firewall.ask_devices_again();
        self.ask_devices = asked.is_err();
        if let Err(error) = asked {
            log::warn!("A device stays blocked: {}", describe(&error));
            self.next_check = Instant::now() + RETRY_PAUSE;
        }
    }

    fn network_changed(&mut self, change: &RouteNetlinkMessage) {
        let Target::Plan(plan) = &self.target else {
            return;
        };
        if let RouteNetlinkMessage::NewNeighbour(neighbour) = change {
            if let Some((interface, address)) = told_address(neighbour)
                && let Err(error) = self.firewall.learn(interface, address)
            {
                log::warn!("A device stays blocked: {}", describe(&error));
            }
            return;
        }
        if routing::concerns_us(change, plan) {
            let pause = match change {
                RouteNetlinkMessage::NewRule(_) | RouteNetlinkMessage::DelRule(_) => HOOK_PAUSE,
                _ => Duration::ZERO,
            };
            self.check_after(pause);
        }
    }

    /// The rules in the table are not compared with the wanted ones. Whoever else touches it, it
    /// is written again. That is also so for a restriction whose plan is still to come.
    fn table_changed(&mut self, ports: std::io::Result<Vec<u32>>) {
        let foreign = match ports {
            Ok(ports) => self.firewall.is_foreign(&ports),
            Err(error) => {
                log::warn!("Changes to the firewall may have been missed: {error}");
                self.firewall.has_table()
            }
        };
        if foreign {
            log::warn!("The private paths' firewall table was changed by another program");
            self.firewall.mark_outdated();
            self.report_problem(self.firewall.revision(), None);
            self.check_soon();
        }
    }

    fn check_soon(&mut self) {
        self.check_after(Duration::ZERO);
    }

    fn check_after(&mut self, pause: Duration) {
        let due = Instant::now() + pause;
        let due = self
            .last_repair
            .map_or(due, |last| due.max(last + REPAIR_PAUSE));
        self.next_check = self.next_check.min(due);
    }

    async fn apply(&mut self, plan: SystemPlan, decision: Decision) -> Result<()> {
        if self.firewall.has_newer_than(plan.revision) {
            return Err(Error::Superseded);
        }
        if plan.is_off() {
            let restricted = self.firewall.restrict(&plan);
            let cleared = self.clear(decision).await;
            return both(restricted, cleared);
        }
        let (plan, checked) = plan.checked();
        let checked = checked.map_err(Error::Plan);
        self.rejected = checked.as_ref().err().map(describe);
        self.target = Target::Plan(plan.clone());
        let result = self.carry_out(&plan).await;
        self.finish(&plan, &result);
        both(checked, result.map(drop))
    }

    /// Returns whether the tunnel's interface is ready. After an error nothing is permitted, also
    /// not what an earlier plan permitted.
    async fn carry_out(&mut self, plan: &SystemPlan) -> Result<bool> {
        let result = self.take_steps(plan).await;
        if let Err(error) = &result
            && !matches!(error, Error::Superseded)
            && let Err(error) = self.firewall.roll_back()
        {
            log::error!("The private paths may still be open: {}", describe(&error));
        }
        // `restrict` does not wait for this to end.
        if self.firewall.has_newer_than(plan.revision) {
            if let Err(error) = &result {
                log::warn!(
                    "A plan that is no longer wanted failed: {}",
                    describe(error)
                );
            }
            return Err(Error::Superseded);
        }
        result
    }

    /// Blocks, rules, routes, openings. All that takes something away is tried, whatever happens
    /// to the rest of it. Only when all of it worked, something is opened.
    ///
    /// The routes come before the openings. They let nothing through by themselves, but without
    /// them the kernel drops the answers to what has left already (`rp_filter`).
    async fn take_steps(&mut self, plan: &SystemPlan) -> Result<bool> {
        let firewall = self.firewall.restrict(plan);
        let routes = self.routing.restrict(plan).await;
        let rules = self.put_rules_first().await;
        // Opens nothing. While the table is refused, the network still needs it for the internet.
        let marks = reverse_path::respect_marks().map_err(Error::Setting);
        if let Err(error) = &marks {
            // The status only has room for the first error, and a block counts more.
            log::warn!("This network may lose the internet: {}", describe(error));
        }
        firewall?;
        routes?;
        rules?;
        marks?;
        let is_ready = self.route(plan, Reason::NewPlan).await?;
        self.firewall.permit(plan)?;
        Ok(is_ready)
    }

    /// The hook in Mullvad's code does it, and does it again whenever Mullvad connects. Asking it
    /// first also waits until it is done with that. Two writers at the same time would add the
    /// rules twice. What it can't do is done here, such as the right order after `ip rule flush`.
    async fn put_rules_first(&self) -> Result<()> {
        let kept = self.keep_first(routing::routing_rules()).await;
        self.routing.ensure_rules().await?;
        kept
    }

    async fn keep_first(&self, rules: Vec<RuleMessage>) -> Result<()> {
        let kept = (self.set_first_rules)(rules).await;
        kept.map_err(Error::FirstRules)
    }

    /// Look whether everything is still as it should be, and put it right.
    async fn repair(&mut self) {
        self.next_check = Instant::now() + CHECK_INTERVAL;
        if self.ask_devices {
            self.ask_devices_again();
        }
        let plan = match self.target.clone() {
            Target::Any => {
                self.finish_restriction();
                return;
            }
            // A newer plan has been restricted to already. Until it is applied, what this one opened
            // must not come back.
            Target::Plan(plan) if self.firewall.has_newer_than(plan.revision) => plan.blocked(),
            Target::Plan(plan) => plan,
            Target::Removal(decision) => {
                // It has reported an error itself.
                let _ = self.clear(decision).await;
                return;
            }
        };
        // What is not certain is closed too. Then everything starts over, which opens it again when it
        // is.
        let closed = self.firewall.close_ended(&plan);
        if let Err(error) = &closed {
            log::warn!("A local network can't be checked: {}", describe(error));
        }
        let result = if closed.is_ok() && self.complete && !self.firewall.is_outdated() {
            match self.repair_routing(&plan).await {
                // From the start, which also blocks when that fails too.
                Err(error) => {
                    log::warn!("The routing was not restored: {}", describe(&error));
                    self.carry_out(&plan).await
                }
                ready => ready,
            }
        } else {
            self.last_repair = Some(Instant::now());
            if let Err(error) = self.firewall.restore() {
                log::warn!("The firewall was not restored: {}", describe(&error));
            }
            // Writes it again if that failed.
            self.carry_out(&plan).await
        };
        self.finish(&plan, &result);
    }

    /// A restriction that failed when there is no plan yet, or none any more.
    fn finish_restriction(&mut self) {
        if !self.firewall.is_outdated() {
            return;
        }
        let revision = self.firewall.revision();
        let reason = self.firewall.restore().err().map(|error| describe(&error));
        if reason.is_some() {
            self.next_check = Instant::now() + RETRY_PAUSE;
        }
        // Its plan has not been applied in either case.
        self.report_problem(revision, reason);
    }

    async fn repair_routing(&mut self, plan: &SystemPlan) -> Result<bool> {
        if !self.routing.has_rules().await? {
            log::info!("The private paths' routing rules are missing or not the first");
            self.somebody_else_changed(plan);
            self.put_rules_first().await?;
        }
        self.route(plan, Reason::Check).await
    }

    /// Returns whether the tunnel's interface is ready.
    async fn route(&mut self, plan: &SystemPlan, reason: Reason) -> Result<bool> {
        let interface = match &plan.tunnel {
            Some(tunnel) => self.routing.ready_interface(tunnel).await?,
            None => None,
        };
        let local = self.routing.local_interfaces(plan).await?;
        let differences = self.routing.differences(plan, interface.as_ref(), &local);
        let differences = differences.await?;
        if !differences.is_empty() {
            // Following an interface that comes, goes or gets its addresses is no repair.
            let is_same = interface == self.interface && local == self.local;
            if matches!(reason, Reason::Check) && is_same {
                log::info!("The private paths' routes were changed by another program");
                self.somebody_else_changed(plan);
            }
            self.routing.settle(differences).await?;
        }
        let ready = plan.tunnel.as_ref().zip(interface.as_ref());
        let ready = ready.is_some_and(|(tunnel, interface)| interface.has_all_addresses(tunnel));
        self.interface = interface;
        self.local = local;
        Ok(ready)
    }

    /// To be called before it is put right.
    fn somebody_else_changed(&mut self, plan: &SystemPlan) {
        self.report_problem(plan.revision, None);
        self.last_repair = Some(Instant::now());
    }

    fn finish(&mut self, plan: &SystemPlan, result: &Result<bool>) {
        match result {
            Ok(tunnel_ready) => {
                self.complete = true;
                if let Some(reason) = &self.rejected {
                    self.report_problem(plan.revision, Some(reason.clone()));
                    return;
                }
                let status = Status::Applied {
                    revision: plan.revision,
                    tunnel_ready: *tunnel_ready,
                    local: self.firewall.local_guard(),
                };
                self.firewall.report(plan.revision, status);
            }
            // The newer plan is on its way.
            Err(Error::Superseded) => {
                self.complete = false;
                // Its restriction may have failed.
                if self.firewall.is_outdated() {
                    self.next_check = Instant::now() + RETRY_PAUSE;
                }
            }
            Err(error) => {
                let reason = describe(error);
                log::error!("The private paths are not in place: {reason}");
                self.complete = false;
                self.report_problem(plan.revision, Some(reason));
                self.next_check = Instant::now() + RETRY_PAUSE;
            }
        }
    }

    fn report_problem(&self, revision: u64, reason: Option<String>) {
        let status = self.firewall.problem(revision, reason);
        self.firewall.report(revision, status);
    }

    /// Remove everything, unless something else was decided since.
    async fn clear(&mut self, decision: Decision) -> Result<()> {
        if !self.firewall.is_the_last(decision) {
            // A later plan that is kept here already is not affected.
            if matches!(self.target, Target::Removal(_)) {
                self.target = Target::Any;
                // What ended it may have failed as well.
                self.next_check = Instant::now() + RETRY_PAUSE;
            }
            return Err(Error::Superseded);
        }
        // From here on nothing is put back.
        self.target = Target::Any;
        self.complete = true;
        let closed = self.firewall.close();
        // Before they are removed, or Mullvad's next connection would bring them back.
        let forgotten = self.keep_first(vec![]).await;
        let cleared = clear_system(&self.routing, || self.firewall.delete(decision)).await;
        let result = both(closed.and(forgotten), cleared);
        let status = match &result {
            Ok(()) => Status::Off,
            // An `apply` is on the way.
            Err(Error::Superseded) => return result,
            Err(error) => {
                let reason = describe(error);
                log::error!("The private paths are not removed: {reason}");
                self.target = Target::Removal(decision);
                self.next_check = Instant::now() + RETRY_PAUSE;
                self.firewall
                    .problem(self.firewall.revision(), Some(reason))
            }
        };
        self.firewall.report_removal(decision, status);
        result
    }
}

/// The first error of two steps. But when the work is no longer wanted, that is what counts.
fn both(first: Result<()>, last: Result<()>) -> Result<()> {
    match last {
        Err(Error::Superseded) => last,
        last => first.and(last),
    }
}

/// Why the routes are looked at.
enum Reason {
    NewPlan,
    Check,
}

/// An error with its causes, for the status and the log.
fn describe(error: &Error) -> String {
    let mut text = error.to_string();
    let mut cause = error.source();
    while let Some(error) = cause {
        text.push_str(": ");
        text.push_str(&error.to_string());
        cause = error.source();
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn being_superseded_counts_more_than_an_earlier_error() {
        let failed = || Err(Error::Stopped);
        assert!(both(Ok(()), Ok(())).is_ok());
        assert!(matches!(both(failed(), Ok(())), Err(Error::Stopped)));
        assert!(matches!(both(Ok(()), failed()), Err(Error::Stopped)));
        let superseded = both(failed(), Err(Error::Superseded));
        assert!(matches!(superseded, Err(Error::Superseded)));
    }
}
