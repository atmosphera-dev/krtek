//! Hearing about changes, and knowing when some of them were missed.

use crate::Listener;
use futures::channel::mpsc::{self, UnboundedReceiver, UnboundedSender};
use netlink_packet_core::{NetlinkMessage, NetlinkPayload};
use netlink_packet_route::RouteNetlinkMessage;
use netlink_sys::protocols::NETLINK_ROUTE;
use rtnetlink::MulticastGroup;
use std::{io, time::Duration};

#[derive(Debug)]
pub enum Change {
    To(RouteNetlinkMessage),
    /// There were more than fit. Whoever keeps something that follows the changes has to ask for all of
    /// it now. No change that comes after this is older than the missed ones.
    Missed,
}

pub type Changes = UnboundedReceiver<Change>;

/// After an error that isn't about lost changes.
const PAUSE: Duration = Duration::from_secs(1);

/// All changes in `groups`, from now on. They are read all the time, whatever the receiver does.
///
/// Has to be called inside a Tokio runtime.
pub fn changes(groups: &[MulticastGroup]) -> io::Result<Changes> {
    let bits = groups.iter().map(|group| 1 << (*group as u32 - 1));
    let listener = Listener::new(NETLINK_ROUTE, bits.fold(0, |all, bit: u32| all | bit))?;
    let (told, changes) = mpsc::unbounded();
    tokio::spawn(read(listener, told));
    Ok(changes)
}

async fn read(listener: Listener, told: UnboundedSender<Change>) {
    while !told.is_closed() {
        match listener.receive().await {
            Ok(datagram) => {
                for change in parse(&datagram) {
                    let _ = told.unbounded_send(Change::To(change));
                }
            }
            Err(error) => {
                let _ = told.unbounded_send(Change::Missed);
                if error.raw_os_error() != Some(libc::ENOBUFS) {
                    log::warn!("Changes of the network can't be read: {error}");
                    tokio::time::sleep(PAUSE).await;
                }
            }
        }
    }
}

/// Those that this version can read.
fn parse(mut datagram: &[u8]) -> Vec<RouteNetlinkMessage> {
    const HEADER: usize = 16;
    let mut changes = vec![];
    while let Some(length) = datagram
        .first_chunk()
        .map(|bytes| u32::from_ne_bytes(*bytes))
    {
        let length = length as usize;
        let Some(message) = datagram.get(..length).filter(|_| length >= HEADER) else {
            break;
        };
        let message = NetlinkMessage::<RouteNetlinkMessage>::deserialize(message);
        if let Ok(NetlinkPayload::InnerMessage(change)) = message.map(|message| message.payload) {
            changes.push(change);
        }
        datagram = datagram
            .get(length.next_multiple_of(4)..)
            .unwrap_or_default();
    }
    changes
}

#[cfg(test)]
mod tests {
    use super::*;
    use netlink_packet_route::link::LinkMessage;

    fn link(index: u32) -> Vec<u8> {
        let mut link = LinkMessage::default();
        link.header.index = index;
        let mut message = NetlinkMessage::from(RouteNetlinkMessage::NewLink(link));
        message.finalize();
        let mut bytes = vec![0; message.buffer_len()];
        message.serialize(&mut bytes);
        bytes
    }

    fn indexes(changes: &[RouteNetlinkMessage]) -> Vec<u32> {
        let index = |change: &RouteNetlinkMessage| match change {
            RouteNetlinkMessage::NewLink(link) => link.header.index,
            other => panic!("{other:?}"),
        };
        changes.iter().map(index).collect()
    }

    #[test]
    fn every_message_of_a_datagram_is_read() {
        let datagram = [link(7), link(8)].concat();
        assert_eq!(indexes(&parse(&datagram)), [7, 8]);
    }

    #[test]
    fn broken_datagrams_are_no_reason_to_panic() {
        let whole = [link(7), link(8)].concat();
        for length in 0..whole.len() {
            assert!(parse(&whole[..length]).len() < 2);
        }
        for byte in [0, 1, 255] {
            assert!(parse(&[byte; 64]).is_empty());
        }
    }
}
