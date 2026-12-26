//! What the firewall lets pass, and the rules that follow from it. Nothing here talks to
//! the kernel, so the tests can send packets through the rules.

use crate::{
    Carrier, CarrierOpening, Confirmed, InterfaceIndex, LocalOpening, MullvadState, Openings, Path,
    SystemPlan, Tunnel,
    names::{
        DIRECT_CARRIER_MARK, DNS_DIRECT_MARK, LOCAL_MARK_BIT, NESTED_CARRIER_MARK, TUNNEL_INTERFACE,
    },
    plan::{local_openings, overlap},
};
use ipnetwork::IpNetwork;
use std::net::{IpAddr, SocketAddr};

/// Every private range and everything into the tunnel's interface is blocked, except for what
/// `tunnel` and `local` permit.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Permissions {
    private: Vec<IpNetwork>,
    /// Also without a tunnel: its interface may still be there, or already.
    interfaces: Vec<String>,
    tunnel: Option<TunnelPermission>,
    local: Vec<LocalPermission>,
    /// Mullvad's interface, while it is connected. A tunnel that goes through Mullvad looks up
    /// its server's name there, with its own mark, before it can be part of a plan.
    lookups_into: Option<String>,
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
        Permissions {
            private: plan.paths.iter().map(|(range, _)| *range).collect(),
            interfaces: vec![interface.unwrap_or(TUNNEL_INTERFACE).to_owned()],
            tunnel: plan
                .tunnel
                .as_ref()
                .map(|tunnel| TunnelPermission::of(tunnel, plan)),
            local: plan
                .local_paths()
                .map(|(range, local)| LocalPermission {
                    range,
                    connection: local.connection,
                })
                .collect(),
            lookups_into: match &plan.mullvad {
                MullvadState::Connected { interface } => Some(interface.clone()),
                MullvadState::Off | MullvadState::Blocked => None,
            },
        }
    }

    /// These ranges are blocked, and nothing is permitted.
    pub fn block(ranges: &[IpNetwork]) -> Self {
        Permissions {
            private: ranges.to_vec(),
            interfaces: vec![TUNNEL_INTERFACE.to_owned()],
            tunnel: None,
            local: vec![],
            lookups_into: None,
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
            lookups_into: common_value(&self.lookups_into, &next.lookups_into),
        }
    }

    /// What Mullvad's own table has to let through for these permissions.
    pub fn openings(&self) -> Openings {
        let carrier = self.tunnel.as_ref().and_then(|tunnel| {
            let carrier = tunnel.carrier.as_ref();
            carrier.filter(|carrier| carrier.only_into.is_none())
        });
        let local = self.local.iter().map(|local| LocalOpening {
            interface: local.connection.interface.0,
            range: local.range,
        });
        Openings {
            tunnel_interface: self.tunnel.as_ref().map(|tunnel| tunnel.interface.clone()),
            carrier: carrier.map(|carrier| CarrierOpening {
                endpoint: carrier.endpoint,
                fwmark: carrier.mark,
            }),
            local: local_openings(local.collect()),
        }
    }

    /// The connections that something is open for.
    pub fn connections(&self) -> Vec<Confirmed> {
        let mut connections = vec![];
        for local in &self.local {
            if !connections.contains(&local.connection) {
                connections.push(local.connection);
            }
        }
        connections
    }

    /// The local ranges, each with the connection it is open for.
    pub fn local_ranges(&self) -> Vec<(Confirmed, IpNetwork)> {
        let local = self.local.iter();
        local.map(|local| (local.connection, local.range)).collect()
    }

    /// The same without the local ranges of other connections.
    pub fn only_with(mut self, is_wanted: impl Fn(&Confirmed) -> bool) -> Self {
        self.local.retain(|local| is_wanted(&local.connection));
        self
    }

    /// The complete content of the table, in order.
    pub fn rules(&self) -> Vec<Rule> {
        let mut rules = vec![];
        for chain in [Chain::Output, Chain::Leaving] {
            rules.push(Rule::accept(chain, [Match::Into("lo".to_owned())]));
            rules.extend(self.carrier_rule(chain));
            rules.push(Rule::block(chain, [Match::Mark(DIRECT_CARRIER_MARK)]));
            rules.extend(self.tunnel_rules(chain));
            rules.extend(self.range_rules(chain));
            rules.extend(self.lookup_rules(chain));
            rules.push(Rule::block(chain, [Match::Mark(NESTED_CARRIER_MARK)]));
        }
        rules.extend(self.tunnel_rules(Chain::Forward));
        rules.extend(self.range_rules(Chain::Forward));
        rules.extend(self.reply_rule());
        rules
    }

    /// The content of the table that ends with this process, in order. It picks the packets that
    /// [`Self::rules`] then let into a local network.
    ///
    /// Those with a mark that has rules of its own are left to them. The home server may be in a
    /// local range, and a tunnel through Mullvad must not go there directly.
    pub fn local_marks(&self) -> Vec<Rule> {
        const OTHERS: [u32; 3] = [DIRECT_CARRIER_MARK, NESTED_CARRIER_MARK, DNS_DIRECT_MARK];
        if self.local.is_empty() {
            return vec![];
        }
        let mut rules = vec![];
        for chain in [Chain::Output, Chain::Forward, Chain::Leaving] {
            let leave = |mark| Rule::accept(chain, [Match::Mark(mark)]);
            rules.extend(OTHERS.map(leave));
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
        const DNS: u16 = 53;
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

/// Everything that is in one of the lists.
fn either<T: Clone + PartialEq>(one: &[T], other: &[T]) -> Vec<T> {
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
}

/// A rule applies when all of its matches do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Match {
    Into(String),
    IntoInterface(InterfaceIndex),
    NotInto(String),
    From(IpAddr),
    To(IpNetwork),
    ToPort(Protocol, u16),
    Mark(u32),
    /// This bit of the mark is set.
    MarkBit(u32),
    ConnectionMark(u32),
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
    Mark(u32),
    /// Set this bit of the mark, and go on.
    AddMark(u32),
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
    use crate::{Connection, LocalPath};

    /// Of the network that `LAN` leads into.
    const LAN_INDEX: InterfaceIndex = InterfaceIndex(3);
    const HOME: &str = "krtek-wg";
    const LAN: &str = "wlan0";
    const MULLVAD: &str = "wg0-mullvad";
    const EVERY_WAY: [&str; 3] = [HOME, LAN, MULLVAD];

    /// A UDP packet.
    #[derive(Clone, Copy)]
    struct Packet {
        into: &'static str,
        from: &'static str,
        to: &'static str,
        port: u16,
        mark: u32,
    }

    /// What an app at home's address sends to a home device.
    const TO_HOME: Packet = Packet {
        into: HOME,
        from: "10.50.0.2",
        to: "192.168.50.20",
        port: 7,
        mark: 0,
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
                Match::Mark(mark) => packet.mark == *mark,
                Match::MarkBit(bit) => packet.mark & bit != 0,
                Match::ConnectionMark(_) => false,
            }
        }
    }

    fn passes_chain(permissions: &Permissions, chain: Chain, packet: &Packet) -> bool {
        let mut packet = *packet;
        let marks = permissions.local_marks();
        let applies = |rule: &&Rule| rule.matches.iter().all(|one| one.applies(&packet));
        let first = marks
            .iter()
            .filter(|rule| rule.chain == chain)
            .find(applies);
        if let Some(Action::AddMark(bit)) = first.map(|rule| rule.action) {
            packet.mark |= bit;
        }
        passes_without_marks(permissions, chain, &packet)
    }

    /// As when the process has ended, and its table with it.
    fn passes_without_marks(permissions: &Permissions, chain: Chain, packet: &Packet) -> bool {
        let rules = permissions.rules();
        let deciding = rules
            .iter()
            .filter(|rule| rule.chain == chain)
            .find(|rule| rule.matches.iter().all(|matching| matching.applies(packet)));
        deciding.is_none_or(|rule| rule.action != Action::Block)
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

    /// Packets that `after` lets through and `before` does not.
    fn opened(before: &Permissions, after: &Permissions) -> usize {
        let addresses = [
            "192.168.50.20",
            "192.168.60.20",
            "192.0.2.80",
            "198.51.100.22",
        ];
        let marks = [0, DIRECT_CARRIER_MARK, NESTED_CARRIER_MARK];
        let mut opened = 0;
        for into in EVERY_WAY {
            for to in addresses {
                for from in ["10.50.0.2", "10.50.0.3", "192.168.1.100"] {
                    for mark in marks {
                        let packet = Packet {
                            into,
                            from,
                            to,
                            port: 51820,
                            mark,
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
            Permissions::of(&plan(&later, Some(direct()), connected())),
            Permissions::of(&plan(&half, Some(direct()), connected())),
            on_the_lan("192.168.50.0/24", confirmed(LAN_INDEX, 7)),
            on_the_lan("192.168.50.0/25", confirmed(LAN_INDEX, 7)),
            on_the_lan("192.168.50.0/24", confirmed(LAN_INDEX, 8)),
        ];
        for now in &states {
            for next in &states {
                let between = now.restricted_to(next);
                assert_eq!(opened(now, &between), 0, "{now:?} -> {next:?}");
                assert_eq!(opened(next, &between), 0, "{now:?} -> {next:?}");
            }
            assert_eq!(&now.restricted_to(now), now);
        }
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
        let reply = rules
            .iter()
            .find(|rule| rule.chain == Chain::Arriving)
            .unwrap();
        assert_eq!(reply.matches, [Match::ConnectionMark(DIRECT_CARRIER_MARK)]);
        assert_eq!(reply.action, Action::Mark(DIRECT_CARRIER_MARK));
        assert!(
            !down()
                .rules()
                .iter()
                .any(|rule| rule.chain == Chain::Arriving)
        );
    }
}
