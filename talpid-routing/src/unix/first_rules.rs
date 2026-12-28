//! Krtek's hook in Mullvad's routing rules: rules that stay ahead of Mullvad's.
//!
//! The kernel puts a rule without a priority ahead of every other but the one for local
//! addresses, and Mullvad relies on it. So whoever adds rules last is first. These are added
//! again in the same step each time Mullvad creates its own.

use super::{Error, Result, RouteManagerImpl};
use crate::imp::{Error as HandleError, RouteManagerCommand, RouteManagerHandle};
use futures::{StreamExt, channel::oneshot};
use netlink_packet_core::{NLM_F_ACK, NLM_F_CREATE, NLM_F_REQUEST, NetlinkMessage, NetlinkPayload};
use netlink_packet_route::{
    AddressFamily, RouteNetlinkMessage,
    rule::{RuleAttribute, RuleFlags, RuleMessage},
};
use talpid_error::ErrorExt;

impl RouteManagerHandle {
    /// Keep `rules` ahead of Mullvad's, now and whenever Mullvad connects. The first is evaluated
    /// first. They must not have a priority.
    ///
    /// They belong to the caller alone: the same rule from anyone else is removed with them.
    ///
    /// Replaces the rules of an earlier call, so an empty list removes them. Rules that were
    /// removed or moved by someone else are put back by another call. Stopping the route manager
    /// leaves them in place.
    pub async fn set_first_rules(
        &self,
        rules: Vec<RuleMessage>,
    ) -> std::result::Result<(), HandleError> {
        let (response_tx, response_rx) = oneshot::channel();
        self.tx
            .unbounded_send(RouteManagerCommand::SetFirstRules(rules, response_tx))
            .map_err(|_| HandleError::RouteManagerDown)?;
        response_rx
            .await
            .map_err(|_| HandleError::ManagerChannelDown)?
            .map_err(HandleError::PlatformError)
    }
}

/// What the route manager remembers. Nothing, until someone sets first rules.
#[derive(Default)]
pub(super) struct FirstRules {
    wanted: Vec<RuleMessage>,
    /// Rules of earlier calls that could not be removed yet.
    obsolete: Vec<RuleMessage>,
}

impl FirstRules {
    fn replace(&mut self, rules: Vec<RuleMessage>) {
        let previous = std::mem::replace(&mut self.wanted, rules);
        self.obsolete.extend(previous);
        self.obsolete
            .retain(|old| !self.wanted.iter().any(|new| same_rule(old, new)));
    }

    /// Every rule of ours that may exist.
    fn known(&self) -> Vec<RuleMessage> {
        [&self.wanted[..], &self.obsolete].concat()
    }
}

impl RouteManagerImpl {
    /// All rules but the first rules, for Mullvad's search for its own.
    pub(super) async fn get_other_rules(&mut self) -> Result<Vec<RuleMessage>> {
        let existing = self.get_rules().await?;
        Ok(others(existing, &self.first_rules.known()))
    }

    /// Create Mullvad's rules, and have the first rules ahead of them afterwards.
    pub(super) async fn create_routing_rules_after_first(
        &mut self,
        enable_ipv6: bool,
    ) -> Result<()> {
        if self.first_rules.known().is_empty() {
            return self.create_routing_rules(enable_ipv6).await;
        }
        // Taken away before, not after: each rule gets a priority one below the lowest that
        // exists, and with one left in place they would reach zero after many attempts to connect.
        let removed = self.remove_first_rules().await;
        let result = self.create_routing_rules(enable_ipv6).await;
        let added = self.add_first_rules().await;
        // Mullvad's connection does not depend on them.
        if let Err(error) = removed.and(added) {
            log::error!(
                "{}",
                error.display_chain_with_msg("Failed to put rules ahead of Mullvad's")
            );
        }
        result
    }

    pub(super) async fn set_first_rules(&mut self, rules: Vec<RuleMessage>) -> Result<()> {
        self.first_rules.replace(rules);
        let existing = self.get_rules().await?;
        if are_first(&existing, &self.first_rules.wanted)
            && matching(&existing, &self.first_rules.obsolete).is_empty()
        {
            self.first_rules.obsolete.clear();
            return Ok(());
        }
        self.remove_first_rules().await?;
        self.add_first_rules().await
    }

    /// Remove every rule of ours, whatever its priority.
    async fn remove_first_rules(&mut self) -> Result<()> {
        let existing = self.get_rules().await?;
        for rule in matching(&existing, &self.first_rules.known()) {
            match self.handle.rule().del(rule.clone()).execute().await {
                Err(rtnetlink::Error::NetlinkError(error)) if error.raw_code() == -libc::ENOENT => {
                }
                result => result.map_err(Error::Netlink)?,
            }
        }
        self.first_rules.obsolete.clear();
        Ok(())
    }

