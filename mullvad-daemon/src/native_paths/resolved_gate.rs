//! Keeps systemd-resolved from asking other servers for listed names. It asks everybody who has the
//! closest claim to a name, so a listed one can get to a server with the same or a closer claim than
//! Krtek's.
//!
//! On port 53 the forwarder gets the question all the same. A server that is asked on another port,
//! with encryption or at an address of one link is refused as a whole, since nobody can see what it is
//! asked for.

use hickory_proto::rr::Name;
use krtek_native_paths::{ControlGroup, DnsManager, Networks, ResolvedGate, names::DNS_ADDRESS};
use mullvad_types::settings::local_network_access::{
    split_dns::SuffixMatcher,
    status::{BlockedDnsReason, BlockedDnsServer},
};
use nix::net::if_::if_indextoname;
use std::{
    collections::{BTreeSet, HashSet},
    net::{IpAddr, SocketAddr},
    time::{Duration, Instant},
};
use talpid_dns::{ClaimedNames, Resolved, Run, Scope, user_of_resolved};

/// Every name.
const ROOT: &str = ".";

/// Where systemd-resolved would ask for a listed name.
#[derive(Clone, PartialEq, Eq)]
pub struct Conflict {
    pub server: SocketAddr,
    /// Of its connection. Zero for the settings of systemd-resolved itself.
    pub interface: u32,
    /// The forwarder does not see what goes there.
    pub is_hidden: bool,
    pub reason: Reason,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reason {
    /// It has a claim to `domain`, which is `entry` or below that.
    Claim { domain: String, entry: String },
    /// `ResolveUnicastSingleLabel=yes` has names with one label asked everywhere, such as `entry`.
    OneLabel { entry: String },
}

/// What this process does with the claims, which it knows before systemd-resolved tells it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Placing {
    /// They are as systemd-resolved says.
    #[default]
    Settled,
    /// It is just changing them, or has taken them back. What systemd-resolved has said before that is not
    /// true any more.
    Changing,
    /// There will be none, because another program has the port on which Krtek would answer.
    Impossible,
}

/// How long systemd-resolved goes on with one lookup, and a moment more. It asks again and again, also
/// if each question is refused.
const LONGEST_LOOKUP: Duration = Duration::from_secs(125);

/// How long a connection takes at most to try again, if that was held back for a moment only.
const NEXT_ATTEMPT: Duration = Duration::from_millis(1200);

/// By then systemd-resolved has given up a connection, and begins another one.
const LONGEST_ATTEMPT: Duration = Duration::from_secs(11);

/// What systemd-resolved began while listed names had no claim: when Krtek starts, or when it takes them
/// back and they are wanted again right after that.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Start {
    /// There is nothing of that any more.
    #[default]
    Over,
    /// It is held back. If it was refused, systemd-resolved would try each lookup again and again at
    /// once, and with many of them it has no time left to take the claims.
    Unclaimed { since: Instant },
    /// The names are claimed. What was held back hears with its next attempt that it can't ask, so it
    /// ends. Otherwise it would go on as soon as something is open.
    Ending { until: Instant },
}

impl Start {
    /// The kernel waits longer before each attempt, but never longer than since the first one and a
    /// moment more.
    fn after_a_look(self, are_claimed: bool, now: Instant) -> Self {
        match self {
            Start::Unclaimed { since } if are_claimed => {
                let held = now.saturating_duration_since(since);
                let until = now + (held + NEXT_ATTEMPT).min(LONGEST_ATTEMPT);
                Start::Ending { until }
            }
            Start::Ending { until } if now >= until => Start::Over,
            other => other,
        }
    }
}

/// The listed names that systemd-resolved was seen to ask Krtek for. A name counts from then on, as
/// when split DNS is turned on: what was looked up before that had been asked already.
#[derive(Default)]
pub struct Claims {
    pub placing: Placing,
    start: Start,
    /// The names that [`Self::start`] is about. It does not matter for any other.
    unclaimed: Vec<String>,
    /// An earlier process may have claimed `seen`, or nothing, if it had left these names to
    /// systemd-resolved. Nobody has looked yet.
    is_left: bool,
    seen: Vec<String>,
    missing: Option<Missing>,
    /// Servers that had a claim to a listed name, once for each entry of the list.
    contested: Vec<Contested>,
    /// Nobody can tell the claims now, so there is no use in looking again until that has changed.
    is_paused: bool,
}

/// Some names were missing.
///
/// systemd-resolved decides at the start of a lookup whom it asks, and stays with that. So those that
/// began without a claim have to end before anything is open again. The same goes for [`Contested`].
struct Missing {
    /// The last time.
    at: Instant,
    /// The run that has them again. The next one has them from its start, and no lookup from before.
    back_in: Option<Run>,
}

struct Contested {
    server: SocketAddr,
    entry: String,
    /// The last time.
    at: Instant,
    run: Option<Run>,
}

impl Claims {
    /// Those that an earlier process has left.
    pub fn left(listed: &SuffixMatcher) -> Self {
        Claims {
            seen: entries(listed),
            is_left: true,
            ..Claims::default()
        }
    }

    /// Nobody has left any, as at the start of the computer.
    pub fn at_start(listed: &SuffixMatcher) -> Self {
        let mut claims = Claims::default();
        claims.are_unclaimed(entries(listed));
        claims
    }

    /// Nobody claims these names from now on. If they are to be claimed again, lookups of them may be under
    /// way to others then, also of questions from before: systemd-resolved may read those late.
    pub fn are_unclaimed(&mut self, mut names: Vec<String>) {
        if names.is_empty() {
            return;
        }
        if !matches!(self.start, Start::Unclaimed { .. }) {
            self.start = Start::Unclaimed {
                since: Instant::now(),
            };
        }
        names.retain(|name| !self.unclaimed.contains(name));
        self.unclaimed.extend(names);
    }

    /// Krtek has taken them back itself. What systemd-resolved was seen to have does not count any more.
    pub fn were_taken_back(&mut self) {
        *self = Claims {
            placing: Placing::Changing,
            start: self.start,
            unclaimed: std::mem::take(&mut self.unclaimed),
            ..Claims::default()
        };
    }

    /// Nobody wants them any more, and whoever was asked for them could be.
    pub fn were_given_up(&mut self) {
        self.start = Start::Over;
        self.unclaimed.clear();
    }

