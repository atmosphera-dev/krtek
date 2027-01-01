//! Turns the DNS forwarder on and off, with the redirection to it and system DNS. It is there for
//! split DNS, and on networks whose DNS server apps can't reach.

use super::{
    super::{
        resolved_gate::{Claims, Placing, closer_claims, entries, is_in_place, servers_with_claim},
        split_dns::system_chooses,
    },
    Shared,
};
use hickory_proto::{
    op::{Message, Query},
    rr::{Name, RData, RecordType},
};
use krtek_native_paths::{
    Asker, DnsForwarder, DnsManager, DnsPlan, Networks, ResolvedGate, Upstream, ask, forget_dns,
    names::{DNS_ADDRESS, DNS_INTERFACE, DNS_MARKS, DNS_REDIRECTED_MARK},
};
use krtek_private_paths::Applied;
use mullvad_types::settings::local_network_access::{
    split_dns::{DnsLane, SuffixMatcher},
    status::{BlockedDnsServer, SplitDnsState},
};
use std::{
    io,
    net::{IpAddr, ToSocketAddrs},
    sync::Arc,
    time::{Duration, Instant},
};
use talpid_core::private_paths::{Forwarder, ForwarderError};
use talpid_dns::{ClaimedNames, is_managed_by_resolved};
use talpid_error::ErrorExt;
use tokio::sync::{Notify, watch};

/// Before something that has failed is tried again. It doubles each time. A DNS manager may need a
/// moment until it knows the new link.
const FIRST_RETRY_PAUSE: Duration = Duration::from_millis(500);
const LONGEST_RETRY_PAUSE: Duration = Duration::from_secs(10);
/// Before the system is told again what it has forgotten. Nothing gets out meanwhile.
const RENEWAL_PAUSE: Duration = Duration::from_millis(100);
/// How long one DNS server may take to tell the address of the WireGuard server.
const LOOKUP_TIMEOUT: Duration = Duration::from_secs(3);

/// What the rest of the paths has to know about it.
#[derive(Default)]
pub struct State {
    is_wanted: bool,
    /// Listed names are nothing special on this network, and systemd-resolved chooses for them as for all
    /// others.
    leaves_names: bool,
    /// What the system is to ask it for.
    names: ClaimedNames,
    /// What it was told, and has accepted. `None`: nothing yet, or it is just being told something else.
    names_in_place: Option<ClaimedNames>,
    /// What the one that turns it on and off was last told of both.
    was_told: (bool, ClaimedNames),
    /// Where redirected questions go. `Some(None)`: there is no forwarder, or not yet, so they get
    /// no answer. Otherwise listed names would go to the network.
    redirection: Option<Option<watch::Sender<DnsPlan>>>,
    /// The forwarder only answers what it was asked before.
    is_finishing: bool,
    /// Everything is in place.
    is_active: bool,
    /// The system has forgotten it since.
    is_forgotten: bool,
    claims: Claims,
    problem: Option<(SplitDnsState, String)>,
}

impl State {
    /// Another process was killed or has ended for a moment.
    pub fn after_another(listed: &SuffixMatcher) -> Self {
        State {
            claims: Claims::left(listed),
            ..State::default()
        }
    }

    /// Nobody has left anything.
    pub fn at_start(listed: &SuffixMatcher) -> Self {
        State {
            claims: Claims::at_start(listed),
            ..State::default()
        }
    }

    /// Whether an earlier process has left what counts until this one knows more.
    pub fn is_waiting(&self, networks: &Networks) -> bool {
        self.claims.is_waiting(networks)
    }

    /// Where systemd-resolved may ask by itself.
    pub fn gate(&self, listed: &SuffixMatcher, networks: &Networks) -> Option<ResolvedGate> {
        self.claims.gate(listed, networks)
    }

    pub fn blocked_servers(
        &self,
        listed: &SuffixMatcher,
        networks: &Networks,
    ) -> Vec<BlockedDnsServer> {
        self.claims.blocked_servers(listed, networks)
    }

    /// Krtek is the system's DNS server.
    pub fn is_active(&self) -> bool {
        self.is_active
    }

