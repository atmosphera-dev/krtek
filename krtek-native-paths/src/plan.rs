use crate::{
    CarrierOpening, Confirmed, InterfaceIndex, LocalOpening, LocalOpenings, Openings, Outlet,
    names::{DIRECT_CARRIER_MARK, DNS_LISTED_MARK, DNS_TUNNEL_MARK, NESTED_CARRIER_MARK},
};
use ipnetwork::IpNetwork;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};

/// Everything the system has to do for the private paths, complete each time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemPlan {
    /// Grows with every new plan. A plan never replaces a newer one.
    pub revision: u64,
    /// Every private range, disjoint, with Mullvad's reserved addresses already cut out.
    /// What is not listed here is not private and left alone.
    pub paths: Vec<(IpNetwork, Path)>,
    pub tunnel: Option<Tunnel>,
    pub mullvad: MullvadState,
    /// Only while the DNS forwarder answers.
    pub dns: Option<DnsRedirect>,
    /// `None`: the apps that are excluded from Mullvad use the private paths like all others.
    pub excluded_apps: Option<ExcludedApps>,
}

/// For the apps that are excluded from Mullvad everything is as if there were no private paths. They
/// use the plain network, also for addresses in private ranges.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExcludedApps {
    /// How to know their packets while Mullvad is off and does not mark them itself.
    pub to_mark: Option<AppGroup>,
}

/// How the kernel tells excluded apps from others. It depends on how Krtek was built.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppGroup {
    /// Class of the `net_cls` controller.
    NetClass(u32),
    /// Number of the directory of a second-version control group, directly below the root.
    Cgroup(u64),
}

/// Apps that ask one of these servers are answered by the DNS forwarder. What still reaches for
/// the server itself, over a connection from before, is refused.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct DnsRedirect {
    /// The servers that Mullvad, every network and other VPNs hand out.
    pub advertised: Vec<IpAddr>,
    /// Those of them that the forwarder asks over the plain network. It may do so also when
    /// they are in a private range.
    pub direct: Vec<IpAddr>,
    /// The forwarder also asks any other server that a question was sent to, but none in a private
    /// range.
    pub asks_any: bool,
    /// The one that the forwarder asks for listed names, only inside the tunnel of the plan. For
    /// everybody else its address is like any other, private only if it is in a private range.
    pub tunnel_server: Option<IpAddr>,
    /// Those that the forwarder asks for listed names in the network that is home, for as long as that
    /// connection lasts. Nothing but these questions gets there because of this, and they go nowhere
    /// else, whatever the ranges of the plan say about the address.
    pub home_servers: Vec<HomeServer>,
    /// Nothing about DNS is known yet, and an earlier process has left its refusals. They stay as they
    /// are until then, and nothing else of this counts.
    pub is_left: bool,
    /// There is a forwarder. Without one nothing is redirected, and what would be is refused.
    pub is_answered: bool,
    /// While systemd-resolved decides whom to ask. `None`: something else does.
    pub resolved: Option<ResolvedGate>,
    /// Every network and VPN. Containers and virtual machines may use the forwarder, but nobody who
    /// comes from there.
    pub networks: Vec<InterfaceIndex>,
    /// A question may be for a server that nobody knows of yet. Those that leave any other way go to
    /// the forwarder, too.
    pub only_over: Option<Vec<Outlet>>,
}

impl DnsRedirect {
    /// Apps ask their servers again, and nothing is refused. What was redirected before still gets its
    /// answers: the kernel would forget where they belong together with the redirection, and who has asked
    /// would wait for many seconds.
    pub fn with_last_answers_only(self) -> Self {
        DnsRedirect {
            advertised: vec![],
            resolved: None,
            only_over: None,
            ..self
        }
    }
}

/// A DNS server, and the way to it in the network that is home.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct HomeServer {
    pub address: IpAddr,
    pub local: LocalPath,
}

