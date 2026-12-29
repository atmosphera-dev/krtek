//! Tables that belong to this process: when that ends, also when it is killed, the kernel removes them
//! with the process's sockets.
//!
//! Without the first one, no packet gets into a local network. The guard ends with the process too,
//! but it must not end first: whoever moves this machine to another network in that moment would find
//! the old one still open. See [`Socket`]. An accept in one table can't undo a block in another one. So
//! this table only marks what is permitted, and the private paths' own table lets nothing into a local
//! network without that.
//!
//! The second one sends questions to the DNS forwarder, which ends with the process.

use super::{
    nft::{BEFORE_OTHERS, REDIRECT_CHAINS, add_chains, batch_for, send_over},
    permissions::{Chain, Rule},
};
use crate::names::{DNS_REDIRECT_TABLE, LOCAL_FIREWALL_TABLE};
use nftnl::{MsgType, NlMsg, ProtoFamily, Table};
use nix::{
    fcntl::{FcntlArg, fcntl},
    sys::{
        resource::{Resource, getrlimit},
        socket::{AddressFamily, SockFlag, SockProtocol, SockType, socket},
    },
};
use std::{
    ffi::{CString, c_void},
    io,
    os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd},
};

pub struct OwnedTable {
    name: &'static str,
    chains: &'static [Chain],
    /// How many steps earlier than usual a packet comes there.
    before: i32,
    /// The owner of the table. `None`: there is no table.
    socket: Option<Socket>,
}

/// The kernel closes the files of a process that has died from the highest number to the lowest. So
/// this one has a second, high number, and the guard's files, which get the lowest free ones, are
/// closed after it. The table is gone when both numbers are.
///
/// No program that this process starts gets it. Otherwise the table would last as long as that.
struct Socket {
    socket: mnl::Socket,
    #[expect(dead_code, reason = "it is there for its number")]
    closed_first: OwnedFd,
}

// SAFETY: It is a descriptor with its address. No thread keeps anything about it.
unsafe impl Send for Socket {}

impl Socket {
    fn new() -> io::Result<Self> {
        let owner = socket(
            AddressFamily::Netlink,
            SockType::Raw,
            SockFlag::SOCK_CLOEXEC,
            SockProtocol::NetlinkNetFilter,
        )?;
        let (limit, _) = getrlimit(Resource::RLIMIT_NOFILE)?;
        let closed_first = fcntl(&owner, FcntlArg::F_DUPFD_CLOEXEC(high_number(limit)))?;
        // SAFETY: It is a new descriptor, and nobody else has it.
        let closed_first = unsafe { OwnedFd::from_raw_fd(closed_first) };
        // `mnl` can't open one that is not inherited. So it opens another one, and the number of
        // that becomes one of this socket, before it is bound.
        let socket = mnl::Socket::open(mnl::Bus::Netfilter)?;
        // SAFETY: Both are open, and only `socket` uses the number that changes its meaning.
        let replaced =
            unsafe { libc::dup3(owner.as_raw_fd(), socket.as_raw_fd(), libc::O_CLOEXEC) };
        if replaced == -1 {
            return Err(io::Error::last_os_error());
        }
        const ANY_PORT: libc::pid_t = 0;
        socket.bind(0, ANY_PORT)?;
        Ok(Socket {
            socket,
            closed_first,
        })
    }
}

/// Far above what this process uses, and a little below what it may use. The kernel keeps a list as
/// long as the highest number, so that is not as high as possible.
fn high_number(limit: u64) -> RawFd {
    const HIGHEST: u64 = 4096;
    const LEFT_ABOVE: u64 = 16;
    limit.min(HIGHEST).saturating_sub(LEFT_ABOVE) as RawFd
}

impl OwnedTable {
    /// Right before the table that asks for the mark.
    pub fn for_local_networks() -> Self {
        OwnedTable {
            name: LOCAL_FIREWALL_TABLE,
            chains: &[Chain::Output, Chain::Forward, Chain::Leaving],
            before: BEFORE_OTHERS + 1,
            socket: None,
        }
    }

