//! What the firewall lets pass, and the rules that follow from it. Nothing here talks to
//! the kernel, so the tests can send packets through the rules.

use crate::{
    AppGroup, Carrier, CarrierOpening, Confirmed, ControlGroup, DnsRedirect, ExcludedApps,
    InterfaceIndex, LocalOpening, LocalPath, MullvadState, Openings, Outlet, Path, ResolvedGate,
    SystemPlan, Tunnel,
    names::{
        DIRECT_CARRIER_MARK, DNS_ADDRESS, DNS_DIRECT_MARK, DNS_LISTED_MARK, DNS_MARKS,
        DNS_REDIRECT_ADDRESS4, DNS_REDIRECT_ADDRESS6, DNS_REDIRECTED_MARK,
        EXCLUDED_CONNECTION_MARK, EXCLUDED_MARK, LOCAL_MARK_BIT, NESTED_CARRIER_MARK,
        TUNNEL_INTERFACE,
    },
    plan::{local_openings, overlap},
};
use ipnetwork::{IpNetwork, Ipv4Network, Ipv6Network};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

const DNS: u16 = 53;

/// Every private range and everything into the tunnel's interface is blocked, except for what
/// `tunnel` and `local` permit.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Permissions {
    private: Vec<IpNetwork>,
    /// Also without a tunnel: its interface may still be there, or already.
    interfaces: Vec<String>,
    tunnel: Option<TunnelPermission>,
    local: Vec<LocalPermission>,
    /// DNS servers in the network that is home, only for questions for listed names. Those of `dns`
    /// are here, because they end with their connection.
    home_servers: Vec<LocalPermission>,
    /// Mullvad's interface, while it is connected. A tunnel that goes through Mullvad looks up
    /// its server's name there, with its own mark, before it can be part of a plan.
    lookups_into: Option<String>,
    dns: Option<DnsRedirect>,
    /// Nothing of this is for them.
    excluded_apps: Option<ExcludedApps>,
    /// Of the tunnel, and of one that is going. Excluded apps send nothing from there.
    tunnel_addresses: Vec<IpAddr>,
}

/// Packets to `range` may enter the network of this one connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct LocalPermission {
    range: IpNetwork,
    connection: Confirmed,
}

/// Packets from `sources` to `destinations` may enter `interface`. No others may.
#[derive(Debug, Clone, PartialEq, Eq)]
struct TunnelPermission {
    interface: String,
    sources: Vec<IpAddr>,
    destinations: Vec<IpNetwork>,
    carrier: Option<CarrierPermission>,
}

/// The tunnel's outer packets, known by their mark, may go to the server.
#[derive(Debug, Clone, PartialEq, Eq)]
struct CarrierPermission {
    endpoint: SocketAddr,
    mark: u32,
    /// Only into this interface. `None`: anywhere but into the tunnel itself.
    only_into: Option<String>,
}

impl Permissions {
    pub fn of(plan: &SystemPlan) -> Self {
        if plan.is_off() {
            return Permissions::default();
        }
        let interface = plan.tunnel.as_ref().map(|tunnel| tunnel.interface.as_str());
        let permission = |(range, local): (IpNetwork, LocalPath)| LocalPermission {
            range,
            connection: local.connection,
        };
        Permissions {
            private: plan.paths.iter().map(|(range, _)| *range).collect(),
            interfaces: vec![interface.unwrap_or(TUNNEL_INTERFACE).to_owned()],
            tunnel: plan
                .tunnel
                .as_ref()
                .map(|tunnel| TunnelPermission::of(tunnel, plan)),
            local: plan.local_paths().map(permission).collect(),
            home_servers: plan.home_servers().map(permission).collect(),
            lookups_into: match &plan.mullvad {
                MullvadState::Connected { interface } => Some(interface.clone()),
                MullvadState::Off | MullvadState::Blocked => None,
            },
            dns: plan.dns.clone().map(|dns| DnsRedirect {
                home_servers: vec![],
                ..dns
            }),
            excluded_apps: plan.excluded_apps,
            tunnel_addresses: plan
                .tunnel
                .iter()
                .flat_map(|tunnel| tunnel.addresses.iter().copied())
                .collect(),
        }
    }

    /// These ranges are blocked, and nothing is permitted.
    pub fn block(ranges: &[IpNetwork]) -> Self {
        Permissions {
            private: ranges.to_vec(),
            interfaces: vec![TUNNEL_INTERFACE.to_owned()],
            tunnel: None,
            local: vec![],
            home_servers: vec![],
            lookups_into: None,
            dns: None,
            excluded_apps: None,
            tunnel_addresses: vec![],
        }
    }

    /// The way from here to `next` that opens nothing: what either blocks is blocked, and
    /// only what both permit is permitted.
    pub fn restricted_to(&self, next: &Permissions) -> Self {
        let tunnel = match (&self.tunnel, &next.tunnel) {
            (Some(now), Some(next)) => now.common(next),
            _ => None,
        };
        Permissions {
            private: either(&self.private, &next.private),
            interfaces: either(&self.interfaces, &next.interfaces),
            tunnel,
            local: common_local(&self.local, &next.local),
            home_servers: common_local(&self.home_servers, &next.home_servers),
            lookups_into: common_value(&self.lookups_into, &next.lookups_into),
            dns: restricted_dns(&self.dns, &next.dns),
            excluded_apps: excluded_by_both(self.excluded_apps, next.excluded_apps),
            tunnel_addresses: either(&self.tunnel_addresses, &next.tunnel_addresses),
        }
    }

    /// What Mullvad's own table has to let through for these permissions.
    pub fn openings(&self) -> Openings {
        let carrier = self.tunnel.as_ref().and_then(|tunnel| {
            let carrier = tunnel.carrier.as_ref();
            carrier.filter(|carrier| carrier.only_into.is_none())
        });
        let opening = |local: &LocalPermission| LocalOpening {
            interface: local.connection.interface.0,
            range: local.range,
        };
        let ranges = self.local.iter().map(opening).collect();
        let servers = self.home_servers.iter().map(opening).collect();
        Openings {
            tunnel_interface: self.tunnel.as_ref().map(|tunnel| tunnel.interface.clone()),
            carrier: carrier.map(|carrier| CarrierOpening {
                endpoint: carrier.endpoint,
                fwmark: carrier.mark,
            }),
            local: local_openings(ranges, servers),
        }
    }

    /// The connections that something is open for.
    pub fn connections(&self) -> Vec<Confirmed> {
        let mut connections = vec![];
        for local in self.all_local() {
            if !connections.contains(&local.connection) {
                connections.push(local.connection);
            }
        }
        connections
    }

    fn all_local(&self) -> impl Iterator<Item = &LocalPermission> {
        self.local.iter().chain(&self.home_servers)
    }

    /// The local ranges and servers, each with the connection it is open for.
    pub fn local_ranges(&self) -> Vec<(Confirmed, IpNetwork)> {
        let local = self.all_local();
        local.map(|local| (local.connection, local.range)).collect()
    }

    /// The same without the local ranges and servers of other connections.
    pub fn only_with(mut self, is_wanted: impl Fn(&Confirmed) -> bool) -> Self {
        for local in [&mut self.local, &mut self.home_servers] {
            local.retain(|local| is_wanted(&local.connection));
        }
        self
    }

    /// The complete content of the table, in order.
    pub fn rules(&self) -> Vec<Rule> {
        let mut rules = vec![];
        for chain in [Chain::Output, Chain::Leaving] {
            rules.push(Rule::accept(chain, [Match::Into("lo".to_owned())]));
            rules.extend(self.forwarder_rules(chain));
            rules.extend(self.listed_rules(chain));
            rules.extend(self.carrier_rule(chain));
            rules.push(Rule::block(chain, [Match::Mark(DIRECT_CARRIER_MARK)]));
            rules.extend(self.excluded_rules(chain));
            if chain == Chain::Output {
                rules.extend(self.older_dns_connections());
            }
            rules.extend(self.tunnel_rules(chain));
            rules.extend(self.range_rules(chain));
            rules.extend(self.lookup_rules(chain));
            rules.push(Rule::block(chain, [Match::Mark(NESTED_CARRIER_MARK)]));
        }
        rules.extend(self.tunnel_rules(Chain::Forward));
        rules.extend(self.range_rules(Chain::Forward));
        rules.extend(self.network_rules());
        rules.extend(self.reply_rule());
        rules.extend(self.arriving_dns_rules());
        rules.extend(self.excluding_rules());
        rules
    }

    /// Over TCP, the kernel does not redirect what an app has opened before. systemd-resolved sends its
    /// next questions there until it hears that the connection is over. A packet of it may seem to be on
    /// its way into the tunnel or a closed range by now.
    fn older_dns_connections(&self) -> Vec<Rule> {
        let servers = self.dns.iter().flat_map(|dns| &dns.advertised);
        let to_server = servers.map(|server| Rule {
            chain: Chain::Output,
            matches: vec![
                Match::Mark(0),
                Match::To((*server).into()),
                Match::ToPort(Protocol::Tcp, DNS),
            ],
            action: Action::Reset,
        });
        to_server.collect()
    }

    /// What refuses questions that were not redirected, in order. It outlives this process. `None`: what
    /// an earlier process has left stays.
    pub fn dns_rules(&self) -> Option<Vec<Rule>> {
        let chains = [Chain::Output, Chain::Forward, Chain::Leaving];
        let is_left = self.dns.as_ref().is_some_and(|dns| dns.is_left);
        (!is_left).then(|| self.rules_for_dns(&chains))
    }

    /// What sends questions to the forwarder, in order. It ends together with that.
    pub fn redirect_rules(&self) -> Vec<Rule> {
        let is_answered = |dns: &DnsRedirect| dns.is_answered && !dns.is_left;
        if !self.dns.as_ref().is_some_and(is_answered) {
            return vec![];
        }
        let chains = [
            Chain::OwnQueries,
            Chain::ForwardedQueries,
            Chain::NotRedirected,
        ];
        let mut rules = self.rules_for_dns(&chains);
        rules.extend(answer_rules());
        rules
    }

    fn rules_for_dns(&self, chains: &[Chain]) -> Vec<Rule> {
        let Some(dns) = &self.dns else {
            return vec![];
        };
        let mut rules = vec![];
        // From a port from which an app has asked the same server, a question of the forwarder would come
        // back to it. Refused, it is asked again from another one.
        let own_marks = DNS_MARKS.into_iter().chain([DNS_LISTED_MARK]);
        rules.extend(own_marks.map(|mark| {
            let redirected = Match::ConnectionMark(DNS_REDIRECTED_MARK);
            Rule::block(Chain::Output, [Match::Mark(mark), redirected])
        }));
        for chain in [Chain::OwnQueries, Chain::Output, Chain::Leaving] {
            let own = |mark| Rule::accept(chain, [Match::Mark(mark)]);
            rules.extend(DNS_MARKS.map(own));
            rules.push(own(DNS_LISTED_MARK));
            let excluded = [Match::ConnectionMark(EXCLUDED_CONNECTION_MARK)];
            let excluded = self.excluded_apps.map(|_| Rule::accept(chain, excluded));
            rules.extend(excluded);
        }
        rules.extend(dns.resolved.iter().flat_map(resolved_rules));
        // Not for others on the same network, nor at the other end of a tunnel.
        let networks = dns.networks.iter().map(|index| Match::ArrivingOn(*index));
        let tunnels = self.interfaces.iter().chain(&self.lookups_into);
        let tunnels = tunnels.map(|name| Match::ArrivingFrom(name.clone()));
        let strangers = networks.chain(tunnels);
        rules.extend(strangers.map(|from| Rule::accept(Chain::ForwardedQueries, [from])));
        for server in &dns.advertised {
            let to = forwarder_for(*server);
            for chain in [Chain::OwnQueries, Chain::ForwardedQueries] {
                rules.extend(to_dns(chain, *server, &[], Action::Redirect(to)));
            }
            for chain in [Chain::Output, Chain::Forward, Chain::Leaving] {
                let [udp, mut tcp] = to_dns(chain, *server, &[], Action::Block);
                if chain == Chain::Output {
                    tcp.action = Action::Reset;
                }
                rules.extend([udp, tcp]);
            }
        }
        if let Some(outlets) = &dns.only_over {
            rules.extend(outlet_rules(outlets));
        }
        rules.retain(|rule| chains.contains(&rule.chain));
        rules
    }