    /// What counts for these names.
    fn start_of(&self, names: &[String]) -> Start {
        match names.iter().any(|name| self.unclaimed.contains(name)) {
            true => self.start,
            false => Start::Over,
        }
    }

    /// The names that systemd-resolved was seen to ask Krtek for.
    pub fn seen(&self) -> &[String] {
        &self.seen
    }

    /// Another program has the port on which Krtek would answer.
    pub fn can_not_come(&mut self) {
        self.placing = Placing::Impossible;
        self.were_given_up();
    }

    #[cfg(test)]
    pub fn let_time_pass(&mut self) {
        let contested = self.contested.iter_mut().map(|one| &mut one.at);
        let missing = self.missing.iter_mut().map(|missing| &mut missing.at);
        for at in contested.chain(missing) {
            *at -= LONGEST_LOOKUP;
        }
        if let Start::Ending { until } = &mut self.start {
            *until -= LONGEST_ATTEMPT;
        }
    }

    /// To be called with every new look at the networks.
    pub fn observe(&mut self, listed: &SuffixMatcher, networks: &Networks, now: Instant) {
        let resolved = match &networks.dns_manager {
            DnsManager::Resolved(resolved) => Some(resolved),
            DnsManager::Unknown | DnsManager::ResolvedIsGone | DnsManager::Other => None,
        };
        self.is_paused = resolved.is_none();
        let Some(resolved) = resolved else {
            return;
        };
        let entries = entries(listed);
        self.look_at_conflicts(&entries, conflicts(listed, resolved), resolved.run, now);
        if self.placing == Placing::Changing {
            // Nobody has lost what Krtek takes back itself.
            return;
        }
        self.seen.retain(|name| entries.contains(name));
        if std::mem::take(&mut self.is_left) && !has_claims(&self.seen, resolved) {
            // As if nobody had left any.
            self.seen.clear();
            self.are_unclaimed(entries.clone());
        }
        match entries.iter().any(|name| self.unclaimed.contains(name)) {
            true => self.start = self.start.after_a_look(has_claims(&entries, resolved), now),
            false => self.were_given_up(),
        }
        if !has_claims(&self.seen, resolved) {
            self.missing = Some(Missing {
                at: now,
                back_in: None,
            });
            return;
        }
        let claimed = entries.into_iter();
        let claimed = claimed.filter(|name| has_claims(std::slice::from_ref(name), resolved));
        self.seen = claimed.collect();
        self.missing.take_if(|missing| {
            let is_another = missing.back_in.is_some() && missing.back_in != resolved.run;
            missing.back_in = resolved.run;
            is_another || now >= missing.at + LONGEST_LOOKUP
        });
    }

    fn look_at_conflicts(
        &mut self,
        entries: &[String],
        conflicts: Vec<Conflict>,
        run: Option<Run>,
        now: Instant,
    ) {
        self.contested.retain(|one| {
            let has_ended = one.run != run || now >= one.at + LONGEST_LOOKUP;
            !has_ended && entries.contains(&one.entry)
        });
        for conflict in conflicts {
            let server = conflict.server;
            let (Reason::Claim { entry, .. } | Reason::OneLabel { entry }) = conflict.reason;
            // Lookups for its other names can go on.
            self.contested
                .retain(|one| one.server != server || one.entry != entry);
            self.contested.push(Contested {
                server,
                entry,
                at: now,
                run,
            });
        }
    }

    /// When to look again, also if nothing changes.
    pub fn next_look(&self) -> Option<Instant> {
        if self.is_paused {
            return None;
        }
        let contested = self.contested.iter().map(|one| one.at);
        let missing = self.missing.iter().map(|missing| missing.at);
        let lookups = contested.chain(missing).map(|at| at + LONGEST_LOOKUP);
        let start = match self.start {
            Start::Ending { until } => Some(until),
            Start::Over | Start::Unclaimed { .. } => None,
        };
        lookups.chain(start).min()
    }

    /// Whether lookups can still be under way to a server that has no claim any more.
    fn is_contested(&self, server: SocketAddr) -> bool {
        self.contested.iter().any(|one| one.server == server)
    }

    /// What the user has to know: servers that systemd-resolved may not ask, although it would.
    pub fn blocked_servers(
        &self,
        listed: &SuffixMatcher,
        networks: &Networks,
    ) -> Vec<BlockedDnsServer> {
        let DnsManager::Resolved(resolved) = &networks.dns_manager else {
            return vec![];
        };
        let conflicts = conflicts(listed, resolved).into_iter();
        let conflicts = conflicts.filter(|conflict| conflict.is_hidden);
        let mut places = HashSet::new();
        // The first reason is enough.
        let conflicts =
            conflicts.filter(|conflict| places.insert((conflict.server, conflict.interface)));
        let mut blocked: Vec<_> = conflicts
            .map(|conflict| BlockedDnsServer {
                address: conflict.server,
                connection: connection_name(conflict.interface),
                reason: match conflict.reason {
                    Reason::Claim { domain, .. } => BlockedDnsReason::SameDomain(domain),
                    Reason::OneLabel { entry } => BlockedDnsReason::OneLabel(entry),
                },
            })
            .collect();
        for scope in resolved.scopes.iter().filter(|scope| !is_krteks(scope)) {
            for endpoint in scope
                .endpoints
                .iter()
                .filter(|one| !one.can_be_redirected())
            {
                let address = endpoint.address;
                let is_closed = self.missing.is_some() || self.is_contested(address);
                if is_closed && blocked.iter().all(|known| known.address != address) {
                    blocked.push(BlockedDnsServer {
                        address,
                        connection: connection_name(scope.interface),
                        reason: BlockedDnsReason::EarlierLookups,
                    });
                }
            }
        }
        blocked
    }

    /// An earlier process has left its claims, and what it has refused because of them. Nobody knows yet
    /// whether that is still right, but nothing else can be better.
    pub fn is_waiting(&self, networks: &Networks) -> bool {
        networks.dns_manager == DnsManager::Unknown && !self.seen.is_empty()
    }

