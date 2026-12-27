//! The link that system DNS is attached to, which carries no packets, and the addresses of the
//! forwarder.

use super::super::{netlink::Connection, routing::has_ipv6};
use crate::names::{
    DNS_INTERFACE, DNS_INTERFACE_ADDRESS, DNS_REDIRECT_ADDRESS4, DNS_REDIRECT_ADDRESS6,
};
use netlink_packet_core::{NLM_F_ACK, NLM_F_CREATE, NLM_F_REPLACE};
use netlink_packet_route::{
    AddressFamily, RouteNetlinkMessage,
    address::{AddressAttribute, AddressHeaderFlags, AddressMessage, AddressScope, CacheInfo},
    link::LinkFlags,
};
use netlink_sys::protocols::NETLINK_ROUTE;
use nix::net::if_::if_nametoindex;
use rtnetlink::LinkUnspec;
use std::{
    fs::{self, File, OpenOptions},
    io,
    net::IpAddr,
    os::fd::AsRawFd,
};

const LOOPBACK: &str = "lo";

/// A TUN device that nobody reads. Unlike other links, the kernel removes it when the process ends
/// in any way.
pub struct Link {
    _device: File,
    addresses: Vec<IpAddr>,
}

impl Link {
    /// Without the forwarder's addresses, also those that a process has left which was killed.
    pub fn create() -> io::Result<Self> {
        let device = open_device()?;
        let mut addresses = vec![DNS_REDIRECT_ADDRESS4.into()];
        if has_ipv6() && !is_ipv6_disabled(LOOPBACK) {
            addresses.push(DNS_REDIRECT_ADDRESS6.into());
        }
        // From here on it cleans up after itself, also after an error.
        let link = Link {
            _device: device,
            addresses,
        };
        remove_addresses()?;
        let mut kernel = Connection::new(NETLINK_ROUTE)?;
        bring_up(&mut kernel, if_nametoindex(DNS_INTERFACE)?)?;
        Ok(link)
    }

    /// Only after the forwarder has its port there. Whoever else has that would get the queries.
    pub fn add_addresses(&self) -> io::Result<()> {
        let mut kernel = Connection::new(NETLINK_ROUTE)?;
        let loopback = if_nametoindex(LOOPBACK)?;
        for address in &self.addresses {
            let address = for_this_machine_only(address_message(loopback, *address));
            add_address(&mut kernel, address)?;
        }
        Ok(())
    }

    /// Where redirected queries are to arrive.
    pub fn addresses(&self) -> &[IpAddr] {
        &self.addresses
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        if let Err(error) = remove_addresses() {
            log::error!("Failed to remove the addresses of the DNS forwarder: {error}");
        }
    }
}

/// Not an error if they are not there. The link removes itself.
pub fn remove_addresses() -> io::Result<()> {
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

fn open_device() -> io::Result<File> {
    let device = OpenOptions::new()
        .read(true)
        .write(true)
        .open("/dev/net/tun")?;
    let mut request = libc::ifreq {
        ifr_name: [0; libc::IFNAMSIZ],
        ifr_ifru: libc::__c_anonymous_ifr_ifru {
            ifru_flags: (libc::IFF_TUN | libc::IFF_NO_PI | libc::IFF_TUN_EXCL) as libc::c_short,
        },
    };
    for (letter, byte) in request.ifr_name.iter_mut().zip(DNS_INTERFACE.bytes()) {
        *letter = byte as libc::c_char;
    }
    // SAFETY: The descriptor is open, and the kernel reads and writes one `ifreq`, whose name ends
    // with a zero because it is shorter than the field.
    let result = unsafe { libc::ioctl(device.as_raw_fd(), libc::TUNSETIFF, &raw mut request) };
    match result {
        -1 => Err(io::Error::last_os_error()),
        _ => Ok(device),
    }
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
