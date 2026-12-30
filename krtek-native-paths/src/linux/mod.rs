//! Linux: an own nftables table, an own routing table, and routing rules ahead of Mullvad's.

mod dns;
mod firewall;
mod guard;
mod lookup;
mod neighbours;
mod netlink;
mod networks;
mod nft;
mod owned_table;
mod permissions;
mod reverse_path;
mod routing;
mod wifi;
mod worker;

use crate::{Openings, PlanError, SystemPlan, plan::canonical};
pub use dns::{DnsForwarder, ask, forget_dns, has_left_dns, restore_dns};
use firewall::Firewall;
use futures::FutureExt;
pub use guard::Guard;
use ipnetwork::IpNetwork;
use krtek_netfilter::Owner;
pub use lookup::interface_for;
use netlink_packet_route::rule::RuleMessage;
pub use networks::watch_networks;
use permissions::Permissions;
use routing::Routing;
use std::{io, sync::Arc};
use tokio::sync::{mpsc, oneshot, watch};
use worker::{Command, Worker};

/// Whatever went wrong in Mullvad's code.
pub type HookError = Box<dyn std::error::Error + Send + Sync>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("The plan can't be carried out")]
    Plan(#[from] PlanError),
    /// A newer plan has been given to `restrict` or `apply`. That one counts.
    #[error("A newer plan has replaced this one")]
    Superseded,
    #[error("Failed to change the firewall table of the private paths")]
    Firewall(#[source] io::Error),
    #[error("Failed to change the firewall table for local networks")]
    LocalFirewall(#[source] io::Error),
    #[error("Failed to change what the kernel guards")]
    Guard(#[source] io::Error),
    #[error("Failed to drop the packets that wait for a hardware address")]
    WaitingPackets(#[source] io::Error),
    #[error("Failed to change what Mullvad's firewall lets through")]
    Openings(#[source] HookError),
    #[error("Failed to keep the routing rules ahead of Mullvad's")]
    FirstRules(#[source] HookError),
    #[error("Failed to change the routes of the private paths")]
    Routing(#[from] rtnetlink::Error),
    #[error("Failed to change a network setting of the kernel")]
    Setting(#[source] io::Error),
    #[error("Failed to watch the system's network")]
    Watch(#[source] io::Error),
    #[error("Failed to create the link of the DNS forwarder")]
    DnsLink(#[source] io::Error),
    #[error("The DNS forwarder can't listen on its addresses")]
    DnsServer(#[source] io::Error),
    #[error("Failed to restore the system's DNS servers")]
    SystemDns(#[source] talpid_dns::Error),
    #[error("The private paths have stopped")]
    Stopped,
}

pub type Result<T> = std::result::Result<T, Error>;

/// Whether the system is as the plan says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// No plan yet. What the boot block or an earlier process set may still be in place.
    Unknown,
    /// There are no private paths, and nothing of them is on the system.
    Off,
    /// Everything is in place.
    Applied {
        revision: u64,
        /// The tunnel's interface is up with its addresses, and the routes lead into it. It says
        /// nothing about whether the server answers.
        tunnel_ready: bool,
        local: LocalGuard,
    },
    /// Not, or not completely. It is changing, somebody else changed it, or `reason` says what
    /// went wrong. It is tried again until it works. A plan that can't be carried out keeps this
    /// status, with its ranges blocked.
    NotApplied {
        revision: u64,
        reason: Option<String>,
        /// Whether the firewall blocks every private range all the same. If not, traffic for them
        /// can go out directly. Known only after an attempt: until then it is the last answer.
        ranges_held: bool,
    },
}

/// What closes the local networks that are open when a connection ends.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LocalGuard {
    /// The plan has none.
    #[default]
    Closed,
    /// The kernel does, before a packet can get into the next network.
    Kernel,
    /// Krtek does, once it has noticed. Packets can get into the next network before that.
    BestEffort,
    /// At least one connection of the plan has ended, and is closed. A plan with the new one opens
    /// it again.
    Ended,
}

/// The private paths of this system. There can be only one.
///
/// Dropping it closes the local networks and leaves everything else in place, like a crash: the
/// private ranges stay blocked. Only [`NativePaths::clear`] removes it.
pub struct NativePaths {
    firewall: Arc<Firewall>,
    guard: Guard,
    commands: mpsc::UnboundedSender<Command>,
    status: watch::Receiver<Status>,
}

impl NativePaths {
    /// Changes nothing yet. What an earlier process left behind stays until the first plan.
    ///
    /// `set_openings` replaces the openings in Mullvad's own table. When it returns, the ones
    /// that are not listed must be gone. It is called from `restrict` too, so it must not wait
    /// for whoever calls that.
    ///
    /// `set_first_rules` hands rules to `RouteManagerHandle::set_first_rules`, which keeps them
    /// ahead of Mullvad's whenever that connects. It gets an empty list when the private paths
    /// are removed. A route manager that has stopped is no error: it adds no rules any more.
    ///
    /// Has to be called inside a Tokio runtime.
    pub fn new<F, G, R>(set_openings: F, set_first_rules: G) -> Result<Self>
    where
        F: Fn(Openings) -> std::result::Result<(), HookError> + Send + Sync + 'static,
        G: Fn(Vec<RuleMessage>) -> R + Send + Sync + 'static,
        R: Future<Output = std::result::Result<(), HookError>> + Send + 'static,
    {
        let set_first_rules = move |rules| set_first_rules(rules).boxed();
        let (status_tx, status) = watch::channel(Status::Unknown);
        let guard = Guard::default();
        let firewall = Firewall::new(Box::new(set_openings), guard.clone(), status_tx);
        let firewall = Arc::new(firewall);
        let (commands, command_rx) = mpsc::unbounded_channel();
        let worker = Worker::new(firewall.clone(), Box::new(set_first_rules), command_rx)?;
        tokio::spawn(worker.run());
        Ok(NativePaths {
            firewall,
            guard,
            commands,
            status,
        })
    }

    /// Take away everything `plan` does not permit, and open nothing. It is gone when this
    /// returns, also packets that had passed the firewall and were still waiting to leave. That
    /// takes one or two firewall transactions.
    ///
    /// From here on no older plan is applied, also not one that is being applied right now. Of a
    /// plan that can't be carried out, the ranges are blocked.
    pub fn restrict(&self, plan: &SystemPlan) -> Result<()> {
        let (plan, checked) = plan.canonical().checked();
        self.firewall.decide_to_restrict(&plan)?;
        Ok(checked?)
    }

    /// Bring the system to `plan`. Blocks come first and openings last. After an error the
    /// ranges are blocked, and it is tried again.
    ///
    /// Has to be called before the engine sends its first packet, which needs its opening. The
    /// tunnel's interface may come later, go away and come back: once it is up and has its
    /// addresses, the routes follow by themselves.
    pub async fn apply(&self, plan: SystemPlan) -> Result<()> {
        let plan = plan.canonical();
        let (done, result) = oneshot::channel();
        self.firewall
            .decide_to_apply(plan.revision, |decision| {
                self.commands
                    .send(Command::Apply(Box::new(plan), decision, done))
            })
            .map_err(|_| Error::Stopped)?;
        result.await.map_err(|_| Error::Stopped)?
    }

    /// Remove everything. The private ranges are then ordinary addresses. After an error it is
    /// tried again, until it works or something is restricted or applied after this call.
    pub async fn clear(&self) -> Result<()> {
        let (done, result) = oneshot::channel();
        self.firewall
            .decide_to_remove(|decision| self.commands.send(Command::Clear(decision, done)))
            .map_err(|_| Error::Stopped)?;
        result.await.map_err(|_| Error::Stopped)?
    }

    /// To be called as the last thing before this process ends in an orderly way, if the blocks stay.
    ///
    /// Until then nobody else can change them, if the kernel can do that. A table that a killed
    /// process has left is one that older versions of Krtek can't replace.
    pub fn let_go(&self) -> Result<()> {
        self.firewall.let_go()
    }

    /// For [`watch_networks`], which has to see the networks with the kernel's counts.
    pub fn guard(&self) -> Guard {
        self.guard.clone()
    }

    pub fn status(&self) -> watch::Receiver<Status> {
        self.status.clone()
    }
}

/// Block `ranges`, before the network is up. The first plan replaces it.
///
/// With no ranges there are no private paths, and nothing is changed.
pub fn boot_block(ranges: &[IpNetwork]) -> Result<()> {
    if ranges.is_empty() {
        return Ok(());
    }
    let ranges: Vec<_> = ranges.iter().copied().map(canonical).collect();
    let rules = Permissions::block(&ranges).rules();
    nft::replace_table(&mut Owner::of_nothing(), &rules, Some(&[]))
        .map(drop)
        .map_err(Error::Firewall)
}

/// Remove everything an earlier process left behind, for uninstalling and for resetting the
/// firewall. While there is a [`NativePaths`], use [`NativePaths::clear`]: it would otherwise
/// put everything back.
pub async fn clear() -> Result<()> {
    let (connection, handle, _) = rtnetlink::new_connection().map_err(Error::Watch)?;
    let connection = tokio::spawn(connection);
    let result = clear_system(&Routing::new(handle), || {
        if let Err(error) = reverse_path::answer_arp(&[]) {
            log::warn!("The firewall table for hardware addresses was not removed: {error}");
        }
        nft::delete_table(&mut Owner::of_nothing())
            .map(drop)
            .map_err(Error::Firewall)
    })
    .await;
    connection.abort();
    let dns = dns::forget_dns();
    result.and(dns)
}

/// The table goes last. Until then the ranges stay blocked, and then they are free at once.
/// What fails does not keep the rest from being removed.
async fn clear_system(routing: &Routing, delete_table: impl FnOnce() -> Result<()>) -> Result<()> {
    let rules = routing.delete_rules().await;
    let routes = routing.delete_routes().await;
    let table = delete_table();
    rules?;
    routes?;
    table
}