    /// Where systemd-resolved may ask. `None`: it does not manage DNS, or no name is listed.
    ///
    /// Every listed name has to be claimed before anything is open. It is not enough that none is gone
    /// that was claimed before: then everything would be open while split DNS is turned on.
    pub fn gate(&self, listed: &SuffixMatcher, networks: &Networks) -> Option<ResolvedGate> {
        let needed = match self.placing {
            Placing::Impossible => self.seen.clone(),
            Placing::Settled | Placing::Changing => entries(listed),
        };
        let resolved = match &networks.dns_manager {
            DnsManager::Resolved(resolved) => resolved,
            // See `is_waiting`.
            DnsManager::Unknown if self.is_waiting(networks) => return None,
            DnsManager::Other if self.seen.is_empty() => return None,
            _ if needed.is_empty() && self.seen.is_empty() => return None,
            // Nobody has asked it yet, or it does not answer while it starts again. If it has gone for
            // good, this stops nobody.
            DnsManager::Unknown | DnsManager::ResolvedIsGone | DnsManager::Other => {
                return user_of_resolved().map(closed_gate);
            }
        };
        // It uses new claims at once, so nothing is open until they are known here too.
        let is_changing = self.placing == Placing::Changing && !needed.is_empty();
        let start = self.start_of(&needed);
        let is_confirmed = !networks.is_dns_outdated
            && !is_changing
            && start == Start::Over
            && self.missing.is_none()
            && has_claims(&needed, resolved);
        let run = resolved.run.filter(|_| is_confirmed);
        let closed_to: BTreeSet<_> = self.contested.iter().map(|one| one.server).collect();
        let mut plain = plain_servers(resolved);
        plain.retain(|server| !closed_to.contains(server));
        let listed_is_empty = listed.canonical_entries().is_empty();
        Some(ResolvedGate {
            user: resolved.user,
            run: run.map(|run| ControlGroup {
                number: run.number,
                level: run.level,
            }),
            refuses: self.missing.is_some(),
            resets: matches!(start, Start::Ending { .. }),
            open_to: harmless_servers(listed, resolved)
                .into_iter()
                .filter(|server| !self.is_contested(*server))
                .collect(),
            closed_to: closed_to.into_iter().collect(),
            is_split: !listed_is_empty,
            plain,
        })
    }
}

/// Nobody knows whom it would ask.
fn closed_gate(user: u32) -> ResolvedGate {
    ResolvedGate {
        user,
        run: None,
        refuses: false,
        resets: false,
        open_to: vec![],
        closed_to: vec![],
        is_split: true,
        plain: vec![],
    }
}

/// Those with a port of their own that are only asked without encryption. The same one can be there twice.
fn plain_servers(resolved: &Resolved) -> Vec<SocketAddr> {
    let all = || resolved.scopes.iter().flat_map(|scope| &scope.endpoints);
    let encrypted: BTreeSet<_> = all()
        .filter(|one| one.is_encrypted)
        .map(|one| one.address)
        .collect();
    let plain = all().filter(|one| one.is_plain_with_own_port());
    let plain: BTreeSet<_> = plain.map(|one| one.address).collect();
    plain.difference(&encrypted).copied().collect()
}

/// Those that get no listed name as long as Krtek has its claims.
fn harmless_servers(listed: &SuffixMatcher, resolved: &Resolved) -> Vec<SocketAddr> {
    let refused = conflicts(listed, resolved);
    let scopes = resolved.scopes.iter();
    let scopes = scopes.filter(|scope| !is_krteks(scope) && !scope.is_new);
    let servers = scopes.flat_map(|scope| scope.endpoints.iter().map(|one| one.address));
    let mut servers: Vec<_> = servers
        .filter(|server| refused.iter().all(|refused| refused.server != *server))
        .collect();
    servers.sort_unstable();
    servers.dedup();
    servers
}

/// Every server that would be asked for a listed name, once for each reason.
pub fn conflicts(listed: &SuffixMatcher, resolved: &Resolved) -> Vec<Conflict> {
    let one_label = entries(listed).into_iter();
    let one_label =
        one_label.filter(|entry| resolved.asks_all_for_one_label && !entry.contains('.'));
    let one_label: Vec<_> = one_label.map(|entry| Reason::OneLabel { entry }).collect();
    let scopes = resolved.scopes.iter().filter(|scope| !is_krteks(scope));
    scopes
        .flat_map(|scope| {
            let reasons = claims_to_listed(listed, scope).chain(one_label.clone());
            let of_reason = reasons.flat_map(|reason| {
                scope.endpoints.iter().map(move |endpoint| Conflict {
                    server: endpoint.address,
                    interface: scope.interface,
                    is_hidden: !endpoint.can_be_redirected(),
                    reason: reason.clone(),
                })
            });
            of_reason.collect::<Vec<_>>()
        })
        .collect()
}

/// `None` for the settings of systemd-resolved itself, and for a connection that has just gone.
fn connection_name(interface: u32) -> Option<String> {
    let name = if_indextoname(interface).ok()?.into_string().ok()?;
    // Where there is none, this is no error.
    (!name.is_empty()).then_some(name)
}

/// Names below listed ones that others have a claim to. Only they would be asked for these, and if they
/// are refused, nobody. With the same claim, Krtek is asked too.
pub fn closer_claims(listed: &SuffixMatcher, networks: &Networks) -> Vec<String> {
    let DnsManager::Resolved(resolved) = &networks.dns_manager else {
        return vec![];
    };
    let entries = entries(listed);
    let scopes = resolved.scopes.iter().filter(|scope| !is_krteks(scope));
    let domains = scopes.flat_map(|scope| &scope.domains);
    let domains = domains.map(|domain| without_dot(domain).to_ascii_lowercase());
    let mut closer: Vec<_> = domains
        .filter(|domain| !entries.contains(domain) && entry_for(listed, domain).is_some())
        .collect();
    closer.sort_unstable();
    closer.dedup();
    closer
}

/// The entry of the list that covers this domain.
fn entry_for(listed: &SuffixMatcher, domain: &str) -> Option<String> {
    let mut name = Name::from_utf8(domain).ok()?;
    name.set_fqdn(true);
    let entry = listed.matching_suffix(&name)?;
    Some(without_dot(&entry).to_owned())
}

fn claims_to_listed(listed: &SuffixMatcher, scope: &Scope) -> impl Iterator<Item = Reason> {
    scope.domains.iter().filter_map(|domain| {
        Some(Reason::Claim {
            domain: domain.clone(),
            entry: entry_for(listed, domain)?,
        })
    })
}