/// Where systemd-resolved may ask by itself. It is not enough to know who has a claim to the listed
/// names. That can change at any moment, and it uses the new one before anybody hears of it. So by
/// default it may ask nobody.
///
/// Its questions on port 53 go to the forwarder as long as there is one. This says who else gets
/// them when that was killed.
#[derive(Clone, PartialEq, Eq)]
pub struct ResolvedGate {
    /// The user that it runs as.
    pub user: u32,
    /// The one run of it that is known to ask Krtek for the listed names. `None`: none is.
    pub run: Option<ControlGroup>,
    /// The sender hears at once that it can't ask. Otherwise it goes on trying, and may get through
    /// once something is open.
    pub refuses: bool,
    /// The same only for connections: one that was held back ends with its next attempt.
    pub resets: bool,
    /// Those that have no claim to a listed name.
    pub open_to: Vec<SocketAddr>,
    /// Those with one, or that have just had one. It hears at once that it can't ask them.
    pub closed_to: Vec<SocketAddr>,
    /// Names are listed. Then the forwarder gets every question that it can look into, also where
    /// systemd-resolved may ask: what was looked up before Krtek had its claims is asked again there.
    pub is_split: bool,
    /// Servers with a port of their own that are only asked without encryption. The forwarder can look into
    /// these questions over TCP, too.
    pub plain: Vec<SocketAddr>,
}

/// A directory of the second version of control groups.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ControlGroup {
    pub number: u64,
    /// How far below the root it is.
    pub level: u32,
}

/// Addresses stay out of logs.
impl std::fmt::Debug for ResolvedGate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ResolvedGate")
            .field("run", &self.run)
            .field("refuses", &self.refuses)
            .field("resets", &self.resets)
            .field("open_to_count", &self.open_to.len())
            .field("closed_to_count", &self.closed_to.len())
            .field("is_split", &self.is_split)
            .field("plain_count", &self.plain.len())
            .finish_non_exhaustive()
    }
}

/// Where a private range goes. It never goes anywhere else.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Path {
    /// Nowhere.
    Blocked,
    /// Into the tunnel of the plan. Nowhere while the tunnel's interface is missing.
    WireGuard,
    /// Into the network that this machine is on. Nowhere once that connection has ended.
    Local(LocalPath),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct LocalPath {
    pub connection: Confirmed,
    /// The device that passes packets on. `None`: the range is directly on the network.
    pub gateway: Option<IpAddr>,
}

/// Addresses stay out of logs.
impl std::fmt::Debug for LocalPath {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LocalPath")
            .field("connection", &self.connection)
            .field("has_gateway", &self.gateway.is_some())
            .finish()
    }
}

/// The home WireGuard tunnel. Whoever runs it creates the interface, gives it `addresses` and
/// `mtu`, and brings it up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tunnel {
    pub interface: String,
    /// What the server gave out: the only source addresses that may enter the tunnel.
    pub addresses: Vec<IpAddr>,
    pub mtu: u16,
    pub carrier: Carrier,
}

/// How the tunnel's outer packets reach the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Carrier {
    /// Over the plain network, also while Mullvad is connected.
    Direct { endpoint: SocketAddr },
    /// Only inside Mullvad's tunnel. Never over the plain network, also when Mullvad's
    /// tunnel is gone.
    ThroughMullvad { endpoint: SocketAddr },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MullvadState {
    Off,
    /// Connecting, reconnecting, in the error state, or lockdown.
    Blocked,
    /// Connected, with its firewall and DNS set.
    Connected {
        interface: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanError {
    /// These two ranges share addresses, so it is not clear where those go.
    Overlap(IpNetwork, IpNetwork),
    /// A range goes into the tunnel, but the plan has none.
    NoTunnel(IpNetwork),
    /// Linux could not have an interface with this name.
    InterfaceName(String),
    /// Ranges are open for two connections of one interface, and it can only have one.
    Connections(InterfaceIndex),
    /// The gateway is no device, or has no address of the range's family.
    Gateway(IpNetwork),
}

impl std::fmt::Display for PlanError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            // The ranges are private, so they stay out of logs.
            PlanError::Overlap(..) => write!(f, "Two private ranges overlap"),
            PlanError::NoTunnel(_) => write!(f, "A range needs a tunnel the plan does not have"),
            PlanError::InterfaceName(name) => write!(f, "Not an interface name: {name:?}"),
            PlanError::Connections(InterfaceIndex(interface)) => {
                write!(f, "Interface {interface} has two connections")
            }
            PlanError::Gateway(_) => write!(f, "A range and its gateway do not fit"),
        }
    }
}

impl std::error::Error for PlanError {}

impl Carrier {
    pub fn endpoint(&self) -> SocketAddr {
        match self {
            Carrier::Direct { endpoint } | Carrier::ThroughMullvad { endpoint } => *endpoint,
        }
    }

