//! The DNS forwarder: a link of its own, the sockets that apps ask, and those that ask servers.

mod link;
mod origin;
mod server;
mod upstream;

use super::{Error, Result, nft};
use crate::{
    dns::{Asker, DNS_PORT, DnsPlan, Upstream, exchange_whole},
    names::{DNS_ADDRESS, DNS_REDIRECT_PORT},
};
use hickory_proto::op::{DnsResponse, Message};
use krtek_dns::transport::ExchangeError;
use link::Link;
use server::{Server, Serves};
use std::net::SocketAddr;
use tokio::sync::watch;

/// Whether an earlier process has left its link, and perhaps names that are attached to it.
pub fn has_left_dns() -> bool {
    link::exists()
}

/// After a forwarder that was killed: give the system its own DNS servers back, except for what must
/// not get out. Private ranges stay blocked.
///
/// With systemd-resolved only the listed names belong to the forwarder's link, and that is all that has
/// no answer until there is another forwarder. The firewall goes on refusing questions that programs
/// send past systemd-resolved to a server that somebody hands out: nobody can tell what they ask for.
///
/// Not while there is a [`DnsForwarder`]. Without anything left behind it changes nothing.
pub fn restore_dns() -> Result<()> {
    let connection = remove_left_connection();
    if link::exists() && talpid_dns::is_managed_by_resolved() {
        return connection;
    }
    forget_dns().and(connection)
}

/// Mullvad's DNS servers would stay the system's. While there is no other process, Mullvad is off.
pub(super) fn remove_left_connection() -> Result<()> {
    talpid_dns::remove_left_connection().map_err(Error::SystemDns)
}

/// Take back all that an earlier forwarder has left.
pub fn forget_dns() -> Result<()> {
    // Or the system's own servers would still be refused.
    let refusals = nft::delete_dns_table().map_err(Error::Firewall);
    let system = talpid_dns::restore_after(DNS_ADDRESS.into()).map_err(Error::SystemDns);
    // What is attached to it goes with it.
    let link = link::remove().map_err(Error::DnsLink);
    refusals.and(system).and(link)
}

/// Send one question to a server on its way, past the forwarder and its plan. An answer that is too
/// long for UDP is fetched over TCP. Nothing else is tried again. The caller limits the time.
///
/// What the firewall permits to `asker` is permitted to this too, and nothing else.
pub async fn ask(
    asker: Asker,
    upstream: &Upstream,
    question: Message,
) -> std::result::Result<DnsResponse, ExchangeError> {
    let (sockets, server) = server::connect_as(asker, upstream);
    exchange_whole(sockets, server, question).await
}

/// Answers the queries that are redirected to it, and on [`DNS_ADDRESS`] once that was asked for.
///
/// Dropping it ends it at once, and removes its link. Who waits for an answer or has a connection is
/// not told, and may wait for many seconds: see [`Self::end`]. When the process is killed the link stays, and
/// what DNS managers have attached to it: then nobody answers, but nobody else is asked either.
pub struct DnsForwarder {
    plan: watch::Sender<DnsPlan>,
    redirected: Server,
    /// What the system itself asks.
    system: Option<Server>,
    link: Link,
}

impl DnsForwarder {
    /// Every name fails until there is a plan.
    ///
    /// Has to be called inside a Tokio runtime.
    pub async fn start() -> Result<Self> {
        let plan = watch::Sender::default();
        let addresses = link::redirect_addresses().into_iter();
        let addresses: Vec<_> = addresses
            .map(|address| SocketAddr::new(address, DNS_REDIRECT_PORT))
            .collect();
        // First, because it fails beside another forwarder, whose link this must not touch.
        let redirected = Server::start(&addresses, Serves::Redirected, &plan).await;
        let redirected = redirected.map_err(Error::DnsServer)?;
        let mut link = Link::create().map_err(Error::DnsLink)?;
        link.add_addresses().map_err(Error::DnsLink)?;
        Ok(DnsForwarder {
            plan,
            redirected,
            system: None,
            link,
        })
    }

    /// Take no more questions, and wait until those that are here have their answer. Nothing may be
    /// redirected to it any more. Can be dropped.
    pub async fn finish(&mut self) {
        let system = async {
            if let Some(system) = &mut self.system {
                system.finish().await;
            }
        };
        tokio::join!(self.redirected.finish(), system);
    }

    /// End it, and close its connections before their address is gone. Afterwards nothing could tell
    /// the other side, and systemd-resolved sends every question of the next ten seconds there.
    pub async fn end(self) {
        self.redirected.end().await;
        if let Some(system) = self.system {
            system.end().await;
        }
        drop(self.link);
    }

    /// End it like a kill does: what is attached to its link has no answer until there is another one,
    /// and nobody else is asked.
    pub fn leave(self) {
        self.link.leave();
    }

    /// Answer on [`DNS_ADDRESS`] too, which can then become the system's DNS server.
    ///
    /// It fails while another program has port 53 on every address. Can be called again.
    pub async fn serve_system(&mut self) -> Result<()> {
        if self.system.is_none() {
            let address = (DNS_ADDRESS, DNS_PORT).into();
            let server = Server::start(&[address], Serves::Everybody, &self.plan).await;
            self.system = Some(server.map_err(Error::DnsServer)?);
        }
        Ok(())
    }

    /// Sets the plan from elsewhere, for as long as the forwarder is there.
    pub fn plans(&self) -> watch::Sender<DnsPlan> {
        self.plan.clone()
    }

    /// Counts at once, also for questions that wait for an answer.
    pub fn set_plan(&self, plan: DnsPlan) {
        self.plan.send_replace(plan);
    }
}