    /// What excluded apps send leaves as without private paths, only not into the tunnel. A connection
    /// that was in the tunnel before keeps the address from there, and does not go on elsewhere.
    fn excluded_rules(&self, chain: Chain) -> Vec<Rule> {
        let of_them = || Match::ConnectionMark(EXCLUDED_CONNECTION_MARK);
        let mut rules = vec![];
        if self.excluded_apps.is_none() {
            return rules;
        }
        // The packet seems to be on its way to the old interface in `Output`, with the old address.
        if chain == Chain::Leaving {
            let into = |name: &String| Rule::block(chain, [of_them(), Match::Into(name.clone())]);
            rules.extend(self.interfaces.iter().map(into));
            let from = |source: &IpAddr| Rule::block(chain, [of_them(), Match::From(*source)]);
            rules.extend(self.tunnel_addresses.iter().map(from));
        }
        rules.push(Rule::accept(chain, [of_them()]));
        rules
    }

    /// Mullvad does the same while it is on: mark what excluded apps send, which gives it another
    /// route, and then the source address that belongs to that. The answers need the mark for reverse
    /// path filtering in any case.
    fn excluding_rules(&self) -> Vec<Rule> {
        let Some(excluded) = self.excluded_apps else {
            return vec![];
        };
        let of_them = Match::ConnectionMark(EXCLUDED_CONNECTION_MARK);
        let not_tunnel = self.interfaces.iter().cloned().map(Match::NotArrivingFrom);
        let mut rules = vec![Rule {
            chain: Chain::Arriving,
            matches: not_tunnel.chain([of_them.clone()]).collect(),
            action: Action::Mark(EXCLUDED_MARK),
        }];
        if let Some(group) = excluded.to_mark {
            rules.push(Rule {
                chain: Chain::Excluding,
                matches: vec![Match::SentBy(group)],
                action: Action::Exclude,
            });
            rules.push(Rule {
                chain: Chain::ExcludedSource,
                matches: vec![Match::NotInto("lo".to_owned()), of_them],
                action: Action::Masquerade,
            });
        }
        rules
    }

    /// Redirected queries stay on this machine, also when the forwarder and its link are gone. The
    /// forwarder may ask a network's own servers, which may be in a private range.
    fn forwarder_rules(&self, chain: Chain) -> Vec<Rule> {
        let mut rules = match chain {
            // The packet seems to be on its way to the old interface here. `Leaving` knows better.
            Chain::Output => {
                // The kernel can't redirect a connection that is older than the redirection, but it
                // gets the mark all the same. Others let the mark pass, so that ends here.
                let redirected = || Match::ConnectionMark(DNS_REDIRECTED_MARK);
                let [first, second] = redirect_ranges()
                    .map(|range| Rule::accept(chain, [redirected(), Match::To(range)]));
                let answer = Rule::accept(chain, [redirected(), Match::IsAnswer]);
                vec![first, second, answer, Rule::block(chain, [redirected()])]
            }
            _ => redirect_ranges()
                .map(|range| Rule::block(chain, [Match::To(range)]))
                .into(),
        };
        let not_tunnel = |name: &String| Match::NotInto(name.clone());
        let mut conditions: Vec<_> = self.interfaces.iter().map(not_tunnel).collect();
        conditions.insert(0, Match::Mark(DNS_DIRECT_MARK));
        let action = match chain {
            Chain::Output => Action::AcceptAndMarkConnection(DNS_DIRECT_MARK),
            _ => Action::Accept,
        };
        for server in self.dns.iter().flat_map(|dns| &dns.direct) {
            rules.extend(to_dns(chain, *server, &conditions, action));
            // Or it can't find out where to send its answer. Over IPv4, that is not the firewall's
            // business.
            if server.is_ipv6() {
                let to_server = Match::To((*server).into());
                rules.push(Rule {
                    chain,
                    matches: vec![to_server, Match::NeighborDiscovery],
                    // It may have got the bit, when the server is in a local range.
                    action: Action::AcceptAndTakeOffMark(LOCAL_MARK_BIT),
                });
            }
        }
        // Everything else in the table still counts for it, such as the private ranges.
        if !self.dns.as_ref().is_some_and(|dns| dns.asks_any) {
            rules.push(Rule::block(chain, [Match::Mark(DNS_DIRECT_MARK)]));
        }
        rules
    }

    /// Queries for listed names go through the tunnel to their one server, or to one in the network
    /// that is home, wherever its address is. Nothing else with their mark leaves.
    fn listed_rules(&self, chain: Chain) -> Vec<Rule> {
        let server = self.dns.as_ref().and_then(|dns| dns.tunnel_server);
        let mut rules = vec![];
        let action = match chain {
            Chain::Output => Action::AcceptAndMarkConnection(DNS_LISTED_MARK),
            _ => Action::Accept,
        };
        for server in &self.home_servers {
            let into = Match::IntoInterface(server.connection.interface);
            let conditions = [Match::Mark(DNS_LISTED_MARK), into.clone()];
            rules.extend(to_dns_in(chain, server.range, &conditions, action));
            // As for the servers that are asked over the plain network.
            if server.range.is_ipv6() {
                let to_server = Match::To(server.range);
                rules.push(Rule {
                    chain,
                    matches: vec![into, to_server, Match::NeighborDiscovery],
                    action: Action::AcceptAndTakeOffMark(LOCAL_MARK_BIT),
                });
            }
        }
        if let (Some(server), Some(tunnel)) = (server, &self.tunnel) {
            let sources = tunnel.sources.iter();
            for source in sources.filter(|source| source.is_ipv4() == server.is_ipv4()) {
                let conditions = [
                    Match::Mark(DNS_LISTED_MARK),
                    Match::Into(tunnel.interface.clone()),
                    Match::From(*source),
                ];
                rules.extend(to_dns(chain, server, &conditions, action));
            }
        }
        rules.push(Rule::block(chain, [Match::Mark(DNS_LISTED_MARK)]));
        rules
    }

    /// The forwarder's own addresses are only for packets of this machine and for redirected ones,
    /// which still have the address of the server here. The answers it gets from the plain network
    /// and for listed names need their mark back, as those of a carrier do.
    fn arriving_dns_rules(&self) -> Vec<Rule> {
        if self.dns.is_none() {
            return vec![];
        }
        let from_outside = || Match::NotArrivingFrom("lo".to_owned());
        let mut rules: Vec<_> = redirect_ranges()
            .map(|range| Rule::block(Chain::Arriving, [from_outside(), Match::To(range)]))
            .into();
        rules.extend([DNS_DIRECT_MARK, DNS_LISTED_MARK].map(|mark| Rule {
            chain: Chain::Arriving,
            matches: vec![Match::ConnectionMark(mark)],
            action: Action::Mark(mark),
        }));
        rules
    }

    /// The content of the table that ends with this process, in order. It picks the packets that
    /// [`Self::rules`] then let into a local network.
    ///
    /// Those with a mark that has rules of its own are left to them. The home server may be in a
    /// local range, and a tunnel through Mullvad must not go there directly. Excluded apps need no
    /// permission, and Mullvad compares the whole mark of their packets.
    pub fn local_marks(&self) -> Vec<Rule> {
        const OTHERS: [u32; 4] = [
            DIRECT_CARRIER_MARK,
            NESTED_CARRIER_MARK,
            DNS_DIRECT_MARK,
            DNS_LISTED_MARK,
        ];
        if self.local.is_empty() {
            return vec![];
        }
        let mut rules = vec![];
        for chain in [Chain::Output, Chain::Forward, Chain::Leaving] {
            let leave = |mark| Rule::accept(chain, [Match::Mark(mark)]);
            rules.extend(OTHERS.map(leave));
            let excluded = [Match::ConnectionMark(EXCLUDED_CONNECTION_MARK)];
            rules.extend(self.excluded_apps.map(|_| Rule::accept(chain, excluded)));
            rules.extend(self.local.iter().map(|local| Rule {
                chain,
                matches: local.matches().into(),
                action: Action::AddMark(LOCAL_MARK_BIT),
            }));
        }
        rules
    }

    /// A packet with a carrier's mark goes to the server of this plan, the way this plan
    /// says. Any other is blocked, also what an engine sends that should have stopped. The
    /// server's address may be a private one, so this comes before the ranges.
    fn carrier_rule(&self, chain: Chain) -> Option<Rule> {
        let tunnel = self.tunnel.as_ref()?;
        let carrier = tunnel.carrier.as_ref()?;
        let way = match &carrier.only_into {
            Some(mullvad) => Match::Into(mullvad.clone()),
            None => Match::NotInto(tunnel.interface.clone()),
        };
        Some(Rule {
            chain,
            matches: vec![
                Match::Mark(carrier.mark),
                way,
                Match::To(carrier.endpoint.ip().into()),
                Match::ToPort(Protocol::Udp, carrier.endpoint.port()),
            ],
            // Once is enough to know the connection by.
            action: match chain {
                Chain::Output => Action::AcceptAndMarkConnection(carrier.mark),
                _ => Action::Accept,
            },
        })
    }

    /// This comes after the ranges: a DNS server inside one is not asked through Mullvad.
    fn lookup_rules(&self, chain: Chain) -> Vec<Rule> {
        let Some(mullvad) = &self.lookups_into else {
            return vec![];
        };
        [Protocol::Udp, Protocol::Tcp]
            .map(|protocol| {
                let matches = [
                    Match::Mark(NESTED_CARRIER_MARK),
                    Match::Into(mullvad.clone()),
                    Match::ToPort(protocol, DNS),
                ];
                Rule::accept(chain, matches)
            })
            .into()
    }

    /// Into the tunnel goes only what is permitted. This also stops the name announcements
    /// of systemd-resolved, and sockets that still have an address from before the plan.
    fn tunnel_rules(&self, chain: Chain) -> Vec<Rule> {
        let permitted = self.tunnel.as_ref().map(|tunnel| tunnel.rules(chain));
        let mut rules = permitted.unwrap_or_default();
        let block = |name: &String| Rule::block(chain, [Match::Into(name.clone())]);
        rules.extend(self.interfaces.iter().map(block));
        rules
    }

    /// Without the mark a permission is worth nothing, so none is left when the process ends. It is
    /// taken off again, because others compare the whole mark.
    fn range_rules(&self, chain: Chain) -> impl Iterator<Item = Rule> + '_ {
        let local = self.local.iter().map(move |local| {
            let [interface, range] = local.matches();
            Rule {
                chain,
                matches: vec![interface, range, Match::MarkBit(LOCAL_MARK_BIT)],
                action: Action::AcceptAndTakeOffMark(LOCAL_MARK_BIT),
            }
        });
        let private = self.private.iter();
        local.chain(private.map(move |range| Rule::block(chain, [Match::To(*range)])))
    }

    /// What the network itself has to say to this machine, also when its range is private. Without
    /// the mark it could be dropped, see [`super::reverse_path`]. IPv6 has no such check.
    fn network_rules(&self) -> Vec<Rule> {
        let not_tunnel = self.interfaces.iter().cloned().map(Match::NotArrivingFrom);
        let not_tunnel: Vec<_> = not_tunnel.collect();
        let ranges = self.private.iter().filter(|range| range.is_ipv4());
        let rules = ranges.flat_map(|range| {
            [Match::Related, Match::DhcpAnswer].map(|kind| Rule {
                chain: Chain::Arriving,
                matches: [&not_tunnel[..], &[Match::FromRange(*range), kind]].concat(),
                action: Action::Mark(DNS_DIRECT_MARK),
            })
        });
        // A router behind the gateway can have a public address.
        let local = self.local.iter().filter(|local| local.range.is_ipv4());
        let errors = local.map(|local| Rule {
            chain: Chain::Arriving,
            matches: vec![
                Match::ArrivingOn(local.connection.interface),
                Match::RelatedTo(local.range),
            ],
            action: Action::Mark(DNS_DIRECT_MARK),
        });
        rules.chain(errors).collect()
    }

    /// Every private range.
    pub fn private_ranges(&self) -> &[IpNetwork] {
        &self.private
    }

    /// With strict reverse path filtering, an answer has to arrive where a packet with its
    /// mark would leave. Unmarked, that would be Mullvad's tunnel.
    fn reply_rule(&self) -> Option<Rule> {
        let carrier = self.tunnel.as_ref()?.carrier.as_ref()?;
        Some(Rule {
            chain: Chain::Arriving,
            matches: vec![Match::ConnectionMark(carrier.mark)],
            action: Action::Mark(carrier.mark),
        })
    }
}

