//! The private paths' own nftables table: writing it, and noticing when others change it.

use super::permissions::{Action, Chain, Match, Protocol, Rule};
use crate::{
    AppGroup,
    names::{
        DNS_FIREWALL_TABLE, DNS_REDIRECT_PORT, DNS_REDIRECTED_MARK, EXCLUDED_CONNECTION_MARK,
        EXCLUDED_MARK, FIREWALL_TABLE,
    },
};
use ipnetwork::IpNetwork;
use netlink_sys::{
    AsyncSocket, AsyncSocketExt, SocketAddr, TokioSocket, protocols::NETLINK_NETFILTER,
};
use nftnl::{
    Batch, FinalizedBatch, MsgType, ProtoFamily, Table,
    expr::{
        IcmpCode, Icmpv6HeaderField, Immediate, InterfaceName, Nat, NatType, Payload, Register,
        RejectionType, TransportHeaderField, Verdict,
    },
    nft_expr,
};
use nix::sys::socket::{setsockopt, sockopt};
use std::{
    ffi::CString,
    io,
    net::IpAddr,
    os::fd::{AsRawFd, BorrowedFd},
};

/// After the source address has been rewritten (`srcnat` is 100).
const AFTER_SOURCE_NAT: i32 = libc::NF_IP_PRI_NAT_SRC + 10;

const CHAINS: [Chain; 6] = [
    Chain::Output,
    Chain::Forward,
    Chain::Leaving,
    Chain::Arriving,
    Chain::Excluding,
    Chain::ExcludedSource,
];
const DNS_CHAINS: [Chain; 5] = [
    Chain::OwnQueries,
    Chain::ForwardedQueries,
    Chain::Output,
    Chain::Forward,
    Chain::Leaving,
];

impl Chain {
    fn name(self) -> &'static std::ffi::CStr {
        match self {
            Chain::Output => c"output",
            Chain::Forward => c"forward",
            Chain::Leaving => c"leaving",
            Chain::Arriving => c"arriving",
            Chain::OwnQueries => c"own-queries",
            Chain::ForwardedQueries => c"forwarded-queries",
            Chain::Excluding => c"excluding",
            Chain::ExcludedSource => c"excluded-source",
        }
    }

    fn hook(self) -> (nftnl::Hook, i32) {
        match self {
            Chain::Output => (nftnl::Hook::Out, libc::NF_IP_PRI_FILTER),
            Chain::Forward => (nftnl::Hook::Forward, libc::NF_IP_PRI_FILTER),
            Chain::Leaving => (nftnl::Hook::PostRouting, AFTER_SOURCE_NAT),
            Chain::Arriving => (nftnl::Hook::PreRouting, libc::NF_IP_PRI_MANGLE),
            Chain::OwnQueries => (nftnl::Hook::Out, libc::NF_IP_PRI_NAT_DST),
            Chain::ForwardedQueries => (nftnl::Hook::PreRouting, libc::NF_IP_PRI_NAT_DST),
            Chain::Excluding => (nftnl::Hook::Out, libc::NF_IP_PRI_MANGLE),
            Chain::ExcludedSource => (nftnl::Hook::PostRouting, libc::NF_IP_PRI_NAT_SRC),
        }
    }

    fn kind(self) -> nftnl::ChainType {
        match self {
            Chain::OwnQueries | Chain::ForwardedQueries | Chain::ExcludedSource => {
                nftnl::ChainType::Nat
            }
            Chain::Excluding => nftnl::ChainType::Route,
            _ => nftnl::ChainType::Filter,
        }
    }

    /// Tells the sender where that is possible. A packet that is already leaving can only
    /// be dropped.
    fn block(self) -> Verdict {
        match self {
            Chain::Output | Chain::Forward => {
                Verdict::Reject(RejectionType::Icmp(IcmpCode::PortUnreach))
            }
            _ => Verdict::Drop,
        }
    }
}

