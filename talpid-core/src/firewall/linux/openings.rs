//! Krtek's hook in the main table, the one Mullvad's code writes: what private paths need open is
//! part of every policy, in the same transaction. Rules that are added from outside disappear with
//! the next policy.

use super::*;
use crate::private_paths::Forwarder;
use krtek_netfilter::Owner;
use nftnl::nftnl_sys as sys;
use std::{
    collections::HashSet,
    ffi::CString,
    net::SocketAddr,
    ptr::NonNull,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};
use talpid_types::net::openings::{CarrierOpening, LocalOpening, LocalOpenings, Openings};
use tokio::sync::watch;

/// What leaves for the ranges of the networks that this machine is on.
const LOCAL_CHAIN_NAME: &CStr = c"private-local";

/// The openings, shared between their owner and the firewall.
///
/// The owner changes them at any time, without waiting for the tunnel state machine.
#[derive(Clone, Default)]
pub struct SharedOpenings(Arc<Shared>);

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    status: watch::Sender<TableStatus>,
}

/// Whether Mullvad's table is what it should be. Everybody who claims that something is blocked has
/// to ask here.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct TableStatus {
    /// The kernel has a table, so nothing passes that no policy permits.
    pub is_there: bool,
    /// The kernel has refused the last change, or a part of it: [`SharedOpenings::try_again`].
    pub is_behind: bool,
    /// That is because there is a table with this name that belongs to another program.
    pub is_taken: bool,
}

#[derive(Default)]
struct State {
    openings: Openings,
    forwarder: Option<Forwarder>,
    /// The last policy that was asked for, and the firewall that did. `None`: there should be no
    /// table.
    wanted: Option<(Firewall, FirewallPolicy)>,
    /// The table that was written last, if it was not removed.
    table: Option<u64>,
    /// Somebody else has changed it since, so it may block nothing.
    is_touched: bool,
    /// Where this process made its changes from.
    ports: HashSet<u32>,
    status: TableStatus,
    /// The table belongs to it.
    owner: Owner,
    kernel: Kernel,
}

/// Replaced in tests.
#[derive(Clone, Copy)]
struct Kernel {
    life: fn(&mut Owner) -> Life,
    send: fn(&mut Owner, &FinalizedBatch) -> Result<u32>,
    table: fn() -> Result<TableInKernel>,
}

impl Default for Kernel {
    fn default() -> Self {
        Self {
            life: Owner::life,
            send: |owner, batch| owner.send(batch).map_err(Error::NetlinkSendError),
            table: Firewall::verify_table,
        }
    }
}

/// How much of a policy is in place.
enum Sent {
    Everything,
    /// The kernel has refused the rest, and no local range is open.
    WithoutLocal(Error),
}

impl SharedOpenings {
    /// Replace all openings, and apply the current policy again if there is one. If there should be
    /// none but the table could not be removed, that is tried again.
    ///
    /// When this returns `Ok`, openings that are no longer listed are gone. After an error no local
    /// range is open, or the previous table is still there. The next policy has the new openings in
    /// any case.
    ///
    /// Blocks for the duration of one netfilter transaction.
    pub fn set(&self, openings: Openings) -> Result<()> {
        self.change(|state| {
            state.openings = openings;
            state.send_everything()
        })
    }

    /// The same for the DNS forwarder. While there is one, it alone may ask Mullvad's DNS servers.
    pub(crate) fn set_forwarder(&self, forwarder: Option<Forwarder>) -> Result<()> {
        self.change(|state| {
            state.forwarder = forwarder;
            state.send_everything()
        })
    }

    /// Send `policy` to the kernel, with the openings. It is more important than they are: if the
    /// kernel only takes it without the local ones, they stay closed, and this is no error.
    pub(super) fn apply(&self, firewall: &Firewall, policy: &FirewallPolicy) -> Result<()> {
        self.change(|state| {
            state.wanted = Some((firewall.detached(), policy.clone()));
            state.send().map(|_| ())
        })
    }

    /// Remove the table. The openings stay for the next policy.
    pub(super) fn remove_policy(&self) -> Result<()> {
        // Locked meanwhile, or `set` could bring the table back.
        self.change(|state| {
            state.wanted = None;
            state.remove()
        })
    }

