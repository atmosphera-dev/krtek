//! The private paths' routing table, the rules that lead into it, and the tunnel's interface.

use crate::{
    DnsRedirect, InterfaceIndex, LocalPath, Path, SystemPlan, Tunnel,
    names::{
        DNS_INTERFACE, DNS_LISTED_MARK, DNS_REDIRECT_ADDRESS4, DNS_REDIRECT_ADDRESS6,
        DNS_ROUTING_TABLE, MULLVAD_ROUTING_TABLE, NESTED_CARRIER_MARK, OWN_NUMBERS,
        PAST_KRTEK_MARKS, PAST_KRTEK_MASK, ROUTING_TABLE,
    },
};
use futures::TryStreamExt;
use ipnetwork::IpNetwork;
use krtek_netlink::answer;
use netlink_packet_core::ErrorMessage;
use netlink_packet_route::{
    AddressFamily, RouteNetlinkMessage,
    address::{AddressAttribute, AddressMessage},
    link::{LinkAttribute, LinkFlags, LinkMessage},
    route::{RouteAddress, RouteAttribute, RouteFlags, RouteMessage, RouteType},
    rule::{RuleAction, RuleAttribute, RuleFlags, RuleHeader, RuleMessage},
};
use rtnetlink::{Error, Handle, IpVersion, LinkUnspec, RouteMessageBuilder};
use std::{
    fs, io,
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
    path::Path as FilePath,
};

pub const MAIN_TABLE: u32 = libc::RT_TABLE_MAIN as u32;
const LOCAL_TABLE: u32 = libc::RT_TABLE_LOCAL as u32;

/// Of the system's own rule for the main table.
const MAIN_RULE_PRIORITY: u32 = 32766;

/// The smaller number wins, so the block takes over when the other route is gone.
const TUNNEL_PRIORITY: u32 = 10;
const LOCAL_PRIORITY: u32 = 20;
const BLOCK_PRIORITY: u32 = 4096;

/// The rules of the private paths, in the order in which they are looked at. They only work when
/// they come before Mullvad's.
///
/// They have no priority, for the hook in Mullvad's code: the kernel puts a rule without one
/// before all others but the one for local addresses. Mullvad relies on that, so the hook adds
/// these again after Mullvad's.
/// Packets that go past Krtek have no rule of their own. They skip the last one, and Mullvad's, and
/// then follow whatever rules there are, also those of another VPN.
pub fn routing_rules() -> Vec<RuleMessage> {
    let versions = Routing::versions().into_iter();
    versions.flat_map(|(_, family)| rules_of(family)).collect()
}

fn rules_of(family: AddressFamily) -> Vec<RuleMessage> {
    let rule = |marks: Vec<RuleAttribute>, table: u32| {
        let mut rule = RuleMessage::default();
        rule.header = RuleHeader {
            family,
            action: RuleAction::ToTable,
            ..RuleHeader::default()
        };
        rule.attributes = marks;
        rule.attributes.push(RuleAttribute::Table(table));
        rule
    };
    let with = |mark: u32| vec![RuleAttribute::FwMark(mark)];
    let past_krtek = vec![
        RuleAttribute::FwMark(PAST_KRTEK_MARKS),
        RuleAttribute::FwMask(PAST_KRTEK_MASK),
    ];
    let mut all_others = rule(past_krtek, ROUTING_TABLE);
    all_others.header.flags = RuleFlags::Invert;
    vec![
        rule(with(NESTED_CARRIER_MARK), MULLVAD_ROUTING_TABLE),
        // Nobody else goes to the server for listed names through the tunnel.
        rule(with(DNS_LISTED_MARK), DNS_ROUTING_TABLE),
        all_others,
    ]
}

/// Whether two messages describe the same rule, wherever it stands: they select the same packets
/// and send them to the same table. The kernel adds more attributes to the rules it lists.
fn same_rule(one: &RuleMessage, other: &RuleMessage) -> bool {
    let is_inverted = |rule: &RuleMessage| rule.header.flags.contains(RuleFlags::Invert);
    let key = |rule: &RuleMessage| {
        let table = table_of_rule(rule);
        (
            rule.header.family,
            mark_of_rule(rule),
            table,
            is_inverted(rule),
        )
    };
    key(one) == key(other) && selects_by_mark_only(one) && selects_by_mark_only(other)
}

/// The mark and its mask. `None` if packets with any mark are selected.
///
/// The defaults are the kernel's: without a mask all bits of a mark count, but the mark zero alone
/// selects nothing. Only a mask makes it a rule for packets without a mark.
fn mark_of_rule(rule: &RuleMessage) -> Option<(u32, u32)> {
    let (mut mark, mut mask) = (None, None);
    for attribute in &rule.attributes {
        match attribute {
            RuleAttribute::FwMark(value) => mark = Some(*value),
            RuleAttribute::FwMask(value) => mask = Some(*value),
            _ => (),
        }
    }
    let mark = mark.unwrap_or(0);
    let mask = mask.unwrap_or(if mark == 0 { 0 } else { u32::MAX });
    (mask != 0).then_some((mark, mask))
}

/// Whether the rule looks up a table, for all packets or for those with a mark or without it.
fn selects_by_mark_only(rule: &RuleMessage) -> bool {
    let header = &rule.header;
    header.action == RuleAction::ToTable
        && (header.src_len, header.dst_len, header.tos) == (0, 0, 0)
        && rule.attributes.iter().all(|attribute| match attribute {
            RuleAttribute::Table(_)
            | RuleAttribute::FwMark(_)
            | RuleAttribute::FwMask(_)
            | RuleAttribute::Priority(_)
            | RuleAttribute::Protocol(_) => true,
            RuleAttribute::SuppressPrefixLen(length) => *length == u32::MAX,
            RuleAttribute::SuppressIfGroup(group) => *group == u32::MAX,
            // What this version does not know yet. Refusing it would mean not to recognize our
            // own rules on a kernel that lists something new with every rule.
            RuleAttribute::Other(_) => true,
            _ => false,
        })
}

fn table_of_rule(rule: &RuleMessage) -> u32 {
    let table = rule
        .attributes
        .iter()
        .find_map(|attribute| match attribute {
            RuleAttribute::Table(table) => Some(*table),
            _ => None,
        });
    table.unwrap_or(rule.header.table.into())
}

/// The kernel does not mention priority zero.
fn priority_of(rule: &RuleMessage) -> u32 {
    let priority = rule
        .attributes
        .iter()
        .find_map(|attribute| match attribute {
            RuleAttribute::Priority(priority) => Some(*priority),
            _ => None,
        });
    priority.unwrap_or(0)
}

/// The rules that `own` ones have to come before: all, also those of other programs. Except the
/// ones for this machine's own addresses, and those with priority zero, which nothing can come
/// before.
fn others<'a>(
    listed: &'a [RuleMessage],
    own: &'a [RuleMessage],
) -> impl Iterator<Item = &'a RuleMessage> {
    listed.iter().filter(move |rule| {
        !is_own(rule, own) && table_of_rule(rule) != LOCAL_TABLE && priority_of(rule) != 0
    })
}

/// Whether `listed`, one family's rules in the kernel's order, has the wanted ones once each, in
/// order, and before all others.
fn in_order(listed: &[RuleMessage], wanted: &[RuleMessage]) -> bool {
    let own: Vec<_> = listed.iter().filter(|rule| is_own(rule, wanted)).collect();
    let complete = own.len() == wanted.len()
        && own
            .iter()
            .zip(wanted)
            .all(|(one, other)| same_rule(one, other));
    let last = own.iter().map(|rule| priority_of(rule)).max();
    let next = others(listed, wanted).map(priority_of).min();
    complete && next.is_none_or(|next| last.is_some_and(|last| last < next))
}

/// Right before all others. This counts from the rules of others only, so it stays the same however
/// often the own ones are put back.
fn priorities(listed: &[RuleMessage], wanted: &[RuleMessage]) -> Vec<u32> {
    let next = others(listed, wanted).map(priority_of).min();
    let next = next.unwrap_or(MAIN_RULE_PRIORITY);
    let places = (1..=wanted.len() as u32).rev();
    places.map(|places| next.saturating_sub(places)).collect()
}