/// Whom systemd-resolved would ask for a name without Krtek: those with the closest claim, as far as
/// they are asked on the usual port. Nobody, if there is no claim to it.
pub fn servers_with_claim(name: &Name, resolved: &Resolved) -> Vec<IpAddr> {
    let claim = |scope: &Scope| {
        let domains = scope.domains.iter().filter_map(|domain| {
            let mut domain = Name::from_utf8(domain).ok()?;
            domain.set_fqdn(true);
            domain.zone_of(name).then(|| domain.num_labels())
        });
        domains.max()
    };
    let scopes = resolved.scopes.iter().filter(|scope| !is_krteks(scope));
    let claims: Vec<_> = scopes
        .filter_map(|scope| Some((claim(scope)?, scope)))
        .collect();
    let closest = claims.iter().map(|(labels, _)| *labels).max();
    let closest = claims.iter().filter(|(labels, _)| Some(*labels) == closest);
    let endpoints = closest.flat_map(|(_, scope)| &scope.endpoints);
    endpoints
        .filter(|endpoint| endpoint.can_be_redirected())
        .map(|endpoint| endpoint.address.ip())
        .collect()
}

/// Whether systemd-resolved still has what Krtek has told it.
pub fn is_in_place(names: &ClaimedNames, resolved: &Resolved) -> bool {
    let all = names.all.then(|| ROOT.to_owned());
    let wanted: Vec<_> = names.listed.iter().cloned().chain(all).collect();
    has_claims(&wanted, resolved)
}

fn has_claims(wanted: &[String], resolved: &Resolved) -> bool {
    if wanted.is_empty() {
        return true;
    }
    let own = resolved.scopes.iter().find(|scope| is_krteks(scope));
    let has = |scope: &Scope, name: &String| {
        let mut domains = scope.domains.iter();
        domains.any(|domain| without_dot(domain).eq_ignore_ascii_case(without_dot(name)))
    };
    own.is_some_and(|own| wanted.iter().all(|name| has(own, name)))
}

fn is_krteks(scope: &Scope) -> bool {
    let mut servers = scope.endpoints.iter();
    servers.any(|endpoint| endpoint.address.ip() == IpAddr::from(DNS_ADDRESS))
}

/// As systemd-resolved writes them.
pub fn entries(listed: &SuffixMatcher) -> Vec<String> {
    let entries = listed.canonical_entries().into_iter();
    entries.map(|name| without_dot(&name).to_owned()).collect()
}

fn without_dot(name: &str) -> &str {
    name.trim_end_matches('.')
}

#[cfg(test)]
mod tests {
    use super::*;
    use talpid_dns::Endpoint;

    const RUN: Run = Run {
        number: 77,
        level: 2,
    };

    fn listed(entries: &[&str]) -> SuffixMatcher {
        SuffixMatcher::compile(entries.iter().copied()).unwrap()
    }

    fn scope(interface: u32, domains: &[&str], servers: &[(&str, bool)]) -> Scope {
        let endpoints = servers.iter().map(|(address, is_encrypted)| Endpoint {
            address: address.parse().unwrap(),
            is_encrypted: *is_encrypted,
        });
        Scope {
            interface,
            domains: domains.iter().map(|domain| (*domain).to_owned()).collect(),
            endpoints: endpoints.collect(),
            is_new: false,
        }
    }

    fn resolved(own: &[&str], others: Vec<Scope>) -> Resolved {
        let mut scopes = vec![scope(9, own, &[("127.0.10.53:53", false)])];
        scopes.extend(others);
        Resolved {
            user: 990,
            run: Some(RUN),
            scopes,
            asks_all_for_one_label: false,
        }
    }

    /// With all names in place that systemd-resolved has.
    fn gate_of(listed: &SuffixMatcher, networks: &Networks) -> Option<ResolvedGate> {
        let mut claims = Claims::default();
        claims.observe(listed, networks, Instant::now());
        claims.gate(listed, networks)
    }

    fn managed_by(dns_manager: DnsManager) -> Networks {
        Networks {
            dns_manager,
            ..Networks::default()
        }
    }

    #[test]
    fn nothing_is_open_between_a_change_and_the_reading_of_it() {
        let others = vec![scope(4, &[], &[("192.0.2.1:853", true)])];
        let manager = DnsManager::Resolved(resolved(&["home.test"], others));
        let mut networks = managed_by(manager);
        let list = listed(&["home.test"]);
        let claims = Claims::left(&list);
        for is_outdated in [false, true, false] {
            networks.is_dns_outdated = is_outdated;
            let gate = claims.gate(&list, &networks).unwrap();
            assert_eq!(gate.run.is_none(), is_outdated);
            assert!(!gate.refuses, "it is only late");
        }
    }

    #[test]
    fn a_new_server_is_not_asked_before_its_names_are_known() {
        let mut new = scope(3, &[], &[("192.0.2.2:853", true)]);
        new.is_new = true;
        let others = vec![scope(4, &[], &[("192.0.2.1:853", true)]), new];
        let manager = DnsManager::Resolved(resolved(&["home.test"], others));
        let gate = gate_of(&listed(&["home.test"]), &managed_by(manager)).unwrap();
        assert_eq!(open_to(&gate), ["192.0.2.1:853"]);
    }

    fn open_to(gate: &ResolvedGate) -> Vec<String> {
        gate.open_to.iter().map(SocketAddr::to_string).collect()
    }

    #[test]
    fn a_server_with_the_same_or_a_closer_claim_is_refused() {
        let list = listed(&["home.test", "nas"]);
        for (claims, expected) in [
            (&["."][..], None),
            (&["test", "other.test"], None),
            (&[".", "home.test"], Some(("home.test", "home.test"))),
            (&["Lab.Home.Test."], Some(("Lab.Home.Test.", "home.test"))),
            (&["box.nas"], Some(("box.nas", "nas"))),
            (&["myhome.test"], None),
        ] {
            let others = vec![
                scope(
                    3,
                    claims,
                    &[("192.0.2.1:853", true), ("192.0.2.1:53", false)],
                ),
                scope(4, &[], &[("192.0.2.2:5353", false)]),
            ];
            let state = resolved(&["home.test", "nas"], others);
            let found = conflicts(&list, &state);
            let expected = expected.map(|(domain, entry)| Reason::Claim {
                domain: domain.to_owned(),
                entry: entry.to_owned(),
            });
            assert_eq!(found.first().map(|one| one.reason.clone()), expected);
            let hidden: Vec<_> = found.iter().map(|one| one.is_hidden).collect();
            let gate = gate_of(&list, &managed_by(DnsManager::Resolved(state))).unwrap();
            if expected.is_none() {
                assert!(found.is_empty());
                assert_eq!(open_to(&gate).len(), 3, "{claims:?}");
            } else {
                assert_eq!(hidden, [true, false]);
                assert_eq!(open_to(&gate), ["192.0.2.2:5353"], "{claims:?}");
            }
        }
    }

