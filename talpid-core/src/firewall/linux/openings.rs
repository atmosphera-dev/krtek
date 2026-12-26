//! Krtek's hook in the main table, the one Mullvad's code writes: what private paths need open is part of every policy, in the
//! same transaction. Rules that are added from outside disappear with the next policy.

use super::*;
use std::{
    ffi::CString,
    net::SocketAddr,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};
use talpid_types::net::openings::{CarrierOpening, LocalOpening, LocalOpenings, Openings};

/// What leaves for the ranges of the networks that this machine is on.
const LOCAL_CHAIN_NAME: &CStr = c"private-local";

/// The openings, shared between their owner and the firewall.
///
/// The owner changes them at any time, without waiting for the tunnel state machine.
#[derive(Clone, Default)]
pub struct SharedOpenings(Arc<Mutex<State>>);

#[derive(Default)]
struct State {
    openings: Openings,
    /// The policy in the kernel, and the firewall that made it. `None` while there is no table.
    in_force: Option<(Firewall, FirewallPolicy)>,
}

impl SharedOpenings {
    /// Replace all openings, and apply the current policy again if there is one.
    ///
    /// When this returns `Ok`, openings that are no longer listed are gone. After an error the
    /// previous table is still there. The next policy has the new openings in any case.
    ///
    /// Blocks for the duration of one netfilter transaction.
    pub fn set(&self, openings: Openings) -> Result<()> {
        let mut state = self.lock();
        state.openings = openings;
        match &state.in_force {
            Some((firewall, policy)) => send_policy(firewall, policy, &state.openings),
            None => Ok(()),
        }
    }

    /// Send `policy` to the kernel, with the openings.
    pub(super) fn apply(&self, firewall: &Firewall, policy: &FirewallPolicy) -> Result<()> {
        let mut state = self.lock();
        send_policy(firewall, policy, &state.openings)?;
        state.in_force = Some((firewall.detached(), policy.clone()));
        Ok(())
    }

    /// Send a batch that removes the table. The openings stay for the next policy.
    pub(super) fn remove_policy(&self, batch: &FinalizedBatch) -> Result<()> {
        // Locked meanwhile, or `set` could bring the table back.
        let mut state = self.lock();
        Firewall::send_and_process(batch)?;
        state.in_force = None;
        Ok(())
    }

    /// Mullvad's firewall must not fail because a user of the openings panicked.
    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl crate::firewall::Firewall {
    /// The openings of this firewall, for a user without a tunnel state machine.
    pub fn openings(&self) -> SharedOpenings {
        self.inner.openings.clone()
    }
}

impl Firewall {
    /// The same firewall without its openings, so that they do not end up owning themselves.
    fn detached(&self) -> Self {
        Firewall {
            fwmark: self.fwmark,
            excluded_cgroup2: self.excluded_cgroup2.clone(),
            net_cls: self.net_cls,
            openings: SharedOpenings::default(),
        }
    }
}

fn send_policy(firewall: &Firewall, policy: &FirewallPolicy, openings: &Openings) -> Result<()> {
    let table = Table::new(TABLE_NAME, ProtoFamily::Inet);
    Firewall::send_and_process(&generate(&table, firewall, policy, openings)?)
}

/// The complete transaction: Mullvad's policy, with the openings ahead of its rules.
pub(super) fn generate(
    table: &Table,
    firewall: &Firewall,
    policy: &FirewallPolicy,
    openings: &Openings,
) -> Result<FinalizedBatch> {
    let mut batch = PolicyBatch::new(table);
    batch.add_openings(openings);
    batch.finalize(policy, firewall)
}

impl PolicyBatch<'_> {
    /// Adds no message when nothing is open.
    fn add_openings(&mut self, openings: &Openings) {
        if let Some(interface) = &openings.tunnel_interface {
            match exact_interface(interface) {
                Some(name) => self.open_private_tunnel(&name),
                None => log::error!("Not opening the firewall for interface {interface:?}"),
            }
        }
        match &openings.carrier {
            // Every unmarked packet has this mark.
            Some(CarrierOpening { fwmark: 0, .. }) => {
                log::error!("Not opening the firewall for a tunnel without a mark");
            }
            Some(carrier) => self.open_carrier(carrier),
            None => (),
        }
        if !openings.local.ranges.is_empty() {
            self.open_local(&openings.local);
        }
    }