/// Replace the whole table in one transaction. There is no moment without it. The table for DNS is
/// replaced with it, and only exists while it has rules.
///
/// Returns the port the change was made from, which is how [`Watcher`] tells it apart.
pub fn replace_table(rules: &[Rule], dns_rules: &[Rule]) -> io::Result<u32> {
    let mut batch = batch_for(rules.len() + dns_rules.len());
    let (table, dns_table) = (table(FIREWALL_TABLE)?, table(DNS_FIREWALL_TABLE)?);
    add_deletion(&mut batch, &table);
    add_table(&mut batch, &table, &CHAINS, rules)?;
    add_deletion(&mut batch, &dns_table);
    if !dns_rules.is_empty() {
        add_table(&mut batch, &dns_table, &DNS_CHAINS, dns_rules)?;
    }
    send(&batch.finalize())
}

/// Deleting a table that does not exist is an error, so add it first.
fn add_deletion(batch: &mut Batch, table: &Table) {
    batch.add(table, MsgType::Add);
    batch.add(table, MsgType::Del);
}

fn add_table(batch: &mut Batch, table: &Table, chains: &[Chain], rules: &[Rule]) -> io::Result<()> {
    batch.add(table, MsgType::Add);
    for chain in chains.iter().copied() {
        let mut nft_chain = nftnl::Chain::new(chain.name(), table);
        let (hook, priority) = chain.hook();
        nft_chain.set_hook(hook, priority);
        nft_chain.set_type(chain.kind());
        nft_chain.set_policy(nftnl::Policy::Accept);
        batch.add(&nft_chain, MsgType::Add);
        for rule in rules.iter().filter(|rule| rule.chain == chain) {
            batch.add(&nft_rule(&nft_chain, rule)?, MsgType::Add);
        }
    }
    Ok(())
}

/// Remove both tables. Not an error if there are none.
pub fn delete_table() -> io::Result<u32> {
    let mut batch = Batch::new();
    add_deletion(&mut batch, &table(FIREWALL_TABLE)?);
    add_deletion(&mut batch, &table(DNS_FIREWALL_TABLE)?);
    send(&batch.finalize())
}

/// Remove the table for DNS and leave the other one.
pub fn delete_dns_table() -> io::Result<()> {
    let mut batch = Batch::new();
    add_deletion(&mut batch, &table(DNS_FIREWALL_TABLE)?);
    send(&batch.finalize()).map(drop)
}

fn table(name: &str) -> io::Result<Table> {
    Ok(Table::new(CString::new(name)?, ProtoFamily::Inet))
}

fn nft_rule<'a>(chain: &'a nftnl::Chain<'_>, rule: &Rule) -> io::Result<nftnl::Rule<'a>> {
    let mut nft_rule = nftnl::Rule::new(chain);
    for matching in &rule.matches {
        add_match(&mut nft_rule, matching)?;
    }
    match rule.action {
        Action::Accept => nft_rule.add_expr(&Verdict::Accept),
        Action::AcceptAndMarkConnection(mark) => {
            nft_rule.add_expr(&nft_expr!(immediate data mark));
            nft_rule.add_expr(&nft_expr!(ct mark set));
            nft_rule.add_expr(&Verdict::Accept);
        }
        Action::Block => nft_rule.add_expr(&rule.chain.block()),
        Action::Mark(mark) => {
            nft_rule.add_expr(&nft_expr!(immediate data mark));
            nft_rule.add_expr(&nft_expr!(meta mark set));
        }
        Action::Exclude => {
            nft_rule.add_expr(&nft_expr!(immediate data EXCLUDED_CONNECTION_MARK));
            nft_rule.add_expr(&nft_expr!(ct mark set));
            nft_rule.add_expr(&nft_expr!(immediate data EXCLUDED_MARK));
            nft_rule.add_expr(&nft_expr!(meta mark set));
        }
        Action::Masquerade => nft_rule.add_expr(&nft_expr!(masquerade)),
        Action::Redirect(address) => {
            nft_rule.add_expr(&nft_expr!(immediate data DNS_REDIRECTED_MARK));
            nft_rule.add_expr(&nft_expr!(ct mark set));
            // The size of what is written has to be that of the address itself.
            let family = match address {
                IpAddr::V4(address) => {
                    nft_rule.add_expr(&nft_expr!(immediate data address));
                    ProtoFamily::Ipv4
                }
                IpAddr::V6(address) => {
                    nft_rule.add_expr(&nft_expr!(immediate data address));
                    ProtoFamily::Ipv6
                }
            };
            nft_rule.add_expr(&Immediate::new(DNS_REDIRECT_PORT.to_be(), Register::Reg2));
            nft_rule.add_expr(&Nat {
                nat_type: NatType::DNat,
                family,
                ip_register: Register::Reg1,
                port_register: Some(Register::Reg2),
            });
        }
    }
    Ok(nft_rule)
}