    /// The mark the tunnel's outer socket has to carry. Without it nothing gets out.
    pub fn mark(&self) -> u32 {
        match self {
            Carrier::Direct { .. } => DIRECT_CARRIER_MARK,
            Carrier::ThroughMullvad { .. } => NESTED_CARRIER_MARK,
        }
    }
}

impl SystemPlan {
    /// No private paths at all.
    pub fn off(revision: u64) -> Self {
        SystemPlan {
            revision,
            paths: vec![],
            tunnel: None,
            mullvad: MullvadState::Off,
            dns: None,
            excluded_apps: None,
        }
    }

    /// The same plan with every range written with its first address. `192.168.50.7/24` and
    /// `192.168.50.0/24` are the same range, but not the same value.
    pub fn canonical(&self) -> Self {
        let paths = self.paths.iter();
        SystemPlan {
            paths: paths
                .map(|(range, path)| (canonical(*range), *path))
                .collect(),
            ..self.clone()
        }
    }

    pub fn is_off(&self) -> bool {
        self.paths.is_empty() && self.tunnel.is_none() && self.dns.is_none()
    }

    /// Whether the plan can be carried out as it is.
    pub fn check(&self) -> Result<(), PlanError> {
        for (index, (range, path)) in self.paths.iter().enumerate() {
            if let Some((other, _)) = self.paths[..index]
                .iter()
                .find(|(other, _)| overlap(*range, *other))
            {
                return Err(PlanError::Overlap(*other, *range));
            }
            if *path == Path::WireGuard && self.tunnel.is_none() {
                return Err(PlanError::NoTunnel(*range));
            }
            if let Path::Local(local) = path {
                self.check_local(*range, local)?;
            }
        }
        for (server, local) in self.home_servers() {
            self.check_local(server, &local)?;
        }
        let mullvad = match &self.mullvad {
            MullvadState::Connected { interface } => Some(interface),
            MullvadState::Off | MullvadState::Blocked => None,
        };
        let tunnel = self.tunnel.as_ref().map(|tunnel| &tunnel.interface);
        match tunnel
            .into_iter()
            .chain(mullvad)
            .find(|name| !is_interface_name(name))
        {
            Some(name) => Err(PlanError::InterfaceName(name.clone())),
            None => Ok(()),
        }
    }

    fn check_local(&self, range: IpNetwork, local: &LocalPath) -> Result<(), PlanError> {
        let is_possible = |gateway: IpAddr| {
            let is_broadcast = gateway == IpAddr::V4(Ipv4Addr::BROADCAST);
            let is_device = !gateway.is_unspecified()
                && !gateway.is_loopback()
                && !gateway.is_multicast()
                && !is_broadcast;
            is_device && gateway.is_ipv4() == range.is_ipv4()
        };
        if !local.gateway.is_none_or(is_possible) {
            return Err(PlanError::Gateway(range));
        }
        let interface = local.connection.interface;
        let mut others = self.local_ways().map(|(_, other)| other.connection);
        match others.any(|other| other.interface == interface && other != local.connection) {
            true => Err(PlanError::Connections(interface)),
            false => Ok(()),
        }
    }