    /// Add all rules that can be added, and return the first error.
    async fn add_first_rules(&self) -> Result<()> {
        let mut result = Ok(());
        // The last one that is added ends up in front.
        for rule in self.first_rules.wanted.iter().rev() {
            result = result.and(self.add_rule_in_front(rule).await);
        }
        result
    }

    async fn add_rule_in_front(&self, rule: &RuleMessage) -> Result<()> {
        let mut request = NetlinkMessage::from(RouteNetlinkMessage::NewRule(rule.clone()));
        request.header.flags = NLM_F_REQUEST | NLM_F_ACK | NLM_F_CREATE;
        let mut handle = self.handle.clone();
        let mut response = handle.request(request).map_err(Error::Netlink)?;
        while let Some(message) = response.next().await {
            if let NetlinkPayload::Error(error) = message.payload {
                return Err(Error::Netlink(rtnetlink::Error::NetlinkError(error)));
            }
        }
        Ok(())
    }
}

fn matching<'a>(existing: &'a [RuleMessage], rules: &[RuleMessage]) -> Vec<&'a RuleMessage> {
    existing
        .iter()
        .filter(|found| rules.iter().any(|rule| same_rule(found, rule)))
        .collect()
}

fn others(existing: Vec<RuleMessage>, rules: &[RuleMessage]) -> Vec<RuleMessage> {
    existing
        .into_iter()
        .filter(|found| !rules.iter().any(|rule| same_rule(found, rule)))
        .collect()
}

/// Whether `rules` come first for their address family, in this order and only once.
/// `existing` is in the kernel's order.
fn are_first(existing: &[RuleMessage], rules: &[RuleMessage]) -> bool {
    // The kernel also lists rules for multicast routing, as families of their own.
    [AddressFamily::Inet, AddressFamily::Inet6]
        .iter()
        .all(|family| {
            let of_family = |rule: &&RuleMessage| rule.header.family == *family;
            let wanted: Vec<_> = rules.iter().filter(of_family).collect();
            let found: Vec<_> = existing
                .iter()
                .filter(of_family)
                .filter(|rule| has_priority(rule))
                .collect();
            let (first, rest) = found.split_at(wanted.len().min(found.len()));
            first.len() == wanted.len()
                && first.iter().zip(&wanted).all(|(a, b)| same_rule(a, b))
                && !rest
                    .iter()
                    .any(|found| wanted.iter().any(|rule| same_rule(found, rule)))
        })
}

/// Only the kernel's rule for local addresses has none, which it reports for priority zero.
fn has_priority(rule: &RuleMessage) -> bool {
    rule.attributes
        .iter()
        .any(|attribute| matches!(attribute, RuleAttribute::Priority(_)))
}

/// Whether two rules select the same packets and do the same with them.
fn same_rule(a: &RuleMessage, b: &RuleMessage) -> bool {
    let inverted = |rule: &RuleMessage| rule.header.flags.contains(RuleFlags::Invert);
    let covers = |a: &RuleMessage, b: &RuleMessage| {
        a.attributes
            .iter()
            .filter(|attribute| !is_bookkeeping(attribute))
            .all(|attribute| b.attributes.contains(attribute))
    };
    a.header.family == b.header.family
        && a.header.action == b.header.action
        && (a.header.src_len, a.header.dst_len, a.header.tos)
            == (b.header.src_len, b.header.dst_len, b.header.tos)
        && inverted(a) == inverted(b)
        && table(a) == table(b)
        && mark(a) == mark(b)
        && covers(a, b)
        && covers(b, a)
}

/// The header only has room for small numbers. The attribute wins when there is one.
fn table(rule: &RuleMessage) -> u32 {
    rule.attributes
        .iter()
        .find_map(|attribute| match attribute {
            RuleAttribute::Table(table) => Some(*table),
            _ => None,
        })
        .unwrap_or(rule.header.table.into())
}

/// The mark and its mask. `None` if packets with any mark are selected.
///
/// The defaults are the kernel's: without a mask all bits of a mark count, but the mark zero alone
/// selects nothing. Only a mask makes it a rule for packets without a mark.
fn mark(rule: &RuleMessage) -> Option<(u32, u32)> {
    let (mut mark, mut mask) = (None, None);
    for attribute in &rule.attributes {
        match attribute {
            RuleAttribute::FwMark(value) => mark = Some(*value),
            RuleAttribute::FwMask(value) => mask = Some(*value),
            _ => (),
        }
    }
    let mark = mark.unwrap_or(0);
    let mask = mask.unwrap_or(if mark == 0 { 0 } else { u32::MAX });
    (mask != 0).then_some((mark, mask))
}

