//! Asks the kernel where an ordinary packet would go now.

use super::netlink::Connection;
use crate::InterfaceIndex;
use netlink_packet_core::NLM_F_ACK;
use netlink_packet_route::{
    AddressFamily, RouteNetlinkMessage,
    route::{RouteAddress, RouteAttribute, RouteMessage},
};
use netlink_sys::protocols::NETLINK_ROUTE;
use std::{io, net::IpAddr};

/// The interface for a packet without a mark. `None`: it has no way out. Whether the firewall lets
/// it pass is another question.
pub fn interface_for(destination: IpAddr) -> io::Result<Option<InterfaceIndex>> {
    interface_with_mark(destination, 0)
}

/// The same for a packet with this mark.
pub fn interface_with_mark(destination: IpAddr, mark: u32) -> io::Result<Option<InterfaceIndex>> {
    let mut question = RouteMessage::default();
    let (family, length, address) = match destination {
        IpAddr::V4(address) => (AddressFamily::Inet, 32, RouteAddress::Inet(address)),
        IpAddr::V6(address) => (AddressFamily::Inet6, 128, RouteAddress::Inet6(address)),
    };
    question.header.address_family = family;
    question.header.destination_prefix_length = length;
    question.attributes = vec![
        RouteAttribute::Destination(address),
        RouteAttribute::Mark(mark),
    ];
    let question = RouteNetlinkMessage::GetRoute(question);
    let answers = match Connection::new(NETLINK_ROUTE)?.request(question, NLM_F_ACK) {
        Err(error) if is_no_way(&error) => return Ok(None),
        answers => answers?,
    };
    let interface = |answer| match answer {
        RouteNetlinkMessage::NewRoute(route) => {
            route
                .attributes
                .iter()
                .find_map(|attribute| match attribute {
                    RouteAttribute::Oif(index) => Some(InterfaceIndex(*index)),
                    _ => None,
                })
        }
        _ => None,
    };
    Ok(answers.messages.into_iter().find_map(interface))
}

/// The answers of routes that lead nowhere, and of an address without any route.
fn is_no_way(error: &io::Error) -> bool {
    let codes = [
        libc::EHOSTUNREACH,
        libc::ENETUNREACH,
        libc::EACCES,
        libc::EINVAL,
    ];
    error
        .raw_os_error()
        .is_some_and(|code| codes.contains(&code))
}
