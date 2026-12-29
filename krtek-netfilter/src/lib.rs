//! The one way to change the firewall, for Mullvad's table and for those of the private paths.
//!
//! The kernel only takes a change as a whole if it comes in one datagram, and it confirms every rule
//! before the first confirmation can be read. A socket has room for neither by itself, once there
//! are a few hundred rules.
//!
//! Also whose a table is, and noticing when somebody else changes it.
#![cfg(target_os = "linux")]

mod table;
mod watcher;

pub use table::{Life, Owner, remove_table, replace_table};
pub use watcher::{REPAIR_PAUSE, Watcher};

use nftnl::{FinalizedBatch, nftnl_sys as sys};
use nix::sys::socket::{
    AddressFamily, SockFlag, SockProtocol, SockType, setsockopt, socket, sockopt,
};
use std::{
    ffi::CStr,
    io,
    os::fd::{AsRawFd, BorrowedFd},
    ptr::NonNull,
};

/// What the kernel counts for a confirmation, generously.
const CONFIRMATION: usize = 2048;
/// The kernel takes no larger number. It doubles it.
const MOST_ROOM: usize = (i32::MAX / 2) as usize;
const LEAST_ROOM: usize = 1 << 17;

/// Send one transaction and wait until the kernel has confirmed every part of it. After an error the
/// firewall is as it was before. The exception is an error while the confirmations are read: then the
/// whole transaction can be in place, and [`table_in_kernel`] tells whether there is another table.
pub fn send(batch: &FinalizedBatch) -> io::Result<u32> {
    send_over(&open_socket()?, batch)
}

/// A socket for changes that no program inherits which this process starts. Otherwise a table that
/// belongs to it would do so for as long as that program runs.
pub fn open_socket() -> io::Result<mnl::Socket> {
    let own = socket(
        AddressFamily::Netlink,
        SockType::Raw,
        SockFlag::SOCK_CLOEXEC,
        SockProtocol::NetlinkNetFilter,
    )?;
    // `mnl` can't open one that is not inherited. So it opens another one, and the number of that
    // becomes one of this socket, before it is bound.
    let socket = mnl::Socket::open(mnl::Bus::Netfilter)?;
    // SAFETY: Both are open, and only `socket` uses the number that changes its meaning.
    let replaced = unsafe { libc::dup3(own.as_raw_fd(), socket.as_raw_fd(), libc::O_CLOEXEC) };
    if replaced == -1 {
        return Err(io::Error::last_os_error());
    }
    const ANY_PORT: libc::pid_t = 0;
    socket.bind(0, ANY_PORT)?;
    Ok(socket)
}

/// [`send`] over a socket that is there already. Returns its port. After an error, answers may be
/// left in it.
pub fn send_over(socket: &mnl::Socket, batch: &FinalizedBatch) -> io::Result<u32> {
    // In pieces, the kernel would take back the first one, whose end is missing.
    let transaction = batch.iter().collect::<Vec<_>>().concat();
    let (sending, receiving) = room_for(transaction.len(), batch.sequence_numbers().len())
        .ok_or_else(|| io::Error::other("the firewall change is too large"))?;
    // SAFETY: The descriptor belongs to `socket`, which outlives this function.
    let descriptor = unsafe { BorrowedFd::borrow_raw(socket.as_raw_fd()) };
    setsockopt(&descriptor, sockopt::SndBufForce, &sending)?;
    setsockopt(&descriptor, sockopt::RcvBufForce, &receiving)?;

    let port = socket.portid();
    if socket.send(&transaction)? < transaction.len() {
        return Err(io::Error::other("the firewall change was cut off"));
    }
    let mut buffer = vec![0; nftnl::nft_nlmsg_maxsize() as usize];
    let mut expected = batch.sequence_numbers();
    while !expected.is_empty() {
        for message in socket.recv(&mut buffer[..])? {
            let sequence = expected
                .next()
                .ok_or_else(|| io::Error::other("netfilter confirmed more than was sent"))?;
            mnl::cb_run(message?, sequence, port)?;
        }
    }
    Ok(port)
}

/// A table as the kernel has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TableInKernel {
    /// Another one for every table that was ever there.
    pub number: u64,
    /// Only the socket that wrote it can change it.
    pub has_owner: bool,
}