fn add_match(rule: &mut nftnl::Rule<'_>, matching: &Match) -> io::Result<()> {
    match matching {
        Match::Into(name) => {
            rule.add_expr(&nft_expr!(meta oifname));
            rule.add_expr(&nft_expr!(
                cmp == InterfaceName::Exact(CString::new(name.as_str())?)
            ));
        }
        Match::NotInto(name) => {
            rule.add_expr(&nft_expr!(meta oifname));
            rule.add_expr(&nft_expr!(
                cmp != InterfaceName::Exact(CString::new(name.as_str())?)
            ));
        }
        Match::From(address) => {
            match_family(rule, *address);
            match address {
                IpAddr::V4(_) => rule.add_expr(&nft_expr!(payload ipv4 saddr)),
                IpAddr::V6(_) => rule.add_expr(&nft_expr!(payload ipv6 saddr)),
            }
            rule.add_expr(&nft_expr!(cmp == *address));
        }
        Match::To(range) => {
            match_family(rule, range.ip());
            match range {
                IpNetwork::V4(range) => {
                    rule.add_expr(&nft_expr!(payload ipv4 daddr));
                    rule.add_expr(&nft_expr!(bitwise mask range.mask(), xor 0u32));
                    rule.add_expr(&nft_expr!(cmp == range.network()));
                }
                IpNetwork::V6(range) => {
                    rule.add_expr(&nft_expr!(payload ipv6 daddr));
                    rule.add_expr(&nft_expr!(bitwise mask range.mask(), xor &[0u16; 8][..]));
                    rule.add_expr(&nft_expr!(cmp == range.network()));
                }
            }
        }
        Match::ToPort(protocol, port) => {
            let (number, field) = match protocol {
                Protocol::Tcp => (libc::IPPROTO_TCP, nft_expr!(payload tcp dport)),
                Protocol::Udp => (libc::IPPROTO_UDP, nft_expr!(payload udp dport)),
            };
            rule.add_expr(&nft_expr!(meta l4proto));
            rule.add_expr(&nft_expr!(cmp == number as u8));
            rule.add_expr(&field);
            rule.add_expr(&nft_expr!(cmp == port.to_be()));
        }
        Match::NeighborDiscovery => {
            const SOLICITATION: u8 = 135;
            const ADVERTISEMENT: u8 = 136;
            rule.add_expr(&nft_expr!(meta l4proto));
            rule.add_expr(&nft_expr!(cmp == libc::IPPROTO_ICMPV6 as u8));
            rule.add_expr(&Payload::Transport(TransportHeaderField::Icmpv6(
                Icmpv6HeaderField::Type,
            )));
            rule.add_expr(&nft_expr!(cmp >= SOLICITATION));
            rule.add_expr(&Payload::Transport(TransportHeaderField::Icmpv6(
                Icmpv6HeaderField::Type,
            )));
            rule.add_expr(&nft_expr!(cmp <= ADVERTISEMENT));
        }
        Match::Mark(mark) => {
            rule.add_expr(&nft_expr!(meta mark));
            rule.add_expr(&nft_expr!(cmp == *mark));
        }
        Match::ConnectionMark(mark) => {
            rule.add_expr(&nft_expr!(ct mark));
            rule.add_expr(&nft_expr!(cmp == *mark));
        }
        Match::ArrivingOn(interface) => {
            rule.add_expr(&nft_expr!(meta iif));
            rule.add_expr(&nft_expr!(cmp == interface.0));
        }
        Match::ArrivingFrom(name) => {
            rule.add_expr(&nft_expr!(meta iifname));
            rule.add_expr(&nft_expr!(
                cmp == InterfaceName::Exact(CString::new(name.as_str())?)
            ));
        }
        Match::SentBy(AppGroup::NetClass(class)) => {
            rule.add_expr(&nft_expr!(meta cgroup));
            rule.add_expr(&nft_expr!(cmp == *class));
        }
        Match::SentBy(AppGroup::Cgroup(number)) => {
            rule.add_expr(&nft_expr!(socket cgroupv2 level 1));
            rule.add_expr(&nft_expr!(cmp == *number));
        }
        Match::NotArrivingFrom(name) => {
            rule.add_expr(&nft_expr!(meta iifname));
            rule.add_expr(&nft_expr!(
                cmp != InterfaceName::Exact(CString::new(name.as_str())?)
            ));
        }
    }
    Ok(())
}