    /// The ranges that go directly into a network.
    pub(crate) fn local_paths(&self) -> impl Iterator<Item = (IpNetwork, LocalPath)> + '_ {
        self.paths.iter().filter_map(|(range, path)| match path {
            Path::Local(local) => Some((*range, *local)),
            Path::Blocked | Path::WireGuard => None,
        })
    }

    /// The DNS servers that are asked for listed names in the network that is home.
    pub(crate) fn home_servers(&self) -> impl Iterator<Item = (IpNetwork, LocalPath)> + '_ {
        let servers = self.dns.iter().flat_map(|dns| &dns.home_servers);
        servers.map(|server| (server.address.into(), server.local))
    }

    /// Everything that goes directly into a network, for every packet or only for some.
    pub(crate) fn local_ways(&self) -> impl Iterator<Item = (IpNetwork, LocalPath)> + '_ {
        self.local_paths().chain(self.home_servers())
    }

    /// What can be carried out of the plan, and what is wrong with it. Of a wrong one that is
    /// nothing but the blocks: none of its names is used, and Mullvad's DNS is not opened.
    pub fn checked(self) -> (Self, Result<(), PlanError>) {
        let checked = self.check();
        if checked.is_ok() {
            return (self, checked);
        }
        let blocks = SystemPlan {
            mullvad: MullvadState::Blocked,
            ..self.blocked()
        };
        (blocks, checked)
    }

    /// The same ranges with every one of them blocked.
    pub fn blocked(&self) -> Self {
        SystemPlan {
            revision: self.revision,
            paths: self
                .paths
                .iter()
                .map(|(range, _)| (*range, Path::Blocked))
                .collect(),
            tunnel: None,
            mullvad: self.mullvad.clone(),
            // Without it, listed names would leave.
            dns: self.dns.clone().map(|dns| DnsRedirect {
                home_servers: vec![],
                ..dns
            }),
            excluded_apps: self.excluded_apps,
        }
    }

    /// What Mullvad's own firewall table has to let through for this plan.
    ///
    /// Outer packets through Mullvad need nothing: inside its tunnel they are ordinary
    /// traffic, and anywhere else they must not pass.
    pub fn openings(&self) -> Openings {
        let carrier = self.tunnel.as_ref().map(|tunnel| tunnel.carrier);
        let carrier = match carrier {
            Some(carrier @ Carrier::Direct { endpoint }) => Some(CarrierOpening {
                endpoint,
                fwmark: carrier.mark(),
            }),
            Some(Carrier::ThroughMullvad { .. }) | None => None,
        };
        let opening = |(range, local): (IpNetwork, LocalPath)| LocalOpening {
            interface: local.connection.interface.0,
            range,
        };
        let ranges = self.local_paths().map(opening).collect();
        let servers = self.home_servers().map(opening).collect();
        Openings {
            tunnel_interface: self.tunnel.as_ref().map(|tunnel| tunnel.interface.clone()),
            carrier,
            local: local_openings(ranges, servers),
        }
    }
}

/// Only the DNS forwarder may ask a server in these ranges past Mullvad's rules for DNS, and of
/// `servers` it may ask nothing but listed names.
pub(crate) fn local_openings(
    ranges: Vec<LocalOpening>,
    servers: Vec<LocalOpening>,
) -> LocalOpenings {
    let mark = |openings: &[LocalOpening], mark| match openings.is_empty() {
        true => 0,
        false => mark,
    };
    LocalOpenings {
        dns_fwmark: mark(&ranges, DNS_TUNNEL_MARK),
        dns_servers_fwmark: mark(&servers, DNS_LISTED_MARK),
        ranges,
        dns_servers: servers,
    }
}

/// Addresses stay out of logs.
impl std::fmt::Debug for DnsRedirect {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DnsRedirect")
            .field("advertised_count", &self.advertised.len())
            .field("asks_any", &self.asks_any)
            .field("is_left", &self.is_left)
            .field("is_answered", &self.is_answered)
            .field("resolved", &self.resolved)
            .field("direct_count", &self.direct.len())
            .field("has_tunnel_server", &self.tunnel_server.is_some())
            .field("home_server_count", &self.home_servers.len())
            .field("networks", &self.networks)
            .field("only_over", &self.only_over)
            .finish()
    }
}

pub(crate) fn canonical(range: IpNetwork) -> IpNetwork {
    IpNetwork::new(range.network(), range.prefix()).unwrap_or(range)
}

/// Whether two ranges share an address. Ranges either contain each other or are disjoint.
pub(crate) fn overlap(one: IpNetwork, other: IpNetwork) -> bool {
    one.contains(other.network()) || other.contains(one.network())
}

