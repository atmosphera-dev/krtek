//! The table without which no packet gets into a local network. It belongs to this process: when
//! that ends, also when it is killed, the kernel removes the table with the process's sockets.
//!
//! An accept in one table can't undo a block in another one. So this table only marks what is
//! permitted, and the private paths' own table lets nothing into a local network without that.

use super::{
    nft::{BEFORE_OTHERS, batch_for, nft_rule, send_over},
    permissions::{Chain, Rule},
};
use crate::names::LOCAL_FIREWALL_TABLE;
use nftnl::{MsgType, NlMsg, ProtoFamily, Table};
use std::{
    ffi::{CString, c_void},
    io,
};

#[derive(Default)]
pub struct LocalTable {
    /// The owner of the table. `None`: there is no table.
    socket: Option<Socket>,
}

struct Socket(mnl::Socket);

// SAFETY: It is a descriptor with its address. No thread keeps anything about it.
unsafe impl Send for Socket {}

impl LocalTable {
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
            None => Socket(mnl::Socket::new(mnl::Bus::Netfilter)?),
        };
        let name = CString::new(LOCAL_FIREWALL_TABLE)?;
        let table = Table::new(&name, ProtoFamily::Inet);
        let owned = OwnedTable(name);
        let mut batch = batch_for(rules.len());
        batch.add(&owned, MsgType::Add);
        batch.add(&owned, MsgType::Del);
        batch.add(&owned, MsgType::Add);
        for chain in [Chain::Output, Chain::Forward, Chain::Leaving] {
            let mut nft_chain = nftnl::Chain::new(chain.name(), &table);
            let (hook, priority) = chain.hook();
            // Right before the table that asks for the mark.
            nft_chain.set_hook(hook, priority - BEFORE_OTHERS - 1);
            nft_chain.set_type(nftnl::ChainType::Filter);
            nft_chain.set_policy(nftnl::Policy::Accept);
            batch.add(&nft_chain, MsgType::Add);
            for rule in rules.iter().filter(|rule| rule.chain == chain) {
                batch.add(&nft_rule(&nft_chain, rule)?, MsgType::Add);
            }
        }
        send_over(&socket.0, &batch.finalize())?;
        self.socket = Some(socket);
        Ok(())
    }
}

/// The message for a table that belongs to the socket it comes from. Linux 5.12 and later.
struct OwnedTable(CString);

impl OwnedTable {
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
unsafe impl NlMsg for OwnedTable {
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
        let table = OwnedTable(CString::new("abcd").unwrap());
        let message = table.message(7, MsgType::Add);
        assert_eq!(message.len(), 40);
        assert_eq!(message[..4], 40u32.to_ne_bytes());
        // The name with its closing zero, and room up to the next multiple of four.
        assert_eq!(message[20..32], *b"\x09\0\x01\0abcd\0\0\0\0");
        assert_eq!(message[32..], *b"\x08\0\x02\0\0\0\0\x02");
    }
}