/// Has to come before anything is read from the packet's network header.
fn match_family(rule: &mut nftnl::Rule<'_>, address: IpAddr) {
    let family = match address {
        IpAddr::V4(_) => libc::NFPROTO_IPV4,
        IpAddr::V6(_) => libc::NFPROTO_IPV6,
    };
    rule.add_expr(&nft_expr!(meta nfproto));
    rule.add_expr(&nft_expr!(cmp == family as u8));
}

/// A batch with room for this many rules in one piece. The default is enough for a few dozen
/// ranges.
fn batch_for(rules: usize) -> Batch {
    /// Every rule here is shorter than that.
    const RULE: usize = 1024;
    let size = rules.saturating_mul(RULE).min(256 << 20) as u32;
    Batch::with_page_size(size.max(nftnl::default_batch_page_size()))
}

/// Send one transaction and wait until the kernel has confirmed every part of it.
fn send(batch: &FinalizedBatch) -> io::Result<u32> {
    // The kernel takes back what arrives without its end in the same datagram.
    let pages: Vec<_> = batch.iter().collect();
    let [transaction] = pages[..] else {
        return Err(io::Error::other("the firewall change is too large"));
    };
    let socket = mnl::Socket::new(mnl::Bus::Netfilter)?;
    make_room(&socket, transaction.len(), batch.sequence_numbers().len())?;
    let port = socket.portid();
    if socket.send(transaction)? < transaction.len() {
        return Err(io::Error::other("the firewall change was cut off"));
    }

    let mut buffer = vec![0; nftnl::nft_nlmsg_maxsize() as usize];
    let mut expected = batch.sequence_numbers();
    while !expected.is_empty() {
        for message in socket.recv(&mut buffer[..])? {
            let sequence = expected
                .next()
                .ok_or_else(|| io::Error::other("netfilter confirmed more than was sent"))?;
            mnl::cb_run(message?, sequence, port)?;
        }
    }
    Ok(port)
}

/// Let the socket hold the whole transaction, and a confirmation for each of its messages: all
/// of them arrive before the first one can be read.
fn make_room(socket: &mnl::Socket, transaction: usize, messages: usize) -> io::Result<()> {
    /// What the kernel counts for a small message, generously.
    const CONFIRMATION: usize = 2048;
    // SAFETY: The descriptor belongs to `socket`, which outlives this function.
    let descriptor = unsafe { BorrowedFd::borrow_raw(socket.as_raw_fd()) };
    let least = 1 << 17;
    setsockopt(
        &descriptor,
        sockopt::SndBufForce,
        &(transaction * 2).max(least),
    )?;
    setsockopt(
        &descriptor,
        sockopt::RcvBufForce,
        &(messages * CONFIRMATION).max(least),
    )?;
    Ok(())
}

/// Hears about every change to the firewall of this system.
pub struct Watcher(TokioSocket);

impl Watcher {
    pub fn new() -> io::Result<Self> {
        /// `NFNLGRP_NFTABLES`, as a bit.
        const NFTABLES_GROUP: u32 = 1 << (7 - 1);
        let mut socket = TokioSocket::new(NETLINK_NETFILTER)?;
        socket
            .socket_mut()
            .bind(&SocketAddr::new(0, NFTABLES_GROUP))?;
        Ok(Watcher(socket))
    }

