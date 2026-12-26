//! Turns split DNS on and off: the forwarder, the redirection to it, and system DNS.

use super::Shared;
use hickory_proto::{
    op::{Message, Query},
    rr::{Name, RData, RecordType},
};
use krtek_native_paths::{
    Asker, DnsForwarder, DnsPlan, Upstream, ask,
    names::{DNS_ADDRESS, DNS_INTERFACE, DNS_MARKS, DNS_REDIRECTED_MARK},
};
use krtek_private_paths::Applied;
use mullvad_types::settings::local_network_access::{split_dns::DnsLane, status::SplitDnsState};
use std::{
    io,
    net::{IpAddr, ToSocketAddrs},
    sync::Arc,
    time::Duration,
};
use talpid_core::private_paths::{Forwarder, ForwarderError};
use talpid_error::ErrorExt;
use tokio::sync::watch;

/// Before something that has failed is tried again. It doubles each time. A DNS manager may need a
/// moment until it knows the new link.
const FIRST_RETRY_PAUSE: Duration = Duration::from_millis(500);
const LONGEST_RETRY_PAUSE: Duration = Duration::from_secs(10);
/// How long one DNS server may take to tell the address of the WireGuard server.
const LOOKUP_TIMEOUT: Duration = Duration::from_secs(3);

/// What the rest of the paths has to know about it.
#[derive(Default)]
pub struct State {
    /// Where redirected questions go. `Some(None)`: there is no forwarder, or not yet, so they get
    /// no answer. Otherwise listed names would go to the network.
    redirection: Option<Option<watch::Sender<DnsPlan>>>,
    /// Everything is in place.
    is_active: bool,
    problem: Option<(SplitDnsState, String)>,
}

impl State {
    pub fn is_redirecting(&self) -> bool {
        self.redirection.is_some()
    }

    /// From the moment that split DNS is wanted no question goes past it, also while there is no
    /// forwarder yet. Until then there is no answer.
    pub fn redirect_if(&mut self, is_wanted: bool) {
        if is_wanted {
            self.redirection.get_or_insert(None);
        }
    }

    pub fn set_plan(&self, plan: DnsPlan) {
        if let Some(Some(forwarder)) = &self.redirection {
            forwarder.send_replace(plan);
        }
    }

    pub fn applied(&self, is_wanted: bool) -> Applied {
        match (&self.problem, self.reported(is_wanted)) {
            (Some((_, problem)), _) => Applied::Failed(problem.clone()),
            (None, SplitDnsState::Off) => Applied::Idle,
            (None, SplitDnsState::Active) => Applied::Active,
            (None, _) => Applied::Working,
        }
    }

    pub fn reported(&self, is_wanted: bool) -> SplitDnsState {
        match (&self.problem, is_wanted, self.is_active) {
            (Some((state, _)), _, _) => *state,
            (None, false, false) => SplitDnsState::Off,
            (None, true, true) => SplitDnsState::Active,
            (None, _, _) => SplitDnsState::Changing,
        }
    }
}

