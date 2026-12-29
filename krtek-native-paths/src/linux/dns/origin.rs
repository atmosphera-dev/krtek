//! Where a question was sent that the firewall has redirected to the forwarder.

use super::super::{
    netlink::Connection,
    wifi::{attribute, attributes},
};
use netlink_packet_core::{NLM_F_ACK, NetlinkDeserializable, NetlinkHeader, NetlinkSerializable};
use netlink_sys::protocols::NETLINK_NETFILTER;
use nix::sys::socket::{getsockopt, sockopt};
use std::{
    io,
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
};
use tokio::net::TcpStream;

/// Of a connection that `stream` accepted.
pub fn of_connection(stream: &TcpStream) -> io::Result<SocketAddr> {
    if stream.local_addr()?.is_ipv4() {
        let address = getsockopt(stream, sockopt::OriginalDst)?;
        let ip = Ipv4Addr::from(u32::from_be(address.sin_addr.s_addr));
        return Ok((ip, u16::from_be(address.sin_port)).into());
    }
    let address = getsockopt(stream, sockopt::Ip6tOriginalDst)?;
    let ip = Ipv6Addr::from(address.sin6_addr.s6_addr);
    Ok((ip, u16::from_be(address.sin6_port)).into())
}

/// Of a datagram from `client` that arrived at `here`. The kernel remembers how it has redirected
/// it, for the answer.
pub fn of_datagram(client: SocketAddr, here: SocketAddr) -> io::Result<SocketAddr> {
    let question = Message::asking_for(client, here);
    let answers = Connection::new(NETLINK_NETFILTER)?.request(question, NLM_F_ACK)?;
    let mut answers = answers.messages.iter();
    let origin = answers.find_map(|answer| destination(&answer.content));
    origin.ok_or_else(|| io::ErrorKind::InvalidData.into())
}

/// Of `linux/netfilter/nfnetlink_conntrack.h`.
mod conntrack {
    const SUBSYSTEM: u16 = 1 << 8;
    pub const GET: u16 = SUBSYSTEM | 1;
    pub const TUPLE_ORIGINAL: u16 = 1;
    pub const TUPLE_REPLY: u16 = 2;
    pub const TUPLE_IP: u16 = 1;
    pub const TUPLE_PROTOCOL: u16 = 2;
    pub const IPV4_SOURCE: u16 = 1;
    pub const IPV4_DESTINATION: u16 = 2;
    pub const IPV6_SOURCE: u16 = 3;
    pub const IPV6_DESTINATION: u16 = 4;
    pub const NUMBER: u16 = 1;
    pub const SOURCE_PORT: u16 = 2;
    pub const DESTINATION_PORT: u16 = 3;
}

/// Family, version and a number that is not used. Attributes follow.
const HEADER: usize = 4;

/// A message of the kernel's connection tracking.
struct Message {
    kind: u16,
    content: Vec<u8>,
}

impl Message {
    /// Asks for the connection by its answers, which go from here to the client.
    fn asking_for(client: SocketAddr, here: SocketAddr) -> Self {
        use conntrack::*;
        let (family, ip) = match (here.ip(), client.ip()) {
            (IpAddr::V4(here), IpAddr::V4(client)) => {
                let source = attribute(IPV4_SOURCE, &here.octets());
                let destination = attribute(IPV4_DESTINATION, &client.octets());
                (libc::AF_INET, [source, destination].concat())
            }
            (here, client) => {
                let bytes = |address: IpAddr| match address {
                    IpAddr::V4(address) => address.to_ipv6_mapped().octets(),
                    IpAddr::V6(address) => address.octets(),
                };
                let source = attribute(IPV6_SOURCE, &bytes(here));
                let destination = attribute(IPV6_DESTINATION, &bytes(client));
                (libc::AF_INET6, [source, destination].concat())
            }
        };
        let protocol = [
            attribute(NUMBER, &[libc::IPPROTO_UDP as u8]),
            attribute(SOURCE_PORT, &here.port().to_be_bytes()),
            attribute(DESTINATION_PORT, &client.port().to_be_bytes()),
        ];
        let tuple = [
            nested(TUPLE_IP, &ip),
            nested(TUPLE_PROTOCOL, &protocol.concat()),
        ];
        let mut content = vec![family as u8, 0, 0, 0];
        content.extend(nested(TUPLE_REPLY, &tuple.concat()));
        Message { kind: GET, content }
    }
}

fn nested(kind: u16, value: &[u8]) -> Vec<u8> {
    const NESTED: u16 = 1 << 15;
    attribute(kind | NESTED, value)
}

fn find(bytes: &[u8], wanted: u16) -> Option<&[u8]> {
    let mut attributes = attributes(bytes);
    attributes.find_map(|(kind, value)| (kind == wanted).then_some(value))
}

/// Where the first packet of a connection was sent.
fn destination(content: &[u8]) -> Option<SocketAddr> {
    use conntrack::*;
    let tuple = find(content.get(HEADER..)?, TUPLE_ORIGINAL)?;
    let ip = find(tuple, TUPLE_IP)?;
    let ip = match find(ip, IPV4_DESTINATION) {
        Some(ip) => IpAddr::from(<[u8; 4]>::try_from(ip).ok()?),
        None => IpAddr::from(<[u8; 16]>::try_from(find(ip, IPV6_DESTINATION)?).ok()?),
    };
    let port = find(find(tuple, TUPLE_PROTOCOL)?, DESTINATION_PORT)?;
    let port = u16::from_be_bytes(port.try_into().ok()?);
    Some((ip, port).into())
}

impl NetlinkSerializable for Message {
    fn message_type(&self) -> u16 {
        self.kind
    }

    fn buffer_len(&self) -> usize {
        self.content.len()
    }

    fn serialize(&self, buffer: &mut [u8]) {
        buffer.copy_from_slice(&self.content);
    }
}

impl NetlinkDeserializable for Message {
    type Error = std::convert::Infallible;

    fn deserialize(header: &NetlinkHeader, payload: &[u8]) -> Result<Self, Self::Error> {
        Ok(Message {
            kind: header.message_type,
            content: payload.to_vec(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The kernel answers with the same kind of tuple.
    #[test]
    fn the_destination_is_read_from_the_original_direction() {
        for (server, client) in [
            ("192.168.1.1:53", "192.168.1.100:4711"),
            ("[2001:db8::53]:53", "[2001:db8::2]:4711"),
        ] {
            let [server, client] = [server, client].map(|text| text.parse().unwrap());
            // From the client's side, a question is an answer in the other direction.
            let mut message = Message::asking_for(server, client);
            assert_eq!(destination(&message.content), None, "only a reply is there");
            message.content[HEADER + 2] = conntrack::TUPLE_ORIGINAL as u8;
            assert_eq!(destination(&message.content), Some(server));
            message.content.truncate(20);
            assert_eq!(destination(&message.content), None);
        }
    }
}