    /// As for Mullvad's own tunnel, but only answers may come in.
    fn open_private_tunnel(&mut self, name: &expr::InterfaceName) {
        for chain in [&self.out_chain, &self.forward_chain] {
            let mut rule = Rule::new(chain);
            rule.add_expr(&nft_expr!(meta oifname));
            rule.add_expr(&nft_expr!(cmp == name));
            add_verdict(&mut rule, &Verdict::Accept);
            self.batch.add(&rule, nftnl::MsgType::Add);
        }
        for chain in [&self.in_chain, &self.forward_chain] {
            let mut rule = Rule::new(chain);
            rule.add_expr(&nft_expr!(meta iifname));
            rule.add_expr(&nft_expr!(cmp == name));
            check_ct_answer(&mut rule);
            add_verdict(&mut rule, &Verdict::Accept);
            self.batch.add(&rule, nftnl::MsgType::Add);
        }
    }

    fn open_carrier(&mut self, carrier: &CarrierOpening) {
        let server = server_endpoint(carrier.endpoint);

        let mut out_rule = Rule::new(&self.out_chain);
        check_endpoint(&mut out_rule, End::Dst, &server);
        out_rule.add_expr(&nft_expr!(meta mark));
        out_rule.add_expr(&nft_expr!(cmp == carrier.fwmark));
        add_verdict(&mut out_rule, &Verdict::Accept);
        self.batch.add(&out_rule, nftnl::MsgType::Add);

        let mut in_rule = Rule::new(&self.in_chain);
        check_endpoint(&mut in_rule, End::Src, &server);
        check_ct_established(&mut in_rule);
        add_verdict(&mut in_rule, &Verdict::Accept);
        self.batch.add(&in_rule, nftnl::MsgType::Add);
    }

    /// In a chain of its own, which is left again before a DNS query could be accepted.
    fn open_local(&mut self, local: &LocalOpenings) {
        let chain = Chain::new(LOCAL_CHAIN_NAME, self.out_chain.get_table());
        self.batch.add(&chain, nftnl::MsgType::Add);
        for protocol in [TransportProtocol::Udp, TransportProtocol::Tcp] {
            let mut rule = Rule::new(&chain);
            if local.dns_fwmark != 0 {
                rule.add_expr(&nft_expr!(meta mark));
                rule.add_expr(&nft_expr!(cmp != local.dns_fwmark));
            }
            check_port(&mut rule, protocol, End::Dst, 53);
            add_verdict(&mut rule, &Verdict::Return);
            self.batch.add(&rule, nftnl::MsgType::Add);
        }
        for LocalOpening { interface, range } in &local.ranges {
            let mut rule = Rule::new(&chain);
            rule.add_expr(&nft_expr!(meta oif));
            rule.add_expr(&nft_expr!(cmp == *interface));
            check_net(&mut rule, End::Dst, *range);
            add_verdict(&mut rule, &Verdict::Accept);
            self.batch.add(&rule, nftnl::MsgType::Add);
        }
        for base in [&self.out_chain, &self.forward_chain] {
            let mut rule = Rule::new(base);
            let chain = LOCAL_CHAIN_NAME.to_owned();
            add_verdict(&mut rule, &Verdict::Jump { chain });
            self.batch.add(&rule, nftnl::MsgType::Add);
        }

        for LocalOpening { interface, range } in &local.ranges {
            for base in [&self.in_chain, &self.forward_chain] {
                let mut rule = Rule::new(base);
                rule.add_expr(&nft_expr!(meta iif));
                rule.add_expr(&nft_expr!(cmp == *interface));
                check_net(&mut rule, End::Src, *range);
                check_ct_answer(&mut rule);
                add_verdict(&mut rule, &Verdict::Accept);
                self.batch.add(&rule, nftnl::MsgType::Add);
            }
        }
    }
}

fn server_endpoint(address: SocketAddr) -> Endpoint {
    Endpoint::from_socket_address(address, TransportProtocol::Udp)
}

/// `None` for what can't be an interface's name. The kernel would refuse the whole transaction,
/// and with it Mullvad's policy.
fn exact_interface(name: &str) -> Option<expr::InterfaceName> {
    let possible = !name.is_empty() && name.len() < libc::IFNAMSIZ;
    let name = CString::new(name).ok().filter(|_| possible)?;
    Some(expr::InterfaceName::Exact(name))
}

/// Add `ct state established,related` to `rule`. Related are the errors that routers send back,
/// for example about a packet's size.
fn check_ct_answer(rule: &mut Rule<'_>) {
    let answer = (expr::ct::States::ESTABLISHED | expr::ct::States::RELATED).bits();
    rule.add_expr(&nft_expr!(ct state));
    rule.add_expr(&nft_expr!(bitwise mask answer, xor 0u32));
    rule.add_expr(&nft_expr!(cmp != 0u32));
}

#[cfg(test)]
mod test {
    use super::{super::policy_test::describe, *};

    const HOME: &str = "krtek-wg";
    const SERVER: ([u8; 4], u16) = ([198, 51, 100, 22], 51820);
    const FWMARK: u32 = 0x6d6f6c65;