    pub fn for_dns() -> Self {
        OwnedTable {
            name: DNS_REDIRECT_TABLE,
            chains: &REDIRECT_CHAINS,
            before: 0,
            socket: None,
        }
    }

    /// Replace the content in one transaction. Without rules the table goes away, which needs no
    /// transaction. It is also gone after an error.
    pub fn set(&mut self, rules: &[Rule]) -> io::Result<()> {
        // Closing it ends the table before this goes on.
        let socket = self.socket.take();
        if rules.is_empty() {
            return Ok(());
        }
        let socket = match socket {
            Some(socket) => socket,
            None => Socket::new()?,
        };
        let name = CString::new(self.name)?;
        let table = Table::new(&name, ProtoFamily::Inet);
        let owned = TableMessage(name);
        let mut batch = batch_for(rules.len());
        batch.add(&owned, MsgType::Add);
        batch.add(&owned, MsgType::Del);
        batch.add(&owned, MsgType::Add);
        add_chains(&mut batch, &table, self.chains, rules, self.before)?;
        send_over(&socket.socket, &batch.finalize())?;
        self.socket = Some(socket);
        Ok(())
    }
}

/// The message for a table that belongs to the socket it comes from. Linux 5.12 and later.
struct TableMessage(CString);

impl TableMessage {
    fn message(&self, sequence: u32, kind: MsgType) -> Vec<u8> {
        const SUBSYSTEM: u16 = libc::NFNL_SUBSYS_NFTABLES as u16;
        const NAME: u16 = 1;
        const FLAGS: u16 = 2;
        const OWNER: u32 = 2;
        let kind = match kind {
            MsgType::Add => libc::NFT_MSG_NEWTABLE,
            MsgType::Del => libc::NFT_MSG_DELTABLE,
        };
        // Family, version and an unused number.
        let mut content = vec![libc::NFPROTO_INET as u8, 0, 0, 0];
        for (attribute, value) in [
            (NAME, self.0.as_bytes_with_nul()),
            (FLAGS, &OWNER.to_be_bytes()),
        ] {
            content.extend((4 + value.len() as u16).to_ne_bytes());
            content.extend(attribute.to_ne_bytes());
            content.extend(value);
            content.resize(content.len().next_multiple_of(4), 0);
        }
        let mut message = (16 + content.len() as u32).to_ne_bytes().to_vec();
        message.extend((SUBSYSTEM << 8 | kind as u16).to_ne_bytes());
        message.extend(((libc::NLM_F_REQUEST | libc::NLM_F_ACK) as u16).to_ne_bytes());
        message.extend(sequence.to_ne_bytes());
        message.extend([0; 4]);
        message.extend(content);
        message
    }
}

// SAFETY: The message is a few dozen bytes long.
unsafe impl NlMsg for TableMessage {
    unsafe fn write(&self, buffer: *mut c_void, sequence: u32, kind: MsgType) {
        let message = self.message(sequence, kind);
        // SAFETY: The caller has room for the largest message there is.
        unsafe { std::ptr::copy_nonoverlapping(message.as_ptr(), buffer.cast(), message.len()) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_message_says_whose_table_it_is() {
        let table = TableMessage(CString::new("abcd").unwrap());
        let message = table.message(7, MsgType::Add);
        assert_eq!(message.len(), 40);
        assert_eq!(message[..4], 40u32.to_ne_bytes());
        // The name with its closing zero, and room up to the next multiple of four.
        assert_eq!(message[20..32], *b"\x09\0\x01\0abcd\0\0\0\0");
        assert_eq!(message[32..], *b"\x08\0\x02\0\0\0\0\x02");
    }

    #[test]
    fn the_number_is_high_but_allowed() {
        assert_eq!(high_number(1024), 1008);
        assert_eq!(high_number(libc::RLIM_INFINITY), 4080);
        assert_eq!(high_number(8), 0);
    }
}