    #[test]
    fn krtek_also_claims_what_others_have_below_a_listed_name() {
        let others = vec![
            scope(3, &["Lab.home.test", "corp.test"], &[]),
            scope(
                4,
                &["home.test", ".", "a.lab.home.test", "lab.home.test."],
                &[],
            ),
        ];
        let networks = managed_by(DnsManager::Resolved(resolved(&["b.home.test"], others)));
        let list = listed(&["home.test"]);
        assert_eq!(
            closer_claims(&list, &networks),
            ["a.lab.home.test", "lab.home.test"]
        );
        assert!(closer_claims(&list, &managed_by(DnsManager::Other)).is_empty());
    }

    /// Many routers hand out such an address.
    #[test]
    fn a_server_that_is_bound_to_a_link_is_asked_directly_unless_it_has_a_claim() {
        for (claims, expected) in [(&[][..], &["[fe80::1]:53"][..]), (&["home.test"], &[])] {
            let others = vec![scope(3, claims, &[("[fe80::1]:53", false)])];
            let state = resolved(&["home.test"], others);
            let list = listed(&["home.test"]);
            assert_eq!(conflicts(&list, &state).len(), claims.len());
            let networks = managed_by(DnsManager::Resolved(state));
            assert_eq!(open_to(&gate_of(&list, &networks).unwrap()), expected);
            let blocked = Claims::left(&list).blocked_servers(&list, &networks);
            assert_eq!(blocked.len(), claims.len());
        }
    }

    /// A lookup for the first name goes on after the claim has moved to another one.
    #[test]
    fn a_server_stays_closed_for_each_name_that_it_had_a_claim_to() {
        let start = Instant::now();
        let with = |claims: &[&str]| {
            let others = vec![scope(3, claims, &[("192.0.2.1:853", true)])];
            managed_by(DnsManager::Resolved(resolved(
                &["a.test", "b.test"],
                others,
            )))
        };
        let (both, one) = (listed(&["a.test", "b.test"]), listed(&["b.test"]));
        for (first, second) in [
            (&["b.test"][..], &["a.test"][..]),
            (&["a.test", "b.test"], &[]),
        ] {
            let mut claims = Claims::default();
            claims.observe(&both, &with(first), start);
            claims.observe(&both, &with(second), start + Duration::from_secs(5));
            // No longer listed: the name that it had a claim to last.
            let later = start + Duration::from_secs(10);
            claims.observe(&one, &with(&[]), later);
            let gate = claims.gate(&one, &with(&[])).unwrap();
            assert!(open_to(&gate).is_empty());
            assert_eq!(gate.closed_to.len(), 1);
            claims.observe(&one, &with(&[]), start + LONGEST_LOOKUP);
            let gate = claims.gate(&one, &with(&[])).unwrap();
            assert_eq!(open_to(&gate), ["192.0.2.1:853"]);
        }
    }

    #[test]
    fn a_server_with_claims_to_two_names_is_reported_once() {
        let others = vec![scope(3, &["a.test", "b.test"], &[("192.0.2.1:853", true)])];
        let state = resolved(&["a.test", "b.test"], others);
        let list = listed(&["a.test", "b.test"]);
        assert_eq!(conflicts(&list, &state).len(), 2);
        let networks = managed_by(DnsManager::Resolved(state));
        let blocked = Claims::left(&list).blocked_servers(&list, &networks);
        assert_eq!(blocked.len(), 1);
    }

    /// Or the one who waits for the time would be woken again and again.
    #[test]
    fn there_is_no_time_to_look_again_while_the_claims_are_unknown() {
        let list = listed(&["home.test"]);
        let others = vec![scope(3, &["home.test"], &[("192.0.2.1:853", true)])];
        let known = managed_by(DnsManager::Resolved(resolved(&["home.test"], others)));
        let start = Instant::now();
        let mut claims = Claims::default();
        claims.observe(&list, &known, start);
        assert_eq!(claims.next_look(), Some(start + LONGEST_LOOKUP));
        for manager in [
            DnsManager::Other,
            DnsManager::ResolvedIsGone,
            DnsManager::Unknown,
        ] {
            claims.observe(&list, &managed_by(manager), start + 2 * LONGEST_LOOKUP);
            assert_eq!(claims.next_look(), None);
            assert!(claims.is_contested("192.0.2.1:853".parse().unwrap()));
        }
        claims.observe(&list, &known, start + 3 * LONGEST_LOOKUP);
        assert_eq!(claims.next_look(), Some(start + 4 * LONGEST_LOOKUP));
    }

    /// It may have the server from two places.
    #[test]
    fn a_server_that_is_refused_for_one_claim_is_not_open_for_another() {
        let servers = [("192.0.2.1:853", true)];
        let others = vec![
            scope(0, &["."], &servers),
            scope(3, &["home.test"], &servers),
        ];
        let manager = DnsManager::Resolved(resolved(&["home.test"], others));
        let gate = gate_of(&listed(&["home.test"]), &managed_by(manager)).unwrap();
        assert!(gate.open_to.is_empty() && gate.run.is_some());
    }

    #[test]
    fn a_name_with_one_label_that_is_asked_everywhere_refuses_every_server() {
        let others = || vec![scope(3, &[], &[("192.0.2.1:853", true)])];
        for (entries, asks_all, expected) in [
            (&["home.test"][..], true, None),
            (&["home.test", "nas"], false, None),
            (&["home.test", "nas"], true, Some("nas")),
        ] {
            let mut state = resolved(entries, others());
            state.asks_all_for_one_label = asks_all;
            let list = listed(entries);
            let expected = expected.map(|entry| Reason::OneLabel {
                entry: entry.to_owned(),
            });
            let found = conflicts(&list, &state);
            assert_eq!(found.first().map(|one| one.reason.clone()), expected);
            let gate = gate_of(&list, &managed_by(DnsManager::Resolved(state))).unwrap();
            assert_eq!(gate.open_to.is_empty(), expected.is_some());
        }
    }