    /// This process is ending. The table that it leaves can be changed and removed by everybody, also
    /// by an older version of Krtek.
    ///
    /// Until then nobody else can change it, if the kernel can do that ([`Life::Owned`]).
    pub fn let_go(&self) -> Result<()> {
        self.change(|state| {
            state.owner.let_go();
            state.send_everything()
        })
    }

    /// Follow whether the table is there and complete. Also told when a try has changed nothing.
    pub fn status(&self) -> watch::Receiver<TableStatus> {
        self.0.status.subscribe()
    }

    /// Bring the table to what was asked for last, if the kernel had refused that.
    pub fn try_again(&self) -> Result<()> {
        self.change(|state| match state.status.is_behind {
            false => Ok(()),
            true => state.send_everything(),
        })
    }

    /// Whether a change that was made from `ports` is somebody else's, and may have opened something.
    /// An error: changes may have been missed.
    pub(super) fn is_foreign(&self, ports: &std::io::Result<Vec<u32>>) -> bool {
        self.lock().is_foreign(ports)
    }

    /// Write the table again after somebody else has changed it.
    pub(super) fn put_back(&self) -> Result<()> {
        self.change(|state| {
            state.is_touched = state.wanted.is_some();
            state.status.is_behind |= state.is_touched;
            state.send_everything()
        })
    }

    fn change(&self, change: impl FnOnce(&mut State) -> Result<()>) -> Result<()> {
        let mut state = self.lock();
        let result = change(&mut state);
        self.0.status.send_replace(state.status);
        result
    }

    /// Mullvad's firewall must not fail because a user of the openings panicked.
    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.state.lock().unwrap_or_else(PoisonError::into_inner)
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

impl State {
    fn send_everything(&mut self) -> Result<()> {
        match self.send()? {
            Sent::Everything => Ok(()),
            Sent::WithoutLocal(error) => Err(error),
        }
    }

    fn send(&mut self) -> Result<Sent> {
        let Some((firewall, policy)) = &self.wanted else {
            // Old openings are only gone together with the table.
            if self.status.is_behind {
                self.remove()?;
            }
            return Ok(Sent::Everything);
        };
        let mut send = |openings: &Openings| {
            let table = Table::new(TABLE_NAME, ProtoFamily::Inet);
            let forwarder = self.forwarder.as_ref();
            let life = (self.kernel.life)(&mut self.owner);
            let batch = generate(&table, life, firewall, policy, openings, forwarder)?;
            let port = (self.kernel.send)(&mut self.owner, &batch)?;
            self.ports.insert(port);
            Ok(())
        };
        let mut sent = send(&self.openings).map(|()| Sent::Everything);
        if let Err(error) = sent {
            let closed = Openings {
                local: LocalOpenings::default(),
                ..self.openings.clone()
            };
            sent = match closed == self.openings {
                true => Err(error),
                false => send(&closed).map(|()| {
                    log::error!("The firewall was refused with the local ranges, closing them");
                    Sent::WithoutLocal(error)
                }),
            };
        }
        self.status.is_behind = !matches!(sent, Ok(Sent::Everything));
        if sent.is_err() {
            self.look_for_table();
            return sent;
        }
        let table = (self.kernel.table)().inspect_err(|_| {
            log::error!("The netfilter table is not there, although it was just set");
        });
        self.table = table.as_ref().ok().map(|table| table.number);
        self.is_touched = false;
        self.status.is_there = table.is_ok();
        self.status.is_behind |= table.is_err();
        self.status.is_taken = false;
        table.and(sent)
    }

    /// A refused change leaves the table that was there, unless somebody else has changed or
    /// replaced it.
    fn look_for_table(&mut self) {
        let table = (self.kernel.table)().ok();
        let is_same = table.is_some() && table.map(|table| table.number) == self.table;
        self.status.is_there = is_same && !self.is_touched;
        self.status.is_taken = !is_same && table.is_some_and(|table| table.has_owner);
    }

    fn is_foreign(&self, ports: &std::io::Result<Vec<u32>>) -> bool {
        let is_possible = match ports {
            Ok(ports) => ports.iter().any(|port| !self.ports.contains(port)),
            Err(_) => true,
        };
        if self.wanted.is_none() || !is_possible {
            return false;
        }
        // Nobody else can have changed it as long as it belongs to this process.
        let table = (self.kernel.table)().ok();
        !table.is_some_and(|table| table.has_owner && Some(table.number) == self.table)
    }

