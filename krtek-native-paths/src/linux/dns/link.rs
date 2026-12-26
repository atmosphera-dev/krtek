//! The link that system DNS is attached to. It carries no packets.

use super::super::{Error, Result, routing::has_ipv6};
use crate::names::{DNS_INTERFACE, DNS_REDIRECT_ADDRESS4, DNS_REDIRECT_ADDRESS6};
use netlink_packet_route::{address::AddressHeaderFlags, link::LinkFlags};
use nix::net::if_::if_nametoindex;
use rtnetlink::{Handle, LinkUnspec};
use std::{
    fs::{self, File, OpenOptions},
    io,
    net::IpAddr,
    os::fd::AsRawFd,
};

/// A TUN device that nobody reads. Unlike other links, the kernel removes it when the process ends
/// in any way.
pub struct Link {
    _device: File,
    has_ipv6: bool,
}

impl Link {
    pub async fn create() -> Result<Self> {
        let device = open_device().map_err(Error::DnsLink)?;
        let index = if_nametoindex(DNS_INTERFACE).map_err(|error| Error::DnsLink(error.into()))?;
        let has_ipv6 = has_ipv6() && !is_ipv6_disabled();
        let (connection, handle, _) = rtnetlink::new_connection().map_err(Error::DnsLink)?;
        let connection = tokio::spawn(connection);
        let configured = configure(&handle, index, has_ipv6).await;
        connection.abort();
        configured?;
        Ok(Link {
            _device: device,
            has_ipv6,
        })
    }

    pub fn has_ipv6(&self) -> bool {
        self.has_ipv6
    }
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

/// Some machines have it switched off for new links.
fn is_ipv6_disabled() -> bool {
    let switch = format!("/proc/sys/net/ipv6/conf/{DNS_INTERFACE}/disable_ipv6");
    fs::read_to_string(switch).is_ok_and(|value| value.trim() != "0")
}

/// DNS managers only use a link that is up and has an address. Without multicast, no resolver
/// asks for names on it with LLMNR or mDNS.
async fn configure(handle: &Handle, index: u32, has_ipv6: bool) -> Result<()> {
    let mut link = LinkUnspec::new_with_index(index).up().build();
    link.header.change_mask |= LinkFlags::Multicast;
    handle.link().set(link).execute().await?;
    add_address(handle, index, DNS_REDIRECT_ADDRESS4.into()).await?;
    if has_ipv6 {
        add_address(handle, index, DNS_REDIRECT_ADDRESS6.into()).await?;
    }
    Ok(())
}

async fn add_address(handle: &Handle, index: u32, address: IpAddr) -> Result<()> {
    let length = if address.is_ipv4() { 32 } else { 128 };
    let mut request = handle.address().add(index, address, length);
    // Nobody else can have it.
    request.message_mut().header.flags |= AddressHeaderFlags::Nodad;
    Ok(request.execute().await?)
}
