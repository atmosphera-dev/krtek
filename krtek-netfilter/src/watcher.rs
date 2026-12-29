//! Noticing when somebody else changes a table.

use super::MOST_ROOM;
use netlink_sys::{
    AsyncSocket, AsyncSocketExt, SocketAddr, TokioSocket, protocols::NETLINK_NETFILTER,
};
use nix::sys::socket::{setsockopt, sockopt};
use std::{
    io,
    os::fd::{AsRawFd, BorrowedFd},
    time::Duration,
};

/// Between two repairs, so that two programs that both insist do not fill the CPU.
pub const REPAIR_PAUSE: Duration = Duration::from_millis(100);

/// Hears about every change to the firewall of this system.
///
/// The kernel also tells about each rule that this process writes, all at once. When that is more
/// than fits, a change by somebody else could be missing, and the table is written again. If that
/// did not fit either, this would go on for ever. So each time there is more room than before.
pub struct Watcher {
    tables: &'static [&'static str],
    socket: TokioSocket,
    /// Bytes that can wait here. The kernel only uses them while something does.
    room: usize,
}

impl Watcher {
    /// For some thousand rules.
    const FIRST_ROOM: usize = 8 << 20;

    pub fn new(tables: &'static [&'static str]) -> io::Result<Self> {
        /// `NFNLGRP_NFTABLES`, as a bit.
        const NFTABLES_GROUP: u32 = 1 << (7 - 1);
        let mut socket = TokioSocket::new(NETLINK_NETFILTER)?;
        socket
            .socket_mut()
            .bind(&SocketAddr::new(0, NFTABLES_GROUP))?;
        let mut watcher = Watcher {
            tables,
            socket,
            room: 0,
        };
        watcher.make_more_room()?;
        Ok(watcher)
    }

    fn make_more_room(&mut self) -> io::Result<()> {
        let room = more_room(self.room);
        // SAFETY: The descriptor belongs to `socket`, which outlives this function.
        let descriptor = unsafe { BorrowedFd::borrow_raw(self.socket.as_raw_fd()) };
        setsockopt(&descriptor, sockopt::RcvBufForce, &room)?;
        self.room = room;
        Ok(())
    }

    /// The ports from which one of the tables was changed.
    ///
    /// An error means that changes may have been missed.
    pub async fn changed_from(&mut self) -> io::Result<Vec<u32>> {
        let received = self.socket.recv_from_full().await;
        if let Err(error) = &received
            && error.raw_os_error() == Some(libc::ENOBUFS)
        {
            self.make_more_room()?;
        }
        let (datagram, _) = received?;
        let tables = self.tables.iter();
        Ok(tables
            .flat_map(|table| changes_to_table(&datagram, table))
            .collect())
    }
}

fn more_room(room: usize) -> usize {
    (2 * room).clamp(Watcher::FIRST_ROOM, MOST_ROOM)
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
    fn there_is_more_room_each_time_until_there_can_not_be_more() {
        let mut room = more_room(0);
        assert_eq!(room, Watcher::FIRST_ROOM);
        while room < MOST_ROOM {
            let more = more_room(room);
            assert!(more > room);
            room = more;
        }
        assert_eq!(more_room(room), room);
        assert!(i32::try_from(2 * room).is_ok(), "the kernel doubles it");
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