/// What the kernel adds to a rule when it lists it, without a meaning of its own. The table and
/// the mark are compared separately.
fn is_bookkeeping(attribute: &RuleAttribute) -> bool {
    matches!(
        attribute,
        RuleAttribute::Priority(_)
            | RuleAttribute::Table(_)
            | RuleAttribute::Protocol(_)
            | RuleAttribute::FwMark(_)
            | RuleAttribute::FwMask(_)
            | RuleAttribute::SuppressPrefixLen(u32::MAX)
            | RuleAttribute::SuppressIfGroup(u32::MAX)
            // Unknown to this version. A newer kernel may list it with every rule.
            | RuleAttribute::Other(_)
    )
}

#[cfg(test)]
mod test {
    use super::{super::all_rules, *};
    use netlink_packet_core::DefaultNla;
    use netlink_packet_route::{route::RouteProtocol, rule::RuleAction};

    const MULLVAD: u32 = 0x6d6f6c65;
    const HOME: u32 = 0x6b72;

    fn rule(family: AddressFamily, attributes: &[RuleAttribute]) -> RuleMessage {
        let mut rule = RuleMessage::default();
        rule.header.family = family;
        rule.header.action = RuleAction::ToTable;
        rule.attributes = attributes.to_vec();
        rule
    }

    fn home(family: AddressFamily) -> RuleMessage {
        rule(family, &[RuleAttribute::Table(HOME)])
    }

    /// As the kernel lists it.
    fn listed(mut rule: RuleMessage, priority: u32) -> RuleMessage {
        let marked = rule
            .attributes
            .iter()
            .any(|attribute| matches!(attribute, RuleAttribute::FwMark(_)));
        let masked = rule
            .attributes
            .iter()
            .any(|attribute| matches!(attribute, RuleAttribute::FwMask(_)));
        let suppresses = rule
            .attributes
            .iter()
            .any(|attribute| matches!(attribute, RuleAttribute::SuppressPrefixLen(_)));
        rule.attributes.reverse();
        rule.attributes
            .push(RuleAttribute::Protocol(RouteProtocol::Unspec));
        if priority > 0 {
            rule.attributes.push(RuleAttribute::Priority(priority));
        }
        if marked && !masked {
            rule.attributes.push(RuleAttribute::FwMask(u32::MAX));
        }
        if !suppresses {
            rule.attributes
                .push(RuleAttribute::SuppressPrefixLen(u32::MAX));
        }
        rule
    }

    fn local(family: AddressFamily) -> RuleMessage {
        listed(rule(family, &[RuleAttribute::Table(255)]), 0)
    }

    #[test]
    fn a_listed_rule_is_the_same_rule() {
        for rule in all_rules(MULLVAD, MULLVAD) {
            assert!(same_rule(&listed(rule.clone(), 32765), &rule));
        }
    }

    #[test]
    fn the_table_counts_wherever_it_is_given() {
        let in_header = |table| {
            let mut rule = rule(AddressFamily::Inet, &[]);
            rule.header.table = table;
            rule
        };
        assert!(!same_rule(&in_header(100), &in_header(101)));
        let attribute = rule(AddressFamily::Inet, &[RuleAttribute::Table(100)]);
        assert!(same_rule(&in_header(100), &attribute));
    }

    /// A rule that could not be removed must not be forgotten, or the next attempt would report
    /// success with the rule still there.
    #[test]
    fn rules_are_remembered_until_they_are_removed() {
        let (old, new) = (home(AddressFamily::Inet), home(AddressFamily::Inet6));
        let mut rules = FirstRules::default();
        rules.replace(vec![old.clone()]);
        rules.replace(vec![]);
        rules.replace(vec![]);
        assert_eq!(rules.known(), std::slice::from_ref(&old));
        rules.replace(vec![new.clone()]);
        assert_eq!(rules.known(), [new.clone(), old.clone()]);
        // Wanted again.
        rules.replace(vec![old.clone()]);
        assert_eq!(rules.wanted, [old]);
        assert_eq!(rules.obsolete, [new]);
    }

    /// Mullvad's search for its own rules ignores further attributes.
    #[test]
    fn mullvad_does_not_find_first_rules() {
        let [_, _, mullvad, _] = all_rules(MULLVAD, MULLVAD);
        let mut similar = mullvad.clone();
        let further = RuleAttribute::Iifname("lan".to_owned());
        similar.attributes.push(further);
        let existing = vec![listed(similar.clone(), 32764), listed(mullvad, 32765)];
        let mullvads = existing[1].clone();
        assert_eq!(others(existing, &[similar]), [mullvads]);
    }

