//! Packets that have passed the firewall and are still here.

use netlink_packet_core::{NLM_F_ACK, NLM_F_DUMP, NLM_F_REQUEST, NetlinkMessage, NetlinkPayload};
use netlink_packet_route::{
    RouteNetlinkMessage,
    neighbour::{NeighbourMessage, NeighbourState},
};
use netlink_sys::{Socket, SocketAddr, protocols::NETLINK_ROUTE};
use std::io;

/// Drop the packets that wait for another device's hardware address. They would still go out
/// once it answers, also to a range that has become private since they passed the firewall.
/// Whoever sent another one just asks again.
///
/// Done without a runtime, because [`super::NativePaths::restrict`] has to be finished when it
/// returns.
pub fn drop_waiting_packets() -> io::Result<()> {
    let mut socket = Socket::new(NETLINK_ROUTE)?;
    socket.bind_auto()?;
    socket.connect(&SocketAddr::new(0, 0))?;
    let list = RouteNetlinkMessage::GetNeighbour(NeighbourMessage::default());
    let listed = request(&socket, list, NLM_F_DUMP)?;
    for message in listed {
        if let RouteNetlinkMessage::NewNeighbour(neighbour) = message
            && neighbour.header.state == NeighbourState::Incomplete
        {
            match request(
                &socket,
                RouteNetlinkMessage::DelNeighbour(neighbour),
                NLM_F_ACK,
            ) {
                // It has answered, or was given up.
                Err(error) if error.kind() == io::ErrorKind::NotFound => (),
                result => drop(result?),
            }
        }
    }
    Ok(())
}

/// Send one message and collect the answers to it.
fn request(
    socket: &Socket,
    message: RouteNetlinkMessage,
    flags: u16,
) -> io::Result<Vec<RouteNetlinkMessage>> {
    let mut request = NetlinkMessage::from(message);
    request.header.flags = NLM_F_REQUEST | flags;
    request.finalize();
    let mut bytes = vec![0; request.buffer_len()];
    request.serialize(&mut bytes);
    socket.send(&bytes, 0)?;

    let mut answers = vec![];
    loop {
        let (datagram, _) = socket.recv_from_full()?;
        let mut rest = &datagram[..];
        while !rest.is_empty() {
            let answer = NetlinkMessage::<RouteNetlinkMessage>::deserialize(rest)
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.to_string()))?;
            let length = (answer.header.length as usize).next_multiple_of(4);
            match answer.payload {
                NetlinkPayload::InnerMessage(message) => answers.push(message),
                NetlinkPayload::Done(_) => return Ok(answers),
                // Without a code it is a confirmation.
                NetlinkPayload::Error(error) if error.code.is_none() => return Ok(answers),
                NetlinkPayload::Error(error) => return Err(error.to_io()),
                _ => (),
            }
            rest = rest.get(length..).unwrap_or_default();
        }
    }
}