/// Which table of this name the kernel has in the family `inet`. Every table has another number, also
/// if it replaces one with the same name. `None`: there is none.
pub fn table_in_kernel(name: &CStr) -> io::Result<Option<TableInKernel>> {
    const SEQUENCE: u32 = 1;
    let socket = mnl::Socket::new(mnl::Bus::Netfilter)?;
    let port = socket.portid();
    socket.send(&table_question(name, SEQUENCE)?)?;
    let mut buffer = vec![0; nftnl::nft_nlmsg_maxsize() as usize];
    let mut table = None;
    // First the table, then the confirmation.
    loop {
        for message in socket.recv(&mut buffer[..])? {
            match mnl::cb_run2(message?, SEQUENCE, port, read_table, &mut table) {
                Ok(mnl::CbResult::Ok) => (),
                Ok(mnl::CbResult::Stop) => return Ok(table),
                Err(error) if error.raw_os_error() == Some(libc::ENOENT) => return Ok(None),
                Err(error) => return Err(error),
            }
        }
    }
}

fn table_question(name: &CStr, sequence: u32) -> io::Result<Vec<u8>> {
    let table = OwnedTable::new()?;
    let mut buffer = vec![0u8; nftnl::nft_nlmsg_maxsize() as usize];
    // SAFETY: The buffer has room for the largest message. libnftnl copies the name.
    let length = unsafe {
        sys::nftnl_table_set_str(
            table.0.as_ptr(),
            sys::NFTNL_TABLE_NAME as u16,
            name.as_ptr(),
        );
        let header = sys::nftnl_nlmsg_build_hdr(
            buffer.as_mut_ptr().cast(),
            libc::NFT_MSG_GETTABLE as u16,
            libc::NFPROTO_INET as u16,
            libc::NLM_F_ACK as u16,
            sequence,
        );
        sys::nftnl_table_nlmsg_build_payload(header, table.0.as_ptr());
        (*header).nlmsg_len
    };
    buffer.truncate(length as usize);
    Ok(buffer)
}

fn read_table(header: &libc::nlmsghdr, found: &mut Option<TableInKernel>) -> libc::c_int {
    let Ok(table) = OwnedTable::new() else {
        return -1;
    };
    // SAFETY: The message is complete, `mnl` has checked that.
    unsafe {
        let result = sys::nftnl_table_nlmsg_parse(header, table.0.as_ptr());
        if result < 0 {
            return result;
        }
        let table = table.0.as_ptr();
        *found = Some(TableInKernel {
            number: sys::nftnl_table_get_u64(table, sys::NFTNL_TABLE_HANDLE as u16),
            has_owner: sys::nftnl_table_is_set(table, sys::NFTNL_TABLE_OWNER as u16),
        });
    }
    1
}

/// `nftnl::Table` can neither ask for a table nor read one.
struct OwnedTable(NonNull<sys::nftnl_table>);

impl OwnedTable {
    fn new() -> io::Result<Self> {
        // SAFETY: Has no conditions.
        let table = unsafe { sys::nftnl_table_alloc() };
        let table = NonNull::new(table).ok_or(io::ErrorKind::OutOfMemory)?;
        Ok(Self(table))
    }
}

impl Drop for OwnedTable {
    fn drop(&mut self) {
        // SAFETY: Nobody else has it.
        unsafe { sys::nftnl_table_free(self.0.as_ptr()) };
    }
}

/// The bytes that a socket needs for sending this many, and for the confirmations. `None`: more than
/// the kernel gives, so nothing should be sent.
fn room_for(transaction: usize, messages: usize) -> Option<(usize, usize)> {
    let sending = transaction.checked_mul(2)?.max(LEAST_ROOM);
    let receiving = messages.checked_mul(CONFIRMATION)?.max(LEAST_ROOM);
    (sending <= MOST_ROOM && receiving <= MOST_ROOM).then_some((sending, receiving))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_is_room_for_every_allowed_rule_and_nothing_is_sent_without_room() {
        assert_eq!(room_for(100, 3), Some((LEAST_ROOM, LEAST_ROOM)));
        // 64 rules with 32 ranges, at most five firewall rules of 1 KiB for each.
        let messages = 64 * 32 * 5;
        let (sending, receiving) = room_for(messages * 1024, messages).unwrap();
        assert!(sending >= messages * 1024 && receiving >= messages * CONFIRMATION);
        for (transaction, messages) in [(1 << 30, 1), (1, 1 << 20), (usize::MAX, usize::MAX)] {
            assert_eq!(room_for(transaction, messages), None);
        }
    }
}