    fn direct() -> Openings {
        Openings {
            tunnel_interface: Some(HOME.to_owned()),
            carrier: Some(CarrierOpening {
                endpoint: SERVER.into(),
                fwmark: FWMARK,
            }),
            local: LocalOpenings::default(),
        }
    }

    fn firewall() -> Firewall {
        Firewall::new(FWMARK, None, None).unwrap()
    }

    fn lines(policy: &FirewallPolicy, openings: &Openings) -> Vec<String> {
        let table = Table::new(TABLE_NAME, ProtoFamily::Inet);
        let batch = generate(&table, &firewall(), policy, openings).unwrap();
        describe(&batch).lines().map(str::to_owned).collect()
    }

    /// The states that need no tunnel interface: lockdown and errors, early boot, disconnecting.
    fn policies() -> [FirewallPolicy; 2] {
        [
            FirewallPolicy::Blocked {
                allow_lan: false,
                allowed_endpoint: None,
            },
            FirewallPolicy::Disconnecting { allow_lan: true },
        ]
    }

    #[test]
    fn openings_are_the_first_rules_and_change_no_other() {
        for policy in policies() {
            let without = lines(&policy, &Openings::default());
            let with = lines(&policy, &direct());
            let at = without.iter().position(|line| line.starts_with("add rule"));
            let (before, after) = without.split_at(at.unwrap());
            assert_eq!(&with[..before.len()], before);
            assert_eq!(&with[with.len() - after.len()..], after);
            assert_eq!(with.len() - without.len(), 6);
        }
    }

    #[test]
    fn opening_rules() {
        let [policy, _] = policies();
        let with = lines(&policy, &direct());
        let without = lines(&policy, &Openings::default());
        let added: Vec<_> = with
            .into_iter()
            .filter(|line| !without.contains(line))
            .collect();
        insta::assert_snapshot!(added.join("\n"));
    }

    #[test]
    fn a_tunnel_through_mullvad_has_no_way_past_it() {
        let nested = Openings {
            carrier: None,
            ..direct()
        };
        for policy in policies() {
            let rules = lines(&policy, &nested).len();
            assert_eq!(rules, lines(&policy, &Openings::default()).len() + 4);
        }
    }

    #[test]
    fn impossible_interface_names_open_nothing() {
        for name in ["", "sixteen-letters!", "nul\0"] {
            assert_eq!(exact_interface(name), None);
            let openings = Openings {
                tunnel_interface: Some(name.to_owned()),
                ..Openings::default()
            };
            let [policy, _] = policies();
            assert_eq!(
                lines(&policy, &openings),
                lines(&policy, &Openings::default())
            );
        }
        assert!(exact_interface("fifteen-letters").is_some());
    }

    #[test]
    fn a_carrier_needs_a_mark() {
        let unmarked = Openings {
            carrier: direct().carrier.map(|carrier| CarrierOpening {
                fwmark: 0,
                ..carrier
            }),
            ..Openings::default()
        };
        let [policy, _] = policies();
        assert_eq!(
            lines(&policy, &unmarked),
            lines(&policy, &Openings::default())
        );
    }

    fn local() -> Openings {
        let range = |range: &str| LocalOpening {
            interface: 3,
            range: range.parse().unwrap(),
        };
        Openings {
            local: LocalOpenings {
                ranges: vec![range("192.168.1.0/24"), range("fd01:0:1::/64")],
                dns_fwmark: 0x6b74,
            },
            ..Openings::default()
        }
    }

    #[test]
    fn local_ranges_are_open_but_for_dns() {
        for policy in policies() {
            let without = lines(&policy, &Openings::default());
            let mut with = lines(&policy, &local());
            // The chain, before every rule. Then what is in it, and the ways into it and back.
            let at = without.iter().position(|line| line.starts_with("add rule"));
            let added: Vec<_> = with.drain(at.unwrap()..at.unwrap() + 11).collect();
            assert_eq!(with, without);
            insta::assert_snapshot!("local_rules", added.join("\n"));
        }
    }

    #[test]
    fn debug_output_does_not_tell_local_ranges() {
        let text = format!("{:?}", local());
        assert!(!text.contains("192.168") && !text.contains("fd01"));
    }

    #[test]
    fn without_a_table_openings_are_only_remembered() {
        let firewall = firewall();
        firewall.openings.set(direct()).unwrap();
        assert_eq!(firewall.openings.lock().openings, direct());
        assert!(firewall.openings.lock().in_force.is_none());
    }

    #[test]
    fn a_remembered_firewall_does_not_own_its_openings() {
        let firewall = firewall();
        firewall.openings.set(direct()).unwrap();
        let copy = firewall.detached();
        assert!(!Arc::ptr_eq(&copy.openings.0, &firewall.openings.0));
        assert_eq!(copy.openings.lock().openings, Openings::default());
        assert_eq!(copy.fwmark, firewall.fwmark);
    }
}
