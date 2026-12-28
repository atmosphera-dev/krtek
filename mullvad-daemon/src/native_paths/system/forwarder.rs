//! Turns the DNS forwarder on and off, with the redirection to it and system DNS. It is there for
//! split DNS, and on networks whose DNS server apps can't reach.

use super::{super::split_dns::system_chooses, Shared};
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
use talpid_dns::ClaimedNames;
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
    is_wanted: bool,
    /// What the system is to ask it for.
    names: ClaimedNames,
    /// What the one that turns it on and off was last told of both.
    was_told: (bool, ClaimedNames),
    /// Where redirected questions go. `Some(None)`: there is no forwarder, or not yet, so they get
    /// no answer. Otherwise listed names would go to the network.
    redirection: Option<Option<watch::Sender<DnsPlan>>>,
    /// Everything is in place.
    is_active: bool,
    problem: Option<(SplitDnsState, String)>,
}

impl State {
    /// Krtek is the system's DNS server.
    pub fn is_active(&self) -> bool {
        self.is_active
    }

    pub fn is_redirecting(&self) -> bool {
        self.redirection.is_some()
    }

    /// Whether there is a forwarder that follows every new plan.
    fn has_forwarder(&self) -> bool {
        matches!(self.redirection, Some(Some(_)))
    }

    /// From the moment that the forwarder is wanted no question goes past it, also while there is
    /// none yet. Until then there is no answer.
    pub fn want(&mut self, is_wanted: bool, names: ClaimedNames) {
        self.is_wanted = is_wanted;
        self.names = names;
        if is_wanted {
            self.redirection.get_or_insert(None);
        }
    }

    /// Whether another state is wanted than when this was last asked.
    pub fn has_news(&mut self) -> bool {
        let wanted = (self.is_wanted, self.names.clone());
        let was_told = std::mem::replace(&mut self.was_told, wanted);
        was_told != self.was_told
    }

    pub fn set_plan(&self, plan: DnsPlan) {
        if let Some(Some(forwarder)) = &self.redirection {
            forwarder.send_replace(plan);
        }
    }

    pub fn applied(&self) -> Applied {
        match (&self.problem, self.is_wanted, self.is_active) {
            (Some((_, problem)), _, _) => Applied::Failed(problem.clone()),
            (None, false, false) => Applied::Idle,
            (None, true, true) => Applied::Active,
            (None, _, _) => Applied::Working,
        }
    }