#[derive(Debug, thiserror::Error)]
enum Problem {
    #[error("The DNS forwarder could not be started, so no name is looked up")]
    Start(#[source] krtek_native_paths::Error),
    #[error("Questions to other DNS servers are not redirected")]
    Redirection(#[source] krtek_native_paths::Error),
    /// Another program has port 53. Apps that ask it get what it knows, and its own questions to
    /// the servers of the network are redirected.
    #[error("The DNS forwarder can't be the system's DNS server")]
    Address(#[source] krtek_native_paths::Error),
    #[error("The system's DNS server was not changed")]
    System(#[source] ForwarderError),
}

impl Problem {
    fn state(&self) -> SplitDnsState {
        match self {
            Problem::Address(_) => SplitDnsState::PortInUse,
            Problem::Start(_) | Problem::Redirection(_) | Problem::System(_) => {
                SplitDnsState::Failed
            }
        }
    }
}

impl super::State {
    pub fn wants_split_dns(&self) -> bool {
        self.plan.dns.matcher.is_some() && !self.stopped
    }
}

impl Shared {
    /// The only one that turns split DNS on and off, so that the two can't overtake each other.
    /// Ends with it turned off, once no path is wanted any more.
    pub(super) async fn manage_dns(self: Arc<Self>) {
        let mut forwarder = None;
        loop {
            self.dns_wanted.notified().await;
            let mut pause = FIRST_RETRY_PAUSE;
            while let Err(problem) = self.settle_dns(&mut forwarder).await {
                self.report_dns(Some(&problem));
                if self.lock().stopped {
                    break;
                }
                tokio::select! {
                    () = self.dns_wanted.notified() => (),
                    () = tokio::time::sleep(pause) => (),
                }
                pause = (2 * pause).min(LONGEST_RETRY_PAUSE);
            }
            if self.lock().stopped {
                // It may have been turned on a moment ago, or not completely.
                if self.lock().dns.is_redirecting()
                    && let Err(problem) = self.turn_dns_off(&mut forwarder).await
                {
                    self.report_dns(Some(&problem));
                }
                // With the process ends what it could not turn off.
                return self.redirect_dns(None);
            }
        }
    }

    async fn settle_dns(&self, forwarder: &mut Option<DnsForwarder>) -> Result<(), Problem> {
        let is_wanted = self.lock().wants_split_dns();
        if is_wanted {
            self.turn_dns_on(forwarder).await?;
        } else if self.lock().dns.is_redirecting() {
            self.turn_dns_off(forwarder).await?;
        }
        self.lock().dns.is_active = is_wanted;
        self.report_dns(None);
        Ok(())
    }

    /// Can be repeated after an error, and does nothing where everything is in place.
    async fn turn_dns_on(&self, forwarder: &mut Option<DnsForwarder>) -> Result<(), Problem> {
        if forwarder.is_none() {
            let started = DnsForwarder::start().await;
            let plans = started.as_ref().ok().map(DnsForwarder::plans);
            self.redirect_dns(Some(plans));
            match started {
                Ok(started) => *forwarder = Some(started),
                Err(error) => {
                    self.settle_and_report().await;
                    return Err(Problem::Start(error));
                }
            }
        }
        let redirected = self.settle().await.map_err(Problem::Redirection);
        let system = self.become_system_dns(forwarder).await;
        // Listed names are private only with the redirection, so without it nothing else counts.
        redirected.and(system)
    }

    async fn become_system_dns(&self, forwarder: &mut Option<DnsForwarder>) -> Result<(), Problem> {
        if let Some(forwarder) = forwarder {
            forwarder.serve_system().await.map_err(Problem::Address)?;
        }
        let system = Some(system_forwarder());
        let system = self.hooks.set_forwarder(system).await;
        system.map_err(Problem::System)
    }

    /// In the opposite order, so that names have an answer until the end.
    async fn turn_dns_off(&self, forwarder: &mut Option<DnsForwarder>) -> Result<(), Problem> {
        let system = self.hooks.set_forwarder(None).await;
        system.map_err(Problem::System)?;
        self.redirect_dns(None);
        let redirected = self.settle().await;
        *forwarder = None;
        redirected.map_err(Problem::Redirection)
    }

    /// Restricts at once. Has to be applied.
    fn redirect_dns(&self, redirection: Option<Option<watch::Sender<DnsPlan>>>) {
        let mut state = self.lock();
        state.dns.redirection = redirection;
        self.restrict_to_state(&mut state);
    }

    fn report_dns(&self, problem: Option<&Problem>) {
        let problem = problem.map(|problem| (problem.state(), problem.display_chain()));
        {
            let mut state = self.lock();
            if let Some((_, text)) = &problem
                && state.dns.problem != problem
            {
                log::error!("{text}");
            }
            state.dns.is_active &= problem.is_none();
            state.dns.problem = problem;
        }
        self.engine_changed.notify_one();
    }

    /// The addresses of a direct WireGuard server. Its name may be a listed one, which would need
    /// the tunnel that is still to come. Blocks.
    pub(super) fn resolve(&self, host: &str) -> io::Result<Vec<IpAddr>> {
        let Some((name, servers)) = self.servers_for_listed(host) else {
            let addresses = (host, 0).to_socket_addrs()?;
            return Ok(addresses.map(|address| address.ip()).collect());
        };
        let runtime = tokio::runtime::Handle::current();
        runtime.block_on(look_up(name, &servers))
    }

    /// `None` unless split DNS would answer this name.
    fn servers_for_listed(&self, host: &str) -> Option<(Name, Vec<Upstream>)> {
        let mut name = Name::from_utf8(host).ok()?;
        name.set_fqdn(true);
        let state = self.lock();
        let forwarder = state.dns.redirection.as_ref()?.as_ref()?;
        let plan = forwarder.borrow();
        let is_listed = plan.listed.lane_for_name(&name) == DnsLane::Home;
        is_listed.then(|| (name, plan.other_servers.clone()))
    }
}

fn system_forwarder() -> Forwarder {
    Forwarder {
        interface: DNS_INTERFACE.to_owned(),
        address: DNS_ADDRESS.into(),
        marks: DNS_MARKS.into(),
        connection_mark: DNS_REDIRECTED_MARK,
    }
}

/// IPv4 first. The first server that answers counts.
async fn look_up(name: Name, servers: &[Upstream]) -> io::Result<Vec<IpAddr>> {
    for server in servers {
        let (ipv4, ipv6) = tokio::join!(
            addresses(&name, RecordType::A, server),
            addresses(&name, RecordType::AAAA, server)
        );
        let found: Vec<_> = ipv4.into_iter().chain(ipv6).flatten().collect();
        if !found.is_empty() {
            return Ok(found);
        }
    }
    Err(io::ErrorKind::NotFound.into())
}

async fn addresses(name: &Name, kind: RecordType, server: &Upstream) -> Option<Vec<IpAddr>> {
    let mut question = Message::query();
    question.metadata.recursion_desired = true;
    question.add_query(Query::query(name.clone(), kind));
    let answer = ask(Asker::Forwarder, server, question);
    let answer = tokio::time::timeout(LOOKUP_TIMEOUT, answer).await.ok()?;
    let answer = answer.ok()?;
    let addresses = answer
        .answers
        .iter()
        .filter_map(|record| match &record.data {
            RData::A(address) => Some(address.0.into()),
            RData::AAAA(address) => Some(address.0.into()),
            _ => None,
        });
    Some(addresses.collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn questions_are_redirected_from_the_moment_that_split_dns_is_wanted() {
        let mut state = State::default();
        state.redirect_if(false);
        assert!(!state.is_redirecting());
        state.redirect_if(true);
        assert!(state.is_redirecting());
        assert_eq!(state.reported(true), SplitDnsState::Changing);

        // One that runs stays, and it is turned off in its own order.
        let plans = watch::Sender::default();
        state.redirection = Some(Some(plans));
        for is_wanted in [true, false] {
            state.redirect_if(is_wanted);
            assert!(matches!(state.redirection, Some(Some(_))));
        }
    }
}
