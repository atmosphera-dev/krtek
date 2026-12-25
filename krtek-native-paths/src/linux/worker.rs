//! Applies one plan after the other, and puts back what others change in between.

use super::{
    Error, Result, Status, clear_system,
    firewall::Firewall,
    nft::Watcher,
    routing::{self, Interface, Routing},
};
use crate::SystemPlan;
use futures::{StreamExt, channel::mpsc::UnboundedReceiver as MessageReceiver};
use netlink_packet_core::{NetlinkMessage, NetlinkPayload};
use netlink_packet_route::RouteNetlinkMessage;
use rtnetlink::{MulticastGroup, sys::SocketAddr};
use std::{error::Error as _, sync::Arc, time::Duration};
use tokio::{
    sync::{mpsc, oneshot},
    time::{Instant, sleep_until},
};

const GROUPS: [MulticastGroup; 7] = [
    MulticastGroup::Link,
    MulticastGroup::Ipv4Ifaddr,
    MulticastGroup::Ipv6Ifaddr,
    MulticastGroup::Ipv4Route,
    MulticastGroup::Ipv6Route,
    MulticastGroup::Ipv4Rule,
    MulticastGroup::Ipv6Rule,
];

/// Between two repairs, so that two programs that both insist do not fill the CPU.
const REPAIR_PAUSE: Duration = Duration::from_millis(100);
/// After a change to the routing rules. The hook in Mullvad's code takes them away and puts them
/// back each time Mullvad connects. Repairing in the middle of that would only double them. The
/// firewall blocks meanwhile.
const HOOK_PAUSE: Duration = Duration::from_millis(50);
/// After something failed.
const RETRY_PAUSE: Duration = Duration::from_secs(1);
/// The kernel drops messages about changes when there are too many. So look anyway.
const CHECK_INTERVAL: Duration = Duration::from_secs(10);

pub enum Command {
    Apply(SystemPlan, oneshot::Sender<Result<()>>),
    Clear(oneshot::Sender<Result<()>>),
}

pub struct Worker {
    firewall: Arc<Firewall>,
    routing: Routing,
    commands: mpsc::UnboundedReceiver<Command>,
    changes: MessageReceiver<(NetlinkMessage<RouteNetlinkMessage>, SocketAddr)>,
    table_changes: Watcher,
    /// What the system is kept at. `None`: no private paths.
    plan: Option<SystemPlan>,
    /// Whether every step for `plan` worked, and nobody has touched the firewall table since.
    complete: bool,
    /// The tunnel's interface as it was when the routes were last looked at.
    interface: Option<Interface>,
    next_check: Instant,
    last_repair: Option<Instant>,
}

impl Worker {
    pub fn new(
        firewall: Arc<Firewall>,
        commands: mpsc::UnboundedReceiver<Command>,
    ) -> Result<Self> {
        let (connection, handle, changes) =
            rtnetlink::new_multicast_connection(&GROUPS).map_err(Error::Watch)?;
        let table_changes = Watcher::new().map_err(Error::Watch)?;
        tokio::spawn(connection);
        Ok(Worker {
            firewall,
            routing: Routing::new(handle),
            commands,
            changes,
            table_changes,
            plan: None,
            complete: true,
            interface: None,
            next_check: Instant::now() + CHECK_INTERVAL,
            last_repair: None,
        })
    }

    pub async fn run(mut self) {
        loop {
            tokio::select! {
                command = self.commands.recv() => match command {
                    Some(Command::Apply(plan, done)) => {
                        let result = self.apply(plan).await;
                        let _ = done.send(result);
                    }
                    Some(Command::Clear(done)) => {
                        let result = self.clear(None).await;
                        let _ = done.send(result);
                    }
                    None => return,
                },
                Some((change, _)) = self.changes.next() => self.network_changed(&change),
                ports = self.table_changes.changed_from() => self.table_changed(ports),
                () = self.firewall.failed.notified() => self.check_soon(),
                () = sleep_until(self.next_check) => self.repair().await,
            }
        }
    }

    fn network_changed(&mut self, change: &NetlinkMessage<RouteNetlinkMessage>) {
        let Some(plan) = &self.plan else {
            return;
        };
        if let NetlinkPayload::InnerMessage(change) = &change.payload
            && routing::concerns_us(change, plan.tunnel.as_ref())
        {
            let pause = match change {
                RouteNetlinkMessage::NewRule(_) | RouteNetlinkMessage::DelRule(_) => HOOK_PAUSE,
                _ => Duration::ZERO,
            };
            self.check_after(pause);
        }
    }

