//! Lets the network carry the internet also when its own range is private.
//!
//! The kernel can check whether an answer to an arriving packet would go back where it came from
//! (`rp_filter`, often on by default). It asks the routing table, and there a private range leads
//! into the tunnel or nowhere. So it drops what the router of such a network says, first of all
//! its question for this machine's hardware address. Without an answer to that, nothing from the
//! internet arrives any more.
//!
//! The check respects marks. With the mark for the plain network, it asks the main routing table,
//! as if there were no private paths. That only concerns what arrives. No packet for a private
//! range can leave because of it.

use super::nft::{batch_for, send};
use crate::names::{DNS_DIRECT_MARK, FIREWALL_TABLE};
use ipnetwork::{IpNetwork, Ipv4Network};
use nftnl::{
    MsgType, ProtoFamily, Rule, Table,
    expr::{NetworkHeaderField, Payload},
    nft_expr,
};
use std::{ffi::CString, fs, io};

/// Let the mark on an incoming packet count. Mullvad sets the same when it connects, and like
/// Mullvad this never sets it back: the other may need it.
pub fn respect_marks() -> io::Result<()> {
    const SWITCH: &str = "/proc/sys/net/ipv4/conf/all/src_valid_mark";
    if fs::read_to_string(SWITCH)?.trim() != "1" {
        fs::write(SWITCH, "1")?;
    }
    Ok(())
}

/// Answer questions for this machine's hardware address also to devices in `private` ranges.
///
/// Returns the port the change was made from. The table is separate, because a kernel can come
/// without tables for these questions, and must block all the same.
pub fn answer_arp(private: &[IpNetwork]) -> io::Result<u32> {
    let ranges = private.iter().filter_map(|range| match range {
        IpNetwork::V4(range) => Some(*range),
        IpNetwork::V6(_) => None,
    });
    let ranges: Vec<Ipv4Network> = ranges.collect();
    let table = Table::new(CString::new(FIREWALL_TABLE)?, ProtoFamily::Arp);
    let mut batch = batch_for(ranges.len());
    batch.add(&table, MsgType::Add);
    batch.add(&table, MsgType::Del);
    if !ranges.is_empty() {
        batch.add(&table, MsgType::Add);
        let mut chain = nftnl::Chain::new(c"arriving", &table);
        // `NF_ARP_IN`, which has the number that this name has for other packets.
        chain.set_hook(nftnl::Hook::PreRouting, libc::NF_IP_PRI_FILTER);
        chain.set_type(nftnl::ChainType::Filter);
        chain.set_policy(nftnl::Policy::Accept);
        batch.add(&chain, MsgType::Add);
        for range in ranges {
            /// The address of the device that asks, for Ethernet and IPv4. In spite of their names,
            /// nftnl hands both numbers to the kernel as bytes.
            const SENDER: NetworkHeaderField = NetworkHeaderField::Raw {
                offset_bits: 14,
                length_bits: 4,
            };
            let mut rule = Rule::new(&chain);
            rule.add_expr(&Payload::Network(SENDER));
            rule.add_expr(&nft_expr!(bitwise mask range.mask(), xor 0u32));
            rule.add_expr(&nft_expr!(cmp == range.network()));
            rule.add_expr(&nft_expr!(immediate data DNS_DIRECT_MARK));
            rule.add_expr(&nft_expr!(meta mark set));
            batch.add(&rule, MsgType::Add);
        }
    }
    send(&batch.finalize())
}