/// Of the own rules that were there before, those that are too many: all but one at each place.
fn obsolete_rules<'a>(
    old: &'a [RuleMessage],
    wanted: &[RuleMessage],
    priorities: &[u32],
) -> Vec<&'a RuleMessage> {
    let mut places: Vec<_> = wanted.iter().zip(priorities).collect();
    let mut stays = |rule: &RuleMessage| {
        let place = places
            .iter()
            .position(|(new, priority)| same_rule(new, rule) && priority_of(rule) == **priority);
        place.map(|place| places.swap_remove(place)).is_some()
    };
    old.iter().filter(|rule| !stays(rule)).collect()
}

fn is_own(rule: &RuleMessage, own: &[RuleMessage]) -> bool {
    own.iter().any(|other| same_rule(rule, other)) || is_of_another_version(rule)
}

/// Whether a version of Krtek with other rules has left this one: for one of Krtek's marks, or for
/// every packet and into Krtek's table. That one would also get what goes past Krtek now.
fn is_of_another_version(rule: &RuleMessage) -> bool {
    let has_own_selector = match mark_of_rule(rule) {
        Some((mark, u32::MAX)) => OWN_NUMBERS.contains(&mark),
        Some(_) => false,
        None => table_of_rule(rule) == ROUTING_TABLE,
    };
    let is_inverted = rule.header.flags.contains(RuleFlags::Invert);
    has_own_selector && !is_inverted && selects_by_mark_only(rule)
}

/// One entry of the routing tables.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Route {
    range: IpNetwork,
    way: Way,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    Nowhere,
    Tunnel {
        interface: u32,
        source: IpAddr,
    },
    /// Into the tunnel too, but only for queries for listed names.
    Listed {
        interface: u32,
        source: IpAddr,
    },
    Local {
        interface: u32,
        gateway: Option<IpAddr>,
        source: Option<IpAddr>,
    },
    /// Into the network that is home, but only for queries for listed names.
    ListedLocal {
        interface: u32,
        gateway: Option<IpAddr>,
        source: Option<IpAddr>,
    },
}

/// The tunnel's interface, up, with those of the plan's addresses that it has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Interface {
    index: u32,
    addresses: Vec<IpAddr>,
}

impl Interface {
    pub fn has_all_addresses(&self, tunnel: &Tunnel) -> bool {
        let present = |address| self.addresses.contains(address);
        tunnel.addresses.iter().all(present)
    }

    /// The address to use for `range`, in the plan's order.
    fn source_for(&self, range: IpNetwork, tunnel: &Tunnel) -> Option<IpAddr> {
        let fits = |address: &&IpAddr| {
            address.is_ipv4() == range.is_ipv4() && self.addresses.contains(address)
        };
        tunnel.addresses.iter().find(fits).copied()
    }
}

/// An interface that a local range is open on, while it is connected, with its addresses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalInterface {
    index: InterfaceIndex,
    addresses: Vec<IpNetwork>,
}

impl LocalInterface {
    /// The address that the device next on the way knows as one of its own network. For IPv6 the
    /// kernel finds it.
    fn source_for(&self, range: IpNetwork, local: &LocalPath) -> Option<IpAddr> {
        let next = local.gateway.unwrap_or(range.network());
        let own = self.addresses.iter().filter(|own| own.contains(next));
        let own = own.max_by_key(|own| own.prefix())?;
        own.is_ipv4().then_some(own.ip())
    }
}

/// The better routes of the ranges that go into a network, for those that are connected.
fn local_routes(plan: &SystemPlan, interfaces: &[LocalInterface], ipv6: bool) -> Vec<Route> {
    let ranges = plan
        .local_paths()
        .filter(|(range, _)| ipv6 || range.is_ipv4());
    let routes = ranges.filter_map(|(range, local)| {
        let mut interfaces = interfaces.iter();
        let interface = interfaces.find(|one| one.index == local.connection.interface)?;
        Some(Route {
            range,
            way: Way::Local {
                interface: interface.index.0,
                gateway: local.gateway,
                source: interface.source_for(range, &local),
            },
        })
    });
    routes.collect()
}

/// The ways to the servers for listed names in the network that is home, while that is connected.
fn listed_local_routes(plan: &SystemPlan, interfaces: &[LocalInterface], ipv6: bool) -> Vec<Route> {
    let servers = plan.home_servers();
    let servers = servers.filter(|(server, _)| ipv6 || server.is_ipv4());
    let routes = servers.filter_map(|(server, local)| {
        let mut interfaces = interfaces.iter();
        let interface = interfaces.find(|one| one.index == local.connection.interface)?;
        Some(Route {
            range: server,
            way: Way::ListedLocal {
                interface: interface.index.0,
                gateway: local.gateway,
                source: interface.source_for(server, &local),
            },
        })
    });
    routes.collect()
}

/// Every range has a route to nowhere. Those that go into the tunnel have a better one while
/// its interface is there and has an address of the same family.
fn wanted_routes(plan: &SystemPlan, interface: Option<&Interface>, ipv6: bool) -> Vec<Route> {
    let ranges = || {
        plan.paths
            .iter()
            .filter(move |(range, _)| ipv6 || range.is_ipv4())
    };
    let blocks = ranges().map(|(range, _)| Route {
        range: *range,
        way: Way::Nowhere,
    });
    let tunnel = ranges()
        .filter(|(_, path)| *path == Path::WireGuard)
        .filter_map(|(range, _)| {
            let interface = interface?;
            Some(Route {
                range: *range,
                way: Way::Tunnel {
                    interface: interface.index,
                    source: interface.source_for(*range, plan.tunnel.as_ref()?)?,
                },
            })
        });
    blocks.chain(tunnel).collect()
}

/// The firewall can only redirect a packet that has a route. An advertised DNS server in a private
/// range may have none, so it gets one to the forwarder's own link, which leads nowhere. Whatever
/// else goes to that address is refused like the rest of the range.
fn routes_to_forwarder(
    plan: &SystemPlan,
    others: &[Route],
    link: Option<u32>,
    ipv6: bool,
) -> Vec<Route> {
    let (Some(dns), Some(link)) = (&plan.dns, link) else {
        return vec![];
    };
    let is_in = |route: &Route, server: IpAddr| route.range.contains(server);
    let has_no_way = |server: &IpAddr| {
        let mut routes = others.iter().filter(|route| is_in(route, *server));
        routes.clone().next().is_some() && routes.all(|route| route.way == Way::Nowhere)
    };
    let servers = dns.advertised.iter().copied().filter(has_no_way);
    let route = |server: IpAddr| Route {
        range: server.into(),
        way: Way::Tunnel {
            interface: link,
            source: match server {
                IpAddr::V4(_) => DNS_REDIRECT_ADDRESS4.into(),
                IpAddr::V6(_) => DNS_REDIRECT_ADDRESS6.into(),
            },
        },
    };
    let servers = servers.filter(|server| ipv6 || server.is_ipv4());
    servers.map(route).collect()
}

/// The way to the server for listed names, in a table of its own.
fn listed_route(plan: &SystemPlan, interface: Option<&Interface>, ipv6: bool) -> Option<Route> {
    let server = plan.dns.as_ref()?.tunnel_server?;
    let range = IpNetwork::from(server);
    let interface = interface.filter(|_| ipv6 || server.is_ipv4())?;
    Some(Route {
        range,
        way: Way::Listed {
            interface: interface.index,
            source: interface.source_for(range, plan.tunnel.as_ref()?)?,
        },
    })
}

impl Route {
    fn table(&self) -> u32 {
        match self.way {
            Way::Listed { .. } | Way::ListedLocal { .. } => DNS_ROUTING_TABLE,
            Way::Nowhere | Way::Tunnel { .. } | Way::Local { .. } => ROUTING_TABLE,
        }
    }