impl LocalPermission {
    fn matches(&self) -> [Match; 2] {
        let interface = Match::IntoInterface(self.connection.interface);
        [interface, Match::To(self.range)]
    }
}

impl TunnelPermission {
    fn of(tunnel: &Tunnel, plan: &SystemPlan) -> Self {
        let destinations = plan
            .paths
            .iter()
            .filter(|(_, path)| *path == Path::WireGuard)
            .map(|(range, _)| *range)
            .collect();
        TunnelPermission {
            interface: tunnel.interface.clone(),
            sources: tunnel.addresses.clone(),
            destinations,
            carrier: CarrierPermission::of(tunnel.carrier, &plan.mullvad),
        }
    }

    fn rules(&self, chain: Chain) -> Vec<Rule> {
        let mut rules = vec![];
        for destination in &self.destinations {
            let sources = self
                .sources
                .iter()
                .filter(|source| source.is_ipv4() == destination.is_ipv4());
            for source in sources {
                let mut matches =
                    vec![Match::Into(self.interface.clone()), Match::To(*destination)];
                // A forwarded packet has its own address here. It gets the tunnel's on its
                // way out, and `Leaving` comes after that.
                if chain != Chain::Forward {
                    matches.push(Match::From(*source));
                }
                rules.push(Rule {
                    chain,
                    matches,
                    action: Action::Accept,
                });
            }
        }
        rules.dedup();
        rules
    }

    fn common(&self, other: &Self) -> Option<Self> {
        if self.interface != other.interface {
            return None;
        }
        let sources = self
            .sources
            .iter()
            .filter(|source| other.sources.contains(source));
        Some(TunnelPermission {
            interface: self.interface.clone(),
            sources: sources.copied().collect(),
            destinations: common_ranges(&self.destinations, &other.destinations),
            carrier: common_value(&self.carrier, &other.carrier),
        })
    }
}

impl CarrierPermission {
    /// `None` while the tunnel goes through Mullvad and Mullvad is not connected.
    fn of(carrier: Carrier, mullvad: &MullvadState) -> Option<Self> {
        let only_into = match (carrier, mullvad) {
            (Carrier::Direct { .. }, _) => None,
            (Carrier::ThroughMullvad { .. }, MullvadState::Connected { interface }) => {
                Some(interface.clone())
            }
            (Carrier::ThroughMullvad { .. }, MullvadState::Off | MullvadState::Blocked) => {
                return None;
            }
        };
        Some(CarrierPermission {
            endpoint: carrier.endpoint(),
            mark: carrier.mark(),
            only_into,
        })
    }
}

/// Mullvad and the crate give the same marks, so while one takes over from the other both may do it.
fn excluded_by_both(now: Option<ExcludedApps>, next: Option<ExcludedApps>) -> Option<ExcludedApps> {
    let (now, next) = (now?, next?);
    Some(ExcludedApps {
        to_mark: now.to_mark.or(next.to_mark),
    })
}

/// Both ones' servers are closed to apps, and the forwarder may only ask those of both.
fn restricted_dns(now: &Option<DnsRedirect>, next: &Option<DnsRedirect>) -> Option<DnsRedirect> {
    if now.is_none() && next.is_none() {
        return None;
    }
    let (now, next) = (
        now.clone().unwrap_or_default(),
        next.clone().unwrap_or_default(),
    );
    let direct = now.direct.iter().filter(|one| next.direct.contains(one));
    Some(DnsRedirect {
        advertised: either(&now.advertised, &next.advertised),
        direct: direct.copied().collect(),
        asks_any: now.asks_any && next.asks_any,
        is_left: now.is_left || next.is_left,
        // A forwarder that is there can have the questions at once. It knows itself whom it may ask.
        is_answered: next.is_answered,
        resolved: restricted_gate(now.resolved, next.resolved),
        tunnel_server: common_value(&now.tunnel_server, &next.tunnel_server),
        home_servers: vec![],
        networks: either(&now.networks, &next.networks),
        only_over: match (now.only_over, next.only_over) {
            (Some(now), Some(next)) => {
                Some(now.into_iter().filter(|one| next.contains(one)).collect())
            }
            (now, next) => now.or(next),
        },
    })
}

/// Only the same run may go on, and only to where both let it. Without one, there is nothing that it may
/// not do yet.
fn restricted_gate(now: Option<ResolvedGate>, next: Option<ResolvedGate>) -> Option<ResolvedGate> {
    match (now, next) {
        (Some(now), Some(next)) => {
            let mut open_to = now.open_to;
            open_to.retain(|server| next.open_to.contains(server));
            Some(ResolvedGate {
                user: next.user,
                run: now
                    .run
                    .filter(|run| next.run == Some(*run) && now.user == next.user),
                refuses: now.refuses || next.refuses,
                resets: now.resets || next.resets,
                closed_to: either(&now.closed_to, &next.closed_to),
                is_split: now.is_split || next.is_split,
                plain: either(&now.plain, &next.plain),
                open_to,
            })
        }
        (now, next) => next.or(now),
    }
}

fn redirect_ranges() -> [IpNetwork; 2] {
    [
        IpAddr::from(DNS_REDIRECT_ADDRESS4).into(),
        IpAddr::from(DNS_REDIRECT_ADDRESS6).into(),
    ]
}

/// What systemd-resolved sends by itself. Whatever other programs send to the same servers is not
/// concerned.
fn resolved_rules(gate: &ResolvedGate) -> Vec<Rule> {
    let of_it = || Match::User(gate.user);
    let rule = |chain, matches: Vec<Match>, action| Rule {
        chain,
        matches: [vec![of_it()], matches].concat(),
        action,
    };
    let forwarder = || Match::To(IpAddr::V4(DNS_ADDRESS).into());
    let to = |protocol, server: &SocketAddr| {
        [
            Match::To(server.ip().into()),
            Match::ToPort(protocol, server.port()),
        ]
    };
    // Nobody has the number of a run that has ended.
    let open = |protocol| {
        let run = gate.run.map(Match::InControlGroup);
        run.into_iter().flat_map(move |run| {
            let servers = gate.open_to.iter();
            servers.map(move |server| [vec![run.clone()], to(protocol, server).into()].concat())
        })
    };
    // What goes past the forwarder over UDP, to be let through or refused later.
    let past_it = || -> Vec<Vec<Match>> {
        let closed = gate.closed_to.iter();
        let closed = closed.map(|server| to(Protocol::Udp, server).into());
        without_a_server().into_iter().chain(closed).collect()
    };
    let looks_into_all = gate.is_split && !gate.refuses;
    let plain = match looks_into_all {
        true => &gate.plain[..],
        false => &[],
    };
    let mut rules = vec![];
    // Whoever it asks on port 53, the question comes here first. No server has to be known for that.
    // Only what is bound to one link can't be redirected.
    let own = Chain::OwnQueries;
    rules.push(rule(own, vec![forwarder()], Action::Accept));
    rules.push(rule(own, vec![Match::To(on_one_link())], Action::Accept));
    for (family, forwarder) in everywhere() {
        let redirected = to_dns_in(own, family, &[of_it()], Action::Redirect(forwarder));
        rules.extend(redirected);
    }
    // Over UDP it never encrypts anything. So the forwarder can answer for a server on another port, too.
    if !gate.refuses {
        let harmless = open(Protocol::Udp).filter(|_| !gate.is_split);
        let others = past_it().into_iter().chain(harmless);
        rules.extend(others.map(|matches| rule(own, matches, Action::Accept)));
        for (_, forwarder) in everywhere() {
            let all = vec![
                Match::Family(forwarder.into()),
                Match::Protocol(Protocol::Udp),
            ];
            rules.push(rule(own, all, Action::Redirect(forwarder)));
        }
        for server in plain {
            let forwarder = forwarder_for(server.ip());
            let to_server = to(Protocol::Tcp, server).into();
            rules.push(rule(own, to_server, Action::Redirect(forwarder)));
        }
    }
    // One that seems to belong to an older connection is not redirected. Over UDP it is sent again. Over
    // TCP the connection is over, and it sends all other questions there until it knows that.
    let rest = Chain::NotRedirected;
    let redirected = Match::ConnectionMark(DNS_REDIRECTED_MARK);
    rules.push(rule(rest, vec![redirected], Action::Accept));
    rules.push(rule(rest, vec![forwarder()], Action::Accept));
    rules.push(rule(rest, vec![Match::To(on_one_link())], Action::Accept));
    for (family, _) in everywhere() {
        let [udp, tcp] = to_dns_in(rest, family, &[of_it()], Action::Drop);
        let action = Action::Reset;
        rules.extend([udp, Rule { action, ..tcp }]);
    }
    if looks_into_all {
        let plain = plain.iter();
        let plain = plain.map(|server| to(Protocol::Tcp, server).into());
        rules.extend(plain.map(|matches| rule(rest, matches, Action::Reset)));
        let others = past_it().into_iter();
        rules.extend(others.map(|matches| rule(rest, matches, Action::Accept)));
        let older = vec![Match::Protocol(Protocol::Udp)];
        rules.push(rule(rest, older, Action::Drop));
    }
    let out = Chain::Output;
    let accept = |matches| rule(out, matches, Action::Accept);
    rules.extend([
        accept(vec![Match::ConnectionMark(DNS_REDIRECTED_MARK)]),
        accept(vec![forwarder()]),
        // To programs that have asked it.
        accept(vec![Match::IsAnswer]),
    ]);
    rules.extend(without_a_server().into_iter().map(accept));
    for protocol in [Protocol::Udp, Protocol::Tcp] {
        rules.extend(open(protocol).map(accept));
    }
    // A connection that is open ignores every refusal but a reset, and would send later what waits.
    let udp = match gate.refuses {
        true => Action::Block,
        false => Action::Drop,
    };
    let tcp = match gate.refuses || gate.resets {
        true => Action::Reset,
        false => Action::Drop,
    };
    for (protocol, action) in [(Protocol::Udp, udp), (Protocol::Tcp, tcp)] {
        rules.push(rule(out, vec![Match::Protocol(protocol)], action));
    }
    // The control group can't be asked for here any more, and what is left has passed.
    rules.push(rule(Chain::Leaving, vec![], Action::Accept));
    rules
}

/// Addresses that are only valid on the link that a packet leaves on.
fn on_one_link() -> IpNetwork {
    let link_local = Ipv6Addr::new(0xfe80, 0, 0, 0, 0, 0, 0, 0);
    IpNetwork::V6(Ipv6Network::new(link_local, 10).expect("a valid length"))
}

/// How systemd-resolved asks for names of neighbours, where no server is involved.
fn without_a_server() -> Vec<Vec<Match>> {
    const MULTICAST_DNS: u16 = 5353;
    const LINK_LOCAL_NAMES: u16 = 5355;
    let everybody: [IpNetwork; 2] = [
        IpNetwork::V4(Ipv4Network::new(Ipv4Addr::new(224, 0, 0, 0), 4).expect("a valid length")),
        IpNetwork::V6(
            Ipv6Network::new(Ipv6Addr::new(0xff00, 0, 0, 0, 0, 0, 0, 0), 8)
                .expect("a valid length"),
        ),
    ];
    let everybody = everybody.map(|range| vec![Match::To(range)]);
    // For the name of an address it asks that one directly.
    let one = [IpFamily::V4, IpFamily::V6].map(|family| vec![Match::OnlyToNeighbors(family)]);
    // Its answers come from the same port.
    let from = [MULTICAST_DNS, LINK_LOCAL_NAMES];
    let from = from.map(|port| vec![Match::FromPort(Protocol::Udp, port)]);
    everybody.into_iter().chain(one).chain(from).collect()
}