    fn remove(&mut self) -> Result<()> {
        let removed = (self.kernel.send)(&mut self.owner, &Firewall::removal());
        self.status.is_behind = removed.is_err();
        match removed {
            Ok(port) => drop(self.ports.insert(port)),
            Err(error) => {
                self.look_for_table();
                // What is there now is another program's, so there is nothing left to remove. If this
                // process has not written one, it can't know.
                if !self.status.is_taken || self.table.is_none() {
                    return Err(error);
                }
            }
        }
        self.table = None;
        self.is_touched = false;
        self.status = TableStatus::default();
        Ok(())
    }
}

/// The complete transaction: Mullvad's policy, with the openings ahead of its rules.
pub(super) fn generate(
    table: &Table,
    life: Life,
    firewall: &Firewall,
    policy: &FirewallPolicy,
    openings: &Openings,
    forwarder: Option<&Forwarder>,
) -> Result<FinalizedBatch> {
    let mut batch = PolicyBatch::new(table, life);
    batch.add_openings(openings);
    if let Some(forwarder) = forwarder {
        batch.open_redirected_dns(forwarder.connection_mark);
        batch.dns_marks = Some(forwarder.marks.clone());
    }
    batch.finalize(policy, firewall)
}

/// Each place for a DNS rule, once for every mark that may ask. Without a forwarder that is once,
/// for any packet. Answers need no mark.
pub(super) fn with_senders<'a, const N: usize>(
    places: [(&'a Chain<'a>, Direction); N],
    marks: &Option<Vec<u32>>,
) -> Vec<(&'a Chain<'a>, Direction, Option<u32>)> {
    let senders = |direction| match (marks, direction) {
        (Some(marks), Direction::Out) => marks.iter().copied().map(Some).collect(),
        (None, _) | (_, Direction::In) => vec![None],
    };
    let with_senders = |(chain, direction)| {
        let senders = senders(direction).into_iter();
        senders.map(move |sender| (chain, direction, sender))
    };
    places.into_iter().flat_map(with_senders).collect()
}