    /// The ports from which one of the private paths' tables was changed.
    ///
    /// An error means that changes may have been missed.
    pub async fn changed_from(&self) -> io::Result<Vec<u32>> {
        let (datagram, _) = self.0.recv_from_full().await?;
        let tables = [FIREWALL_TABLE, DNS_FIREWALL_TABLE];
        let changes = tables.map(|table| changes_to_table(&datagram, table));
        Ok(changes.concat())
    }
}

/// Finds the messages in a netlink datagram that are about `table`, and who caused them.
fn changes_to_table(datagram: &[u8], table: &str) -> Vec<u32> {
    // Length, type, flags, sequence and port. Then family, version and resource.
    const HEADER: usize = 16;
    const NETFILTER_HEADER: usize = 4;

    let mut ports = vec![];
    let mut rest = datagram;
    while let Some(length) = read_u32(rest, 0).map(|length| length as usize) {
        let Some(message) = rest.get(..length).filter(|_| length >= HEADER) else {
            break;
        };
        let about = message
            .get(HEADER + NETFILTER_HEADER..)
            .and_then(table_name);
        if let (Some(port), Some(about)) = (read_u32(message, 12), about)
            && about == table.as_bytes()
        {
            ports.push(port);
        }
        rest = rest.get(length.next_multiple_of(4)..).unwrap_or_default();
    }
    ports
}

/// The first attribute of type 1. In every message about a table, chain, rule, set or object
/// that is the name of its table.
fn table_name(mut attributes: &[u8]) -> Option<&[u8]> {
    const TABLE_NAME: u16 = 1;
    loop {
        let length = usize::from(read_u16(attributes, 0)?);
        let kind = read_u16(attributes, 2)?;
        let value = attributes.get(4..length)?;
        if kind == TABLE_NAME {
            return value.strip_suffix(&[0]);
        }
        attributes = attributes.get(length.next_multiple_of(4)..)?;
    }
}

fn read_u32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_ne_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn read_u16(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_ne_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn attribute(kind: u16, value: &[u8]) -> Vec<u8> {
        let mut bytes = (4 + value.len() as u16).to_ne_bytes().to_vec();
        bytes.extend(kind.to_ne_bytes());
        bytes.extend(value);
        bytes.resize(bytes.len().next_multiple_of(4), 0);
        bytes
    }

    fn message(port: u32, attributes: &[u8]) -> Vec<u8> {
        let mut bytes = (20 + attributes.len() as u32).to_ne_bytes().to_vec();
        bytes.extend([0; 8]);
        bytes.extend(port.to_ne_bytes());
        bytes.extend([0; 4]);
        bytes.extend(attributes);
        bytes
    }

    #[test]
    fn changes_are_attributed() {
        let ours = message(7, &attribute(1, b"krtek-private\0"));
        let other_table = message(8, &attribute(1, b"mullvad\0"));
        let later_attribute = message(
            9,
            &[attribute(3, b"x"), attribute(1, b"krtek-private\0")].concat(),
        );
        // The number of the new ruleset has type 1 too.
        let generation = message(10, &attribute(1, &5u32.to_be_bytes()));
        let datagram = [ours, other_table, later_attribute, generation].concat();
        assert_eq!(changes_to_table(&datagram, "krtek-private"), [7, 9]);
    }

    #[test]
    fn a_longer_name_is_another_table() {
        let other = message(7, &attribute(1, b"krtek-private2\0"));
        assert!(changes_to_table(&other, "krtek-private").is_empty());
    }

    #[test]
    fn broken_datagrams_are_no_reason_to_panic() {
        let whole = message(7, &attribute(1, b"krtek-private\0"));
        for length in 0..whole.len() {
            changes_to_table(&whole[..length], "krtek-private");
        }
        changes_to_table(&[0; 64], "krtek-private");
        changes_to_table(&[255; 64], "krtek-private");
        changes_to_table(&message(7, &[0; 8]), "krtek-private");
    }
}