    fn is_open(claims: &Claims, list: &SuffixMatcher, networks: &Networks) -> [bool; 2] {
        let gate = claims.gate(list, networks).unwrap();
        [gate.run.is_some(), gate.refuses]
    }

    const OPEN: [bool; 2] = [true, false];
    const REFUSED: [bool; 2] = [false, true];
    /// For a moment, so the sender does not hear of it.
    const HELD: [bool; 2] = [false, false];

    /// When it is turned on or a name comes to the list, nothing has to wait for lookups from before. But
    /// nothing is open until systemd-resolved has every name.
    #[test]
    fn a_name_counts_from_when_it_was_claimed() {
        let list = listed(&["home.test", "nas"]);
        let with = |own: &[&str]| managed_by(DnsManager::Resolved(resolved(own, vec![])));
        let (mut claims, now) = (Claims::default(), Instant::now());
        for (own, expected) in [
            (&[][..], HELD),
            (&["home.test."], HELD),
            (&["home.test", "nas"], OPEN),
            (&["nas", ".", "HOME.test"], OPEN),
        ] {
            claims.observe(&list, &with(own), now);
            assert_eq!(is_open(&claims, &list, &with(own)), expected, "{own:?}");
        }
        claims.observe(&list, &with(&["home.test"]), now);
        assert_eq!(is_open(&claims, &list, &with(&["home.test"])), REFUSED);
        // It is not listed any more.
        let list = listed(&["home.test"]);
        let mut claims = Claims::left(&listed(&["home.test", "nas"]));
        claims.observe(&list, &with(&["home.test"]), now);
        assert_eq!(is_open(&claims, &list, &with(&["home.test"])), OPEN);
    }

    #[test]
    fn the_forwarder_looks_into_every_server_that_is_never_asked_with_encryption() {
        let others = vec![
            scope(
                0,
                &["."],
                &[("192.0.2.1:5353", false), ("192.0.2.2:53", false)],
            ),
            // Where that is possible.
            scope(
                3,
                &[],
                &[("192.0.2.3:5300", true), ("192.0.2.3:5300", false)],
            ),
            scope(
                4,
                &["home.test"],
                &[("192.0.2.4:5353", false), ("[fe80::1]:5353", false)],
            ),
        ];
        let networks = managed_by(DnsManager::Resolved(resolved(&["home.test"], others)));
        let gate = gate_of(&listed(&["home.test"]), &networks).unwrap();
        let plain: Vec<_> = gate.plain.iter().map(SocketAddr::to_string).collect();
        // The last one has a claim, and is refused.
        assert_eq!(plain, ["192.0.2.1:5353"]);
        assert!(gate.is_split);
        assert!(!gate_of(&listed(&[]), &networks).unwrap().is_split);
    }

    /// Without names, what was looked up before is only held back: refusing it keeps systemd-resolved so
    /// busy that it may not take them. With them it has to end, or it would go on where it began.
    #[test]
    fn a_process_that_starts_opens_once_its_names_are_claimed_and_older_lookups_over() {
        let list = listed(&["home.test"]);
        let with = |own: &[&str]| managed_by(DnsManager::Resolved(resolved(own, vec![])));
        let started = Instant::now();
        let after = |ms| started + Duration::from_millis(ms);
        let mut claims = Claims::at_start(&list);
        claims.start = Start::Unclaimed { since: started };
        let resets = |gate: Option<ResolvedGate>| gate.map(|gate| [gate.refuses, gate.resets]);
        for manager in [DnsManager::Unknown, DnsManager::ResolvedIsGone] {
            let gate = claims.gate(&list, &managed_by(manager));
            assert_eq!(resets(gate), user_of_resolved().map(|_| [false, false]));
        }
        for (own, ms, expected, ends) in [
            (&[][..], 0, HELD, false),
            (&["other.test"], 500, HELD, false),
            (&["home.test"], 800, HELD, true),
            (&["home.test"], 2_799, HELD, true),
            (&["home.test"], 2_800, OPEN, false),
        ] {
            claims.observe(&list, &with(own), after(ms));
            assert_eq!(is_open(&claims, &list, &with(own)), expected, "{ms}");
            let gate = claims.gate(&list, &with(own));
            assert_eq!(resets(gate), Some([false, ends]), "{ms}");
            assert_eq!(claims.next_look(), ends.then(|| after(2_800)), "{ms}");
        }
        let mut claims = Claims::at_start(&listed(&[]));
        claims.observe(&list, &with(&[]), Instant::now());
        assert_eq!(is_open(&claims, &list, &with(&[])), HELD, "it is turned on");
    }

    /// systemd-resolved may have read a question in between that was asked before that.
    #[test]
    fn what_began_while_the_names_were_taken_back_ends_before_a_server_opens() {
        let list = listed(&["home.test"]);
        let with = |own: &[&str]| managed_by(DnsManager::Resolved(resolved(own, vec![])));
        let (claimed, none) = (with(&["home.test"]), with(&[]));
        for (taken_back, is_given_up, expected) in [
            (&["home.test"][..], false, HELD),
            (&["home.test"], true, OPEN),
            (&["lab.test"], false, OPEN),
        ] {
            let mut claims = Claims::default();
            claims.observe(&list, &claimed, Instant::now());
            // Also each time after that, and while the time before is not over.
            for waits in [true, false, true] {
                claims.are_unclaimed(taken_back.iter().map(|one| (*one).to_owned()).collect());
                claims.placing = Placing::Changing;
                claims.were_taken_back();
                if is_given_up {
                    claims.were_given_up();
                }
                claims.observe(&list, &none, Instant::now());
                assert_eq!(is_open(&claims, &list, &none), HELD);
                claims.placing = Placing::Settled;
                claims.observe(&list, &claimed, Instant::now());
                assert_eq!(is_open(&claims, &list, &claimed), expected);
                let resets = claims.gate(&list, &claimed).unwrap().resets;
                assert_eq!(resets, expected == HELD, "older connections end");
                if waits {
                    if let Some(next_look) = claims.next_look() {
                        claims.observe(&list, &claimed, next_look);
                    }
                    assert_eq!(is_open(&claims, &list, &claimed), OPEN);
                }
            }
        }
    }