fn is_interface_name(name: &str) -> bool {
    let forbidden =
        |byte: u8| byte == 0 || byte == b'/' || byte == b':' || byte.is_ascii_whitespace();
    (1..16).contains(&name.len()) && name != "." && name != ".." && !name.bytes().any(forbidden)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Connection;

    fn tunnel(carrier: Carrier) -> Tunnel {
        Tunnel {
            interface: "krtek-wg".to_owned(),
            addresses: vec!["10.50.0.2".parse().unwrap()],
            mtu: 1420,
            carrier,
        }
    }

    fn endpoint() -> SocketAddr {
        "198.51.100.22:51820".parse().unwrap()
    }

    fn plan(paths: &[(&str, Path)], tunnel: Option<Tunnel>) -> SystemPlan {
        SystemPlan {
            revision: 1,
            paths: paths
                .iter()
                .map(|(range, path)| (range.parse().unwrap(), *path))
                .collect(),
            tunnel,
            mullvad: MullvadState::Off,
            dns: None,
            excluded_apps: None,
        }
    }

    #[test]
    fn of_a_wrong_plan_only_the_blocks_are_left() {
        let direct = Carrier::Direct {
            endpoint: endpoint(),
        };
        let mut right = plan(
            &[("192.168.50.0/24", Path::WireGuard)],
            Some(tunnel(direct)),
        );
        right.mullvad = MullvadState::Connected {
            interface: "krtek-mullvad".to_owned(),
        };
        assert_eq!(right.clone().checked(), (right.clone(), Ok(())));

        let mut wrong = right;
        wrong.tunnel.as_mut().unwrap().interface = "krtek\0wg".to_owned();
        let (blocks, checked) = wrong.checked();
        assert!(matches!(checked, Err(PlanError::InterfaceName(_))));
        let blocked = plan(&[("192.168.50.0/24", Path::Blocked)], None);
        let expected = SystemPlan {
            mullvad: MullvadState::Blocked,
            ..blocked
        };
        assert_eq!(blocks, expected);
    }

    #[test]
    fn each_way_to_the_server_has_its_own_mark() {
        let direct = Carrier::Direct {
            endpoint: endpoint(),
        };
        let nested = Carrier::ThroughMullvad {
            endpoint: endpoint(),
        };
        assert_ne!(direct.mark(), nested.mark());
        assert_eq!(direct.endpoint(), nested.endpoint());
    }

    #[test]
    fn direct_tunnel_needs_both_openings() {
        let carrier = Carrier::Direct {
            endpoint: endpoint(),
        };
        let openings = plan(&[], Some(tunnel(carrier))).openings();
        assert_eq!(openings.tunnel_interface.as_deref(), Some("krtek-wg"));
        assert_eq!(
            openings.carrier,
            Some(CarrierOpening {
                endpoint: endpoint(),
                fwmark: DIRECT_CARRIER_MARK
            })
        );
    }

    #[test]
    fn nothing_is_opened_outside_mullvad_for_a_nested_tunnel() {
        let carrier = Carrier::ThroughMullvad {
            endpoint: endpoint(),
        };
        assert_eq!(plan(&[], Some(tunnel(carrier))).openings().carrier, None);
    }

    #[test]
    fn no_tunnel_no_openings() {
        let blocked = plan(&[("192.168.50.0/24", Path::Blocked)], None);
        assert_eq!(blocked.openings(), Openings::default());
    }

    #[test]
    fn overlapping_ranges_are_refused_in_either_order() {
        let (wide, narrow) = (
            ("10.0.0.0/8", Path::Blocked),
            ("10.50.0.0/24", Path::Blocked),
        );
        assert!(matches!(
            plan(&[wide, narrow], None).check(),
            Err(PlanError::Overlap(..))
        ));
        assert!(matches!(
            plan(&[narrow, wide], None).check(),
            Err(PlanError::Overlap(..))
        ));
        let apart = [
            ("10.0.0.0/9", Path::Blocked),
            ("10.128.0.0/9", Path::Blocked),
        ];
        assert_eq!(plan(&apart, None).check(), Ok(()));
    }

    /// `::a00:0/104` has the bytes of `10.0.0.0/8`, and is something else.
    #[test]
    fn families_never_overlap() {
        assert!(!overlap(
            "0.0.0.0/1".parse().unwrap(),
            "::/1".parse().unwrap()
        ));
    }

    #[test]
    fn a_range_can_not_use_a_missing_tunnel() {
        let without = plan(&[("10.50.0.0/24", Path::WireGuard)], None);
        assert!(matches!(without.check(), Err(PlanError::NoTunnel(_))));
        assert_eq!(without.blocked().check(), Ok(()));
        assert_eq!(without.blocked().paths[0].1, Path::Blocked);
    }

    fn local(interface: u32, count: u64) -> LocalPath {
        LocalPath {
            connection: Confirmed {
                interface: InterfaceIndex(interface),
                count: Some(count),
                connection: Connection::default(),
            },
            gateway: None,
        }
    }

    #[test]
    fn an_interface_has_one_connection_at_a_time() {
        let two = |one, other| {
            let paths = [
                ("192.168.1.0/25", Path::Local(one)),
                ("192.168.1.128/25", Path::Local(other)),
            ];
            plan(&paths, None).check()
        };
        assert_eq!(two(local(3, 7), local(3, 7)), Ok(()));
        assert_eq!(two(local(3, 7), local(4, 9)), Ok(()));
        let refused = Err(PlanError::Connections(InterfaceIndex(3)));
        assert_eq!(two(local(3, 7), local(3, 9)), refused);
    }

    #[test]
    fn a_gateway_has_the_family_of_its_range() {
        let behind = |range, gateway: &str| {
            let gateway = Some(gateway.parse().unwrap());
            let local = LocalPath {
                gateway,
                ..local(3, 7)
            };
            plan(&[(range, Path::Local(local))], None).check()
        };
        assert_eq!(behind("10.0.0.0/16", "192.168.1.1"), Ok(()));
        assert_eq!(behind("fd00::/16", "fe80::1"), Ok(()));
        let refused = |range: &str| Err(PlanError::Gateway(range.parse().unwrap()));
        assert_eq!(behind("10.0.0.0/16", "fe80::1"), refused("10.0.0.0/16"));
        assert_eq!(behind("fd00::/16", "192.168.1.1"), refused("fd00::/16"));
        for no_device in ["0.0.0.0", "127.0.0.1", "224.0.0.1", "255.255.255.255"] {
            assert_eq!(behind("10.0.0.0/16", no_device), refused("10.0.0.0/16"));
        }
        assert_eq!(behind("fd00::/16", "ff02::1"), refused("fd00::/16"));
    }

    #[test]
    fn a_local_range_is_open_on_its_interface_without_a_tunnel() {
        let paths = [
            ("192.168.1.0/24", Path::Local(local(3, 7))),
            ("192.168.50.0/24", Path::Blocked),
        ];
        let openings = plan(&paths, None).openings();
        let expected = LocalOpening {
            interface: 3,
            range: "192.168.1.0/24".parse().unwrap(),
        };
        assert_eq!(openings.local.ranges, [expected]);
        assert_eq!(openings.local.dns_fwmark, DNS_TUNNEL_MARK);
        assert_eq!((openings.tunnel_interface, openings.carrier), (None, None));
    }

    #[test]
    fn interface_names_are_checked() {
        for name in ["", "a-name-of-16-chr", "a/b", "a b", "..", "a\0b"] {
            assert!(!is_interface_name(name), "{name:?}");
        }
        for name in ["krtek-wg", "krtek-mullvad", "a-name-of-15-ch"] {
            assert!(is_interface_name(name), "{name:?}");
        }
    }

    #[test]
    fn errors_do_not_tell_the_ranges() {
        let range = "10.50.0.0/24".parse().unwrap();
        for error in [
            PlanError::Overlap(range, range),
            PlanError::NoTunnel(range),
            PlanError::Gateway(range),
        ] {
            assert!(!error.to_string().contains("10.50"));
        }
    }

    #[test]
    fn a_range_is_the_same_whichever_address_it_is_written_with() {
        let written = [
            ("192.168.50.7/24", Path::Blocked),
            ("fd50:0:50::7/64", Path::Blocked),
            ("10.0.0.0/8", Path::Blocked),
        ];
        let canonical = plan(&written, None).canonical();
        let ranges: Vec<_> = canonical
            .paths
            .iter()
            .map(|(range, _)| range.to_string())
            .collect();
        assert_eq!(ranges, ["192.168.50.0/24", "fd50:0:50::/64", "10.0.0.0/8"]);
        assert_eq!(canonical.canonical(), canonical);
    }

    #[test]
    fn a_plan_for_dns_alone_is_a_plan() {
        let mut names = plan(&[], None);
        assert!(names.is_off());
        names.dns = Some(DnsRedirect::default());
        assert!(!names.is_off());
        assert_eq!(names.blocked().dns, names.dns);
    }

    #[test]
    fn debug_output_does_not_tell_dns_servers() {
        let redirect = DnsRedirect {
            advertised: vec!["192.168.7.1".parse().unwrap()],
            asks_any: false,
            is_left: false,
            is_answered: true,
            resolved: None,
            direct: vec!["192.168.7.1".parse().unwrap()],
            tunnel_server: Some("192.168.7.1".parse().unwrap()),
            home_servers: vec![],
            networks: vec![InterfaceIndex(3)],
            only_over: None,
        };
        assert!(!format!("{redirect:?}").contains("192"));
    }

    #[test]
    fn off_is_off() {
        assert!(SystemPlan::off(3).is_off());
        assert!(!plan(&[("10.50.0.0/24", Path::Blocked)], None).is_off());
    }
}