    /// The rules in the table are not compared with the wanted ones. Whoever else touches it, it
    /// is written again.
    fn table_changed(&mut self, ports: std::io::Result<Vec<u32>>) {
        let Some(revision) = self.plan.as_ref().map(|plan| plan.revision) else {
            return;
        };
        let foreign = match ports {
            Ok(ports) => self.firewall.is_foreign(&ports),
            Err(error) => {
                log::warn!("Changes to the firewall may have been missed: {error}");
                true
            }
        };
        if foreign {
            log::warn!("The private paths' firewall table was changed by another program");
            self.complete = false;
            self.report_problem(revision, None);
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

    async fn apply(&mut self, plan: SystemPlan) -> Result<()> {
        if self.firewall.has_newer_than(plan.revision) {
            return Err(Error::Superseded);
        }
        if plan.is_off() {
            let restricted = self.firewall.restrict(&plan);
            let cleared = self.clear(Some(plan.revision)).await;
            return restricted.and(cleared);
        }
        let checked = plan.check();
        let plan = if checked.is_ok() {
            plan
        } else {
            plan.blocked()
        };
        self.plan = Some(plan.clone());
        let result = self.carry_out(&plan).await;
        self.finish(&plan, &result);
        checked?;
        result.map(drop)
    }

    /// Blocks, rules, openings, routes. Each step only happens when the ones before it worked,
    /// except that both kinds of blocks are always tried.
    ///
    /// Returns whether the tunnel's interface is ready.
    async fn carry_out(&mut self, plan: &SystemPlan) -> Result<bool> {
        let firewall = self.firewall.restrict(plan);
        let blocks = self.routing.add_blocks(plan).await;
        let rules = self.routing.ensure_rules().await;
        firewall?;
        self.routing.drop_waiting_packets().await?;
        blocks?;
        rules?;
        if plan.tunnel.is_some() {
            routing::respect_marks_in_reverse_path().map_err(Error::Setting)?;
        }
        self.firewall.permit(plan)?;
        self.route(plan).await
    }

    /// Look whether everything is still as it should be, and put it right.
    async fn repair(&mut self) {
        self.next_check = Instant::now() + CHECK_INTERVAL;
        let Some(plan) = self.plan.clone() else {
            return;
        };
        let result = if self.complete && !self.firewall.is_outdated() {
            self.repair_routing(&plan).await
        } else {
            self.last_repair = Some(Instant::now());
            match self.firewall.restore() {
                Ok(()) => self.carry_out(&plan).await,
                Err(error) => Err(error),
            }
        };
        self.finish(&plan, &result);
    }

    async fn repair_routing(&mut self, plan: &SystemPlan) -> Result<bool> {
        if !self.routing.has_rules().await? {
            log::info!("The private paths' routing rules are missing or behind Mullvad's");
            self.report_problem(plan.revision, None);
            self.last_repair = Some(Instant::now());
            self.routing.ensure_rules().await?;
        }
        self.route(plan).await
    }

    /// Returns whether the tunnel's interface is ready.
    async fn route(&mut self, plan: &SystemPlan) -> Result<bool> {
        let interface = match &plan.tunnel {
            Some(tunnel) => self.routing.ready_interface(tunnel).await?,
            None => None,
        };
        let changed = self.routing.ensure_routes(plan, interface.as_ref()).await?;
        // Following an interface that comes, goes or gets its addresses is no repair, so the
        // next change to it is not kept waiting.
        if changed && interface == self.interface {
            log::debug!("Another program changed the routes of the private paths");
            self.last_repair = Some(Instant::now());
        }
        let ready = plan.tunnel.as_ref().zip(interface.as_ref());
        let ready = ready.is_some_and(|(tunnel, interface)| interface.has_all_addresses(tunnel));
        self.interface = interface;
        Ok(ready)
    }

    fn finish(&mut self, plan: &SystemPlan, result: &Result<bool>) {
        match result {
            Ok(tunnel_ready) => {
                self.complete = true;
                let status = Status::Applied {
                    revision: plan.revision,
                    tunnel_ready: *tunnel_ready,
                };
                self.firewall.report(plan.revision, status);
            }
            // The newer plan is on its way.
            Err(Error::Superseded) => self.complete = false,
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
        self.firewall
            .report(revision, Status::NotApplied { revision, reason });
    }

    /// `revision` is that of the plan that says so. `None`: whatever any plan says.
    async fn clear(&mut self, revision: Option<u64>) -> Result<()> {
        // From here on nothing is put back.
        let last = self.plan.take().map_or(0, |plan| plan.revision);
        self.complete = true;
        let closed = self.firewall.close();
        let cleared = clear_system(&self.routing, || self.firewall.delete(revision)).await;
        let result = closed.and(cleared);
        let reported = revision.unwrap_or(u64::MAX);
        let status = match &result {
            Ok(()) => Status::Off,
            Err(error) => Status::NotApplied {
                revision: revision.unwrap_or(last),
                reason: Some(describe(error)),
            },
        };
        self.firewall.report(reported, status);
        result
    }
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