    /// However long it took, systemd-resolved begins another connection after a while.
    #[test]
    fn older_lookups_end_in_time() {
        let now = Instant::now();
        let later = now + Duration::from_secs(600);
        let start = Start::Unclaimed { since: now };
        let until = later + LONGEST_ATTEMPT;
        assert_eq!(start.after_a_look(true, later), Start::Ending { until });
        assert_eq!(start.after_a_look(false, later), start);
        assert_eq!(Start::Over.after_a_look(false, later), Start::Over);
    }

    /// It had left the names to systemd-resolved, or somebody has taken them away since. Nobody can tell.
    #[test]
    fn what_an_earlier_process_has_not_claimed_was_not_lost() {
        let list = listed(&["home.test"]);
        let with = |own: &[&str]| managed_by(DnsManager::Resolved(resolved(own, vec![])));
        let (claimed, none) = (with(&["home.test"]), with(&[]));
        let now = Instant::now();
        for last in [&list, &listed(&[])] {
            let mut claims = Claims::left(&list);
            claims.observe(&list, &none, now);
            assert_eq!(is_open(&claims, &list, &none), HELD);
            // It claims them, or leaves them where they are.
            let networks = match last.canonical_entries().is_empty() {
                true => &none,
                false => &claimed,
            };
            claims.observe(last, networks, now);
            claims.observe(last, networks, now + NEXT_ATTEMPT);
            assert_eq!(is_open(&claims, last, networks), OPEN);
        }
        let mut claims = Claims::left(&list);
        claims.observe(&list, &claimed, now);
        claims.observe(&list, &none, now);
        claims.observe(&list, &claimed, now);
        assert_eq!(is_open(&claims, &list, &claimed), REFUSED, "it was lost");
    }

    /// Krtek knows that first. Somebody can have read them right before.
    #[test]
    fn claims_that_krtek_is_changing_do_not_count() {
        let list = listed(&["home.test"]);
        let with = |own: &[&str]| managed_by(DnsManager::Resolved(resolved(own, vec![])));
        let (claimed, none) = (with(&["home.test"]), with(&[]));
        let now = Instant::now();
        let mut claims = Claims::default();
        claims.observe(&list, &claimed, now);
        assert_eq!(is_open(&claims, &list, &claimed), OPEN);
        claims.placing = Placing::Changing;
        for networks in [&claimed, &none, &claimed] {
            claims.observe(&list, networks, now);
            assert_eq!(is_open(&claims, &list, networks), HELD);
        }
        let nothing = listed(&[]);
        assert_eq!(is_open(&claims, &nothing, &none), OPEN, "it is off");
        // Nobody has lost them, so nothing has to wait.
        claims.placing = Placing::Settled;
        claims.observe(&list, &claimed, now);
        assert_eq!(is_open(&claims, &list, &claimed), OPEN);
    }

    /// Its other names would never be found again.
    #[test]
    fn nothing_waits_for_claims_that_can_not_come() {
        let list = listed(&["home.test"]);
        let networks = managed_by(DnsManager::Resolved(resolved(&[], vec![])));
        for (mut claims, before) in [(Claims::default(), HELD), (Claims::at_start(&list), HELD)] {
            claims.observe(&list, &networks, Instant::now());
            assert_eq!(is_open(&claims, &list, &networks), before);
            claims.can_not_come();
            claims.observe(&list, &networks, Instant::now());
            assert_eq!(is_open(&claims, &list, &networks), OPEN);
        }
    }

    /// Or a lookup from before would go on where it began.
    #[test]
    fn after_a_claim_was_lost_nothing_is_open_for_a_moment() {
        let list = listed(&["home.test"]);
        let with = |own: &[&str]| managed_by(DnsManager::Resolved(resolved(own, vec![])));
        let (claimed, start) = (&["home.test"][..], Instant::now());
        let mut claims = Claims::left(&list);
        for (own, seconds, expected) in [
            (claimed, 0, OPEN),
            (&[], 1, REFUSED),
            (&[], 5, REFUSED),
            (claimed, 6, REFUSED),
            (claimed, 129, REFUSED),
            (claimed, 130, OPEN),
        ] {
            let networks = with(own);
            claims.observe(&list, &networks, start + Duration::from_secs(seconds));
            assert_eq!(is_open(&claims, &list, &networks), expected, "{seconds}");
            assert_eq!(claims.next_look().is_some(), expected == REFUSED);
        }
    }

    /// systemd-resolved goes on asking it for what was looked up while it had the claim.
    #[test]
    fn a_server_stays_closed_for_a_moment_after_its_claim_has_ended() {
        let list = listed(&["home.test"]);
        let with = |claims: &[&str], run| {
            let others = vec![scope(3, claims, &[("192.0.2.1:853", true)])];
            let mut state = resolved(&["home.test"], others);
            state.run = Some(Run {
                number: run,
                level: 2,
            });
            managed_by(DnsManager::Resolved(state))
        };
        let start = Instant::now();
        for (last_run, last_second, expected) in [(1, 126, false), (1, 127, true), (2, 3, true)] {
            let mut claims = Claims::left(&list);
            for (domains, run, second, is_open) in [
                (&["corp.test"][..], 1, 0, true),
                (&["home.test"], 1, 1, false),
                (&["home.test"], 1, 2, false),
                (&["corp.test"], 1, 3, false),
                (&["corp.test"], last_run, last_second, expected),
            ] {
                let networks = with(domains, run);
                claims.observe(&list, &networks, start + Duration::from_secs(second));
                let gate = claims.gate(&list, &networks).unwrap();
                assert_eq!(!gate.open_to.is_empty(), is_open, "{run}, {second}");
                assert_eq!(claims.next_look().is_none(), is_open);
                let blocked = claims.blocked_servers(&list, &networks);
                assert_eq!(blocked.is_empty(), is_open);
            }
        }
        // The name is not on the list any more.
        let mut claims = Claims::left(&list);
        claims.observe(&list, &with(&["home.test"], 1), start);
        let list = listed(&["other.test"]);
        claims.observe(&list, &with(&["home.test"], 1), start);
        assert!(claims.contested.is_empty());
    }