    /// Of split DNS, which may be off while the forwarder is there for another reason. Then only
    /// what keeps names from being answered is of interest.
    ///
    /// `is_held_back`: a network has just changed, and its servers are still to be redirected.
    pub fn reported(&self, is_split: bool, is_held_back: bool) -> SplitDnsState {
        match (&self.problem, is_split, self.is_active) {
            (Some((SplitDnsState::PortInUse, _)), false, _) => SplitDnsState::Off,
            (Some((SplitDnsState::PortInUse, _)), true, _) if is_held_back => {
                SplitDnsState::Changing
            }
            (Some((state, _)), _, _) => *state,
            (None, false, _) if self.is_active == self.is_wanted => SplitDnsState::Off,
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
    /// Mullvad's state machine changes it, as soon as it runs.
    #[error("The system's DNS server is not changed yet")]
    TooEarly,
}

impl Problem {
    fn state(&self) -> SplitDnsState {
        match self {
            Problem::Address(_) => SplitDnsState::PortInUse,
            Problem::Start(_) | Problem::Redirection(_) | Problem::System(_) => {
                SplitDnsState::Failed
            }
            Problem::TooEarly => SplitDnsState::Changing,
        }
    }
}

impl super::State {
    pub fn wants_split_dns(&self) -> bool {
        self.plan.dns.matcher.is_some() && !self.stopped
    }

    /// The listed ones by themselves, so that nobody who wants every name gets them too. All others
    /// only while systemd-resolved is not to choose for them.
    pub fn claimed_names(&self) -> ClaimedNames {
        let listed = self.plan.dns.matcher.iter();
        let listed = listed.flat_map(|listed| listed.canonical_entries());
        ClaimedNames {
            listed: listed
                .map(|name| name.trim_end_matches('.').to_owned())
                .collect(),
            all: !system_chooses(&self.plan.dns, &self.networks),
        }
    }

    fn wants_forwarder(&self) -> bool {
        self.dns.is_wanted && !self.stopped
    }
}

impl Shared {
    /// The only one that turns the forwarder on and off, so that the two can't overtake each other.
    /// Ends with it turned off, once no path is wanted any more.
    pub(super) async fn manage_dns(self: Arc<Self>) {
        let mut forwarder = None;
        loop {
            self.dns_wanted.notified().await;
            let mut pause = FIRST_RETRY_PAUSE;
            while let Err(problem) = self.settle_dns(&mut forwarder).await {
                let is_too_early = matches!(problem, Problem::TooEarly);
                self.report_dns((!is_too_early).then_some(&problem));
                if self.lock().stopped {
                    break;
                }
                tokio::select! {
                    () = self.dns_wanted.notified() => (),
                    () = tokio::time::sleep(pause) => (),
                }
                pause = match is_too_early {
                    true => FIRST_RETRY_PAUSE,
                    false => (2 * pause).min(LONGEST_RETRY_PAUSE),
                };
            }
            if self.lock().stopped {
                // It may have been turned on a moment ago, or not completely.
                if (forwarder.is_some() || self.lock().dns.is_redirecting())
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
        let is_wanted = self.lock().wants_forwarder();
        if is_wanted {
            self.turn_dns_on(forwarder).await?;
        } else if forwarder.is_some() || self.lock().dns.is_redirecting() {
            self.turn_dns_off(forwarder).await?;
        }
        let is_held_back = {
            let mut state = self.lock();
            state.dns.is_active = is_wanted;
            // It does not depend on the networks' servers any more.
            self.restrict_to_state(&mut state)
        };
        if is_held_back {
            self.settle().await.map_err(Problem::Redirection)?;
        }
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
        } else if let Some(left) = forwarder
            && !self.lock().dns.has_forwarder()
        {
            // It could not be turned off.
            self.redirect_dns(Some(Some(left.plans())));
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
        let system = Some(system_forwarder(self.lock().dns.names.clone()));
        match self.hooks.set_forwarder(system).await {
            Ok(true) => Ok(()),
            Ok(false) => Err(Problem::TooEarly),
            Err(error) => Err(Problem::System(error)),
        }
    }

    /// In the opposite order, so that names have an answer until the end.
    async fn turn_dns_off(&self, forwarder: &mut Option<DnsForwarder>) -> Result<(), Problem> {
        let system = self.hooks.set_forwarder(None).await;
        system.map_err(Problem::System)?;
        self.redirect_dns(None);
        // Until then, questions may still be redirected to it.
        self.settle().await.map_err(Problem::Redirection)?;
        *forwarder = None;
        Ok(())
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

fn system_forwarder(names: ClaimedNames) -> Forwarder {
    Forwarder {
        interface: DNS_INTERFACE.to_owned(),
        address: DNS_ADDRESS.into(),
        names,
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
    fn questions_are_redirected_from_the_moment_that_the_forwarder_is_wanted() {
        let mut state = State::default();
        let names = ClaimedNames::default;
        state.want(false, names());
        assert!(!state.is_redirecting() && !state.has_news());
        state.want(true, names());
        assert!(state.is_redirecting() && !state.has_forwarder());
        assert!(state.has_news() && !state.has_news(), "it is told once");
        let all = ClaimedNames {
            all: true,
            ..names()
        };
        state.want(true, all);
        assert!(state.has_news() && !state.has_news(), "of other names too");
        assert_eq!(state.reported(true, false), SplitDnsState::Changing);

        // One that runs stays, and it is turned off in its own order.
        let plans = watch::Sender::default();
        state.redirection = Some(Some(plans));
        for is_wanted in [true, false] {
            state.want(is_wanted, names());
            assert!(state.has_forwarder());
        }
    }

    #[test]
    fn split_dns_is_off_while_the_forwarder_is_there_for_another_reason() {
        let mut state = State::default();
        for (is_wanted, is_active, off, on) in [
            (false, false, SplitDnsState::Off, SplitDnsState::Changing),
            (
                true,
                false,
                SplitDnsState::Changing,
                SplitDnsState::Changing,
            ),
            (true, true, SplitDnsState::Off, SplitDnsState::Active),
            (false, true, SplitDnsState::Changing, SplitDnsState::Active),
        ] {
            (state.is_wanted, state.is_active) = (is_wanted, is_active);
            assert_eq!(
                [state.reported(false, false), state.reported(true, false)],
                [off, on]
            );
        }
        // Names are answered all the same. After any other problem they are not.
        for (problem, off) in [
            (SplitDnsState::PortInUse, SplitDnsState::Off),
            (SplitDnsState::Failed, SplitDnsState::Failed),
        ] {
            state.problem = Some((problem, String::new()));
            assert_eq!(
                [state.reported(false, false), state.reported(true, false)],
                [off, problem]
            );
            let held_back = match problem {
                SplitDnsState::PortInUse => SplitDnsState::Changing,
                problem => problem,
            };
            assert_eq!(
                [state.reported(false, true), state.reported(true, true)],
                [off, held_back]
            );
        }
    }
}
