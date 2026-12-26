//! The DNS forwarder: a link of its own, the sockets that apps ask, and those that ask servers.

mod link;
mod server;
mod upstream;

use super::{Error, Result, nft};
use crate::{
    dns::DnsPlan,
    names::{DNS_ADDRESS, DNS_REDIRECT_ADDRESS4, DNS_REDIRECT_ADDRESS6},
};
use link::Link;
use server::Server;
use std::net::IpAddr;
use tokio::sync::watch;

/// Give the system its own DNS servers back, after a forwarder that was killed. Private ranges stay
/// blocked.
///
/// Not while there is a [`DnsForwarder`]. Without anything left behind it changes nothing.
pub fn restore_dns() -> Result<()> {
    // Or the system's own servers would still be redirected to nobody.
    let redirect = nft::delete_dns_table().map_err(Error::Firewall);
    let system = talpid_dns::restore_after(DNS_ADDRESS.into()).map_err(Error::SystemDns);
    redirect?;
    system
}

/// Answers on [`DNS_ADDRESS`] and on the addresses that queries are redirected to.
///
/// Dropping it ends it at once, and removes the link, also when the process is killed. DNS
/// managers that attach servers to a link then forget this one by themselves.
pub struct DnsForwarder {
    plan: watch::Sender<DnsPlan>,
    _server: Server,
    _link: Link,
}

impl DnsForwarder {
    /// Every name fails until there is a plan.
    ///
    /// Has to be called inside a Tokio runtime.
    pub async fn start() -> Result<Self> {
        let link = Link::create().await?;
        let plan = watch::Sender::default();
        let mut addresses: Vec<IpAddr> = vec![DNS_ADDRESS.into(), DNS_REDIRECT_ADDRESS4.into()];
        if link.has_ipv6() {
            addresses.push(DNS_REDIRECT_ADDRESS6.into());
        }
        let server = Server::start(&addresses, &plan).await;
        Ok(DnsForwarder {
            plan,
            _server: server.map_err(Error::DnsServer)?,
            _link: link,
        })
    }

    /// Counts at once, also for questions that wait for an answer.
    pub fn set_plan(&self, plan: DnsPlan) {
        self.plan.send_replace(plan);
    }
}