    fn priority(&self) -> u32 {
        match self.way {
            Way::Nowhere => BLOCK_PRIORITY,
            Way::Tunnel { .. } | Way::Listed { .. } => TUNNEL_PRIORITY,
            Way::Local { .. } | Way::ListedLocal { .. } => LOCAL_PRIORITY,
        }
    }

    fn message(&self) -> RouteMessage {
        let priority = RouteAttribute::Priority(self.priority());
        let mut message = match self.range {
            IpNetwork::V4(range) => RouteMessageBuilder::<Ipv4Addr>::new()
                .destination_prefix(range.network(), range.prefix())
                .table_id(self.table())
                .build(),
            IpNetwork::V6(range) => RouteMessageBuilder::<Ipv6Addr>::new()
                .destination_prefix(range.network(), range.prefix())
                .table_id(self.table())
                .build(),
        };
        match self.way {
            Way::Nowhere => {
                message.header.kind = RouteType::Unreachable;
                message.attributes.push(priority);
            }
            Way::Tunnel { interface, source } | Way::Listed { interface, source } => {
                message.attributes.extend([
                    priority,
                    RouteAttribute::Oif(interface),
                    RouteAttribute::PrefSource(source.into()),
                ]);
            }
            Way::Local {
                interface,
                gateway,
                source,
            }
            | Way::ListedLocal {
                interface,
                gateway,
                source,
            } => {
                message
                    .attributes
                    .extend([priority, RouteAttribute::Oif(interface)]);
                let source = source.map(|source| RouteAttribute::PrefSource(source.into()));
                message.attributes.extend(source);
                if let Some(gateway) = gateway {
                    message
                        .attributes
                        .push(RouteAttribute::Gateway(gateway.into()));
                    // The kernel would look for the way to it, and find that its range is blocked.
                    message.header.flags |= RouteFlags::Onlink;
                }
            }
        }
        message
    }

    /// `None` for a route that is not one of ours.
    fn parse(message: &RouteMessage) -> Option<Self> {
        let (mut destination, mut priority, mut interface) = (None, None, None);
        let (mut source, mut gateway) = (None, None);
        for attribute in &message.attributes {
            match attribute {
                RouteAttribute::Destination(address) => destination = ip(address),
                RouteAttribute::Priority(number) => priority = Some(*number),
                RouteAttribute::Oif(index) => interface = Some(*index),
                RouteAttribute::PrefSource(address) => source = ip(address),
                RouteAttribute::Gateway(address) => gateway = ip(address),
                RouteAttribute::Via(_) | RouteAttribute::MultiPath(_) => return None,
                _ => (),
            }
        }
        let everything = match message.header.address_family {
            AddressFamily::Inet => IpAddr::V4(Ipv4Addr::UNSPECIFIED),
            AddressFamily::Inet6 => IpAddr::V6(Ipv6Addr::UNSPECIFIED),
            _ => return None,
        };
        let is_listed = table_of_route(message) == DNS_ROUTING_TABLE;
        let way = match (message.header.kind, priority, gateway) {
            (RouteType::Unicast, Some(TUNNEL_PRIORITY), None) if is_listed => Way::Listed {
                interface: interface?,
                source: source?,
            },
            (RouteType::Unicast, Some(LOCAL_PRIORITY), gateway) if is_listed => Way::ListedLocal {
                interface: interface?,
                gateway,
                source,
            },
            _ if is_listed => return None,
            (RouteType::Unreachable, Some(BLOCK_PRIORITY), None) => Way::Nowhere,
            (RouteType::Unicast, Some(TUNNEL_PRIORITY), None) => Way::Tunnel {
                interface: interface?,
                source: source?,
            },
            (RouteType::Unicast, Some(LOCAL_PRIORITY), gateway) => Way::Local {
                interface: interface?,
                gateway,
                source,
            },
            _ => return None,
        };
        let prefix = message.header.destination_prefix_length;
        let range = IpNetwork::new(destination.unwrap_or(everything), prefix).ok()?;
        Some(Route { range, way })
    }
}

pub fn ip(address: &RouteAddress) -> Option<IpAddr> {
    match address {
        RouteAddress::Inet(address) => Some((*address).into()),
        RouteAddress::Inet6(address) => Some((*address).into()),
        _ => None,
    }
}

pub fn table_of_route(message: &RouteMessage) -> u32 {
    let table = message
        .attributes
        .iter()
        .find_map(|attribute| match attribute {
            RouteAttribute::Table(table) => Some(*table),
            _ => None,
        });
    table.unwrap_or(message.header.table.into())
}

fn is_in_own_table(message: &RouteMessage) -> bool {
    [ROUTING_TABLE, DNS_ROUTING_TABLE].contains(&table_of_route(message))
}

/// Whether a change in the system's network may concern the private paths.
pub fn concerns_us(message: &RouteNetlinkMessage, plan: &SystemPlan) -> bool {
    let tunnel = plan.tunnel.as_ref();
    let is_local = |index: u32| {
        let mut local = plan.local_ways();
        local.any(|(_, local)| local.connection.interface.0 == index)
    };
    match message {
        RouteNetlinkMessage::NewRule(_) | RouteNetlinkMessage::DelRule(_) => true,
        RouteNetlinkMessage::NewRoute(route) | RouteNetlinkMessage::DelRoute(route) => {
            is_in_own_table(route)
        }
        RouteNetlinkMessage::NewLink(link) | RouteNetlinkMessage::DelLink(link) => {
            is_named(link, DNS_INTERFACE)
                || tunnel.is_some_and(|tunnel| is_named(link, &tunnel.interface))
                || is_local(link.header.index)
        }
        // They only have the interface's number, and are rare. An interface's routes go with its
        // last address, and that is not reported.
        RouteNetlinkMessage::NewAddress(address) | RouteNetlinkMessage::DelAddress(address) => {
            tunnel.is_some() || plan.dns.is_some() || is_local(address.header.index)
        }
        _ => false,
    }
}

fn is_named(link: &LinkMessage, name: &str) -> bool {
    link.attributes
        .iter()
        .any(|attribute| matches!(attribute, LinkAttribute::IfName(found) if found == name))
}

/// Reads and changes the kernel's routing. Every function only changes what is not yet as
/// wanted.
#[derive(Clone)]
pub struct Routing(Handle);

impl Routing {
    pub fn new(handle: Handle) -> Self {
        Routing(handle)
    }

    /// Without a kernel that knows IPv6 there is nothing to route, and nothing to block.
    fn versions() -> Vec<(IpVersion, AddressFamily)> {
        let mut versions = vec![(IpVersion::V4, AddressFamily::Inet)];
        if has_ipv6() {
            versions.push((IpVersion::V6, AddressFamily::Inet6));
        }
        versions
    }