pub(super) fn check_sender(rule: &mut Rule<'_>, mark: Option<u32>) {
    if let Some(mark) = mark {
        rule.add_expr(&nft_expr!(meta mark));
        rule.add_expr(&nft_expr!(cmp == mark));
    }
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
        if openings.local.dns_servers_fwmark != 0 {
            for server in &openings.local.dns_servers {
                self.open_dns_server(server, openings.local.dns_servers_fwmark);
            }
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

    /// Queries that the private paths' table has redirected to the forwarder on this machine, and
    /// its answers. In this table they still seem to be on their way to the interface that they
    /// were for.
    fn open_redirected_dns(&mut self, connection_mark: u32) {
        for chain in [&self.out_chain, &self.in_chain] {
            let mut rule = Rule::new(chain);
            rule.add_expr(&nft_expr!(ct mark));
            rule.add_expr(&nft_expr!(cmp == connection_mark));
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

    /// Only queries with this mark, and their answers.
    fn open_dns_server(&mut self, server: &LocalOpening, fwmark: u32) {
        for protocol in [TransportProtocol::Udp, TransportProtocol::Tcp] {
            let mut out_rule = Rule::new(&self.out_chain);
            out_rule.add_expr(&nft_expr!(meta mark));
            out_rule.add_expr(&nft_expr!(cmp == fwmark));
            check_interface(&mut out_rule, End::Dst, server.interface);
            check_net(&mut out_rule, End::Dst, server.range);
            check_port(&mut out_rule, protocol, End::Dst, 53);
            add_verdict(&mut out_rule, &Verdict::Accept);
            self.batch.add(&out_rule, nftnl::MsgType::Add);

            let mut in_rule = Rule::new(&self.in_chain);
            check_interface(&mut in_rule, End::Src, server.interface);
            check_net(&mut in_rule, End::Src, server.range);
            check_port(&mut in_rule, protocol, End::Src, 53);
            check_ct_established(&mut in_rule);
            add_verdict(&mut in_rule, &Verdict::Accept);
            self.batch.add(&in_rule, nftnl::MsgType::Add);
        }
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

                // A router on the way can have any address when it says that a packet was too big.
                // Only about connections to the range: all others are Mullvad's business.
                let mut rule = Rule::new(base);
                rule.add_expr(&nft_expr!(meta iif));
                rule.add_expr(&nft_expr!(cmp == *interface));
                check_ct_error(&mut rule);
                check_original_destination(&mut rule, *range);
                add_verdict(&mut rule, &Verdict::Accept);
                self.batch.add(&rule, nftnl::MsgType::Add);
            }
        }
    }
}

fn check_interface(rule: &mut Rule<'_>, end: End, interface: u32) {
    match end {
        End::Src => rule.add_expr(&nft_expr!(meta iif)),
        End::Dst => rule.add_expr(&nft_expr!(meta oif)),
    }
    rule.add_expr(&nft_expr!(cmp == interface));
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

/// Add `ct state related` to `rule`.
fn check_ct_error(rule: &mut Rule<'_>) {
    let related = expr::ct::States::RELATED.bits();
    rule.add_expr(&nft_expr!(ct state));
    rule.add_expr(&nft_expr!(bitwise mask related, xor 0u32));
    rule.add_expr(&nft_expr!(cmp != 0u32));
}

/// The packet belongs to a connection that was opened to an address in `range`.
fn check_original_destination(rule: &mut Rule<'_>, range: IpNetwork) {
    rule.add_expr(&OriginalDestination {
        is_ipv4: range.is_ipv4(),
    });
    match range {
        IpNetwork::V4(_) => rule.add_expr(&nft_expr!(bitwise mask range.mask(), xor 0u32)),
        IpNetwork::V6(_) => {
            rule.add_expr(&nft_expr!(bitwise mask range.mask(), xor &[0u16; 8][..]));
        }
    }
    rule.add_expr(&nft_expr!(cmp == range.ip()));
}

/// `ct original ip daddr` and `ct original ip6 daddr`, which nftnl has no expression for. A
/// connection of the other family does not match.
struct OriginalDestination {
    is_ipv4: bool,
}

impl expr::Expression for OriginalDestination {
    fn to_expr(&self, _rule: &Rule<'_>) -> NonNull<sys::nftnl_expr> {
        /// Of `linux/netfilter/nf_tables.h`.
        const DESTINATION_IPV4: u32 = 20;
        const DESTINATION_IPV6: u32 = 22;
        const ORIGINAL: u8 = 0;
        let key = match self.is_ipv4 {
            true => DESTINATION_IPV4,
            false => DESTINATION_IPV6,
        };
        // SAFETY: The name ends with a zero. The expression is a new one, and these are attributes
        // of its kind, with their types.
        unsafe {
            let expression = sys::nftnl_expr_alloc(c"ct".as_ptr());
            let expression = NonNull::new(expression).expect("memory for a firewall rule");
            let to = expression.as_ptr();
            sys::nftnl_expr_set_u32(
                to,
                sys::NFTNL_EXPR_CT_DREG as u16,
                sys::libc::NFT_REG_1 as u32,
            );
            sys::nftnl_expr_set_u32(to, sys::NFTNL_EXPR_CT_KEY as u16, key);
            sys::nftnl_expr_set_u8(to, sys::NFTNL_EXPR_CT_DIR as u16, ORIGINAL);
            expression
        }
    }
}

#[cfg(test)]
mod test {
    use super::{super::policy_test::describe, *};
    use talpid_dns::DnsConfig;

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
        lines_with(policy, openings, None)
    }

    fn lines_with(
        policy: &FirewallPolicy,
        openings: &Openings,
        forwarder: Option<&Forwarder>,
    ) -> Vec<String> {
        let table = Table::new(TABLE_NAME, ProtoFamily::Inet);
        let batch = generate(&table, Life::Open, &firewall(), policy, openings, forwarder).unwrap();
        describe(&batch).lines().map(str::to_owned).collect()
    }

    fn forwarder() -> Forwarder {
        Forwarder {
            interface: "krtek-dns".to_owned(),
            address: [127, 0, 10, 53].into(),
            names: Default::default(),
            marks: vec![0x6b74, 0x6b73],
            connection_mark: 0x6b75,
        }
    }

    /// With one DNS server in the tunnel and one on the network.
    fn connected() -> FirewallPolicy {
        let gateway = Ipv4Addr::new(10, 64, 0, 1);
        let dns = [[192, 168, 1, 1].into()];
        FirewallPolicy::Connected {
            peer_endpoints: vec![],
            tunnel: TunnelMetadata {
                // Exists wherever this test runs.
                interface: "lo".to_owned(),
                dummy_dns: None,
                ips: vec![[10, 64, 0, 2].into()],
                ipv4_gateway: gateway,
                ipv6_gateway: None,
            },
            allow_lan: false,
            dns_config: DnsConfig::from_addresses(&[gateway.into()], &dns).resolve(&[]),
        }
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
                ..LocalOpenings::default()
            },
            ..Openings::default()
        }
    }

    /// The server's address stays closed for everybody else.
    #[test]
    fn a_dns_server_is_open_only_for_queries_with_the_mark() {
        const MARK: &str = "3=[1=786b0000]";
        let with_mark = |dns_servers_fwmark| Openings {
            local: LocalOpenings {
                dns_servers: vec![LocalOpening {
                    interface: 3,
                    range: "192.168.1.1/32".parse().unwrap(),
                }],
                dns_servers_fwmark,
                ..LocalOpenings::default()
            },
            ..Openings::default()
        };
        for policy in policies() {
            let without = lines(&policy, &Openings::default());
            assert_eq!(lines(&policy, &with_mark(0)), without);
            let mut with = lines(&policy, &with_mark(0x6b78));
            let at = without.iter().position(|line| line.starts_with("add rule"));
            let added: Vec<_> = with.drain(at.unwrap()..at.unwrap() + 4).collect();
            assert_eq!(with, without);
            let is_to_dns = |line: &&String| line.contains(TO_DNS);
            let (out, back): (Vec<_>, Vec<_>) = added.iter().partition(is_to_dns);
            assert_eq!((out.len(), back.len()), (2, 2));
            assert!(out.iter().all(|line| line.contains(MARK)));
            // Answers only. The mark is not on them in every hook.
            assert!(back.iter().all(|line| line.contains(" ct(")));
        }
    }

    #[test]
    fn local_ranges_are_open_but_for_dns() {
        for policy in policies() {
            let without = lines(&policy, &Openings::default());
            let mut with = lines(&policy, &local());
            // The chain, before every rule. Then what is in it, and the ways into it and back.
            let at = without.iter().position(|line| line.starts_with("add rule"));
            let added: Vec<_> = with.drain(at.unwrap()..at.unwrap() + 15).collect();
            assert_eq!(with, without);
            insta::assert_snapshot!("local_rules", added.join("\n"));
        }
    }

    #[test]
    fn debug_output_does_not_tell_local_ranges() {
        let text = format!("{:?}", local());
        assert!(!text.contains("192.168") && !text.contains("fd01"));
    }

    /// Port 53, in the lines of the rules for TCP and UDP.
    const TO_DNS: &str = "3=00000002 4=00000002) cmp(1=00000001 2=00000000 3=[1=0035])";
    const ACCEPT: &str = "immediate(1=00000000 2=[2=[1=00000001]])";

    #[test]
    fn a_forwarder_alone_may_ask_mullvads_dns_servers() {
        let is_way_out = |line: &&String| line.contains(TO_DNS) && line.ends_with(ACCEPT);
        let without = lines(&connected(), &Openings::default());
        let with = lines_with(&connected(), &Openings::default(), Some(&forwarder()));
        // Two servers, two protocols, own and forwarded packets.
        assert_eq!(without.iter().filter(is_way_out).count(), 8);
        let is_marked = |line: &&String| {
            let marks = ["3=[1=746b0000]", "3=[1=736b0000]"];
            line.contains("meta(2=00000003") && marks.iter().any(|mark| line.contains(mark))
        };
        assert_eq!(with.iter().filter(is_way_out).count(), 16);
        assert!(with.iter().filter(is_way_out).all(|line| is_marked(&line)));
        // Nothing else is different, but for the two rules for redirected connections.
        let rest = |lines: &[String]| -> Vec<String> {
            let others = lines.iter().filter(|line| !is_way_out(line));
            others.cloned().collect()
        };
        let (with, without) = (rest(&with), rest(&without));
        let at = without.iter().position(|line| line.starts_with("add rule"));
        let (before, after) = without.split_at(at.unwrap());
        assert_eq!(&with[..before.len()], before);
        assert_eq!(&with[with.len() - after.len()..], after);
        assert_eq!(with.len() - without.len(), 2);
    }

    /// Mullvad blocks DNS in the other states, for the forwarder too.
    #[test]
    fn while_mullvad_blocks_only_redirected_queries_pass() {
        for policy in policies() {
            let without = lines(&policy, &Openings::default());
            let mut with = lines_with(&policy, &Openings::default(), Some(&forwarder()));
            let at = without.iter().position(|line| line.starts_with("add rule"));
            let added: Vec<_> = with.drain(at.unwrap()..at.unwrap() + 2).collect();
            assert_eq!(with, without);
            insta::assert_snapshot!("redirected_dns_rules", added.join("\n"));
        }
    }

    #[test]
    fn without_a_table_openings_are_only_remembered() {
        let firewall = firewall();
        firewall.openings.set(direct()).unwrap();
        assert_eq!(firewall.openings.lock().openings, direct());
        assert!(firewall.openings.lock().wanted.is_none());
        assert_eq!(*firewall.openings.status().borrow(), TableStatus::default());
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

    fn with_kernel(send: fn(&mut Owner, &FinalizedBatch) -> Result<u32>) -> Firewall {
        let firewall = firewall();
        firewall.openings.lock().kernel = Kernel {
            life: |_| Life::Owned,
            send,
            table: || Ok(OURS),
        };
        firewall
    }

    fn refusal() -> Error {
        Error::NetlinkSendError(std::io::Error::from_raw_os_error(libc::ENOBUFS))
    }

    /// As with a policy, but not with the chain for local ranges.
    fn only_without_local(_: &mut Owner, batch: &FinalizedBatch) -> Result<u32> {
        match describe(batch).contains("private-local") {
            true => Err(refusal()),
            false => Ok(PORT),
        }
    }

    const IN_PLACE: TableStatus = TableStatus {
        is_there: true,
        is_behind: false,
        is_taken: false,
    };
    const PORT: u32 = 7;
    const OURS: TableInKernel = TableInKernel {
        number: 1,
        has_owner: true,
    };

    #[test]
    fn a_policy_is_in_place_even_if_the_local_ranges_are_refused() {
        let [policy, _] = policies();
        let mut firewall = with_kernel(only_without_local);
        let status = firewall.openings.status();
        // Nothing to block yet.
        firewall.openings.set(local()).unwrap();
        assert_eq!(*status.borrow(), TableStatus::default());
        // The state machine has its block, and the owner of the ranges learns that they are closed.
        firewall.openings.apply(&firewall, &policy).unwrap();
        let closed = TableStatus {
            is_there: true,
            is_behind: true,
            is_taken: false,
        };
        assert_eq!(*status.borrow(), closed);
        assert!(firewall.openings.set(local()).is_err());
        assert!(firewall.openings.try_again().is_err());
        assert_eq!(*status.borrow(), closed);

        firewall.openings.lock().kernel.send = |_, _| Ok(PORT);
        firewall.openings.try_again().unwrap();
        assert_eq!(*status.borrow(), IN_PLACE);
        firewall.reset_policy().unwrap();
        assert_eq!(*status.borrow(), TableStatus::default());
    }

    #[test]
    fn a_refused_block_is_known_and_tried_again() {
        let [policy, other] = policies();
        let mut firewall = with_kernel(|_, _| Err(refusal()));
        firewall.openings.lock().kernel.table = || Err(Error::NetfilterTableNotSetError);
        let status = firewall.openings.status();
        for openings in [Openings::default(), local()] {
            firewall.openings.set(openings).ok();
            assert!(firewall.openings.apply(&firewall, &policy).is_err());
            let refused = TableStatus {
                is_there: false,
                is_behind: true,
                is_taken: false,
            };
            assert_eq!(*status.borrow(), refused);
            assert!(firewall.openings.try_again().is_err());
            assert_eq!(*status.borrow(), refused);
        }
        firewall.openings.lock().kernel.table = || Ok(OURS);
        firewall.openings.lock().kernel.send = |_, _| Ok(PORT);
        firewall.openings.try_again().unwrap();
        assert_eq!(*status.borrow(), IN_PLACE);

        // The table from before stays, also when it should go.
        firewall.openings.lock().kernel.send = |_, _| Err(refusal());
        let behind = TableStatus {
            is_there: true,
            is_behind: true,
            is_taken: false,
        };
        assert!(firewall.openings.apply(&firewall, &other).is_err());
        assert_eq!(*status.borrow(), behind);
        assert!(firewall.reset_policy().is_err());
        assert_eq!(*status.borrow(), behind);
        // Nobody may believe that the openings in it are gone.
        assert!(firewall.openings.set(Openings::default()).is_err());
        assert_eq!(*status.borrow(), behind);
        firewall.openings.lock().kernel.send = |_, _| Ok(PORT);
        firewall.openings.try_again().unwrap();
        assert_eq!(*status.borrow(), TableStatus::default());
    }

    #[test]
    fn a_table_that_is_not_there_is_no_block() {
        let [policy, _] = policies();
        let firewall = with_kernel(|_, _| Ok(PORT));
        firewall.openings.lock().kernel.table = || Err(Error::NetfilterTableNotSetError);
        assert!(firewall.openings.apply(&firewall, &policy).is_err());
        let status = *firewall.openings.status().borrow();
        assert!(!status.is_there && status.is_behind);

        // Another program has replaced it, and lets nobody change it.
        let of_another = || Ok(TableInKernel { number: 2, ..OURS });
        let none = || Err(Error::NetfilterTableNotSetError);
        for (table, is_taken) in [(of_another as fn() -> _, true), (none, false)] {
            let mut firewall = with_kernel(|_, _| Ok(PORT));
            firewall.openings.apply(&firewall, &policy).unwrap();
            assert_eq!(*firewall.openings.status().borrow(), IN_PLACE);
            firewall.openings.lock().kernel = Kernel {
                life: |_| Life::Owned,
                send: |_, _| Err(refusal()),
                table,
            };
            assert!(firewall.openings.apply(&firewall, &policy).is_err());
            assert!(!firewall.openings.status().borrow().is_there);
            let status = *firewall.openings.status().borrow();
            assert!(!status.is_there && status.is_behind);
            assert_eq!(status.is_taken, is_taken);
            // What belongs to another program is not this one's to remove.
            assert_eq!(firewall.reset_policy().is_ok(), is_taken);
            assert_eq!(firewall.openings.status().borrow().is_behind, !is_taken);
        }
    }

    #[test]
    fn a_table_that_somebody_else_has_changed_is_written_again() {
        let [policy, _] = policies();
        let (own, other) = (|| Ok(vec![PORT]), || Ok(vec![PORT, 8]));
        let missed = || Err(std::io::Error::from_raw_os_error(libc::ENOBUFS));
        let mut firewall = with_kernel(|_, _| Ok(PORT));
        let table = firewall.openings.clone();
        let status = table.status();
        for ports in [own(), other(), missed()] {
            assert!(!table.is_foreign(&ports), "there should be no table");
        }
        firewall.openings.apply(&firewall, &policy).unwrap();
        for ports in [own(), other(), missed()] {
            assert!(!table.is_foreign(&ports), "nobody else can change it");
        }
        table.lock().kernel.table = || {
            Ok(TableInKernel {
                has_owner: false,
                ..OURS
            })
        };
        assert!(!table.is_foreign(&own()));
        assert!(table.is_foreign(&other()) && table.is_foreign(&missed()));
        table.put_back().unwrap();
        assert_eq!(*status.borrow(), IN_PLACE);

        // It has the same number, but nobody knows what is in it.
        table.lock().kernel.send = |_, _| Err(refusal());
        table.put_back().unwrap_err();
        assert!(!status.borrow().is_there && status.borrow().is_behind);
        table.lock().kernel.send = |_, _| Ok(PORT);
        table.try_again().unwrap();
        assert_eq!(*status.borrow(), IN_PLACE);

        firewall.reset_policy().unwrap();
        assert!(!table.is_foreign(&other()));
        table.put_back().unwrap();
        assert_eq!(*status.borrow(), TableStatus::default());
    }
}
