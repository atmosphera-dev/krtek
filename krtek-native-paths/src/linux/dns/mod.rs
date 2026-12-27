//! The DNS forwarder: a link of its own, the sockets that apps ask, and those that ask servers.

mod link;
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
use server::Server;
use std::net::SocketAddr;
use tokio::sync::watch;

/// Give the system its own DNS servers back, after a forwarder that was killed. Private ranges stay
/// blocked.
///
/// Not while there is a [`DnsForwarder`]. Without anything left behind it changes nothing.
pub fn restore_dns() -> Result<()> {
    // Or the system's own servers would still be redirected to nobody.
    let redirect = nft::delete_dns_table().map_err(Error::Firewall);
    let system = talpid_dns::restore_after(DNS_ADDRESS.into()).map_err(Error::SystemDns);
    let addresses = link::remove_addresses().map_err(Error::DnsLink);
    redirect.and(system).and(addresses)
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
/// Dropping it ends it at once. The link also disappears when the process is killed, and DNS
/// managers that attach servers to a link then forget this one by themselves.
pub struct DnsForwarder {
    plan: watch::Sender<DnsPlan>,
    _redirected: Server,
    /// What the system itself asks.
    system: Option<Server>,
    _link: Link,
}

impl DnsForwarder {
    /// Every name fails until there is a plan.
    ///
    /// Has to be called inside a Tokio runtime.
    pub async fn start() -> Result<Self> {
        let link = Link::create().map_err(Error::DnsLink)?;
        let plan = watch::Sender::default();
        let addresses = link.addresses().iter().copied();
        let addresses: Vec<_> = addresses
            .map(|address| SocketAddr::new(address, DNS_REDIRECT_PORT))
            .collect();
        let redirected = Server::start(&addresses, &plan).await;
        let redirected = redirected.map_err(Error::DnsServer)?;
        link.add_addresses().map_err(Error::DnsLink)?;
        Ok(DnsForwarder {
            plan,
            _redirected: redirected,
            system: None,
            _link: link,
        })
    }

    /// Answer on [`DNS_ADDRESS`] too, which can then become the system's DNS server.
    ///
    /// It fails while another program has port 53 on every address. Can be called again.
    pub async fn serve_system(&mut self) -> Result<()> {
        if self.system.is_none() {
            let address = (DNS_ADDRESS, DNS_PORT).into();
            let server = Server::start(&[address], &self.plan).await;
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
