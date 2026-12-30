//! Tables as a whole: replacing and removing them, and whose they are.

use super::{open_socket, send_over};
use nftnl::{Batch, FinalizedBatch, MsgType, NlMsg, Table};
use std::{
    ffi::{CString, c_void},
    io,
};

/// How long a table is there, and who may change it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Life {
    /// Until somebody removes it. Everybody may change it.
    Open,
    /// The same, but nobody else may change it while the socket that wrote it is open. After that,
    /// also if the process was killed, it is as with [`Self::Open`]. Linux 6.9 and later.
    Owned,
    /// Until the socket that wrote it is closed. Linux 5.12 and later.
    WithProcess,
}

impl Life {
    /// `NFT_TABLE_F_OWNER` and `NFT_TABLE_F_PERSIST`.
    fn flags(self) -> u32 {
        const OWNER: u32 = 2;
        const PERSIST: u32 = 4;
        match self {
            Self::Open => 0,
            Self::Owned => OWNER | PERSIST,
            Self::WithProcess => OWNER,
        }
    }
}

/// An empty table instead of the one that is there, if there is one. In the same transaction as its
/// content, there is no moment without a table.
pub fn replace_table(batch: &mut Batch, table: &Table, life: Life) {
    remove_table(batch, table);
    batch.add(&TableMessage::new(table, Some(life)), MsgType::Add);
}

/// Not an error if there is none.
///
/// Deleting a table that does not exist is one, so it is added first. That message must not have
/// flags, not even none: the kernel refuses to take [`Life::Owned`] back from a table that was left.
pub fn remove_table(batch: &mut Batch, table: &Table) {
    let any = TableMessage::new(table, None);
    batch.add(&any, MsgType::Add);
    batch.add(&any, MsgType::Del);
}

/// `nftnl::Table` always sends its flags, and has no way to set them.
struct TableMessage {
    name: CString,
    family: u8,
    flags: Option<u32>,
}

impl TableMessage {
    fn new(table: &Table, life: Option<Life>) -> Self {
        Self {
            name: table.get_name().to_owned(),
            family: table.get_family() as u8,
            flags: life.map(Life::flags),
        }
    }

    fn message(&self, sequence: u32, kind: MsgType) -> Vec<u8> {
        const SUBSYSTEM: u16 = libc::NFNL_SUBSYS_NFTABLES as u16;
        const NAME: u16 = 1;
        const FLAGS: u16 = 2;
        let kind = match kind {
            MsgType::Add => libc::NFT_MSG_NEWTABLE,
            MsgType::Del => libc::NFT_MSG_DELTABLE,
        };
        // Family, version and an unused number.
        let mut content = vec![self.family, 0, 0, 0];
        let flags = self.flags.map(u32::to_be_bytes);
        let name = Some((NAME, self.name.as_bytes_with_nul()));
        let flags = flags.as_ref().map(|flags| (FLAGS, &flags[..]));
        for (attribute, value) in name.into_iter().chain(flags) {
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

/// Writes tables that nobody else may change meanwhile, if the kernel can do that.
#[derive(Default)]
pub struct Owner {
    /// The tables belong to it. Closed after an error, because answers may be left in it: the tables
    /// stay, and belong to the next one from the next change on.
    socket: Option<Socket>,
    /// `None`: not asked yet.
    can_own: Option<bool>,
}

struct Socket(mnl::Socket);

// SAFETY: It is a descriptor with its address. No thread keeps anything about it.
unsafe impl Send for Socket {}

impl Owner {
    /// For somebody who writes something and ends, or removes what another process has left.
    pub fn of_nothing() -> Self {
        Self {
            socket: None,
            can_own: Some(false),
        }
    }

    /// Everything that is written from now on can be changed and removed by everybody, also by an
    /// older version of this program, which could not replace a table that was left with
    /// [`Life::Owned`].
    pub fn let_go(&mut self) {
        self.can_own = Some(false);
    }

    /// For the tables in the next change.
    pub fn life(&mut self) -> Life {
        let can_own = match self.can_own {
            Some(can_own) => can_own,
            None => self.ask_kernel(),
        };
        match can_own {
            true => Life::Owned,
            false => Life::Open,
        }
    }

    /// The table is gone again before the kernel has used it.
    fn ask_kernel(&mut self) -> bool {
        let table = Table::new(c"krtek-test-owner", nftnl::ProtoFamily::Inet);
        let mut batch = Batch::new();
        replace_table(&mut batch, &table, Life::Owned);
        batch.add(&TableMessage::new(&table, None), MsgType::Del);
        let answer = self.send(&batch.finalize());
        // Anything else says nothing about the kernel, so it is asked again.
        self.can_own = match &answer {
            Ok(_) => Some(true),
            Err(error) => {
                let is_unknown = [libc::EOPNOTSUPP, libc::EINVAL]
                    .map(Some)
                    .contains(&error.raw_os_error());
                is_unknown.then_some(false)
            }
        };
        answer.is_ok()
    }

    /// Like [`send`](super::send).
    pub fn send(&mut self, batch: &FinalizedBatch) -> io::Result<u32> {
        let socket = match self.socket.take() {
            Some(socket) => socket,
            None => Socket(open_socket()?),
        };
        let port = send_over(&socket.0, batch)?;
        self.socket = Some(socket);
        Ok(port)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nftnl::ProtoFamily;

    #[test]
    fn the_message_says_whose_table_it_is() {
        let table = Table::new(c"abcd", ProtoFamily::Inet);
        let message = |life| TableMessage::new(&table, life).message(7, MsgType::Add);
        for (life, flags) in [(Life::Open, 0), (Life::Owned, 6), (Life::WithProcess, 2)] {
            let message = message(Some(life));
            assert_eq!(message.len(), 40);
            assert_eq!(message[..4], 40u32.to_ne_bytes());
            // The name with its closing zero, and room up to the next multiple of four.
            assert_eq!(message[20..32], *b"\x09\0\x01\0abcd\0\0\0\0");
            assert_eq!(message[32..], [8, 0, 2, 0, 0, 0, 0, flags]);
        }
        // Without flags, not with none.
        assert_eq!(message(None).len(), 32);
    }

    #[test]
    fn what_is_let_go_can_be_changed_by_everybody() {
        let mut owner = Owner {
            socket: None,
            can_own: Some(true),
        };
        assert_eq!(owner.life(), Life::Owned);
        owner.let_go();
        assert_eq!(owner.life(), Life::Open);
        assert_eq!(Owner::of_nothing().life(), Life::Open);
    }
}
