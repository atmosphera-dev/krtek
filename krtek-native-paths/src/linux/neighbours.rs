//! The hardware addresses of other devices, and the packets that wait for one.

use super::{guard::Guard, netlink::Connection};
use crate::InterfaceIndex;
use netlink_packet_core::{NLM_F_ACK, NLM_F_DUMP};
use netlink_packet_route::{
    RouteNetlinkMessage,
    neighbour::{NeighbourAttribute, NeighbourMessage, NeighbourState},
};
use netlink_sys::protocols::NETLINK_ROUTE;
use std::io;

/// Drop the packets that wait for another device's hardware address. They would still go out
/// once it answers, also to a range that has become private since they passed the firewall.
/// Whoever sent another one just asks again.
///
/// Done without a runtime, because [`super::NativePaths::restrict`] has to be finished when it
/// returns.
pub fn drop_waiting_packets() -> io::Result<()> {
    let mut kernel = Connection::new(NETLINK_ROUTE)?;
    for neighbour in list(&mut kernel)? {
        if neighbour.header.state == NeighbourState::Incomplete {
            forget(&mut kernel, neighbour)?;
        }
    }
    Ok(())
}

/// Forget the devices of `interface` whose address was not learned during the connection that
/// `guard` has open there. The kernel asks them again, and so `guard` learns those that are here.
///
/// An address that somebody has set by hand is what they want, on every network.
pub fn forget_unknown_devices(interface: InterfaceIndex, guard: &Guard) -> io::Result<()> {
    let mut kernel = Connection::new(NETLINK_ROUTE)?;
    for neighbour in list(&mut kernel)? {
        let address = hardware_address(&neighbour);
        let Some(address) = address.filter(|_| neighbour.header.ifindex == interface.0) else {
            continue;
        };
        match neighbour.header.state {
            NeighbourState::Permanent => guard.learn(interface, address),
            // Of a group of devices, calculated and not asked for.
            NeighbourState::Noarp => (),
            _ if guard.knows(interface, address) => (),
            _ => forget(&mut kernel, neighbour)?,
        }
    }
    Ok(())
}

fn list(kernel: &mut Connection) -> io::Result<Vec<NeighbourMessage>> {
    let list = RouteNetlinkMessage::GetNeighbour(NeighbourMessage::default());
    let listed = kernel.request(list, NLM_F_DUMP)?;
    if listed.has_unreadable {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let neighbours = listed
        .messages
        .into_iter()
        .filter_map(|message| match message {
            RouteNetlinkMessage::NewNeighbour(neighbour) => Some(neighbour),
            _ => None,
        });
    Ok(neighbours.collect())
}

fn forget(kernel: &mut Connection, neighbour: NeighbourMessage) -> io::Result<()> {
    match kernel.request(RouteNetlinkMessage::DelNeighbour(neighbour), NLM_F_ACK) {
        // It has answered, or was given up.
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result.map(drop),
    }
}

/// The interface and the hardware address, when a device has just told its own.
pub fn told_address(neighbour: &NeighbourMessage) -> Option<(InterfaceIndex, [u8; 6])> {
    let is_told = neighbour.header.state == NeighbourState::Reachable;
    let address = hardware_address(neighbour).filter(|_| is_told)?;
    Some((InterfaceIndex(neighbour.header.ifindex), address))
}

/// `None` as long as it is not known, and for links with other kinds of addresses.
fn hardware_address(neighbour: &NeighbourMessage) -> Option<[u8; 6]> {
    neighbour
        .attributes
        .iter()
        .find_map(|attribute| match attribute {
            NeighbourAttribute::LinkLayerAddress(address) => address[..].try_into().ok(),
            _ => None,
        })
}
