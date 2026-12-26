//! Packets that have passed the firewall and are still here.

use super::netlink::Connection;
use netlink_packet_core::{NLM_F_ACK, NLM_F_DUMP};
use netlink_packet_route::{
    RouteNetlinkMessage,
    neighbour::{NeighbourMessage, NeighbourState},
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
    let list = RouteNetlinkMessage::GetNeighbour(NeighbourMessage::default());
    let listed = kernel.request(list, NLM_F_DUMP)?;
    if listed.has_unreadable {
        return Err(io::ErrorKind::InvalidData.into());
    }
    for message in listed.messages {
        if let RouteNetlinkMessage::NewNeighbour(neighbour) = message
            && neighbour.header.state == NeighbourState::Incomplete
        {
            match kernel.request(RouteNetlinkMessage::DelNeighbour(neighbour), NLM_F_ACK) {
                // It has answered, or was given up.
                Err(error) if error.kind() == io::ErrorKind::NotFound => (),
                result => drop(result?),
            }
        }
    }
    Ok(())
}