    #[test]
    fn the_run_after_the_one_that_got_the_claims_back_has_no_lookup_from_before() {
        let list = listed(&["home.test"]);
        let with = |own: &[&str], number| {
            let mut state = resolved(own, vec![]);
            state.run = Some(Run { number, level: 2 });
            managed_by(DnsManager::Resolved(state))
        };
        let (mut claims, now) = (Claims::left(&list), Instant::now());
        for (own, run, expected) in [
            (&["home.test"][..], 1, OPEN),
            (&["home.test"], 2, OPEN),
            (&[], 3, REFUSED),
            (&["home.test"], 3, REFUSED),
            (&["home.test"], 3, REFUSED),
            (&["home.test"], 4, OPEN),
            // It may have got them after its start.
            (&[], 4, REFUSED),
            (&["home.test"], 5, REFUSED),
            (&["home.test"], 6, OPEN),
        ] {
            let networks = with(own, run);
            claims.observe(&list, &networks, now);
            assert_eq!(is_open(&claims, &list, &networks), expected, "{run}");
        }
    }

    #[test]
    fn a_server_from_the_settings_has_no_connection() {
        assert_eq!(connection_name(0), None);
        assert_eq!(connection_name(1).as_deref(), Some("lo"));
        assert_eq!(connection_name(u32::MAX), None);
    }

    #[test]
    fn the_user_hears_of_every_server_that_is_blocked_and_why() {
        let list = listed(&["home.test"]);
        let servers = [("192.0.2.1:853", true), ("192.0.2.1:53", false)];
        let others = || {
            vec![
                scope(0, &["lab.home.test"], &servers),
                scope(
                    0,
                    &["."],
                    &[("192.0.2.2:5353", false), ("192.0.2.3:53", false)],
                ),
            ]
        };
        let networks = |own: &[&str]| managed_by(DnsManager::Resolved(resolved(own, others())));
        let blocked = |claims: &Claims, networks: &Networks| -> Vec<_> {
            let blocked = claims.blocked_servers(&list, networks).into_iter();
            blocked
                .map(|one| (one.address.to_string(), one.reason))
                .collect()
        };
        let mut claims = Claims::left(&list);
        let same = BlockedDnsReason::SameDomain("lab.home.test".to_owned());
        let same = || ("192.0.2.1:853".to_owned(), same.clone());
        assert!(blocked(&claims, &networks(&["home.test"])) == [same()]);
        for own in [&["home.test"][..], &[]] {
            claims.observe(&list, &networks(own), Instant::now());
        }
        let lost = (
            "192.0.2.2:5353".to_owned(),
            BlockedDnsReason::EarlierLookups,
        );
        assert!(blocked(&claims, &networks(&["home.test"])) == [same(), lost]);
        assert!(blocked(&claims, &managed_by(DnsManager::Other)).is_empty());
    }

    /// Somebody else may have the names instead, or systemd-resolved another run.
    #[test]
    fn only_krteks_own_claims_count_and_only_for_their_run() {
        let list = listed(&["home.test"]);
        let mut state = resolved(&[], vec![scope(3, &["home.test"], &[])]);
        let of = |state: &Resolved| managed_by(DnsManager::Resolved(state.clone()));
        let claims = Claims::left(&list);
        assert_eq!(claims.gate(&list, &of(&state)).unwrap().run, None);
        state.scopes.remove(0);
        assert_eq!(claims.gate(&list, &of(&state)).unwrap().run, None);
        let mut state = resolved(&["home.test"], vec![]);
        let confirmed = ControlGroup {
            number: RUN.number,
            level: RUN.level,
        };
        assert_eq!(
            claims.gate(&list, &of(&state)).unwrap().run,
            Some(confirmed)
        );
        state.run = None;
        assert_eq!(claims.gate(&list, &of(&state)).unwrap().run, None);
    }

    /// Such as that of the WireGuard server, which can't be asked at home.
    #[test]
    fn a_listed_name_can_be_looked_up_as_without_krtek() {
        let others = vec![
            scope(3, &["."], &[("192.0.2.1:53", false)]),
            scope(4, &["example"], &[("192.0.2.2:53", false)]),
            scope(
                5,
                &["corp.example"],
                &[("192.0.2.3:853", true), ("192.0.2.3:53", false)],
            ),
            scope(6, &[], &[("192.0.2.4:53", false)]),
        ];
        let state = resolved(&["corp.example"], others);
        for (name, server) in [
            ("vpn.corp.example.", "192.0.2.3"),
            ("www.example.", "192.0.2.2"),
            ("www.test.", "192.0.2.1"),
        ] {
            let servers = servers_with_claim(&name.parse().unwrap(), &state);
            assert_eq!(servers, [server.parse::<IpAddr>().unwrap()], "{name}");
        }
        let nobody = resolved(&["corp.example"], vec![]);
        assert!(servers_with_claim(&"vpn.corp.example.".parse().unwrap(), &nobody).is_empty());
    }

    #[test]
    fn it_notices_what_was_forgotten() {
        let names = |all| ClaimedNames {
            listed: vec!["home.test".to_owned()],
            all,
        };
        assert!(is_in_place(
            &names(false),
            &resolved(&["home.test"], vec![])
        ));
        assert!(!is_in_place(
            &names(true),
            &resolved(&["home.test"], vec![])
        ));
        assert!(is_in_place(
            &names(true),
            &resolved(&["home.test", "."], vec![])
        ));
        assert!(!is_in_place(&names(false), &resolved(&[], vec![])));
    }

    #[test]
    fn nothing_is_open_before_anybody_has_answered() {
        let list = listed(&["home.test"]);
        assert_eq!(gate_of(&list, &managed_by(DnsManager::Other)), None);
        // Where there is no systemd-resolved, there is nobody to stop.
        let closed = user_of_resolved().map(closed_gate);
        for manager in [DnsManager::Unknown, DnsManager::ResolvedIsGone] {
            let networks = managed_by(manager);
            assert_eq!(gate_of(&list, &networks), closed, "{networks:?}");
            assert_eq!(gate_of(&listed(&[]), &networks), None, "nothing is listed");
        }
        // The names were left by a process that was killed.
        let left = Claims::left(&list);
        assert_eq!(left.gate(&list, &managed_by(DnsManager::Other)), closed);
        let unknown = managed_by(DnsManager::Unknown);
        assert!(left.is_waiting(&unknown) && !Claims::default().is_waiting(&unknown));
        assert!(!left.is_waiting(&managed_by(DnsManager::Other)));
    }
}
