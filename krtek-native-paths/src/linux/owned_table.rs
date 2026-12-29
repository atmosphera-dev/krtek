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
    nft::{BEFORE_OTHERS, REDIRECT_CHAINS, add_chains},
    permissions::{Chain, Rule},
};
use crate::names::{DNS_REDIRECT_TABLE, LOCAL_FIREWALL_TABLE};
use krtek_netfilter::{Life, replace_table};
use nftnl::{Batch, ProtoFamily, Table};
use nix::{
    fcntl::{FcntlArg, fcntl},
    sys::resource::{Resource, getrlimit},
};
use std::{
    ffi::CString,
    io,
    os::fd::{AsRawFd, BorrowedFd, FromRawFd, OwnedFd, RawFd},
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
        let socket = krtek_netfilter::open_socket()?;
        // SAFETY: It is open for as long as `socket` lives.
        let owner = unsafe { BorrowedFd::borrow_raw(socket.as_raw_fd()) };
        let (limit, _) = getrlimit(Resource::RLIMIT_NOFILE)?;
        let closed_first = fcntl(owner, FcntlArg::F_DUPFD_CLOEXEC(high_number(limit)))?;
        // SAFETY: It is a new descriptor, and nobody else has it.
        let closed_first = unsafe { OwnedFd::from_raw_fd(closed_first) };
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
        let mut batch = Batch::new();
        replace_table(&mut batch, &table, Life::WithProcess);
        add_chains(&mut batch, &table, self.chains, rules, self.before)?;
        krtek_netfilter::send_over(&socket.socket, &batch.finalize())?;
        self.socket = Some(socket);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_number_is_high_but_allowed() {
        assert_eq!(high_number(1024), 1008);
        assert_eq!(high_number(libc::RLIM_INFINITY), 4080);
        assert_eq!(high_number(8), 0);
    }
}
