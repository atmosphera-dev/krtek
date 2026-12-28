//! The link that system DNS is attached to, which carries no packets, and the addresses of the
//! forwarder.
//!
//! It does not belong to the process. Whoever attaches names to a link forgets them with it, and
//! then those names would go to others when the process is killed.

use super::super::{netlink::Connection, routing::has_ipv6};
use crate::names::{
    DNS_INTERFACE, DNS_INTERFACE_ADDRESS, DNS_REDIRECT_ADDRESS4, DNS_REDIRECT_ADDRESS6,
};
use netlink_packet_core::{NLM_F_ACK, NLM_F_CREATE, NLM_F_EXCL, NLM_F_REPLACE};
use netlink_packet_route::{
    AddressFamily, RouteNetlinkMessage,
    address::{AddressAttribute, AddressHeaderFlags, AddressMessage, AddressScope, CacheInfo},
    link::LinkFlags,
};
use netlink_sys::protocols::NETLINK_ROUTE;
use nix::net::if_::if_nametoindex;
use rtnetlink::{LinkDummy, LinkUnspec};
use std::{fs, io, net::IpAddr};

const LOOPBACK: &str = "lo";

/// Where redirected queries are to arrive.
pub fn redirect_addresses() -> Vec<IpAddr> {
    let mut addresses = vec![DNS_REDIRECT_ADDRESS4.into()];
    if has_ipv6() && !is_ipv6_disabled(LOOPBACK) {
        addresses.push(DNS_REDIRECT_ADDRESS6.into());
    }
    addresses
}

/// Removed when it is dropped.
pub struct Link {
    addresses: Vec<IpAddr>,
    /// Another process has left it, and nobody answers there yet. Then it stays, or the names that are
    /// attached to it would go to others.
    is_left: bool,
}

impl Link {
    /// Without the forwarder's addresses, also those that a process has left which was killed. The
    /// link of that one is used again, with what is attached to it.
    pub fn create() -> io::Result<Self> {
        let addresses = redirect_addresses();
        let mut kernel = Connection::new(NETLINK_ROUTE)?;
        let link = LinkDummy::new(DNS_INTERFACE).build();
        let link = RouteNetlinkMessage::NewLink(link);
        let is_left = match kernel.request(link, NLM_F_ACK | NLM_F_CREATE | NLM_F_EXCL) {
            Err(error) if error.raw_os_error() == Some(libc::EEXIST) => true,
            result => result.map(|_| false)?,
        };
        // From here on it cleans up after itself, also after an error.
        let link = Link { addresses, is_left };
        remove_addresses()?;
        bring_up(&mut kernel, if_nametoindex(DNS_INTERFACE)?)?;
        Ok(link)
    }

    /// Leave it as after a kill: names that are attached to it stay with it.
    pub fn leave(self) {
        std::mem::forget(self);
    }

    /// Only after the forwarder has its port there. Whoever else has that would get the queries.
    pub fn add_addresses(&mut self) -> io::Result<()> {
        let mut kernel = Connection::new(NETLINK_ROUTE)?;
        let loopback = if_nametoindex(LOOPBACK)?;
        for address in &self.addresses {
            let address = for_this_machine_only(address_message(loopback, *address));
            add_address(&mut kernel, address)?;
        }
        self.is_left = false;
        Ok(())
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        if !self.is_left
            && let Err(error) = remove()
        {
            log::error!("Failed to remove the link of the DNS forwarder: {error}");
        }
    }
}

/// The link and all addresses. Not an error if there are none.
pub fn remove() -> io::Result<()> {
    let addresses = remove_addresses();
    let link = match if_nametoindex(DNS_INTERFACE) {
        Ok(index) => remove_link(index),
        Err(nix::Error::ENODEV) => Ok(()),
        Err(error) => Err(error.into()),
    };
    addresses.and(link)
}

fn remove_link(index: u32) -> io::Result<()> {
    let link = LinkUnspec::new_with_index(index).build();
    let link = RouteNetlinkMessage::DelLink(link);
    match Connection::new(NETLINK_ROUTE)?.request(link, NLM_F_ACK) {
        Err(error) if error.raw_os_error() == Some(libc::ENODEV) => Ok(()),
        result => result.map(drop),
    }
}

pub fn exists() -> bool {
    if_nametoindex(DNS_INTERFACE).is_ok()
}

/// Not an error if they are not there.
fn remove_addresses() -> io::Result<()> {
    let mut kernel = Connection::new(NETLINK_ROUTE)?;
    let loopback = if_nametoindex(LOOPBACK)?;
    for address in [
        IpAddr::from(DNS_REDIRECT_ADDRESS4),
        DNS_REDIRECT_ADDRESS6.into(),
    ] {
        let address = RouteNetlinkMessage::DelAddress(address_message(loopback, address));
        match kernel.request(address, NLM_F_ACK) {
            Err(error) if is_missing(&error) => (),
            result => drop(result?),
        }
    }
    Ok(())
}

fn is_missing(error: &io::Error) -> bool {
    // The last two are for a kernel without IPv6.
    let missing = [libc::EADDRNOTAVAIL, libc::EAFNOSUPPORT, libc::EOPNOTSUPP];
    error
        .raw_os_error()
        .is_some_and(|code| missing.contains(&code))
}

fn is_ipv6_disabled(interface: &str) -> bool {
    let switch = format!("/proc/sys/net/ipv6/conf/{interface}/disable_ipv6");
    fs::read_to_string(switch).is_ok_and(|value| value.trim() != "0")
}

/// DNS managers only use a link that is up and has an address. Without multicast, no resolver
/// asks for names on it with LLMNR or mDNS.
fn bring_up(kernel: &mut Connection, index: u32) -> io::Result<()> {
    let mut link = LinkUnspec::new_with_index(index).up().build();
    link.header.change_mask |= LinkFlags::Multicast;
    kernel.request(RouteNetlinkMessage::SetLink(link), NLM_F_ACK)?;
    add_address(kernel, address_message(index, DNS_INTERFACE_ADDRESS.into()))
}

/// A process that was killed may have left it.
fn add_address(kernel: &mut Connection, address: AddressMessage) -> io::Result<()> {
    let message = RouteNetlinkMessage::NewAddress(address);
    let flags = NLM_F_ACK | NLM_F_CREATE | NLM_F_REPLACE;
    kernel.request(message, flags).map(drop)
}

fn address_message(index: u32, address: IpAddr) -> AddressMessage {
    let mut message = AddressMessage::default();
    message.header.index = index;
    message.header.family = match address {
        IpAddr::V4(_) => AddressFamily::Inet,
        IpAddr::V6(_) => AddressFamily::Inet6,
    };
    message.header.prefix_len = if address.is_ipv4() { 32 } else { 128 };
    // Nobody else can have it, so there is no need to ask around.
    message.header.flags = AddressHeaderFlags::Nodad;
    message.attributes = vec![
        AddressAttribute::Local(address),
        AddressAttribute::Address(address),
    ];
    message
}

/// One that is never the source of a packet to somebody else.
fn for_this_machine_only(mut message: AddressMessage) -> AddressMessage {
    message.header.scope = AddressScope::Host;
    let mut lifetime = CacheInfo::default();
    lifetime.ifa_preferred = 0;
    lifetime.ifa_valid = u32::MAX;
    message
        .attributes
        .push(AddressAttribute::CacheInfo(lifetime));
    message
}