/// Where questions to this server are redirected.
fn forwarder_for(server: IpAddr) -> IpAddr {
    match server {
        IpAddr::V4(_) => DNS_REDIRECT_ADDRESS4.into(),
        IpAddr::V6(_) => DNS_REDIRECT_ADDRESS6.into(),
    }
}

/// Every address, and the forwarder's one for them.
fn everywhere() -> [(IpNetwork, IpAddr); 2] {
    let every = |address: IpAddr| IpNetwork::new(address, 0).expect("a range with every address");
    [
        (
            every(Ipv4Addr::UNSPECIFIED.into()),
            DNS_REDIRECT_ADDRESS4.into(),
        ),
        (
            every(Ipv6Addr::UNSPECIFIED.into()),
            DNS_REDIRECT_ADDRESS6.into(),
        ),
    ]
}

/// The forwarder's answer to a redirected question seems to come from the server. For a question from
/// the address of a VPN, that is a packet to this address which did not arrive through the VPN.
/// `wg-quick` drops these, but not if they come from this machine, as this one does. So it says that
/// for as long as others look at it.
fn answer_rules() -> [Rule; 4] {
    let answers = |family| {
        vec![
            Match::ArrivingFrom("lo".to_owned()),
            Match::ConnectionMark(DNS_REDIRECTED_MARK),
            Match::IsAnswer,
            Match::Family(family),
        ]
    };
    let before = |family, address| Rule {
        chain: Chain::AnswersBeforeOthers,
        matches: answers(family),
        action: Action::WriteSource(address),
    };
    let after = |family| Rule {
        chain: Chain::AnswersAfterOthers,
        matches: answers(family),
        action: Action::WriteServerAsSource(family),
    };
    [
        before(IpFamily::V4, DNS_REDIRECT_ADDRESS4.into()),
        before(IpFamily::V6, DNS_REDIRECT_ADDRESS6.into()),
        after(IpFamily::V4),
        after(IpFamily::V6),
    ]
}

/// Whatever server a question is for, it leaves only over `outlets`. All others go to the forwarder,
/// and there is no answer where that is not possible.
fn outlet_rules(outlets: &[Outlet]) -> Vec<Rule> {
    let mut rules = vec![];
    for chain in [Chain::OwnQueries, Chain::Output] {
        rules.push(Rule::accept(chain, [Match::Into("lo".to_owned())]));
        // The server of a tunnel may have the port for DNS.
        let carrier = |mark| Rule::accept(chain, [Match::Mark(mark)]);
        rules.extend([DIRECT_CARRIER_MARK, EXCLUDED_MARK].map(carrier));
    }
    // It seems to be on its way to the old interface there.
    let redirected = Match::ConnectionMark(DNS_REDIRECTED_MARK);
    rules.push(Rule::accept(Chain::Output, [redirected]));
    for Outlet { interface, source } in outlets {
        let into = Match::IntoInterface(*interface);
        let matches: Vec<_> = [into.clone()]
            .into_iter()
            .chain(source.map(Match::From))
            .collect();
        for chain in [Chain::OwnQueries, Chain::Output] {
            rules.push(Rule {
                chain,
                matches: matches.clone(),
                action: Action::Accept,
            });
        }
        // Containers and virtual machines have addresses of their own.
        rules.push(Rule::accept(Chain::Forward, [into]));
    }
    for (all, forwarder) in everywhere() {
        for (chain, action) in [
            (Chain::OwnQueries, Action::Redirect(forwarder)),
            (Chain::Output, Action::Block),
            (Chain::Forward, Action::Block),
        ] {
            rules.extend([Protocol::Udp, Protocol::Tcp].map(|protocol| Rule {
                chain,
                matches: vec![Match::To(all), Match::ToPort(protocol, DNS)],
                action,
            }));
        }
    }
    rules
}

/// For questions to `server`, over both protocols.
fn to_dns(chain: Chain, server: IpAddr, conditions: &[Match], action: Action) -> [Rule; 2] {
    to_dns_in(chain, server.into(), conditions, action)
}

fn to_dns_in(chain: Chain, servers: IpNetwork, conditions: &[Match], action: Action) -> [Rule; 2] {
    [Protocol::Udp, Protocol::Tcp].map(|protocol| {
        let mut matches = conditions.to_vec();
        matches.extend([Match::To(servers), Match::ToPort(protocol, DNS)]);
        Rule {
            chain,
            matches,
            action,
        }
    })
}

/// Everything that is in one of the lists.
pub fn either<T: Clone + PartialEq>(one: &[T], other: &[T]) -> Vec<T> {
    let new = other.iter().filter(|value| !one.contains(value));
    one.iter().chain(new).cloned().collect()
}

/// The ranges that are open for the same connection in both lists.
fn common_local(one: &[LocalPermission], other: &[LocalPermission]) -> Vec<LocalPermission> {
    let pairs = one.iter().flat_map(|a| other.iter().map(move |b| (a, b)));
    pairs
        .filter(|(a, b)| a.connection == b.connection)
        .flat_map(|(a, b)| {
            let ranges = common_ranges(&[a.range], &[b.range]).into_iter();
            ranges.map(|range| LocalPermission { range, ..*a })
        })
        .collect()
}

fn common_value<T: Clone + PartialEq>(one: &Option<T>, other: &Option<T>) -> Option<T> {
    one.clone().filter(|_| one == other)
}