    /// Whether the rules are there and come before all others.
    pub async fn has_rules(&self) -> Result<bool, Error> {
        for (version, family) in Self::versions() {
            let listed: Vec<_> = answer(self.0.rule().get(version).execute().try_collect()).await?;
            if !in_order(&listed, &rules_of(family)) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Put the rules before all others.
    pub async fn ensure_rules(&self) -> Result<(), Error> {
        for (version, family) in Self::versions() {
            let listed: Vec<_> = answer(self.0.rule().get(version).execute().try_collect()).await?;
            let wanted = rules_of(family);
            if in_order(&listed, &wanted) {
                continue;
            }
            let priorities = priorities(&listed, &wanted);
            let old = listed.iter().filter(|rule| is_own(rule, &wanted));
            // The old rules go last, so the way into the routing table is never missing. Only
            // with no room for all of them does the order depend on who was there first.
            let crowded = priorities[0] == priorities[1];
            if crowded {
                for rule in old.clone() {
                    self.delete_rule(rule.clone()).await?;
                }
            }
            for (rule, priority) in wanted.iter().zip(&priorities) {
                self.add_rule(rule, *priority).await?;
            }
            if !crowded {
                let old: Vec<_> = old.cloned().collect();
                for rule in obsolete_rules(&old, &wanted, &priorities) {
                    self.delete_rule(rule.clone()).await?;
                }
            }
        }
        Ok(())
    }

    /// Not an error if the same rule is there already.
    async fn add_rule(&self, rule: &RuleMessage, priority: u32) -> Result<(), Error> {
        let mut request = self.0.rule().add();
        *request.message_mut() = rule.clone();
        match answer(request.priority(priority).execute()).await {
            Err(Error::NetlinkError(error)) if has_code(&error, &[libc::EEXIST]) => Ok(()),
            other => other,
        }
    }

    pub async fn delete_rules(&self) -> Result<(), Error> {
        for (version, family) in Self::versions() {
            let listed: Vec<_> = answer(self.0.rule().get(version).execute().try_collect()).await?;
            let own = rules_of(family);
            for rule in listed.into_iter().filter(|rule| is_own(rule, &own)) {
                self.delete_rule(rule).await?;
            }
        }
        Ok(())
    }

    async fn delete_rule(&self, rule: RuleMessage) -> Result<(), Error> {
        ignore_missing(answer(self.0.rule().del(rule).execute()).await)
    }

    async fn listed_routes(&self) -> Result<Vec<RouteMessage>, Error> {
        let mut routes = vec![];
        for (_, family) in Self::versions() {
            let mut request = RouteMessage::default();
            request.header.address_family = family;
            let mut found = self.0.route().get(request).execute();
            while let Some(route) = answer(found.try_next()).await? {
                if is_in_own_table(&route) {
                    routes.push(route);
                }
            }
        }
        Ok(routes)
    }

    /// Block every range of `plan`, and take away every route that `plan` would not have. This
    /// opens nothing. Blocks of an older plan stay, and so do routes into the tunnel for ranges
    /// that still go there, whatever their source: the plan's own replace them.
    pub async fn restrict(&self, plan: &SystemPlan) -> Result<(), Error> {
        let listed = self.listed_routes().await?;
        let present: Vec<_> = listed.iter().filter_map(Route::parse).collect();
        // Each one makes it safer, so none is left out because of another one.
        let mut result = Ok(());
        for route in wanted_routes(plan, None, has_ipv6()) {
            if !present.contains(&route) {
                result = result.and(self.add_route(&route).await);
            }
        }
        for message in listed {
            if !may_stay(Route::parse(&message), plan) {
                let deleted = answer(self.0.route().del(message).execute()).await;
                result = result.and(ignore_missing(deleted));
            }
        }
        result
    }

    /// What is missing from the routes of `plan`, and what should not be there. Routes into the
    /// tunnel and into a network are only wanted when their interface is ready.
    pub async fn differences(
        &self,
        plan: &SystemPlan,
        interface: Option<&Interface>,
        local: &[LocalInterface],
    ) -> Result<Differences, Error> {
        // Its link is there before its address, which such a route needs.
        let has_forwarder =
            plan.dns.is_some() && self.has_address(DNS_REDIRECT_ADDRESS4.into()).await?;
        let forwarder = match has_forwarder {
            true => self.find_link(DNS_INTERFACE).await?,
            false => None,
        };
        let forwarder = forwarder.map(|link| link.header.index);
        let mut wanted = wanted_routes(plan, interface, has_ipv6());
        wanted.extend(local_routes(plan, local, has_ipv6()));
        let ipv6 = plan.dns.is_some() && self.has_address(DNS_REDIRECT_ADDRESS6.into()).await?;
        // Last, because it is for servers that have no other way.
        wanted.extend(routes_to_forwarder(plan, &wanted, forwarder, ipv6));
        wanted.extend(listed_route(plan, interface, has_ipv6()));
        wanted.extend(listed_local_routes(plan, local, has_ipv6()));
        Ok(differences(self.listed_routes().await?, wanted))
    }

    pub async fn settle(&self, differences: Differences) -> Result<(), Error> {
        for route in &differences.missing {
            let added = self.add_route(route).await;
            match route.way {
                // Its interface has just lost the network. That is followed like any other change.
                Way::Local { .. } | Way::ListedLocal { .. } => ignore_unusable(added)?,
                Way::Nowhere | Way::Tunnel { .. } | Way::Listed { .. } => added?,
            }
        }
        for route in differences.unwanted {
            ignore_missing(answer(self.0.route().del(route).execute()).await)?;
        }
        Ok(())
    }

    pub async fn delete_routes(&self) -> Result<(), Error> {
        for route in self.listed_routes().await? {
            ignore_missing(answer(self.0.route().del(route).execute()).await)?;
        }
        Ok(())
    }

    async fn add_route(&self, route: &Route) -> Result<(), Error> {
        answer(self.0.route().add(route.message()).replace().execute()).await
    }

    /// The tunnel's interface, once whoever runs the tunnel has brought it up. Creating it and
    /// giving it addresses is not done here: two owners would get in each other's way.
    pub async fn ready_interface(&self, tunnel: &Tunnel) -> Result<Option<Interface>, Error> {
        let Some(link) = self.find_link(&tunnel.interface).await? else {
            return Ok(None);
        };
        if !link.header.flags.contains(LinkFlags::Up) {
            return Ok(None);
        }
        if let Err(error) = refuse_router_advertisements(&tunnel.interface) {
            log::warn!(
                "Router advertisements stay on for {}: {error}",
                tunnel.interface
            );
        }
        let index = link.header.index;
        if link_needs_change(&link, tunnel.mtu) {
            let link = without_multicast(index, tunnel.mtu);
            answer(self.0.link().set(link).execute()).await?;
        }
        let mut listed = self
            .0
            .address()
            .get()
            .set_link_index_filter(index)
            .execute();
        let mut addresses = vec![];
        while let Some(message) = answer(listed.try_next()).await? {
            addresses.extend(address_of(&message).filter(|found| tunnel.addresses.contains(found)));
        }
        Ok(Some(Interface { index, addresses }))
    }

    /// The interfaces of the plan's local networks that are connected right now, also of those where
    /// only a DNS server is asked.
    pub async fn local_interfaces(&self, plan: &SystemPlan) -> Result<Vec<LocalInterface>, Error> {
        let mut interfaces: Vec<LocalInterface> = vec![];
        for (_, local) in plan.local_ways() {
            let index = local.connection.interface;
            if interfaces.iter().any(|known| known.index == index) {
                continue;
            }
            let mut found = self.0.link().get().match_index(index.0).execute();
            let link = match answer(found.try_next()).await {
                Err(Error::NetlinkError(error)) if is_missing(&error) => None,
                link => link?,
            };
            let up = LinkFlags::Up | LinkFlags::LowerUp;
            if !link.is_some_and(|link| link.header.flags.contains(up)) {
                continue;
            }
            let addresses = self.0.address().get().set_link_index_filter(index.0);
            let mut listed = addresses.execute();
            let mut addresses = vec![];
            while let Some(message) = answer(listed.try_next()).await? {
                let own = address_of(&message);
                let own = own.map(|own| IpNetwork::new(own, message.header.prefix_len));
                addresses.extend(own.and_then(Result::ok));
            }
            interfaces.push(LocalInterface { index, addresses });
        }
        Ok(interfaces)
    }

    /// Whether this machine has it, on any link.
    async fn has_address(&self, address: IpAddr) -> Result<bool, Error> {
        let found = self.0.address().get().set_address_filter(address);
        let mut found = found.execute();
        Ok(answer(found.try_next()).await?.is_some())
    }

    async fn find_link(&self, name: &str) -> Result<Option<LinkMessage>, Error> {
        let mut found = self.0.link().get().match_name(name).execute();
        match answer(found.try_next()).await {
            Err(Error::NetlinkError(error)) if is_missing(&error) => Ok(None),
            other => other,
        }
    }
}

#[derive(Debug, Default)]
pub struct Differences {
    missing: Vec<Route>,
    unwanted: Vec<RouteMessage>,
}

impl Differences {
    pub fn is_empty(&self) -> bool {
        self.missing.is_empty() && self.unwanted.is_empty()
    }
}

fn differences(listed: Vec<RouteMessage>, wanted: Vec<Route>) -> Differences {
    let present: Vec<_> = listed.iter().map(Route::parse).collect();
    let missing = wanted
        .iter()
        .filter(|route| !present.contains(&Some(**route)));
    let missing = missing.copied().collect();
    let replaced = |old: Option<Route>| {
        old.is_some_and(|old| wanted.iter().any(|new| takes_place_of(new, &old)))
    };
    let unwanted = listed.into_iter().zip(present);
    let unwanted = unwanted.filter(|(_, route)| !replaced(*route));
    Differences {
        missing,
        unwanted: unwanted.map(|(message, _)| message).collect(),
    }
}

/// Whether a route blocks, leads into the tunnel or a network for a range that `plan` sends there,
/// or leads to the forwarder for a server whose queries it gets.
fn may_stay(route: Option<Route>, plan: &SystemPlan) -> bool {
    match route {
        Some(Route {
            way: Way::Nowhere, ..
        }) => true,
        Some(Route {
            range,
            way: Way::Tunnel { .. },
        }) => {
            let is_redirected = |dns: &DnsRedirect| {
                let mut servers = dns.advertised.iter().copied().map(IpNetwork::from);
                servers.any(|server| server == range)
            };
            plan.paths.contains(&(range, Path::WireGuard))
                || plan.dns.as_ref().is_some_and(is_redirected)
        }
        Some(Route {
            range,
            way: Way::Listed { .. },
        }) => {
            let server = plan.dns.as_ref().and_then(|dns| dns.tunnel_server);
            plan.tunnel.is_some() && server.map(IpNetwork::from) == Some(range)
        }
        Some(Route {
            range,
            way: Way::Local {
                interface, gateway, ..
            },
        }) => leads_to(plan.local_paths(), range, interface, gateway),
        Some(Route {
            range,
            way: Way::ListedLocal {
                interface, gateway, ..
            },
        }) => leads_to(plan.home_servers(), range, interface, gateway),
        None => false,
    }
}

/// Whether one of `ways` is this one.
fn leads_to(
    mut ways: impl Iterator<Item = (IpNetwork, LocalPath)>,
    range: IpNetwork,
    interface: u32,
    gateway: Option<IpAddr>,
) -> bool {
    ways.any(|(wanted, local)| {
        let to = (local.connection.interface.0, local.gateway);
        wanted == range && to == (interface, gateway)
    })
}

/// Whether `new` is `old`, or has replaced it in the kernel: in one table, one range has one route of
/// each priority.
fn takes_place_of(new: &Route, old: &Route) -> bool {
    let place = |route: &Route| (route.range, route.table(), route.priority());
    place(new) == place(old)
}

fn link_needs_change(link: &LinkMessage, mtu: u16) -> bool {
    let multicast = link.header.flags.contains(LinkFlags::Multicast);
    multicast || !link.attributes.contains(&LinkAttribute::Mtu(mtu.into()))
}

/// Without multicast, no resolver uses the interface for LLMNR or mDNS. The kernel's own
/// WireGuard interfaces are like that too.
fn without_multicast(index: u32, mtu: u16) -> LinkMessage {
    let mut link = LinkUnspec::new_with_index(index).mtu(mtu.into()).build();
    link.header.change_mask = LinkFlags::Multicast;
    link
}

/// The interface's own address, not the other end's.
fn address_of(message: &AddressMessage) -> Option<IpAddr> {
    let address = |local: bool| {
        message
            .attributes
            .iter()
            .find_map(|attribute| match attribute {
                AddressAttribute::Local(address) if local => Some(*address),
                AddressAttribute::Address(address) if !local => Some(*address),
                _ => None,
            })
    };
    address(true).or_else(|| address(false))
}

fn refuse_router_advertisements(interface: &str) -> io::Result<()> {
    let switch = format!("/proc/sys/net/ipv6/conf/{interface}/accept_ra");
    if FilePath::new(&switch).exists() && fs::read_to_string(&switch)?.trim() != "0" {
        fs::write(switch, "0")?;
    }
    Ok(())
}

pub fn has_ipv6() -> bool {
    FilePath::new("/proc/sys/net/ipv6").exists()
}

fn ignore_missing(result: Result<(), Error>) -> Result<(), Error> {
    match result {
        Err(Error::NetlinkError(error)) if is_missing(&error) => Ok(()),
        other => other,
    }
}

/// For an interface that is gone or down, or has lost the address the route starts from.
fn ignore_unusable(result: Result<(), Error>) -> Result<(), Error> {
    const UNUSABLE: [i32; 3] = [libc::ENETDOWN, libc::ENETUNREACH, libc::EINVAL];
    match result {
        Err(Error::NetlinkError(error)) if has_code(&error, &UNUSABLE) => Ok(()),
        other => ignore_missing(other),
    }
}

fn is_missing(error: &ErrorMessage) -> bool {
    const GONE: [i32; 4] = [libc::ENOENT, libc::ESRCH, libc::ENODEV, libc::EADDRNOTAVAIL];
    has_code(error, &GONE)
}

fn has_code(error: &ErrorMessage, codes: &[i32]) -> bool {
    let code = error.to_io().raw_os_error();
    code.is_some_and(|code| codes.contains(&code))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Carrier, Confirmed, Connection, HomeServer, MullvadState,
        names::{DIRECT_CARRIER_MARK, DNS_DIRECT_MARK, DNS_TUNNEL_MARK, EXCLUDED_MARK},
    };

    fn ours() -> [RuleMessage; 3] {
        rules_of(AddressFamily::Inet).try_into().unwrap()
    }

    /// As the kernel lists it.
    fn listed(mut rule: RuleMessage, priority: u32) -> RuleMessage {
        let has_mask = |one: &RuleAttribute| matches!(one, RuleAttribute::FwMask(_));
        if mark_of_rule(&rule).is_some() && !rule.attributes.iter().any(has_mask) {
            rule.attributes.push(RuleAttribute::FwMask(u32::MAX));
        }
        rule.attributes.extend([
            RuleAttribute::Priority(priority),
            RuleAttribute::SuppressPrefixLen(u32::MAX),
        ]);
        rule
    }

    fn plain(table: u32) -> RuleMessage {
        let mut rule = ours()[0].clone();
        rule.attributes = vec![RuleAttribute::Table(table)];
        rule
    }

    fn mullvads() -> [RuleMessage; 2] {
        let marked = |table| {
            let mut rule = plain(table);
            rule.header.flags = RuleFlags::Invert;
            rule.attributes.extend([
                RuleAttribute::FwMark(PAST_KRTEK_MARKS),
                RuleAttribute::FwMask(PAST_KRTEK_MASK),
            ]);
            rule
        };
        let mut without_default = marked(MAIN_TABLE);
        without_default
            .attributes
            .push(RuleAttribute::SuppressPrefixLen(0));
        [without_default, marked(MULLVAD_ROUTING_TABLE)]
    }

    fn system(middle: &[RuleMessage]) -> Vec<RuleMessage> {
        let mut rules = vec![listed(plain(LOCAL_TABLE), 0)];
        let middle = middle.iter().cloned().zip(100..);
        rules.extend(middle.map(|(rule, priority)| listed(rule, priority)));
        rules.extend([listed(plain(MAIN_TABLE), 32766), listed(plain(253), 32767)]);
        rules
    }

    #[test]
    fn rules_are_in_order_before_others() {
        assert!(in_order(&system(&ours()), &ours()));
        assert!(in_order(
            &system(&[ours().as_slice(), &mullvads()].concat()),
            &ours()
        ));
    }

    #[test]
    fn rules_behind_mullvads_are_noticed() {
        assert!(!in_order(
            &system(&[mullvads().as_slice(), &ours()].concat()),
            &ours()
        ));
        let [first, second, last] = ours();
        let [without_default, marked] = mullvads();
        assert!(!in_order(
            &system(&[first, second, without_default, last, marked]),
            &ours()
        ));
    }

    #[test]
    fn missing_repeated_and_swapped_rules_are_noticed() {
        assert!(!in_order(&system(&[]), &ours()));
        assert!(!in_order(&system(&ours()[1..]), &ours()));
        assert!(!in_order(&system(&[ours(), ours()].concat()), &ours()));
        let [first, second, last] = ours();
        assert!(!in_order(&system(&[last, first, second]), &ours()));
    }

    #[test]
    fn rules_get_the_places_before_all_others() {
        assert_eq!(priorities(&system(&[]), &ours()), [32763, 32764, 32765]);
        assert_eq!(priorities(&system(&mullvads()), &ours()), [97, 98, 99]);
        // `ip rule flush` leaves one rule.
        let flushed = [listed(plain(LOCAL_TABLE), 0)];
        assert_eq!(priorities(&flushed, &ours()), [32763, 32764, 32765]);
    }

    /// Or they would move towards zero each time they are put back.
    #[test]
    fn own_rules_do_not_count_for_the_places() {
        let behind = system(&[mullvads().as_slice(), &ours()].concat());
        let twice = system(&[ours().as_slice(), &mullvads()].concat());
        assert_eq!(priorities(&behind, &ours()), [97, 98, 99]);
        assert_eq!(priorities(&twice, &ours()), [100, 101, 102]);
    }

    #[test]
    fn a_rule_that_nothing_can_come_before_is_no_reason_to_repair() {
        let mut rules = vec![listed(plain(LOCAL_TABLE), 0), listed(plain(100), 0)];
        assert!(!in_order(&rules, &ours()));
        rules.extend(
            ours()
                .into_iter()
                .zip([32763, 32764, 32765])
                .map(|(rule, priority)| listed(rule, priority)),
        );
        assert!(in_order(&rules, &ours()));
        rules.push(listed(plain(MAIN_TABLE), 32766));
        assert!(in_order(&rules, &ours()));
    }

    #[test]
    fn another_program_in_front_is_noticed() {
        let mut rules = system(&ours());
        rules.insert(1, listed(plain(52), 6));
        assert!(!in_order(&rules, &ours()));
        assert_eq!(priorities(&rules, &ours()), [3, 4, 5]);
    }

    /// Mullvad's rule is not the nested carrier's.
    #[test]
    fn rules_of_others_are_not_ours() {
        for rule in system(&mullvads()) {
            assert!(!is_own(&rule, &ours()), "{rule:?}");
        }
        for selector in [
            RuleAttribute::Iifname("eth0".to_owned()),
            RuleAttribute::Oifname("eth0".to_owned()),
            RuleAttribute::L3MDev(true),
            RuleAttribute::TunId(1),
            // Every packet without a mark.
            RuleAttribute::FwMask(u32::MAX),
        ] {
            let mut lookalike = ours()[2].clone();
            lookalike.attributes.push(selector);
            assert!(!is_own(&lookalike, &ours()), "{lookalike:?}");
        }
        let mut for_one_service = ours()[2].clone();
        for_one_service.header.tos = 0x10;
        assert!(!is_own(&for_one_service, &ours()));
        let mut for_more_marks = ours()[0].clone();
        for_more_marks.attributes.push(RuleAttribute::FwMask(0xff));
        assert!(!is_own(&for_more_marks, &ours()));
        let mut for_the_others = ours()[2].clone();
        for_the_others.header.flags = RuleFlags::empty();
        assert!(!is_own(&for_the_others, &ours()));
    }

    #[test]
    fn rules_of_another_version_are_replaced() {
        let marked = |mark, table| {
            let mut rule = plain(table);
            rule.attributes.push(RuleAttribute::FwMark(mark));
            rule
        };
        // Those of the first test builds, where they are not the same as now.
        let earlier = [
            marked(0x6b76, MAIN_TABLE),
            marked(NESTED_CARRIER_MARK, 0x6d6f_6c65),
            marked(0x6b75, MAIN_TABLE),
            plain(ROUTING_TABLE),
        ];
        for place in [0, 3] {
            let mut rules = ours().to_vec();
            rules.splice(place..place, earlier.clone());
            let rules = system(&rules);
            assert!(!in_order(&rules, &ours()));
            assert_eq!(priorities(&rules, &ours()), [32763, 32764, 32765]);
        }
        let listed: Vec<_> = earlier.map(|rule| listed(rule, 100)).into();
        assert_eq!(obsolete_rules(&listed, &ours(), &[97, 98, 99]).len(), 4);
        for rule in listed {
            assert!(is_own(&rule, &ours()), "{rule:?}");
        }
    }

    /// The kernel lists it like a rule for all packets.
    #[test]
    fn the_mark_zero_without_a_mask_selects_nothing() {
        let without_a_mark = [plain(100)];
        let mut the_same = plain(100);
        the_same.attributes.push(RuleAttribute::FwMark(0));
        assert!(is_own(&the_same, &without_a_mark));
        the_same.attributes.push(RuleAttribute::FwMask(u32::MAX));
        assert!(!is_own(&the_same, &without_a_mark));
    }

    #[test]
    fn of_two_equal_rules_one_is_obsolete() {
        let places = [97, 98, 99];
        let [first, second, last] = ours();
        let right = [
            listed(first.clone(), 97),
            listed(second, 98),
            listed(last, 99),
        ];
        assert!(obsolete_rules(&right, &ours(), &places).is_empty());
        let twice = [right[0].clone(), right[0].clone(), listed(first, 50)];
        assert_eq!(
            obsolete_rules(&twice, &ours(), &places),
            [&twice[1], &twice[2]]
        );
    }

    /// Whether the kernel would use the rule for a packet with this mark.
    fn selects(rule: &RuleMessage, mark: u32) -> bool {
        let is_marked = mark_of_rule(rule).is_none_or(|(value, mask)| (mark ^ value) & mask == 0);
        is_marked != rule.header.flags.contains(RuleFlags::Invert)
    }

    /// Neither the private paths nor Mullvad's tunnel are for them.
    #[test]
    fn what_goes_past_krtek_skips_its_rules_and_all_others_do_not() {
        let [_, own] = mullvads();
        for rule in [&ours()[2], &own] {
            for mark in [EXCLUDED_MARK, DIRECT_CARRIER_MARK, DNS_DIRECT_MARK] {
                assert!(!selects(rule, mark), "{mark:x}");
            }
            for mark in [0, DNS_TUNNEL_MARK, 0x6d6f_6c65, 51820, 0x306c, 0x3067] {
                assert!(selects(rule, mark), "{mark:x}");
            }
        }
        assert!(selects(&ours()[0], NESTED_CARRIER_MARK));
        assert!(selects(&ours()[1], DNS_LISTED_MARK));
        assert!(!selects(&ours()[0], 0) && !selects(&ours()[1], 0));
    }

    #[test]
    fn a_dns_server_without_a_way_gets_one_to_the_forwarder() {
        const LINK: u32 = 7;
        let servers = ["192.168.60.1", "192.168.50.1", "192.0.2.53", "fd50:0:50::1"];
        let mut plan = plan();
        plan.dns = Some(DnsRedirect {
            advertised: servers.map(|server| server.parse().unwrap()).into(),
            ..DnsRedirect::default()
        });
        let tunnel = Interface {
            index: 5,
            addresses: plan.tunnel.as_ref().unwrap().addresses.clone(),
        };
        let redirected = |tunnel: Option<&Interface>, link, ipv6| -> Vec<String> {
            let others = wanted_routes(&plan, tunnel, true);
            let routes = routes_to_forwarder(&plan, &others, link, ipv6);
            for route in &routes {
                assert_eq!(Route::parse(&route.message()), Some(*route));
                assert!(may_stay(Some(*route), &plan));
            }
            let ranges = routes.iter().map(|route| route.range.to_string());
            ranges.collect()
        };
        // Blocked, into the tunnel, and not private.
        assert_eq!(
            redirected(Some(&tunnel), Some(LINK), true),
            ["192.168.60.1/32"]
        );
        assert_eq!(
            redirected(None, Some(LINK), true),
            ["192.168.60.1/32", "192.168.50.1/32", "fd50:0:50::1/128"]
        );
        assert_eq!(
            redirected(None, Some(LINK), false),
            ["192.168.60.1/32", "192.168.50.1/32"]
        );
        assert!(redirected(None, None, true).is_empty());
    }

    #[test]
    fn the_server_for_listed_names_has_a_way_of_its_own() {
        for server in ["192.0.2.53", "2001:db8::53", "192.168.50.53"] {
            let server: IpAddr = server.parse().unwrap();
            let mut plan = plan();
            plan.dns = Some(DnsRedirect {
                tunnel_server: Some(server),
                ..DnsRedirect::default()
            });
            assert_eq!(listed_route(&plan, None, true), None);
            let route = listed_route(&plan, Some(&interface(&plan)), true).unwrap();
            assert_eq!(route.range, server.into());
            assert_eq!(table_of_route(&route.message()), DNS_ROUTING_TABLE);
            assert_eq!(Route::parse(&route.message()), Some(route));
            assert!(may_stay(Some(route), &plan));
            assert!(!may_stay(Some(route), &plan.blocked()));
            // Nobody else sees it.
            let others = wanted_routes(&plan, Some(&interface(&plan)), true);
            assert!(others.iter().all(|other| other.table() == ROUTING_TABLE));
            assert_eq!(
                others.len(),
                wanted_routes(&super::tests::plan(), Some(&interface(&plan)), true).len()
            );
        }
    }

    #[test]
    fn both_families_have_the_same_rules() {
        let rules = routing_rules();
        assert_eq!(rules.len(), 6);
        for (one, other) in rules[..3].iter().zip(&rules[3..]) {
            assert_eq!(one.header.family, AddressFamily::Inet);
            assert_eq!(other.header.family, AddressFamily::Inet6);
            assert_eq!(one.header.flags, other.header.flags);
            assert_eq!(one.attributes, other.attributes);
        }
    }

    fn plan() -> SystemPlan {
        SystemPlan {
            revision: 1,
            paths: vec![
                ("192.168.50.0/24".parse().unwrap(), Path::WireGuard),
                ("192.168.60.0/24".parse().unwrap(), Path::Blocked),
                ("fd50:0:50::/64".parse().unwrap(), Path::WireGuard),
            ],
            tunnel: Some(Tunnel {
                interface: "krtek-wg".to_owned(),
                addresses: vec!["10.50.0.2".parse().unwrap(), "fd50:0:1::2".parse().unwrap()],
                mtu: 1420,
                carrier: Carrier::Direct {
                    endpoint: "198.51.100.22:51820".parse().unwrap(),
                },
            }),
            mullvad: MullvadState::Off,
            dns: None,
            excluded_apps: None,
        }
    }

    /// Up, with all addresses.
    fn interface(plan: &SystemPlan) -> Interface {
        Interface {
            index: 5,
            addresses: plan.tunnel.as_ref().unwrap().addresses.clone(),
        }
    }

    fn local(gateway: Option<&str>) -> LocalPath {
        LocalPath {
            connection: Confirmed {
                interface: InterfaceIndex(7),
                count: Some(1),
                connection: Connection::default(),
            },
            gateway: gateway.map(|gateway| gateway.parse().unwrap()),
        }
    }

    /// One range on the network, one behind another device of it, and one of IPv6.
    fn local_plan() -> SystemPlan {
        let path = |range: &str, gateway| (range.parse().unwrap(), Path::Local(local(gateway)));
        SystemPlan {
            paths: vec![
                path("10.0.5.0/24", None),
                path("10.9.0.0/16", Some("192.168.1.1")),
                path("fd01::/64", None),
            ],
            ..plan().blocked()
        }
    }

    fn local_interface() -> LocalInterface {
        let addresses = ["192.168.1.100/24", "10.0.5.2/24", "fd01::2/64"];
        LocalInterface {
            index: InterfaceIndex(7),
            addresses: addresses.map(|own| own.parse().unwrap()).into(),
        }
    }

    #[test]
    fn a_local_range_leads_into_its_network_from_an_address_that_is_known_there() {
        let sources = |interfaces: &[LocalInterface]| -> Vec<_> {
            let routes = local_routes(&local_plan(), interfaces, true);
            let source = |route: &Route| match route.way {
                Way::Local { source, .. } => source.map(|source| source.to_string()),
                _ => panic!("only local routes"),
            };
            routes.iter().map(source).collect()
        };
        let expected = [Some("10.0.5.2".into()), Some("192.168.1.100".into()), None];
        assert_eq!(sources(&[local_interface()]), expected);
        // Not connected, or connected with another interface.
        assert!(sources(&[]).is_empty());
        let other = LocalInterface {
            index: InterfaceIndex(8),
            ..local_interface()
        };
        assert!(sources(&[other]).is_empty());
        assert_eq!(
            local_routes(&local_plan(), &[local_interface()], false).len(),
            2
        );
    }

    /// Whatever the ranges of the plan are, and behind a router too.
    #[test]
    fn a_server_for_listed_names_at_home_has_a_way_of_its_own() {
        for (address, gateway) in [("192.168.1.53", None), ("10.99.0.53", Some("192.168.1.1"))] {
            let mut plan = plan().blocked();
            let connection = Confirmed {
                interface: InterfaceIndex(7),
                count: None,
                connection: Connection::default(),
            };
            plan.dns = Some(DnsRedirect {
                home_servers: vec![HomeServer {
                    address: address.parse().unwrap(),
                    local: LocalPath {
                        connection,
                        gateway: gateway.map(|gateway| gateway.parse().unwrap()),
                    },
                }],
                ..DnsRedirect::default()
            });
            assert!(
                listed_local_routes(&plan, &[], true).is_empty(),
                "not connected"
            );
            let routes = listed_local_routes(&plan, &[local_interface()], true);
            let [route] = routes[..] else {
                panic!("one server has one route");
            };
            let message = route.message();
            assert_eq!(table_of_route(&message), DNS_ROUTING_TABLE);
            assert_eq!(Route::parse(&message), Some(route));
            let source = Some("192.168.1.100".parse().unwrap());
            assert!(matches!(route.way, Way::ListedLocal { source: from, .. } if from == source));
            assert!(may_stay(Some(route), &plan));
            assert!(!may_stay(Some(route), &plan.blocked()));
            // Once it is there, it is left alone, also beside another one for the same range.
            let beside = Route {
                way: Way::Nowhere,
                ..route
            };
            let wanted = vec![route, beside];
            let listed = wanted.iter().map(Route::message).collect();
            assert!(differences(listed, wanted).is_empty());
            // Nobody else sees it.
            assert!(local_routes(&plan, &[local_interface()], true).is_empty());
        }
    }

    /// It has a way there already, so what goes to it is the firewall's business alone.
    #[test]
    fn a_dns_server_in_a_permitted_local_range_needs_no_route_to_the_forwarder() {
        let mut plan = local_plan();
        plan.dns = Some(DnsRedirect {
            advertised: vec!["10.0.5.1".parse().unwrap()],
            ..DnsRedirect::default()
        });
        let to_forwarder = |interfaces: &[LocalInterface]| {
            let mut others = wanted_routes(&plan, None, true);
            others.extend(local_routes(&plan, interfaces, true));
            routes_to_forwarder(&plan, &others, Some(9), true).len()
        };
        assert_eq!(to_forwarder(&[local_interface()]), 0);
        assert_eq!(to_forwarder(&[]), 1);
    }

    #[test]
    fn local_routes_are_recognized_and_end_with_their_permission() {
        let plan = local_plan();
        let routes = local_routes(&plan, &[local_interface()], true);
        for route in &routes {
            assert_eq!(Route::parse(&route.message()), Some(*route));
            assert!(may_stay(Some(*route), &plan));
            assert!(!may_stay(Some(*route), &plan.blocked()));
        }
        // The same range behind another device.
        let mut moved = local_plan();
        moved.paths[1].1 = Path::Local(local(Some("192.168.1.2")));
        assert!(!may_stay(Some(routes[1]), &moved));
        assert_eq!(wanted_routes(&plan, None, true).len(), 3);
        let link = |index| {
            let mut link = LinkMessage::default();
            link.header.index = index;
            RouteNetlinkMessage::NewLink(link)
        };
        assert!(concerns_us(&link(7), &plan));
        assert!(!concerns_us(&link(8), &plan));
    }

    fn into_tunnel(routes: &[Route]) -> Vec<String> {
        let tunnel = routes.iter().filter(|route| route.way != Way::Nowhere);
        tunnel.map(|route| route.range.to_string()).collect()
    }

    #[test]
    fn every_range_is_blocked_underneath() {
        for interface in [None, Some(interface(&plan()))] {
            let routes = wanted_routes(&plan(), interface.as_ref(), true);
            let blocked = routes
                .iter()
                .filter(|route| route.way == Way::Nowhere)
                .count();
            assert_eq!(blocked, 3);
        }
    }

    #[test]
    fn routes_into_the_tunnel_need_its_interface() {
        assert!(into_tunnel(&wanted_routes(&plan(), None, true)).is_empty());
        let routes = wanted_routes(&plan(), Some(&interface(&plan())), true);
        assert_eq!(into_tunnel(&routes), ["192.168.50.0/24", "fd50:0:50::/64"]);
    }

    #[test]
    fn a_family_without_an_address_stays_blocked() {
        let mut only_ipv4 = plan();
        only_ipv4.tunnel.as_mut().unwrap().addresses.pop();
        let routes = wanted_routes(&only_ipv4, Some(&interface(&plan())), true);
        assert_eq!(into_tunnel(&routes), ["192.168.50.0/24"]);
    }

    /// The kernel refuses a route with a source address that does not exist yet.
    #[test]
    fn a_route_waits_for_its_source_address() {
        let mut early = interface(&plan());
        early.addresses.pop();
        assert!(!early.has_all_addresses(plan().tunnel.as_ref().unwrap()));
        let routes = wanted_routes(&plan(), Some(&early), true);
        assert_eq!(into_tunnel(&routes), ["192.168.50.0/24"]);
        assert!(interface(&plan()).has_all_addresses(plan().tunnel.as_ref().unwrap()));
    }

    #[test]
    fn without_ipv6_there_are_no_ipv6_routes() {
        let routes = wanted_routes(&plan(), Some(&interface(&plan())), false);
        assert!(routes.iter().all(|route| route.range.is_ipv4()));
        assert_eq!(routes.len(), 3);
    }

    #[test]
    fn routes_are_recognized_when_they_are_read_back() {
        for route in wanted_routes(&plan(), Some(&interface(&plan())), true) {
            assert_eq!(Route::parse(&route.message()), Some(route));
            assert_eq!(table_of_route(&route.message()), ROUTING_TABLE);
        }
    }

    #[test]
    fn a_route_somebody_else_added_is_not_ours() {
        let mut route = wanted_routes(&plan(), Some(&interface(&plan())), true)[0].message();
        route.header.kind = RouteType::Unicast;
        route.attributes.push(RouteAttribute::Oif(2));
        assert_eq!(Route::parse(&route), None);
    }

    #[test]
    fn a_changed_source_replaces_the_route() {
        let old = wanted_routes(&plan(), Some(&interface(&plan())), true);
        let mut changed = plan();
        changed.tunnel.as_mut().unwrap().addresses[0] = "10.50.0.3".parse().unwrap();
        let new = wanted_routes(&changed, Some(&interface(&changed)), true);
        assert_ne!(old, new);
        assert!(
            old.iter()
                .all(|old| new.iter().any(|new| takes_place_of(new, old)))
        );
        let block = old[0];
        assert!(
            !new.iter()
                .any(|new| new.way != Way::Nowhere && takes_place_of(new, &block))
        );
    }

    #[test]
    fn routes_that_are_as_wanted_are_left_alone() {
        let wanted = wanted_routes(&plan(), Some(&interface(&plan())), true);
        let listed: Vec<_> = wanted.iter().map(Route::message).collect();
        assert!(differences(listed.clone(), wanted.clone()).is_empty());

        let without_one = differences(listed[1..].to_vec(), wanted.clone());
        assert_eq!(without_one.missing, wanted[..1]);
        assert!(without_one.unwanted.is_empty());

        let mut foreign = wanted[0].message();
        foreign.header.kind = RouteType::Unicast;
        let with_foreign = differences([listed, vec![foreign.clone()]].concat(), wanted);
        assert!(with_foreign.missing.is_empty());
        assert_eq!(with_foreign.unwanted, [foreign]);
    }

    #[test]
    fn restricting_only_keeps_blocks_and_what_the_new_plan_has_too() {
        let routes = wanted_routes(&plan(), Some(&interface(&plan())), true);
        let kept = |next: &SystemPlan| {
            let kept = routes.iter().filter(|route| may_stay(Some(**route), next));
            (
                kept.clone().count(),
                into_tunnel(&kept.copied().collect::<Vec<_>>()),
            )
        };
        assert_eq!(kept(&plan()).0, routes.len());
        assert_eq!(kept(&plan().blocked()), (3, vec![]));
        let mut fewer = plan();
        fewer.paths[0].1 = Path::Blocked;
        assert_eq!(kept(&fewer), (4, vec!["fd50:0:50::/64".to_owned()]));
        assert!(!may_stay(None, &plan()));
    }

    fn link(flags: LinkFlags, mtu: u32) -> LinkMessage {
        let mut link = LinkMessage::default();
        link.header.flags = flags;
        link.attributes = vec![
            LinkAttribute::IfName("krtek-wg".to_owned()),
            LinkAttribute::Mtu(mtu),
        ];
        link
    }

    #[test]
    fn a_ready_interface_is_left_alone() {
        assert!(!link_needs_change(
            &link(LinkFlags::Up | LinkFlags::Noarp, 1420),
            1420
        ));
        assert!(link_needs_change(
            &link(LinkFlags::Up | LinkFlags::Multicast, 1420),
            1420
        ));
        assert!(link_needs_change(&link(LinkFlags::Up, 1500), 1420));
    }

    #[test]
    fn multicast_is_switched_off_and_nothing_else() {
        let link = without_multicast(5, 1420);
        assert_eq!(link.header.flags, LinkFlags::empty());
        assert_eq!(link.header.change_mask, LinkFlags::Multicast);
    }

    #[test]
    fn only_changes_that_matter_are_looked_at() {
        let with_tunnel = plan();
        let without = plan().blocked();
        let mut with_dns = without.clone();
        with_dns.dns = Some(DnsRedirect::default());
        let named = |name: &str| {
            let mut link = link(LinkFlags::Up, 1420);
            link.attributes = vec![LinkAttribute::IfName(name.to_owned())];
            RouteNetlinkMessage::NewLink(link)
        };
        assert!(concerns_us(&named("krtek-wg"), &with_tunnel));
        assert!(!concerns_us(&named("eth0"), &with_tunnel));
        assert!(!concerns_us(&named("krtek-wg"), &without));
        let address = RouteNetlinkMessage::DelAddress(AddressMessage::default());
        assert!(concerns_us(&address, &with_tunnel));
        assert!(concerns_us(&address, &with_dns));
        assert!(!concerns_us(&address, &without));
        let own = wanted_routes(&plan(), None, true)[0].message();
        let mut other = own.clone();
        other
            .attributes
            .retain(|attribute| !matches!(attribute, RouteAttribute::Table(_)));
        assert!(concerns_us(&RouteNetlinkMessage::DelRoute(own), &without));
        assert!(!concerns_us(
            &RouteNetlinkMessage::DelRoute(other),
            &without
        ));
        assert!(concerns_us(
            &RouteNetlinkMessage::DelRule(ours()[0].clone()),
            &without
        ));
    }
}