    /// Otherwise a newer kernel would get one more copy with every connection.
    #[test]
    fn attributes_from_a_newer_kernel_do_not_hide_a_rule() {
        let mut found = listed(home(AddressFamily::Inet), 32765);
        found
            .attributes
            .push(RuleAttribute::Other(DefaultNla::new(1000, vec![0; 4])));
        assert!(same_rule(&found, &home(AddressFamily::Inet)));
    }

    #[test]
    fn rules_that_select_other_packets_differ() {
        let plain = home(AddressFamily::Inet);
        let marked = rule(
            AddressFamily::Inet,
            &[RuleAttribute::Table(HOME), RuleAttribute::FwMark(MULLVAD)],
        );
        let mut inverted = marked.clone();
        inverted.header.flags = RuleFlags::Invert;
        let masked = rule(
            AddressFamily::Inet,
            &[
                RuleAttribute::Table(HOME),
                RuleAttribute::FwMark(MULLVAD),
                RuleAttribute::FwMask(0xff),
            ],
        );
        let all = [plain, marked, inverted, masked, home(AddressFamily::Inet6)];
        for (at, a) in all.iter().enumerate() {
            for (other, b) in all.iter().enumerate() {
                assert_eq!(same_rule(a, b), at == other, "{a:?} {b:?}");
            }
        }
    }

    #[test]
    fn only_a_mask_makes_the_mark_zero_a_selector() {
        let marked = |mark: &[RuleAttribute]| {
            rule(
                AddressFamily::Inet,
                &[&[RuleAttribute::Table(HOME)], mark].concat(),
            )
        };
        let any = home(AddressFamily::Inet);
        for selects_nothing in [RuleAttribute::FwMark(0), RuleAttribute::FwMask(0)] {
            assert!(same_rule(&any, &marked(&[selects_nothing])));
        }
        let zero = marked(&[RuleAttribute::FwMark(0), RuleAttribute::FwMask(u32::MAX)]);
        // As the kernel lists it.
        let listed_zero = marked(&[RuleAttribute::FwMask(u32::MAX)]);
        assert!(same_rule(&zero, &listed_zero));
        assert!(!same_rule(&any, &listed_zero));
    }

    #[test]
    fn only_the_same_rules_are_removed() {
        let foreign = listed(
            rule(
                AddressFamily::Inet,
                &[
                    RuleAttribute::Table(HOME),
                    RuleAttribute::Iifname("eth0".to_owned()),
                ],
            ),
            5000,
        );
        let twice = [
            listed(home(AddressFamily::Inet), 32700),
            foreign,
            listed(home(AddressFamily::Inet), 32765),
        ];
        assert_eq!(
            matching(&twice, &[home(AddressFamily::Inet)]),
            [&twice[0], &twice[2]]
        );
    }

    #[test]
    fn first_means_ahead_of_all_but_local() {
        let [mullvad4, mullvad6, ..] = all_rules(MULLVAD, MULLVAD);
        let wanted = [home(AddressFamily::Inet), home(AddressFamily::Inet6)];
        let first4 = [
            local(AddressFamily::Inet),
            listed(home(AddressFamily::Inet), 32764),
            listed(mullvad4.clone(), 32765),
        ];
        let first6 = [
            local(AddressFamily::Inet6),
            listed(home(AddressFamily::Inet6), 32764),
            listed(mullvad6.clone(), 32765),
        ];
        let behind6 = [
            local(AddressFamily::Inet6),
            listed(mullvad6, 32764),
            listed(home(AddressFamily::Inet6), 32765),
        ];
        assert!(are_first(
            &[first4.clone(), first6.clone()].concat(),
            &wanted
        ));
        let multicast = [listed(home(AddressFamily::Other(128)), 32767)];
        assert!(are_first(
            &[&multicast[..], &first4, &first6].concat(),
            &wanted
        ));
        assert!(!are_first(&[first4.clone(), behind6].concat(), &wanted));
        assert!(!are_first(&first4, &wanted));
        assert!(!are_first(&[], &wanted));
        // Nothing wanted is always in place.
        assert!(are_first(&first4, &[]));
        // A second copy further down has to go.
        let twice = [&first4[..], &[listed(home(AddressFamily::Inet), 32766)]].concat();
        assert!(!are_first(&twice, &wanted[..1]));
    }

    #[test]
    fn first_rules_keep_their_order() {
        let marked = rule(
            AddressFamily::Inet,
            &[RuleAttribute::Table(254), RuleAttribute::FwMark(HOME)],
        );
        let existing = [
            local(AddressFamily::Inet),
            listed(marked.clone(), 32764),
            listed(home(AddressFamily::Inet), 32765),
        ];
        let home = home(AddressFamily::Inet);
        assert!(are_first(&existing, &[marked.clone(), home.clone()]));
        assert!(!are_first(&existing, &[home, marked]));
    }
}