/// The addresses that are in both lists.
fn common_ranges(one: &[IpNetwork], other: &[IpNetwork]) -> Vec<IpNetwork> {
    let pairs = one.iter().flat_map(|a| other.iter().map(move |b| (*a, *b)));
    pairs
        .filter(|(a, b)| overlap(*a, *b))
        .map(|(a, b)| if a.prefix() >= b.prefix() { a } else { b })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub chain: Chain,
    pub matches: Vec<Match>,
    pub action: Action,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chain {
    /// Packets of this machine. Can tell the app that it was refused, but does not notice
    /// when Mullvad's marking of an excluded app changes a packet's interface.
    Output,
    /// Packets this machine forwards, for containers and virtual machines.
    Forward,
    /// Every packet, with the interface and the source address it really leaves with.
    Leaving,
    /// Every packet that comes in, before its route is looked up.
    Arriving,
    /// The first packet of each connection of this machine, where its destination can be changed.
    OwnQueries,
    /// The same for connections that come in.
    ForwardedQueries,
    /// Every packet of this machine, before all others, where it can get another route.
    Excluding,
    /// The first packet of each connection, where it can get another source address.
    ExcludedSource,
    /// Every packet of this machine, after [`Chain::OwnQueries`].
    NotRedirected,
    /// Every packet that comes in, before anybody else looks at it.
    AnswersBeforeOthers,
    /// The same right after others have looked at it.
    AnswersAfterOthers,
}

/// A rule applies when all of its matches do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Match {
    Into(String),
    IntoInterface(InterfaceIndex),
    NotInto(String),
    From(IpAddr),
    FromRange(IpNetwork),
    To(IpNetwork),
    ToPort(Protocol, u16),
    /// A question for a hardware address or the answer to one, which never leave the link.
    NeighborDiscovery,
    /// The answer of a server that gives out addresses.
    DhcpAnswer,
    /// What a router says about a connection of this machine, such as that a packet was too big.
    Related,
    /// The same, about a connection that was opened to an address in the range.
    RelatedTo(IpNetwork),
    Mark(u32),
    /// This bit of the mark is set.
    MarkBit(u32),
    ConnectionMark(u32),
    /// It goes in the other direction than the first packet of its connection.
    IsAnswer,
    Family(IpFamily),
    /// The first router drops it.
    OnlyToNeighbors(IpFamily),
    /// A program of this user has sent it.
    User(u32),
    /// A program in this control group has sent it. Not for packets that are leaving already.
    InControlGroup(ControlGroup),
    Protocol(Protocol),
    FromPort(Protocol, u16),
    ArrivingOn(InterfaceIndex),
    ArrivingFrom(String),
    NotArrivingFrom(String),
    SentBy(AppGroup),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Protocol {
    Tcp,
    Udp,
}

/// What decides about a packet ends its way through the chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// As far as this table is concerned. Mullvad's table decides separately.
    Accept,
    AcceptAndMarkConnection(u32),
    /// Clear this bit of the packet's mark.
    AcceptAndTakeOffMark(u32),
    Block,
    /// The sender hears nothing of it.
    Drop,
    /// End the TCP connection of the packet. An open one takes every other refusal for something that
    /// passes, and goes on trying.
    Reset,
    Mark(u32),
    /// Set this bit of the mark, and go on.
    AddMark(u32),
    /// Send it to the forwarder at this address and its port for that instead, and mark the
    /// connection with [`DNS_REDIRECTED_MARK`].
    Redirect(IpAddr),
    /// Mark packet and connection as Mullvad marks those of excluded apps, and look up the route
    /// again.
    Exclude,
    /// Give it the source address of the interface that it leaves with.
    Masquerade,
    /// Write this source address into the packet. Unlike all others here, nobody takes it back.
    WriteSource(IpAddr),
    /// The one of the server that the question of this answer was sent to.
    WriteServerAsSource(IpFamily),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IpFamily {
    V4,
    V6,
}

impl From<IpAddr> for IpFamily {
    fn from(address: IpAddr) -> Self {
        match address {
            IpAddr::V4(_) => IpFamily::V4,
            IpAddr::V6(_) => IpFamily::V6,
        }
    }
}

impl Rule {
    fn accept<const N: usize>(chain: Chain, matches: [Match; N]) -> Self {
        Rule {
            chain,
            matches: matches.into(),
            action: Action::Accept,
        }
    }

    fn block<const N: usize>(chain: Chain, matches: [Match; N]) -> Self {
        Rule {
            chain,
            matches: matches.into(),
            action: Action::Block,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Connection, HomeServer};

    /// Of the network that `LAN` leads into.
    const LAN_INDEX: InterfaceIndex = InterfaceIndex(3);
    const HOME: &str = "krtek-wg";
    const LAN: &str = "wlan0";
    const MULLVAD: &str = "krtek-mullvad";
    const EVERY_WAY: [&str; 3] = [HOME, LAN, MULLVAD];

    /// A UDP packet.
    #[derive(Clone, Copy)]
    struct Packet {
        into: &'static str,
        from: &'static str,
        to: &'static str,
        port: u16,
        mark: u32,
        connection_mark: u32,
    }

    /// What an app at home's address sends to a home device.
    const TO_HOME: Packet = Packet {
        into: HOME,
        from: "10.50.0.2",
        to: "192.168.50.20",
        port: 7,
        mark: 0,
        connection_mark: 0,
    };
    const TO_HOME6: Packet = Packet {
        from: "fd50:0:1::2",
        to: "fd50:0:50::20",
        ..TO_HOME
    };
    const OUTER: Packet = Packet {
        into: LAN,
        from: "192.168.1.100",
        to: "198.51.100.22",
        port: 51820,
        mark: DIRECT_CARRIER_MARK,
        connection_mark: 0,
    };

    impl Match {
        fn applies(&self, packet: &Packet) -> bool {
            let to: IpAddr = packet.to.parse().unwrap();
            match self {
                Match::Into(name) => packet.into == name,
                Match::NotInto(name) => packet.into != name,
                Match::IntoInterface(index) => packet.into == LAN && *index == LAN_INDEX,
                Match::From(address) => *address == packet.from.parse::<IpAddr>().unwrap(),
                Match::To(range) => range.contains(to),
                Match::ToPort(protocol, port) => *protocol == Protocol::Udp && packet.port == *port,
                Match::NeighborDiscovery | Match::IsAnswer => false,
                Match::FromRange(_)
                | Match::DhcpAnswer
                | Match::Related
                | Match::RelatedTo(_)
                | Match::Family(_)
                | Match::OnlyToNeighbors(_)
                | Match::User(_)
                | Match::InControlGroup(_)
                | Match::Protocol(_)
                | Match::FromPort(..) => {
                    panic!("the packets here are on their way out")
                }
                Match::Mark(mark) => packet.mark == *mark,
                Match::ConnectionMark(mark) => packet.connection_mark == *mark,
                Match::SentBy(_) => panic!("it is marked already"),
                Match::MarkBit(bit) => packet.mark & bit != 0,
                Match::ArrivingOn(_) | Match::ArrivingFrom(_) | Match::NotArrivingFrom(_) => {
                    panic!("the packets here are on their way out")
                }
            }
        }
    }

    fn passes_chain(permissions: &Permissions, chain: Chain, packet: &Packet) -> bool {
        let mut packet = *packet;
        if let Some(Action::AddMark(bit)) = decision(&permissions.local_marks(), chain, &packet) {
            packet.mark |= bit;
        }
        passes_without_marks(permissions, chain, &packet)
    }

    /// As when the process has ended, and its table with it.
    fn passes_without_marks(permissions: &Permissions, chain: Chain, packet: &Packet) -> bool {
        // Both tables have to agree.
        [
            permissions.rules(),
            permissions.dns_rules().unwrap_or_default(),
            permissions.redirect_rules(),
        ]
        .iter()
        .all(|table| decision(table, chain, packet) != Some(Action::Block))
    }

    fn decision(table: &[Rule], chain: Chain, packet: &Packet) -> Option<Action> {
        let mut rules = table.iter().filter(|rule| rule.chain == chain);
        let applies = |rule: &&Rule| rule.matches.iter().all(|matching| matching.applies(packet));
        rules.find(applies).map(|rule| rule.action)
    }

    /// Whether a packet of this machine gets out. Both chains always agree about it.
    fn passes(permissions: &Permissions, packet: Packet) -> bool {
        let output = passes_chain(permissions, Chain::Output, &packet);
        let leaving = passes_chain(permissions, Chain::Leaving, &packet);
        assert_eq!(output, leaving);
        output
    }

    fn endpoint() -> SocketAddr {
        "198.51.100.22:51820".parse().unwrap()
    }

    fn direct() -> Carrier {
        Carrier::Direct {
            endpoint: endpoint(),
        }
    }

    fn nested() -> Carrier {
        Carrier::ThroughMullvad {
            endpoint: endpoint(),
        }
    }

    fn connected() -> MullvadState {
        MullvadState::Connected {
            interface: MULLVAD.to_owned(),
        }
    }

    fn plan(paths: &[(&str, Path)], carrier: Option<Carrier>, mullvad: MullvadState) -> SystemPlan {
        SystemPlan {
            revision: 1,
            paths: paths
                .iter()
                .map(|(range, path)| (range.parse().unwrap(), *path))
                .collect(),
            tunnel: carrier.map(|carrier| Tunnel {
                interface: HOME.to_owned(),
                addresses: vec!["10.50.0.2".parse().unwrap(), "fd50:0:1::2".parse().unwrap()],
                mtu: 1420,
                carrier,
            }),
            mullvad,
            dns: None,
            excluded_apps: None,
        }
    }

    const HOME_RANGES: [(&str, Path); 2] = [
        ("192.168.50.0/24", Path::WireGuard),
        ("fd50:0:50::/64", Path::WireGuard),
    ];

    fn up(carrier: Carrier, mullvad: MullvadState) -> Permissions {
        Permissions::of(&plan(&HOME_RANGES, Some(carrier), mullvad))
    }

    fn down() -> Permissions {
        Permissions::of(&plan(&HOME_RANGES, None, MullvadState::Off).blocked())
    }

    #[test]
    fn private_ranges_only_enter_the_tunnel() {
        for packet in [TO_HOME, TO_HOME6] {
            for mullvad in [MullvadState::Off, MullvadState::Blocked, connected()] {
                let up = up(direct(), mullvad);
                assert!(passes(&up, packet));
                assert!(!passes(
                    &up,
                    Packet {
                        into: LAN,
                        ..packet
                    }
                ));
                assert!(!passes(
                    &up,
                    Packet {
                        into: MULLVAD,
                        ..packet
                    }
                ));
            }
        }
    }

    #[test]
    fn without_a_tunnel_private_ranges_go_nowhere() {
        for packet in [TO_HOME, TO_HOME6] {
            for into in EVERY_WAY {
                assert!(!passes(&down(), Packet { into, ..packet }));
                assert!(!passes_chain(
                    &down(),
                    Chain::Forward,
                    &Packet { into, ..packet }
                ));
            }
        }
    }

    #[test]
    fn other_traffic_is_left_alone() {
        let web = Packet {
            to: "192.0.2.80",
            ..TO_HOME
        };
        for permissions in [down(), up(direct(), connected())] {
            for into in [LAN, MULLVAD] {
                assert!(passes(&permissions, Packet { into, ..web }));
                assert!(passes_chain(
                    &permissions,
                    Chain::Forward,
                    &Packet { into, ..web }
                ));
            }
        }
    }

    #[test]
    fn this_machine_reaches_itself() {
        // The tunnel's own address may be inside a private range.
        assert!(passes(
            &down(),
            Packet {
                into: "lo",
                ..TO_HOME
            }
        ));
    }

    /// Finding (e): sockets that were open before the plan keep their address.
    #[test]
    fn only_the_address_home_gave_out_enters_the_tunnel() {
        let up = up(direct(), connected());
        assert!(!passes(
            &up,
            Packet {
                from: "10.100.0.2",
                ..TO_HOME
            }
        ));
        assert!(!passes(
            &up,
            Packet {
                from: "2001:db8:1::2",
                ..TO_HOME6
            }
        ));
        assert!(!passes(
            &up,
            Packet {
                from: "fe80::1",
                ..TO_HOME6
            }
        ));
    }

    /// Finding 12, and routes someone else points at the tunnel.
    #[test]
    fn only_private_ranges_enter_the_tunnel() {
        let up = up(direct(), MullvadState::Off);
        for to in ["224.0.0.251", "192.0.2.80", "10.64.0.1"] {
            assert!(!passes(&up, Packet { to, ..TO_HOME }));
        }
        assert!(!passes(
            &up,
            Packet {
                to: "ff02::fb",
                ..TO_HOME6
            }
        ));
    }

    /// WireGuard is switched off, and its interface is still there for a moment.
    #[test]
    fn nothing_enters_the_interface_without_a_tunnel() {
        for to in ["224.0.0.251", "192.0.2.80", "192.168.50.20"] {
            assert!(!passes(&down(), Packet { to, ..TO_HOME }));
        }
    }

    #[test]
    fn a_blocked_range_does_not_enter_the_tunnel() {
        let mixed = [
            ("192.168.50.0/25", Path::WireGuard),
            ("192.168.50.128/25", Path::Blocked),
        ];
        let mixed = Permissions::of(&plan(&mixed, Some(direct()), MullvadState::Off));
        assert!(passes(&mixed, TO_HOME));
        for into in EVERY_WAY {
            assert!(!passes(
                &mixed,
                Packet {
                    into,
                    to: "192.168.50.200",
                    ..TO_HOME
                }
            ));
        }
    }

    /// Their source is rewritten later, by Docker or libvirt.
    #[test]
    fn forwarded_packets_are_checked_for_their_source_when_they_leave() {
        let up = up(direct(), MullvadState::Off);
        let container = Packet {
            from: "172.17.0.2",
            ..TO_HOME
        };
        assert!(passes_chain(&up, Chain::Forward, &container));
        assert!(!passes_chain(&up, Chain::Leaving, &container));
        assert!(passes_chain(&up, Chain::Leaving, &TO_HOME));
        assert!(!passes_chain(
            &up,
            Chain::Forward,
            &Packet {
                into: LAN,
                ..container
            }
        ));
    }

    #[test]
    fn direct_outer_packets_only_go_to_the_server() {
        let up = up(direct(), connected());
        assert!(passes(&up, OUTER));
        assert!(!passes(
            &up,
            Packet {
                to: "198.51.100.23",
                ..OUTER
            }
        ));
        assert!(!passes(&up, Packet { port: 53, ..OUTER }));
        assert!(!passes(
            &up,
            Packet {
                into: HOME,
                ..OUTER
            }
        ));
    }

    #[test]
    fn nested_outer_packets_only_leave_through_mullvad() {
        let outer = Packet {
            mark: NESTED_CARRIER_MARK,
            ..OUTER
        };
        let connected = up(nested(), connected());
        assert!(passes(
            &connected,
            Packet {
                into: MULLVAD,
                ..outer
            }
        ));
        assert!(!passes(&connected, outer));
        for mullvad in [MullvadState::Off, MullvadState::Blocked] {
            for into in EVERY_WAY {
                assert!(!passes(
                    &up(nested(), mullvad.clone()),
                    Packet { into, ..outer }
                ));
            }
        }
    }

    #[test]
    fn an_engine_of_another_plan_gets_nothing_out() {
        let stopped = [down(), up(nested(), connected())];
        for permissions in stopped {
            for into in EVERY_WAY {
                assert!(!passes(&permissions, Packet { into, ..OUTER }));
            }
        }
        for into in EVERY_WAY {
            let outer = Packet {
                into,
                mark: NESTED_CARRIER_MARK,
                ..OUTER
            };
            assert!(!passes(&up(direct(), connected()), outer));
        }
    }

    /// The engine looks up its server inside Mullvad before there is a tunnel to plan with.
    #[test]
    fn a_nested_tunnel_may_ask_mullvads_dns_and_no_other() {
        let lookup = Packet {
            into: MULLVAD,
            to: "10.64.0.1",
            port: 53,
            mark: NESTED_CARRIER_MARK,
            ..OUTER
        };
        let mut connected_without_tunnel = plan(&HOME_RANGES, None, connected()).blocked();
        connected_without_tunnel.mullvad = connected();
        for permissions in [
            Permissions::of(&connected_without_tunnel),
            up(nested(), connected()),
        ] {
            assert!(passes(&permissions, lookup));
            for other in [
                Packet {
                    into: LAN,
                    ..lookup
                },
                Packet {
                    into: HOME,
                    ..lookup
                },
                Packet { port: 80, ..lookup },
                Packet {
                    to: "192.168.50.53",
                    ..lookup
                },
                Packet {
                    mark: DIRECT_CARRIER_MARK,
                    ..lookup
                },
            ] {
                assert!(!passes(&permissions, other));
            }
        }
        for mullvad in [MullvadState::Off, MullvadState::Blocked] {
            assert!(!passes(&up(nested(), mullvad), lookup));
        }
    }

    /// At home the server's address may be a private one, or a range may be very wide.
    #[test]
    fn the_server_may_be_inside_a_private_range() {
        let wide = [("128.0.0.0/1", Path::WireGuard)];
        let wide = Permissions::of(&plan(&wide, Some(direct()), MullvadState::Off));
        assert!(passes(&wide, OUTER));
        assert!(!passes(&wide, Packet { mark: 0, ..OUTER }));
    }

    fn confirmed(interface: InterfaceIndex, count: u64) -> Confirmed {
        Confirmed {
            interface,
            count: Some(count),
            connection: Connection::default(),
        }
    }

    /// The range is on this machine's network and at home.
    fn on_the_lan(range: &str, connection: Confirmed) -> Permissions {
        let local = Path::Local(LocalPath {
            connection,
            gateway: None,
        });
        let paths = [(range, local), HOME_RANGES[1]];
        Permissions::of(&plan(&paths, Some(direct()), connected()))
    }

    const TO_LAN: Packet = Packet {
        into: LAN,
        from: "192.168.50.100",
        ..TO_HOME
    };

    #[test]
    fn a_local_range_only_enters_the_network_it_is_permitted_for() {
        let open = on_the_lan("192.168.50.0/25", confirmed(LAN_INDEX, 7));
        assert!(passes(&open, TO_LAN));
        assert!(passes_chain(&open, Chain::Forward, &TO_LAN));
        for into in [HOME, MULLVAD] {
            assert!(!passes(&open, Packet { into, ..TO_LAN }));
        }
        let beside = Packet {
            to: "192.168.50.200",
            ..TO_LAN
        };
        // Not in the plan, so not private.
        assert!(passes(&open, beside));
        // The other range still goes into the tunnel.
        assert!(passes(&open, TO_HOME6));
        let lan6 = Packet {
            into: LAN,
            ..TO_HOME6
        };
        assert!(!passes(&open, lan6));

        let other = on_the_lan("192.168.50.0/25", confirmed(InterfaceIndex(4), 7));
        assert!(!passes(&other, TO_LAN));
    }

    /// The table with the marks goes with the process, the other one stays.
    #[test]
    fn a_local_range_is_blocked_when_the_process_has_ended() {
        let open = on_the_lan("192.168.50.0/25", confirmed(LAN_INDEX, 7));
        for chain in [Chain::Output, Chain::Forward, Chain::Leaving] {
            assert!(passes_chain(&open, chain, &TO_LAN));
            assert!(!passes_without_marks(&open, chain, &TO_LAN));
            let marked = Packet {
                mark: 0x5,
                ..TO_LAN
            };
            assert!(!passes_without_marks(&open, chain, &marked));
        }
        assert_eq!(down().local_marks(), []);
    }

    /// Mullvad's rules and those for listed names compare the whole mark.
    #[test]
    fn a_local_range_leaves_excluded_apps_and_listed_names_their_marks() {
        let mut open = on_the_lan("192.168.50.0/25", confirmed(LAN_INDEX, 7));
        let picked = |permissions: &Permissions, packet: Packet| {
            let marks = permissions.local_marks();
            let chains = [Chain::Output, Chain::Leaving];
            chains.map(|chain| decision(&marks, chain, &packet))
        };
        let excluded = Packet {
            mark: EXCLUDED_MARK,
            connection_mark: EXCLUDED_CONNECTION_MARK,
            ..TO_LAN
        };
        let listed = Packet {
            mark: DNS_LISTED_MARK,
            ..TO_LAN
        };
        assert_eq!(picked(&open, listed), [Some(Action::Accept); 2]);
        assert!(!passes(&open, listed), "they are for the tunnel only");
        open.excluded_apps = Some(ExcludedApps { to_mark: None });
        assert_eq!(picked(&open, excluded), [Some(Action::Accept); 2]);
        assert!(passes(&open, excluded));
        let bit = Some(Action::AddMark(LOCAL_MARK_BIT));
        assert_eq!(picked(&open, TO_LAN), [bit; 2]);
    }

    /// At home, the server that the tunnel connects to is in the range of the Local rule.
    #[test]
    fn a_local_range_does_not_change_what_marked_packets_may_do() {
        let server = SocketAddr::new("192.168.50.20".parse().unwrap(), 51820);
        let outer = |mark| Packet {
            into: LAN,
            to: "192.168.50.20",
            port: 51820,
            mark,
            ..TO_LAN
        };
        let open = |carrier| {
            let local = Path::Local(LocalPath {
                connection: confirmed(LAN_INDEX, 7),
                gateway: None,
            });
            let paths = [("192.168.50.0/24", local)];
            Permissions::of(&plan(&paths, Some(carrier), connected()))
        };
        let direct = open(Carrier::Direct { endpoint: server });
        assert!(passes(&direct, outer(DIRECT_CARRIER_MARK)));
        let other_port = Packet {
            port: 53,
            ..outer(DIRECT_CARRIER_MARK)
        };
        assert!(!passes(&direct, other_port));
        let nested = open(Carrier::ThroughMullvad { endpoint: server });
        assert!(!passes(&nested, outer(NESTED_CARRIER_MARK)));
        assert!(!passes(&nested, outer(DIRECT_CARRIER_MARK)));
        for permissions in [direct, nested] {
            assert!(passes(&permissions, outer(0)));
        }
    }

    #[test]
    fn a_permission_ends_with_its_connection() {
        let now = on_the_lan("192.168.50.0/24", confirmed(LAN_INDEX, 7));
        let narrower = on_the_lan("192.168.50.0/27", confirmed(LAN_INDEX, 7));
        assert!(passes(&now.restricted_to(&narrower), TO_LAN));
        let next = on_the_lan("192.168.50.0/24", confirmed(LAN_INDEX, 8));
        let between = now.restricted_to(&next);
        assert!(!passes(&between, TO_LAN));
        assert_eq!(between.connections(), []);
        assert_eq!(next.connections(), [confirmed(LAN_INDEX, 8)]);
        assert!(!passes(&now.restricted_to(&down()), TO_LAN));
        let without = next.only_with(|connection| connection.count == Some(7));
        assert_eq!(without.local_ranges(), []);
        assert!(!passes(&without, TO_LAN));
    }

    const ROUTER: &str = "192.168.50.1";
    const MULLVADS_DNS: &str = "10.64.0.1";
    const PUBLIC_DNS: &str = "192.0.2.53";

    /// On a network that uses the same range as home.
    fn with_dns(mullvad: MullvadState) -> Permissions {
        let mut plan = plan(&HOME_RANGES, Some(direct()), mullvad);
        plan.dns = Some(DnsRedirect {
            advertised: vec![
                ROUTER.parse().unwrap(),
                MULLVADS_DNS.parse().unwrap(),
                "fe80::1".parse().unwrap(),
            ],
            direct: vec![ROUTER.parse().unwrap()],
            asks_any: false,
            is_left: false,
            is_answered: true,
            resolved: None,
            tunnel_server: Some(PUBLIC_DNS.parse().unwrap()),
            home_servers: vec![],
            networks: vec![LAN_INDEX],
            only_over: None,
        });
        Permissions::of(&plan)
    }

    /// The network that is home hands out this server.
    fn with_home_server(address: &str, connection: Confirmed, mullvad: MullvadState) -> SystemPlan {
        let mut plan = plan(&[("192.168.50.0/24", Path::Blocked)], None, mullvad);
        let local = LocalPath {
            connection,
            gateway: None,
        };
        plan.dns = Some(DnsRedirect {
            is_answered: true,
            home_servers: vec![HomeServer {
                address: address.parse().unwrap(),
                local,
            }],
            ..DnsRedirect::default()
        });
        plan
    }

    /// In one of the ranges and outside of them.
    #[test]
    fn a_server_at_home_gets_listed_names_and_nothing_else_for_as_long_as_the_connection_lasts() {
        for server in ["192.168.50.53", ROUTER] {
            let ask = question(server, DNS_LISTED_MARK);
            for mullvad in [MullvadState::Off, MullvadState::Blocked, connected()] {
                let connection = confirmed(LAN_INDEX, 7);
                let plan = with_home_server(server, connection, mullvad.clone());
                assert_eq!(plan.check(), Ok(()));
                let on = Permissions::of(&plan);
                assert!(passes(&on, ask));
                for other in [
                    Packet { into: HOME, ..ask },
                    Packet {
                        into: MULLVAD,
                        ..ask
                    },
                    Packet { port: 443, ..ask },
                    Packet {
                        to: "192.168.50.54",
                        ..ask
                    },
                ] {
                    assert!(!passes(&on, other));
                }
                let without = Permissions::of(&plan.blocked());
                // For everybody else the address is what it would be without.
                let of_an_app = Packet { mark: 0, ..ask };
                assert_eq!(passes(&on, of_an_app), passes(&without, of_an_app));
                assert!(!passes(&without, ask));

                // The kernel guards it, and Mullvad's table lets nothing but the mark through.
                assert_eq!(on.connections(), [connection]);
                assert_eq!(on.local_ranges().len(), 1);
                let openings = on.openings();
                assert_eq!(openings, plan.openings());
                assert!(openings.local.ranges.is_empty() && openings.local.dns_fwmark == 0);
                assert_eq!(openings.local.dns_servers_fwmark, DNS_LISTED_MARK);
                assert!(!passes(&on.clone().only_with(|_| false), ask));
                let next = with_home_server(server, confirmed(LAN_INDEX, 8), mullvad);
                assert!(!passes(&on.restricted_to(&Permissions::of(&next)), ask));
                assert!(passes(&on.restricted_to(&on), ask));
            }
        }
    }

    /// The rules of the two tables, which have no chain in common.
    fn both_for_dns(permissions: &Permissions) -> Vec<Rule> {
        let refusals = permissions.dns_rules().unwrap();
        [refusals, permissions.redirect_rules()].concat()
    }

    /// Whatever would refuse it after that, such as the block into the tunnel, can't end a connection.
    #[test]
    fn a_dns_connection_from_before_ends_before_anything_else_is_looked_at() {
        let permissions = with_dns(MullvadState::Off);
        let rules = permissions.rules();
        let out = rules.iter().filter(|rule| rule.chain == Chain::Output);
        let out: Vec<_> = out.collect();
        for server in &permissions.dns.as_ref().unwrap().advertised {
            let of_apps = [Match::Mark(0), Match::To((*server).into())];
            let ends = |rule: &&Rule| {
                let is_theirs = of_apps.iter().all(|one| rule.matches.contains(one));
                is_theirs && rule.action == Action::Reset
            };
            let end = out.iter().position(ends).expect("there is one for each");
            let to_range = |rule: &&Rule| {
                let mut matches = rule.matches.iter();
                rule.action == Action::Block
                    && matches.any(|one| matches!(one, Match::To(range) if range.contains(*server)))
            };
            assert!(
                out.iter()
                    .position(to_range)
                    .is_none_or(|block| end < block)
            );
        }
    }

    #[test]
    fn without_a_forwarder_questions_are_refused_and_not_redirected() {
        let mut permissions = with_dns(MullvadState::Off);
        permissions.dns.as_mut().unwrap().is_answered = false;
        assert_eq!(permissions.redirect_rules(), []);
        assert!(!passes(&permissions, question(ROUTER, 0)));
        let between = with_dns(MullvadState::Off).restricted_to(&permissions);
        assert_eq!(between.redirect_rules(), []);
    }

    /// Or a question would be neither redirected nor let through for a moment, and lost.
    #[test]
    fn questions_are_redirected_until_nothing_refuses_them() {
        let before = with_dns(MullvadState::Off);
        let mut after = before.clone();
        after.dns = after.dns.map(DnsRedirect::with_last_answers_only);
        let between = before.restricted_to(&after);
        assert_eq!(between.redirect_rules(), before.redirect_rules());
        // And from when something refuses them.
        let between = Permissions::default().restricted_to(&before);
        assert_eq!(between.redirect_rules(), before.redirect_rules());
        let is_about_new_questions = |rule: &Rule| matches!(rule.action, Action::Redirect(_));
        let left = after.redirect_rules();
        assert!(!left.is_empty() && !left.iter().any(is_about_new_questions));
        // Except for the forwarder's own, which would come back to it.
        let redirected = Match::ConnectionMark(DNS_REDIRECTED_MARK);
        let mut refusals = after.dns_rules().unwrap().into_iter();
        assert!(
            refusals.all(|rule| {
                rule.action == Action::Accept || rule.matches.contains(&redirected)
            })
        );
    }

    #[test]
    fn what_another_process_has_left_stays_until_a_whole_plan_replaces_it() {
        let known = with_dns(MullvadState::Off);
        let mut left = known.clone();
        left.dns.as_mut().unwrap().is_left = true;
        for unknown in [
            &left,
            &left.restricted_to(&known),
            &known.restricted_to(&left),
        ] {
            assert_eq!(unknown.dns_rules(), None);
            assert_eq!(unknown.redirect_rules(), []);
        }
        assert!(known.dns_rules().is_some());
    }

    #[test]
    fn open_connections_of_systemd_resolved_end_when_it_is_refused() {
        let gate = |refuses, resets| ResolvedGate {
            user: 990,
            run: None,
            refuses,
            resets,
            open_to: vec![],
            closed_to: vec![],
            is_split: true,
            plain: vec![],
        };
        for (refuses, resets, expected) in [
            (true, false, [Action::Block, Action::Reset]),
            (false, true, [Action::Drop, Action::Reset]),
            (false, false, [Action::Drop, Action::Drop]),
        ] {
            let rules = resolved_rules(&gate(refuses, resets));
            let found = [Protocol::Udp, Protocol::Tcp].map(|protocol| {
                let all = [Match::User(990), Match::Protocol(protocol)];
                let mut of_all = rules.iter();
                let of_all = of_all.find(|rule| rule.chain == Chain::Output && rule.matches == all);
                of_all.unwrap().action
            });
            assert_eq!(found, expected);
        }
    }

    #[test]
    fn between_two_plans_systemd_resolved_asks_only_where_both_let_it() {
        let run = |number| ControlGroup { number, level: 2 };
        let gate = |number, servers: &[&str]| ResolvedGate {
            user: 990,
            run: Some(run(number)),
            refuses: false,
            resets: false,
            closed_to: vec![],
            is_split: true,
            plain: vec![],
            open_to: servers.iter().map(|one| one.parse().unwrap()).collect(),
        };
        let now = || Some(gate(1, &["192.0.2.1:853", "192.0.2.2:853"]));
        let next = |number| Some(gate(number, &["192.0.2.2:853", "192.0.2.3:853"]));
        let between = restricted_gate(now(), next(1)).unwrap();
        assert!(between == gate(1, &["192.0.2.2:853"]));
        assert_eq!(restricted_gate(now(), next(2)).unwrap().run, None);
        assert!(restricted_gate(None, next(2)) == next(2));
        assert!(restricted_gate(now(), None) == now());
    }

    fn question(to: &'static str, mark: u32) -> Packet {
        Packet {
            into: LAN,
            from: "192.168.50.100",
            to,
            port: 53,
            mark,
            connection_mark: 0,
        }
    }

    #[test]
    fn apps_that_ask_an_advertised_server_reach_the_forwarder() {
        let rules = both_for_dns(&with_dns(connected()));
        let redirected = |to, mark| decision(&rules, Chain::OwnQueries, &question(to, mark));
        let to_forwarder = |address: &str| Some(Action::Redirect(address.parse().unwrap()));
        for server in [ROUTER, MULLVADS_DNS] {
            assert_eq!(redirected(server, 0), to_forwarder("192.0.0.53"));
            // Or it would ask itself.
            for own in DNS_MARKS {
                assert_eq!(redirected(server, own), Some(Action::Accept));
            }
        }
        let over_ipv6 = Packet {
            from: "fe80::2",
            ..question("fe80::1", 0)
        };
        let decision = decision(&rules, Chain::OwnQueries, &over_ipv6);
        assert_eq!(decision, to_forwarder("fd6b:7274:656b::53"));
        assert_eq!(redirected(PUBLIC_DNS, 0), None);
        assert_eq!(both_for_dns(&up(direct(), connected())), []);
    }

    /// The server is a public one, in no private range.
    #[test]
    fn listed_names_are_asked_only_in_the_tunnel_and_others_reach_the_server_as_usual() {
        let ask = Packet {
            into: HOME,
            from: "10.50.0.2",
            ..question(PUBLIC_DNS, DNS_LISTED_MARK)
        };
        let of_an_app = question(PUBLIC_DNS, 0);
        for mullvad in [MullvadState::Off, MullvadState::Blocked, connected()] {
            let on = with_dns(mullvad.clone());
            assert!(passes(&on, ask));
            // Neither another server, another port, nor another way.
            for other in [
                Packet { into: LAN, ..ask },
                Packet {
                    into: MULLVAD,
                    ..ask
                },
                Packet { port: 443, ..ask },
                Packet {
                    to: "192.168.50.53",
                    ..ask
                },
                Packet {
                    from: "192.168.50.100",
                    ..ask
                },
            ] {
                assert!(!passes(&on, other));
            }
            // Only the mark gets there through the tunnel.
            assert!(!passes(&on, Packet { mark: 0, ..ask }));
            assert!(passes(&on, of_an_app));

            let mut off = plan(&[("192.168.50.0/24", Path::Blocked)], None, mullvad);
            off.dns = on.dns.clone();
            let off = Permissions::of(&off);
            for into in [HOME, LAN, MULLVAD] {
                assert!(!passes(&off, Packet { into, ..ask }), "{into}");
            }
            assert!(passes(&off, of_an_app));
        }
        // The next plan may have another server.
        let mut other = with_dns(MullvadState::Off);
        other.dns.as_mut().unwrap().tunnel_server = None;
        let between = with_dns(MullvadState::Off).restricted_to(&other);
        assert!(!passes(&between, ask));
        assert!(!passes(&down(), ask), "without split DNS");
    }

    #[test]
    fn a_question_with_the_mark_but_without_the_forwarders_address_is_refused() {
        let marked = |to| Packet {
            connection_mark: DNS_REDIRECTED_MARK,
            ..question(to, 0)
        };
        for mullvad in [MullvadState::Off, MullvadState::Blocked, connected()] {
            let on = with_dns(mullvad);
            let mut killed = on.clone();
            killed.dns.as_mut().unwrap().is_answered = false;
            for permissions in [on, killed] {
                for server in [PUBLIC_DNS, MULLVADS_DNS] {
                    assert!(!passes_chain(&permissions, Chain::Output, &marked(server)));
                }
                let redirected = marked("192.0.0.53");
                assert!(passes_chain(&permissions, Chain::Output, &redirected));
            }
        }
    }

    #[test]
    fn an_answer_gets_a_source_of_this_machine_and_the_servers_again() {
        let rules = with_dns(MullvadState::Off).redirect_rules();
        let of = |chain| {
            let rules = rules.iter().filter(move |rule| rule.chain == chain);
            rules.map(|rule| {
                assert!(rule.matches.contains(&Match::IsAnswer), "{rule:?}");
                let mark = Match::ConnectionMark(DNS_REDIRECTED_MARK);
                assert!(rule.matches.contains(&mark), "{rule:?}");
                rule.action
            })
        };
        let before = [
            Action::WriteSource(DNS_REDIRECT_ADDRESS4.into()),
            Action::WriteSource(DNS_REDIRECT_ADDRESS6.into()),
        ];
        assert_eq!(Vec::from_iter(of(Chain::AnswersBeforeOthers)), before);
        let after = [IpFamily::V4, IpFamily::V6].map(Action::WriteServerAsSource);
        assert_eq!(Vec::from_iter(of(Chain::AnswersAfterOthers)), after);
    }

    /// The kernel redirects only new connections.
    #[test]
    fn what_still_points_at_an_advertised_server_is_refused() {
        let permissions = with_dns(connected());
        for into in [LAN, MULLVAD] {
            let old = |to| Packet {
                into,
                ..question(to, 0)
            };
            assert!(!passes(&permissions, old(MULLVADS_DNS)));
            assert!(!passes_chain(
                &permissions,
                Chain::Forward,
                &old(MULLVADS_DNS)
            ));
            assert!(passes(&permissions, old(PUBLIC_DNS)));
            let web = Packet {
                port: 443,
                ..old(MULLVADS_DNS)
            };
            assert!(passes(&permissions, web));
        }
    }

    #[test]
    fn the_forwarder_reaches_the_networks_own_server_inside_a_private_range() {
        let ask = question(ROUTER, DNS_DIRECT_MARK);
        for mullvad in [MullvadState::Off, connected()] {
            let permissions = with_dns(mullvad);
            assert!(passes(&permissions, ask));
            for other in [
                Packet { mark: 0, ..ask },
                Packet { port: 80, ..ask },
                Packet { into: HOME, ..ask },
                question("192.168.50.20", DNS_DIRECT_MARK),
                question(PUBLIC_DNS, DNS_DIRECT_MARK),
            ] {
                assert!(!passes(&permissions, other));
            }
        }
        // An old forwarder, or one of a plan that is over.
        assert!(!passes(&up(direct(), connected()), ask));
        assert!(!passes(&down(), ask));
    }

    /// It passes a question on to whatever server the system has chosen.
    #[test]
    fn the_forwarder_asks_any_server_but_none_in_a_private_range() {
        let mut permissions = with_dns(MullvadState::Off);
        permissions.dns.as_mut().unwrap().asks_any = true;
        for (server, is_asked) in [(PUBLIC_DNS, true), (ROUTER, true), ("192.168.50.20", false)] {
            let ask = question(server, DNS_DIRECT_MARK);
            assert_eq!(passes(&permissions, ask), is_asked, "{server}");
            assert!(!passes(&permissions, Packet { into: HOME, ..ask }));
        }
        let between = permissions.restricted_to(&with_dns(MullvadState::Off));
        assert!(!passes(&between, question(PUBLIC_DNS, DNS_DIRECT_MARK)));
    }

    /// To the device at home and to the network's DNS server, on the plain network.
    #[test]
    fn excluded_apps_use_the_plain_network_and_nothing_private() {
        let of_an_app = |mark| Packet {
            into: LAN,
            from: "192.168.50.100",
            connection_mark: mark,
            ..TO_HOME
        };
        let excluded = of_an_app(EXCLUDED_CONNECTION_MARK);
        let to_dns = Packet {
            connection_mark: EXCLUDED_CONNECTION_MARK,
            ..question(ROUTER, EXCLUDED_MARK)
        };
        let to_mark = Some(AppGroup::Cgroup(7));
        for (mullvad, to_mark) in [(MullvadState::Off, to_mark), (connected(), None)] {
            let mut skipping = with_dns(mullvad);
            assert!(!passes(&skipping, excluded), "they use the private paths");
            assert!(!passes(&skipping, to_dns));
            skipping.excluded_apps = Some(ExcludedApps { to_mark });
            assert!(passes(&skipping, excluded));
            assert!(passes(&skipping, to_dns));
            let redirected = decision(&both_for_dns(&skipping), Chain::OwnQueries, &to_dns);
            assert_eq!(
                redirected,
                Some(Action::Accept),
                "it asks the server itself"
            );
            assert!(!passes(&skipping, of_an_app(0)), "others still can't");

            // Neither into the tunnel, nor with an address from there.
            for wrong in [
                Packet {
                    into: HOME,
                    ..excluded
                },
                Packet {
                    from: "10.50.0.2",
                    ..excluded
                },
            ] {
                assert!(!passes_chain(&skipping, Chain::Leaving, &wrong));
            }
            let rules = skipping.rules();
            let marks = rules.iter().filter(|rule| rule.action == Action::Exclude);
            assert_eq!(marks.count(), usize::from(to_mark.is_some()));
            // Until the next plan is in place, only what both allow.
            let mut next = skipping.clone();
            next.excluded_apps = None;
            assert!(!passes(&skipping.restricted_to(&next), excluded));
            assert!(!passes(&next.restricted_to(&skipping), excluded));
        }
    }

    /// `OTHER` is a server that nobody has told about yet.
    #[test]
    fn no_question_leaves_into_a_network_that_nobody_has_looked_at() {
        const OTHER: &str = "192.0.2.77";
        let to_other = question(OTHER, 0);
        let only_over = |sources: &[&str]| {
            let outlets = sources.iter().map(|source| Outlet {
                interface: LAN_INDEX,
                source: Some(source.parse().unwrap()),
            });
            let mut permissions = with_dns(MullvadState::Off);
            permissions.dns.as_mut().unwrap().only_over = Some(outlets.collect());
            permissions
        };
        let asks = |permissions: &Permissions, chain, packet| {
            decision(&both_for_dns(permissions), chain, &packet)
        };
        let settled = only_over(&[to_other.from]);
        // The network has just come, or has given out another address.
        let mut held = vec![only_over(&[]), only_over(&["192.168.50.101"])];
        held.push(settled.restricted_to(&held[1]));
        held.push(held[0].restricted_to(&settled));
        held.push(held[0].restricted_to(&with_dns(MullvadState::Off)));
        let redirect = Action::Redirect(DNS_REDIRECT_ADDRESS4.into());
        for permissions in &held {
            let asks = |chain, packet| asks(permissions, chain, packet);
            assert_eq!(asks(Chain::OwnQueries, to_other), Some(redirect));
            assert_eq!(asks(Chain::Output, to_other), Some(Action::Block));
            // The forwarder itself, tunnels, and what is no question.
            for mark in [DNS_DIRECT_MARK, DIRECT_CARRIER_MARK, EXCLUDED_MARK] {
                for chain in [Chain::OwnQueries, Chain::Output] {
                    let own = asks(chain, question(OTHER, mark));
                    assert_eq!(own, Some(Action::Accept), "{mark:x}");
                }
            }
            let redirected = Packet {
                to: "10.99.99.1",
                connection_mark: DNS_REDIRECTED_MARK,
                ..to_other
            };
            assert_eq!(asks(Chain::Output, redirected), Some(Action::Accept));
            let web = Packet {
                port: 443,
                ..to_other
            };
            assert_eq!(asks(Chain::OwnQueries, web), None);
            assert_eq!(asks(Chain::Output, web), None);
        }
        assert_eq!(
            asks(&held[0], Chain::Forward, to_other),
            Some(Action::Block)
        );

        for chain in [Chain::OwnQueries, Chain::Output, Chain::Forward] {
            assert_eq!(asks(&settled, chain, to_other), Some(Action::Accept));
        }
        // What is known to be a network's server is still the forwarder's.
        let to_router = question(ROUTER, 0);
        assert_eq!(asks(&settled, Chain::OwnQueries, to_router), Some(redirect));
        assert_eq!(
            asks(&settled, Chain::Forward, to_router),
            Some(Action::Block)
        );
    }

    #[test]
    fn excluded_apps_stay_excluded_while_mullvad_takes_over_their_marks() {
        let group = AppGroup::Cgroup(7);
        let skipping = |mullvad, to_mark| Permissions {
            excluded_apps: Some(ExcludedApps { to_mark }),
            ..with_dns(mullvad)
        };
        let off = skipping(MullvadState::Off, Some(group));
        let on = skipping(connected(), None);
        let to_dns = Packet {
            connection_mark: EXCLUDED_CONNECTION_MARK,
            ..question(ROUTER, EXCLUDED_MARK)
        };
        for between in [off.restricted_to(&on), on.restricted_to(&off)] {
            assert_eq!(between.excluded_apps.unwrap().to_mark, Some(group));
            assert!(passes(&between, to_dns));
            let redirected = decision(&both_for_dns(&between), Chain::OwnQueries, &to_dns);
            assert_eq!(redirected, Some(Action::Accept));
        }
    }

    #[test]
    fn excluded_apps_keep_no_address_of_a_tunnel_that_goes() {
        let skipping = |permissions| Permissions {
            excluded_apps: Some(ExcludedApps { to_mark: None }),
            ..permissions
        };
        let up = skipping(up(direct(), connected()));
        let down = skipping(down());
        for packet in [TO_HOME, TO_HOME6] {
            let from_before = Packet {
                into: LAN,
                connection_mark: EXCLUDED_CONNECTION_MARK,
                ..packet
            };
            for between in [up.restricted_to(&down), down.restricted_to(&up)] {
                assert!(!passes_chain(&between, Chain::Leaving, &from_before));
            }
        }
    }

    /// It asks for our hardware address with its own one as the sender.
    #[test]
    fn a_server_inside_a_private_range_can_find_this_machine() {
        const SERVER: &str = "fd50:0:50::1";
        let mut plan = plan(&HOME_RANGES, Some(direct()), MullvadState::Off);
        plan.dns = Some(DnsRedirect {
            direct: vec![SERVER.parse().unwrap(), ROUTER.parse().unwrap()],
            ..DnsRedirect::default()
        });
        let discovery: Vec<_> = Permissions::of(&plan)
            .rules()
            .into_iter()
            .filter(|rule| rule.matches.contains(&Match::NeighborDiscovery))
            .collect();
        let to_server = [Match::To(SERVER.parse().unwrap()), Match::NeighborDiscovery];
        let expected = [Chain::Output, Chain::Leaving].map(|chain| Rule {
            chain,
            matches: to_server.clone().into(),
            action: Action::AcceptAndTakeOffMark(LOCAL_MARK_BIT),
        });
        assert_eq!(discovery, expected);
    }

    /// Without the link, the redirected query would follow the default route.
    #[test]
    fn a_redirected_query_never_leaves_this_machine() {
        for permissions in [down(), with_dns(MullvadState::Off)] {
            for to in ["192.0.0.53", "fd6b:7274:656b::53"] {
                let query = question(to, 0);
                assert!(!passes_chain(&permissions, Chain::Leaving, &query));
                let here = Packet {
                    into: "lo",
                    ..query
                };
                assert!(passes_chain(&permissions, Chain::Leaving, &here));
            }
        }
    }

    #[test]
    fn nobody_outside_can_use_the_forwarder() {
        let permissions = with_dns(connected());
        let rules = both_for_dns(&permissions);
        let forwarded: Vec<_> = rules
            .iter()
            .filter(|rule| rule.chain == Chain::ForwardedQueries)
            .collect();
        let strangers = [
            Match::ArrivingOn(LAN_INDEX),
            Match::ArrivingFrom(HOME.to_owned()),
            Match::ArrivingFrom(MULLVAD.to_owned()),
        ];
        for (rule, stranger) in forwarded.iter().zip(strangers) {
            assert_eq!(rule.matches, [stranger]);
            assert_eq!(rule.action, Action::Accept);
        }
        assert!(matches!(forwarded[3].action, Action::Redirect(_)));

        // Neither at its own addresses.
        let arriving = permissions.rules();
        let blocked = arriving
            .iter()
            .filter(|rule| rule.chain == Chain::Arriving && rule.action == Action::Block);
        assert_eq!(blocked.count(), 2);
    }

    /// Packets that `after` lets through and `before` does not.
    fn opened(before: &Permissions, after: &Permissions) -> usize {
        let addresses = [
            "192.168.50.20",
            "192.168.60.20",
            "192.0.2.80",
            "198.51.100.22",
            ROUTER,
        ];
        let marks = [
            0,
            DIRECT_CARRIER_MARK,
            NESTED_CARRIER_MARK,
            DNS_DIRECT_MARK,
            DNS_LISTED_MARK,
        ];
        let ports = [51820, DNS];
        let mut opened = 0;
        for into in EVERY_WAY {
            for to in addresses {
                for from in ["10.50.0.2", "10.50.0.3", "192.168.1.100"] {
                    for (mark, port) in marks
                        .iter()
                        .flat_map(|mark| ports.map(|port| (*mark, port)))
                    {
                        let packet = Packet {
                            into,
                            from,
                            to,
                            port,
                            mark,
                            connection_mark: 0,
                        };
                        opened += usize::from(passes(after, packet) && !passes(before, packet));
                    }
                }
            }
        }
        opened
    }

    #[test]
    fn restricting_opens_nothing_and_ends_what_the_new_plan_forbids() {
        let later = [
            ("192.168.50.0/24", Path::WireGuard),
            ("192.168.60.0/24", Path::WireGuard),
        ];
        let half = [("192.168.50.0/25", Path::WireGuard)];
        let states = [
            Permissions::default(),
            down(),
            up(direct(), MullvadState::Off),
            up(nested(), connected()),
            up(nested(), MullvadState::Blocked),
            with_dns(connected()),
            Permissions::of(&plan(&later, Some(direct()), connected())),
            Permissions::of(&plan(&half, Some(direct()), connected())),
            on_the_lan("192.168.50.0/24", confirmed(LAN_INDEX, 7)),
            on_the_lan("192.168.50.0/25", confirmed(LAN_INDEX, 7)),
            on_the_lan("192.168.50.0/24", confirmed(LAN_INDEX, 8)),
            Permissions::of(&with_home_server(
                ROUTER,
                confirmed(LAN_INDEX, 7),
                connected(),
            )),
        ];
        for now in &states {
            for next in &states {
                let between = now.restricted_to(next);
                assert_eq!(opened(now, &between), 0, "{now:?} -> {next:?}");
                assert_eq!(opened(next, &between), 0, "{now:?} -> {next:?}");
            }
            assert_eq!(&now.restricted_to(now), now);
        }
        assert_eq!(
            with_dns(connected())
                .restricted_to(&Permissions::default())
                .dns
                .unwrap()
                .direct,
            [] as [IpAddr; 0]
        );
        // The check itself sees an opening.
        assert_ne!(opened(&down(), &up(direct(), MullvadState::Off)), 0);
    }

    #[test]
    fn a_tunnel_that_stays_keeps_working_while_the_plan_changes() {
        let now = up(direct(), MullvadState::Off);
        let next = up(direct(), connected());
        assert!(passes(&now.restricted_to(&next), TO_HOME));
        assert!(passes(&now.restricted_to(&next), OUTER));
    }

    #[test]
    fn another_address_from_home_is_not_accepted_early() {
        let now = up(direct(), MullvadState::Off);
        let mut next = plan(&HOME_RANGES, Some(direct()), MullvadState::Off);
        next.tunnel.as_mut().unwrap().addresses = vec!["10.50.0.3".parse().unwrap()];
        let between = now.restricted_to(&Permissions::of(&next));
        assert!(!passes(&between, TO_HOME));
        assert!(!passes(
            &between,
            Packet {
                from: "10.50.0.3",
                ..TO_HOME
            }
        ));
    }

    #[test]
    fn common_ranges_are_the_narrower_ones() {
        let ranges = |list: &[&str]| -> Vec<IpNetwork> {
            list.iter().map(|range| range.parse().unwrap()).collect()
        };
        let one = ranges(&["10.0.0.0/8", "192.168.50.0/25", "fd50::/64"]);
        let other = ranges(&["10.50.0.0/24", "192.168.50.0/24", "fd51::/64"]);
        assert_eq!(
            common_ranges(&one, &other),
            ranges(&["10.50.0.0/24", "192.168.50.0/25"])
        );
    }

    #[test]
    fn openings_match_the_plans() {
        for (carrier, mullvad) in [
            (direct(), connected()),
            (direct(), MullvadState::Off),
            (nested(), connected()),
        ] {
            let plan = plan(&HOME_RANGES, Some(carrier), mullvad);
            assert_eq!(Permissions::of(&plan).openings(), plan.openings());
        }
        let mut local = plan(&HOME_RANGES, None, MullvadState::Blocked);
        local.paths[0].1 = Path::Local(LocalPath {
            connection: confirmed(LAN_INDEX, 7),
            gateway: None,
        });
        assert_eq!(Permissions::of(&local).openings(), local.openings());
        assert_eq!(down().openings(), Openings::default());
    }

    /// Only about what arrives, and only what belongs to the network itself.
    #[test]
    fn a_network_with_a_private_range_can_tell_this_machine_what_it_needs() {
        let rules = down().network_rules();
        let from = |kind| {
            let not_tunnel = Match::NotArrivingFrom(HOME.to_owned());
            let range = Match::FromRange("192.168.50.0/24".parse().unwrap());
            Rule {
                chain: Chain::Arriving,
                matches: vec![not_tunnel, range, kind],
                action: Action::Mark(DNS_DIRECT_MARK),
            }
        };
        assert_eq!(rules, [from(Match::Related), from(Match::DhcpAnswer)]);
        let mut local = plan(&HOME_RANGES, None, MullvadState::Blocked);
        let (range, path) = &mut local.paths[0];
        *path = Path::Local(LocalPath {
            connection: confirmed(LAN_INDEX, 7),
            gateway: None,
        });
        let error = Rule {
            chain: Chain::Arriving,
            matches: vec![Match::ArrivingOn(LAN_INDEX), Match::RelatedTo(*range)],
            action: Action::Mark(DNS_DIRECT_MARK),
        };
        let last = Permissions::of(&local).network_rules().pop();
        assert_eq!(last, Some(error));
        // Nothing with that mark goes out by itself.
        let marked = question("192.168.50.20", DNS_DIRECT_MARK);
        assert!(!passes(&down(), marked));
    }

    /// The connection is marked on its way out, and its answers on their way in.
    #[test]
    fn answers_from_the_server_get_the_mark_back() {
        let rules = up(direct(), connected()).rules();
        let marks_connection = Action::AcceptAndMarkConnection(DIRECT_CARRIER_MARK);
        assert!(
            rules
                .iter()
                .any(|rule| rule.chain == Chain::Output && rule.action == marks_connection)
        );
        let is_reply = |rule: &&Rule| {
            rule.chain == Chain::Arriving && rule.action == Action::Mark(DIRECT_CARRIER_MARK)
        };
        let reply = rules.iter().find(is_reply).unwrap();
        assert_eq!(reply.matches, [Match::ConnectionMark(DIRECT_CARRIER_MARK)]);
        assert_eq!(down().rules().iter().find(is_reply), None);
    }
}