    /// Tell the system again what it has to ask for.
    pub fn renew(&mut self) {
        self.is_forgotten = true;
    }

    pub fn is_redirecting(&self) -> bool {
        self.redirection.is_some()
    }

    pub fn is_finishing(&self) -> bool {
        self.is_finishing
    }

    /// Whether there is a forwarder that follows every new plan.
    pub fn has_forwarder(&self) -> bool {
        matches!(self.redirection, Some(Some(_)))
    }

    /// From the moment that the forwarder is wanted no question goes past it, also while there is
    /// none yet. Until then there is no answer.
    pub fn want(&mut self, is_wanted: bool, names: ClaimedNames) {
        self.is_wanted = is_wanted;
        self.names = names;
        if is_wanted {
            self.redirection.get_or_insert(None);
            self.is_finishing = false;
        }
    }

    pub fn leave_names(&mut self, leaves_names: bool, listed: &SuffixMatcher) {
        let did_leave_names = std::mem::replace(&mut self.leaves_names, leaves_names);
        if did_leave_names && !leaves_names {
            // It may have asked others for them a moment ago, as at the start.
            self.claims.are_unclaimed(entries(listed));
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

    /// See [`DnsPlan::is_changing`]. What has failed is asked again now, also if more is still to come.
    pub fn set_changing(&self, is_changing: bool) {
        if let Some(Some(forwarder)) = &self.redirection {
            forwarder.send_modify(|plan| plan.is_changing = is_changing);
        }
    }

    /// To be called before the system is told for which names it has to ask Krtek, or that there are none.
    /// From then on it may ask anybody, until [`Self::was_told_names`].
    fn will_be_told(&mut self, names: Option<&ClaimedNames>) {
        let is_same = names.is_some() && names == self.names_in_place.as_ref();
        if is_same {
            return;
        }
        // Names that an earlier process has left stay in place until they are replaced.
        let takes_nothing_away = names.is_some()
            && self.names_in_place.is_none()
            && self.claims.placing != Placing::Changing;
        let before = self.names_in_place.take();
        let mut lost = before.map_or_else(|| self.claims.seen().to_vec(), |names| names.listed);
        lost.retain(|name| names.is_none_or(|names| !names.listed.contains(name)));
        self.claims.are_unclaimed(lost);
        self.claims.placing = match takes_nothing_away {
            true => Placing::Settled,
            false => Placing::Changing,
        };
    }

    /// It has accepted them.
    fn was_told_names(&mut self, names: ClaimedNames) {
        self.names_in_place = Some(names);
        self.claims.placing = Placing::Settled;
    }

    /// It has none of Krtek's names any more.
    fn names_were_taken_back(&mut self) {
        self.claims.were_taken_back();
    }

    /// The forwarder is gone. What was looked up until now could go to others, if it is not wanted again.
    fn was_turned_off(&mut self) {
        if !self.is_wanted {
            self.claims.were_given_up();
        }
    }

    /// The system asks for the names of the latest settings.
    fn is_complete(&self) -> bool {
        self.is_active && self.names_in_place.as_ref() == Some(&self.names)
    }

    /// It is as it should be, on or off.
    fn is_settled(&self) -> bool {
        match self.is_wanted {
            true => self.is_complete(),
            false => !self.is_active,
        }
    }

    pub fn applied(&self) -> Applied {
        match (&self.problem, self.is_wanted, self.is_settled()) {
            (Some((_, problem)), _, _) => Applied::Failed(problem.clone()),
            (None, _, false) => Applied::Working,
            (None, false, true) => Applied::Idle,
            (None, true, true) => Applied::Active,
        }
    }

    /// Of split DNS, which may be off while the forwarder is there for another reason. Then only
    /// what keeps names from being answered is of interest.
    ///
    /// `is_held_back`: a network has just changed, and its servers are still to be redirected.
    pub fn reported(&self, is_split: bool, is_held_back: bool) -> SplitDnsState {
        match (&self.problem, is_split) {
            (Some((SplitDnsState::PortInUse, _)), false) => SplitDnsState::Off,
            (Some((SplitDnsState::PortInUse, _)), true) if is_held_back => SplitDnsState::Changing,
            (Some((state, _)), _) => *state,
            (None, false) if self.is_settled() => SplitDnsState::Off,
            (None, true) if self.is_complete() => SplitDnsState::Active,
            (None, _) => SplitDnsState::Changing,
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

    /// Without a forwarder their questions are still redirected, and then nobody asks anybody.
    pub fn answers_listed_names(&self) -> bool {
        self.wants_split_dns() && self.dns.has_forwarder()
    }

    /// The listed names that systemd-resolved may ask nobody else for.
    pub fn kept_names(&self) -> SuffixMatcher {
        let listed = self.plan.dns.matcher.as_ref();
        let listed = listed.filter(|_| !self.dns.leaves_names);
        listed.map(|listed| (**listed).clone()).unwrap_or_default()
    }

    /// These by themselves, so that nobody who wants every name gets them too. All others only while
    /// systemd-resolved is not to choose for them.
    pub fn claimed_names(&self) -> ClaimedNames {
        let kept = self.kept_names();
        let closer = closer_claims(&kept, &self.networks);
        ClaimedNames {
            listed: entries(&kept).into_iter().chain(closer).collect(),
            all: !system_chooses(&self.plan.dns, &self.networks),
        }
    }

    /// While a forwarder that is no longer wanted answers its last questions.
    fn needs_dns_to_end(&self) -> bool {
        self.dns.is_wanted || self.stopped || self.keeps_names
    }

    fn wants_forwarder(&self) -> bool {
        self.dns.is_wanted && !self.stopped
    }

    /// To be called with every new look at the networks.
    pub fn look_at_claims(&mut self) {
        let kept = self.kept_names();
        let claims = &mut self.dns.claims;
        claims.observe(&kept, &self.networks, Instant::now());
    }

    /// systemd-resolved keeps them over a restart, but not if somebody resets it.
    pub fn has_lost_names(&self) -> bool {
        match &self.networks.dns_manager {
            DnsManager::Resolved(resolved) => {
                self.dns.is_active && !is_in_place(&self.dns.names, resolved)
            }
            DnsManager::Unknown | DnsManager::ResolvedIsGone | DnsManager::Other => false,
        }
    }
}

impl Shared {
    /// The only one that turns the forwarder on and off, so that the two can't overtake each other.
    /// Ends with it turned off, once no path is wanted any more.
    pub(super) async fn manage_dns(self: Arc<Self>) {
        let mut forwarder = None;
        self.dns_wanted.notified().await;
        if !self.lock().dns.is_wanted {
            // The last process may have wanted it.
            let forgotten = tokio::task::spawn_blocking(forget_dns).await;
            if let Ok(Err(error)) = forgotten {
                let message = "Something is left of an earlier DNS forwarder";
                log::error!("{}", error.display_chain_with_msg(message));
            }
        }
        self.dns_wanted.notify_one();
        loop {
            tokio::select! {
                () = self.dns_wanted.notified() => (),
                () = self.time_for_claims() => {
                    self.look_at_claims_again().await;
                    continue;
                }
            }
            let mut pause = FIRST_RETRY_PAUSE;
            while !self.lock().keeps_names
                && let Err(problem) = self.settle_dns(&mut forwarder).await
            {
                let is_too_early = matches!(problem, Problem::TooEarly);
                self.report_dns((!is_too_early).then_some(&problem));
                // What was refused for a while can open again, however long this fails.
                self.look_at_claims_again().await;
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
            if self.lock().keeps_names {
                // As after a kill. The firewall goes on refusing what would be redirected.
                self.redirect_dns(Some(None));
                if let Some(forwarder) = forwarder {
                    forwarder.leave();
                }
                return;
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

    /// Ends when what was refused can be opened again.
    async fn time_for_claims(&self) {
        // It is told when there is another time.
        let next_look = self.lock().dns.claims.next_look();
        match next_look {
            Some(next_look) => tokio::time::sleep_until(next_look.into()).await,
            None => std::future::pending().await,
        }
    }

    async fn look_at_claims_again(&self) {
        let has_changed = {
            let mut state = self.lock();
            state.look_at_claims();
            self.restrict_to_state(&mut state)
        };
        if has_changed {
            self.settle_and_report().await;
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
        let (is_forgotten, names, is_unknown) = {
            let mut state = self.lock();
            let is_forgotten = std::mem::take(&mut state.dns.is_forgotten);
            let is_unknown = state.networks.dns_manager == DnsManager::Unknown;
            (is_forgotten, state.dns.names.clone(), is_unknown)
        };
        // It would be told to ask for every name, which is only right for all others.
        if is_unknown && is_resolved_there().await {
            return Err(Problem::TooEarly);
        }
        if is_forgotten {
            // Somebody may reset it each time.
            tokio::time::sleep(RENEWAL_PAUSE).await;
            self.hooks.renew_forwarder().await;
        }
        match self.tell_system(Some(names)).await? {
            true => Ok(()),
            false => Err(Problem::TooEarly),
        }
    }

    /// For which names the system is to ask Krtek, or `None`. Before it hears of that, nothing is open any
    /// more where a listed name could go meanwhile. Returns whether it was told.
    async fn tell_system(&self, names: Option<ClaimedNames>) -> Result<bool, Problem> {
        {
            let mut state = self.lock();
            state.dns.will_be_told(names.as_ref());
            self.restrict_to_state(&mut state);
        }
        let forwarder = names.clone().map(system_forwarder);
        let was_told = self.hooks.set_forwarder(forwarder).await;
        let was_told = was_told.map_err(Problem::System)?;
        let dns = &mut self.lock().dns;
        match names {
            Some(names) if was_told => dns.was_told_names(names),
            Some(_) => (),
            None => dns.names_were_taken_back(),
        }
        Ok(was_told)
    }

    /// In the opposite order, so that names have an answer until the end. Before that, the ways are
    /// opened that apps take without it.
    ///
    /// The system may take long to answer. When the forwarder is wanted again by then, it stays.
    async fn turn_dns_off(&self, forwarder: &mut Option<DnsForwarder>) -> Result<(), Problem> {
        if !self.lock().stopped {
            self.settle().await.map_err(Problem::Redirection)?;
        }
        if self.lock().wants_forwarder() {
            return Ok(());
        }
        self.tell_system(None).await?;
        if self.lock().wants_forwarder() {
            return Ok(());
        }
        let is_stopped = self.lock().stopped;
        if !is_stopped {
            self.let_dns_finish();
            // Until then, questions may still be redirected to it.
            self.settle().await.map_err(Problem::Redirection)?;
        }
        let mut forwarder = forwarder.take();
        if let Some(forwarder) = &mut forwarder {
            let hurry = told_that(&self.dns_wanted, || self.lock().needs_dns_to_end());
            tokio::select! {
                () = forwarder.finish(), if !is_stopped => (),
                // Something else is wanted now, which is not kept waiting.
                () = hurry, if !is_stopped => (),
                else => (),
            }
        }
        self.redirect_dns(None);
        let settled = self.settle().await.map_err(Problem::Redirection);
        if let Some(forwarder) = forwarder {
            forwarder.end().await;
        }
        self.lock().dns.was_turned_off();
        settled
    }

    /// Nothing new is redirected. Has to be applied.
    fn let_dns_finish(&self) {
        let mut state = self.lock();
        state.dns.is_finishing = !state.dns.is_wanted;
        self.restrict_to_state(&mut state);
    }

    /// Restricts at once. Has to be applied.
    fn redirect_dns(&self, redirection: Option<Option<watch::Sender<DnsPlan>>>) {
        let mut state = self.lock();
        state.dns.redirection = redirection;
        state.dns.is_finishing = false;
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
            if matches!(problem, Some((SplitDnsState::PortInUse, _))) {
                state.dns.claims.can_not_come();
            }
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
        let mut servers = match &state.networks.dns_manager {
            DnsManager::Resolved(resolved) if plan.system_chooses => {
                let claimed = servers_with_claim(&name, resolved).into_iter();
                claimed.map(|server| plan.way_to(server)).collect()
            }
            _ => vec![],
        };
        servers.extend(plan.other_servers.iter().cloned());
        is_listed.then_some((name, servers))
    }
}

/// Ends when somebody is told of something after which `is_so`. Much else can be told that changes nothing.
/// The next one who waits hears of it, too.
async fn told_that(told: &Notify, is_so: impl Fn() -> bool) {
    loop {
        told.notified().await;
        if is_so() {
            return told.notify_one();
        }
    }
}

async fn is_resolved_there() -> bool {
    let is_there = tokio::task::spawn_blocking(is_managed_by_resolved);
    is_there.await.unwrap_or_default()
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
    use super::{
        super::{LinuxPaths, tests::in_namespace},
        *,
    };
    use crate::{
        native_paths::{
            fixtures::{condition, network, networks, split_dns_through_wireguard},
            observation::observed,
            policy::Policy,
        },
        settings::file_vault::FileVault,
    };
    use krtek_native_paths::Transport;
    use krtek_private_paths::{PrivatePaths, TunnelPhase};
    use mullvad_types::states::TargetState;
    use talpid_dns::{Endpoint, Resolved, Scope};

    /// It could not be started, or is still to come.
    #[test]
    fn nobody_answers_listed_names_without_a_forwarder() {
        let saved = split_dns_through_wireguard(&["192.168.50.0/24"], "192.168.50.53");
        let mut state = super::super::tests::state(&saved, Networks::default());
        assert!(!state.answers_listed_names());
        state.dns.want(true, ClaimedNames::default());
        assert!(state.dns.is_redirecting() && !state.answers_listed_names());
        state.dns.redirection = Some(Some(watch::Sender::default()));
        assert!(state.answers_listed_names());
        state.stopped = true;
        assert!(!state.answers_listed_names());
    }

    /// As systemd-resolved shows Krtek's claim.
    fn krteks_claim(name: &str) -> Scope {
        Scope {
            domains: vec![name.to_owned()],
            endpoints: vec![Endpoint {
                address: (DNS_ADDRESS, 53).into(),
                is_encrypted: false,
            }],
            ..Scope::default()
        }
    }

    /// Of systemd-resolved, with a server that has these claims.
    fn resolved(claims: &[&str]) -> DnsManager {
        let server = Endpoint {
            address: "192.0.2.1:853".parse().unwrap(),
            is_encrypted: true,
        };
        DnsManager::Resolved(Resolved {
            user: 990,
            run: None,
            scopes: vec![Scope {
                domains: claims.iter().map(|one| (*one).to_owned()).collect(),
                endpoints: vec![server],
                ..Scope::default()
            }],
            asks_all_for_one_label: false,
        })
    }

    /// The network has no server of its own, or only a public one. Then the user's settings of
    /// systemd-resolved count for these names as without Krtek.
    #[test]
    fn names_that_are_nothing_special_are_left_to_systemd_resolved() {
        let mut saved = split_dns_through_wireguard(&["10.4.0.0/16"], "10.4.200.53");
        saved.home_tunnels[0].conditions = condition("10.4.0.0/16");
        let at = |address: &str, server: Option<&str>| {
            let mut cable = network(3, Transport::Cable, address, None);
            cable.dns_servers = server.into_iter().map(|one| one.parse().unwrap()).collect();
            let mut seen = networks(&[cable]);
            seen.dns_manager = resolved(&["."]);
            seen
        };
        let (home, cafe) = ("10.4.10.104/24", "192.168.77.20/24");
        for (networks, is_left) in [
            (at(home, None), true),
            (at(home, Some("9.9.9.9")), true),
            (at(home, Some("10.4.10.53")), false),
            (at(cafe, None), false),
            (at(cafe, Some("9.9.9.9")), false),
        ] {
            let policy = Policy::new(&saved);
            policy.observe_mullvad(TargetState::Unsecured, TunnelPhase::Disconnected);
            let mut state = super::super::tests::state(&saved, Networks::default());
            let come_to = |state: &mut super::super::State, networks: Networks| {
                let _ = policy.observe_networks(observed(Some(&networks)), |_| ());
                (state.plan, state.networks) = (policy.plan(), networks);
                state.decide();
            };
            come_to(&mut state, networks);
            let (listed, all) = (state.claimed_names().listed, state.claimed_names().all);
            assert_eq!((listed.is_empty(), all), (is_left, false));
            assert!(state.wants_split_dns() && state.dns.is_redirecting());
            let gate = state
                .system
                .dns
                .as_ref()
                .unwrap()
                .resolved
                .as_ref()
                .unwrap();
            assert_eq!(gate.is_split, !is_left, "nothing waits for claims");
            // The next network is another one. Nobody has to hear of it first.
            let mut next = at(cafe, None);
            next.just_changed = vec![next.list[0].interface];
            come_to(&mut state, next);
            assert_eq!(state.claimed_names().listed, ["home"]);
            let gate = state
                .system
                .dns
                .as_ref()
                .unwrap()
                .resolved
                .as_ref()
                .unwrap();
            assert!(gate.is_split && gate.run.is_none() && !gate.refuses);
            if is_left {
                // What began before ends once they are claimed again.
                let mut claimed = state.networks.clone();
                if let DnsManager::Resolved(resolved) = &mut claimed.dns_manager {
                    resolved.scopes.push(krteks_claim("home"));
                }
                state.networks = claimed;
                state.look_at_claims();
                state.decide();
                let dns = state.system.dns.as_ref().unwrap();
                assert!(dns.resolved.as_ref().unwrap().resets);
            }
            // Where something else manages DNS, they are claimed with all others.
            let mut other = at(home, None);
            other.dns_manager = DnsManager::Other;
            come_to(&mut state, other);
            assert!(state.claimed_names().all && !state.dns.leaves_names);
        }
    }

    /// Mullvad's state machine does not run here, so the system never gets Krtek's names.
    #[test]
    #[ignore = "needs root in a disposable machine"]
    fn a_server_is_open_again_in_time_while_the_system_can_not_be_told() {
        in_namespace(async || {
            let saved = split_dns_through_wireguard(&["192.168.50.0/24"], "192.168.50.53");
            let vault = Arc::new(FileVault::new(std::env::temp_dir()));
            let plan = Policy::new(&saved).plan();
            let mut paths = LinuxPaths::new(plan.clone(), vault).unwrap();
            let shared = paths.shared();
            for claims in [&["home"][..], &[]] {
                let networks = Networks {
                    dns_manager: resolved(claims),
                    ..Networks::default()
                };
                shared.restrict_on(&plan, &networks);
            }
            paths.block().await;
            let closed = || {
                let state = shared.lock();
                let dns = state.system.dns.as_ref().unwrap();
                dns.resolved.as_ref().unwrap().closed_to.len()
            };
            tokio::time::sleep(Duration::from_secs(1)).await;
            assert_eq!(closed(), 1, "a lookup from before can go on");
            shared.lock().dns.claims.let_time_pass();
            let opens = async {
                while closed() > 0 {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
            };
            let opens = tokio::time::timeout(Duration::from_secs(10), opens).await;
            assert!(opens.is_ok(), "it stays closed");
            assert_eq!(paths.split_dns_state(), SplitDnsState::Changing);
            paths.shutdown().await.unwrap();
        });
    }

    /// The forwarder would end before its last answers, and systemd-resolved wait five seconds for them.
    #[tokio::test(start_paused = true)]
    async fn only_what_matters_ends_the_waiting() {
        use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
        let (told, is_so) = (Notify::new(), AtomicBool::new(false));
        let mut waiting = std::pin::pin!(told_that(&told, || is_so.load(SeqCst)));
        let soon = Duration::from_millis(100);
        for _ in 0..3 {
            told.notify_one();
            let ended = tokio::time::timeout(soon, &mut waiting).await;
            assert!(ended.is_err(), "nothing has changed");
        }
        is_so.store(true, SeqCst);
        told.notify_one();
        tokio::time::timeout(soon, &mut waiting).await.unwrap();
        let next = tokio::time::timeout(soon, told.notified()).await;
        assert!(next.is_ok(), "the next one hears of it");

        let saved = crate::native_paths::fixtures::home_policy(&["192.168.50.0/24"]);
        let mut state = super::super::tests::state(&saved, Networks::default());
        assert!(!state.needs_dns_to_end());
        state.dns.is_wanted = true;
        assert!(state.needs_dns_to_end());
        (state.dns.is_wanted, state.stopped) = (false, true);
        assert!(state.needs_dns_to_end());
    }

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
    fn it_is_changing_until_the_system_has_the_latest_names() {
        let mut state = State::default();
        let names = |name: &str| ClaimedNames {
            listed: vec![name.to_owned()],
            all: false,
        };
        state.want(true, names("home.test"));
        (state.is_active, state.names_in_place) = (true, Some(names("home.test")));
        assert_eq!(state.reported(true, false), SplitDnsState::Active);
        state.want(true, names("lab.test"));
        assert_eq!(state.reported(true, false), SplitDnsState::Changing);
        state.names_in_place = Some(names("lab.test"));
        assert_eq!(state.reported(true, false), SplitDnsState::Active);
    }

    /// systemd-resolved may take long to hear that Krtek's names are to go, and somebody turns split DNS
    /// on again meanwhile.
    #[test]
    fn it_is_not_on_again_before_the_system_has_its_names_again() {
        let names = || ClaimedNames {
            listed: vec!["home.test".to_owned()],
            all: false,
        };
        let mut state = State::default();
        state.want(true, names());
        state.will_be_told(Some(&names()));
        assert_eq!(state.claims.placing, Placing::Settled, "nothing goes away");
        state.was_told_names(names());
        state.is_active = true;
        assert_eq!(state.reported(true, false), SplitDnsState::Active);

        state.want(false, ClaimedNames::default());
        assert_eq!(state.reported(false, false), SplitDnsState::Changing);
        state.will_be_told(None);
        for is_taken_back in [false, true] {
            if is_taken_back {
                state.names_were_taken_back();
            }
            state.want(false, ClaimedNames::default());
            assert_eq!(state.reported(false, false), SplitDnsState::Changing);
            assert_eq!(state.applied(), Applied::Working);
            state.want(true, names());
            assert_eq!(state.reported(true, false), SplitDnsState::Changing);
            assert_eq!(state.claims.placing, Placing::Changing);
        }
        state.will_be_told(Some(&names()));
        assert_eq!(state.claims.placing, Placing::Changing);
        state.was_told_names(names());
        assert_eq!(state.claims.placing, Placing::Settled);
        assert_eq!(state.reported(true, false), SplitDnsState::Active);
        // The same again changes nothing, and other names do.
        state.will_be_told(Some(&names()));
        assert_eq!(state.claims.placing, Placing::Settled);
        state.will_be_told(Some(&ClaimedNames::default()));
        assert_eq!(state.claims.placing, Placing::Changing);
    }

    /// systemd-resolved reads some questions from before only when it has taken them back.
    #[test]
    fn lookups_end_if_the_names_are_wanted_again_before_it_is_off() {
        let names = || ClaimedNames {
            listed: vec!["home.test".to_owned()],
            all: false,
        };
        let listed = SuffixMatcher::compile(["home.test"]).unwrap();
        let mut networks = Networks {
            dns_manager: resolved(&["."]),
            ..Networks::default()
        };
        if let DnsManager::Resolved(resolved) = &mut networks.dns_manager {
            resolved.scopes.push(krteks_claim("home.test"));
        }
        for is_through in [false, true] {
            let mut state = State::default();
            state.want(true, names());
            state.will_be_told(Some(&names()));
            state.was_told_names(names());
            state.want(false, ClaimedNames::default());
            state.will_be_told(None);
            state.names_were_taken_back();
            if is_through {
                state.was_turned_off();
            }
            state.want(true, names());
            state.was_turned_off();
            state.will_be_told(Some(&names()));
            state.was_told_names(names());
            let now = Instant::now();
            state.claims.observe(&listed, &networks, now);
            let gate = state.gate(&listed, &networks).unwrap();
            assert_eq!(gate.resets, !is_through);
        }
    }

    #[test]
    fn split_dns_is_off_while_the_forwarder_is_there_for_another_reason() {
        let mut state = State {
            names_in_place: Some(ClaimedNames::default()),
            ..State::default()
        };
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
