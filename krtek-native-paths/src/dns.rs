//! What the DNS forwarder does with each name. How its queries leave the machine is up to the
//! system.

use crate::{InterfaceIndex, LocalPath};
use hickory_net::runtime::RuntimeProvider;
use hickory_proto::op::{DnsResponse, Message, ResponseCode};
use krtek_dns::{
    attempts::{HomeDeadline, SYSTEM_DEADLINE, ordered_exchange, retryable},
    response::{failure, fit},
    transport::{ExchangeError, Protocol, decode_message, exchange, exchange_wire},
};
use krtek_private_paths::{TcpVerdict, UdpVerdict, tcp_verdict, udp_verdict};
use mullvad_types::settings::local_network_access::split_dns::SuffixMatcher;
use std::{
    fmt,
    future::pending,
    io,
    net::{IpAddr, SocketAddr},
    sync::Arc,
};
use tokio::{
    sync::watch,
    time::{Instant, timeout, timeout_at},
};

pub(crate) const DNS_PORT: u16 = 53;

/// Whom the forwarder asks, complete each time. The default is nobody.
#[derive(Clone, Debug, Default)]
pub struct DnsPlan {
    /// The names that go over a private path or fail.
    pub listed: Arc<SuffixMatcher>,
    pub listed_by: Listed,
    /// For all other names, in this order. None: they fail.
    pub other_servers: Vec<Upstream>,
    /// The system chooses a server for each other name by itself. A question that was redirected on its
    /// way there goes on to that one, and `other_servers` only get those that were sent to Krtek.
    pub system_chooses: bool,
    /// The servers of networks, VPNs and this machine, each with its way.
    pub known_servers: Vec<Upstream>,
    /// The ways are still being opened or closed, or a network has just changed and its servers are
    /// not known yet. What fails meanwhile is asked again when that is over: systemd-resolved would
    /// remember a failure for some seconds, and other programs tell it to the user.
    pub is_changing: bool,
}

/// Who answers listed names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Listed {
    /// These servers, in this order, and nobody else. Without any, the names fail.
    Only(Vec<Upstream>),
    /// Whoever answers all other names.
    LikeOthers,
}

impl Listed {
    /// Those that are asked for nothing else.
    pub fn servers(&self) -> &[Upstream] {
        match self {
            Self::Only(servers) => servers,
            Self::LikeOthers => &[],
        }
    }
}

impl Default for Listed {
    fn default() -> Self {
        Self::Only(vec![])
    }
}

/// Where an app has sent its question.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SentTo {
    Forwarder,
    /// It was redirected.
    Server(SocketAddr),
    /// It was redirected, and nobody knows from where.
    Unknown,
}

/// Whose question the firewall sees.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asker {
    /// The one that alone may ask while split DNS is on.
    Forwarder,
    /// Any program.
    App,
}

/// A DNS server, and the only way on which it may be asked.
#[derive(Clone, PartialEq, Eq)]
pub struct Upstream {
    pub server: IpAddr,
    pub way: Way,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Way {
    /// The way of any app without Krtek. This network or VPN hands out the server. Also when the
    /// server's address is in a private range, since it is the network's own.
    Network(InterfaceIndex),
    /// This network, for as long as a Local rule is permitted on it.
    Local(InterfaceIndex),
    /// The WireGuard tunnel, for listed names. Only the server that the `SystemPlan` has for them
    /// is asked there, wherever its address is.
    WireGuard(String),
    /// The network that is home, for listed names. Only a server that the `SystemPlan` has for them is
    /// asked there, wherever its address is.
    Home(LocalPath),
    /// This tunnel, Mullvad's or the WireGuard one. By name, since it may come later.
    Tunnel(String),
}

impl Upstream {
    /// An address that is only valid on one link needs the number of that link.
    pub(crate) fn endpoint(&self) -> SocketAddr {
        let mut endpoint = SocketAddr::new(self.server, DNS_PORT);
        if let SocketAddr::V6(address) = &mut endpoint
            && address.ip().is_unicast_link_local()
            && let Some(interface) = self.way.network()
        {
            address.set_scope_id(interface.0);
        }
        endpoint
    }
}

impl Way {
    /// The one that the server belongs to. `None` for tunnels.
    fn network(&self) -> Option<InterfaceIndex> {
        match self {
            Self::Network(interface) | Self::Local(interface) => Some(*interface),
            Self::Home(local) => Some(local.connection.interface),
            Self::WireGuard(_) | Self::Tunnel(_) => None,
        }
    }
}

/// Addresses stay out of logs.
impl fmt::Debug for Upstream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Upstream")
            .field("way", &self.way)
            .finish_non_exhaustive()
    }
}

/// What a plan says about one message.
#[derive(Clone, PartialEq, Eq)]
enum Decision {
    /// It is no question, so there is no answer.
    Ignore,
    Refuse(ResponseCode),
    Listed(Vec<Upstream>),
    /// Each with its port.
    Other(Vec<(Upstream, u16)>),
}

impl DnsPlan {
    /// For a name that is not listed.
    fn servers_for(&self, sent_to: SentTo) -> Vec<(Upstream, u16)> {
        match sent_to {
            SentTo::Server(server) if self.system_chooses => {
                vec![(self.way_to(server.ip()), server.port())]
            }
            SentTo::Unknown if self.system_chooses => vec![],
            _ => {
                let servers = self.other_servers.iter().cloned();
                servers.map(|server| (server, DNS_PORT)).collect()
            }
        }
    }

    /// The way of any app, for a server that somebody hands out or that was typed in.
    pub fn way_to(&self, server: IpAddr) -> Upstream {
        let mut known = self.known_servers.iter();
        if let Some(known) = known.find(|known| known.server == server) {
            return known.clone();
        }
        let way = match server.is_loopback() {
            true => Way::Tunnel("lo".to_owned()),
            // It has just come, or a user has typed it. The number only matters for an address that is
            // valid on one link, and such a server is known.
            false => Way::Network(InterfaceIndex::default()),
        };
        Upstream { server, way }
    }

    fn decide(&self, request: &Message, protocol: Protocol, sent_to: SentTo) -> Decision {
        let other = || Decision::Other(self.servers_for(sent_to));
        let listed = || match &self.listed_by {
            Listed::Only(servers) => Decision::Listed(servers.clone()),
            Listed::LikeOthers => other(),
        };
        match protocol {
            Protocol::Udp => match udp_verdict(&self.listed, request) {
                UdpVerdict::Drop => Decision::Ignore,
                UdpVerdict::Refuse(code) => Decision::Refuse(code),
                UdpVerdict::Listed => listed(),
                UdpVerdict::Pass => other(),
            },
            Protocol::Tcp => match tcp_verdict(&self.listed, request) {
                TcpVerdict::Close => Decision::Ignore,
                TcpVerdict::Refuse(code) => Decision::Refuse(code),
                TcpVerdict::Listed => listed(),
                TcpVerdict::Unlisted => other(),
            },
        }
    }
}

/// The answer to a message that arrived over `protocol`. `None`: there is none, and over TCP the
/// connection ends.
///
/// `connect` gives what sends to a server on its way, and the server's address. When the plan
/// changes and another server is responsible for the name, the question is asked again there, and
/// what the first one says no longer counts. It is also asked again when a change is over in which
/// it or its answer may have been lost. All that ends when nobody waits for the answer any more: each
/// question takes up a place, and changes can follow each other for ever.
pub(crate) async fn answer<P: RuntimeProvider>(
    mut plan: watch::Receiver<DnsPlan>,
    protocol: Protocol,
    bytes: &[u8],
    sent_to: SentTo,
    connect: impl Fn(&Upstream) -> (P, SocketAddr),
) -> Option<Vec<u8>> {
    let request = decode_message(bytes).ok()?;
    let deadline = HomeDeadline::new();
    let others_deadline = Instant::now() + SYSTEM_DEADLINE;
    // The first time, each server has that long.
    let mut until = None;
    loop {
        let decide = |plan: &DnsPlan| plan.decide(&request, protocol, sent_to);
        let (decision, mut is_changing) = {
            let plan = plan.borrow_and_update();
            (decide(&plan), plan.is_changing)
        };
        let ask = async {
            match &decision {
                Decision::Ignore => None,
                Decision::Refuse(code) => Some(failure(&request, *code)),
                Decision::Listed(servers) => {
                    let asked = servers.iter().map(&connect).collect();
                    let answer = ask_listed_in_order(&request, protocol, asked, &deadline);
                    Some(deadline.run(answer).await)
                }
                Decision::Other(servers) => {
                    let mut asked = vec![];
                    for (server, port) in servers {
                        let (sockets, mut address) = connect(server);
                        if *port != DNS_PORT {
                            address.set_port(*port);
                        }
                        asked.push((sockets, address));
                    }
                    let answer = ask_in_order(&request, protocol, bytes, asked.into_iter());
                    Some(answer_until(until, answer).await)
                }
            }
        };
        let answer = tokio::select! {
            biased;
            () = replaced(&mut plan, &decision, &mut is_changing, decide) => {
                until = Some(others_deadline);
                continue;
            }
            answer = ask => answer?,
        };
        if let Ok(answer) = answer {
            return Some(answer);
        }
        let give_up = match &decision {
            Decision::Listed(_) => deadline.instant(),
            _ => others_deadline,
        };
        let changed = next_plan(&mut plan, is_changing);
        if timeout_at(give_up, changed).await != Ok(true) {
            return no_answer(&request).ok();
        }
        until = Some(others_deadline);
    }
}

async fn answer_until(
    deadline: Option<Instant>,
    answer: impl Future<Output = Result<Vec<u8>, ExchangeError>>,
) -> Result<Vec<u8>, ExchangeError> {
    match deadline {
        Some(deadline) => timeout_at(deadline, answer)
            .await
            .unwrap_or(Err(ExchangeError::Closed)),
        None => answer.await,
    }
}

/// Ends when the plan says something else about this message, or when a change is over.
async fn replaced(
    plan: &mut watch::Receiver<DnsPlan>,
    decision: &Decision,
    is_changing: &mut bool,
    decide: impl Fn(&DnsPlan) -> Decision,
) {
    while plan.changed().await.is_ok() {
        let plan = plan.borrow_and_update();
        let was_changing = std::mem::replace(is_changing, plan.is_changing);
        if decide(&plan) != *decision || (was_changing && !plan.is_changing) {
            return;
        }
    }
    // The forwarder is ending, and this with it.
    pending().await
}

/// Whether there is another plan than the one with which a question has failed. While something is
/// changing this waits for it.
async fn next_plan(plan: &mut watch::Receiver<DnsPlan>, is_changing: bool) -> bool {
    match is_changing {
        true => plan.changed().await.is_ok(),
        false => plan.has_changed().unwrap_or(false),
    }
}

fn no_answer(request: &Message) -> Result<Vec<u8>, ExchangeError> {
    failure(request, ResponseCode::ServFail)
}

/// As on Android: an answer that is too long for UDP is fetched over TCP on the same way.
pub(crate) async fn exchange_whole<P: RuntimeProvider>(
    sockets: P,
    server: SocketAddr,
    request: Message,
) -> Result<DnsResponse, ExchangeError> {
    let reply = exchange(sockets.clone(), server, Protocol::Udp, request.clone()).await?;
    if !reply.metadata.truncation {
        return Ok(reply);
    }
    let reply = exchange(sockets, server, Protocol::Tcp, request).await?;
    if reply.metadata.truncation {
        return Err(ExchangeError::Malformed);
    }
    Ok(reply)
}

/// The kernel remembers the question of an app that was redirected here, with its port. If the forwarder
/// gets the same port for the same server, the firewall takes its question for the one of the app and
/// refuses it. Each new socket has another port.
async fn from_a_free_port<T, F>(ask: impl Fn() -> F) -> Result<T, ExchangeError>
where
    F: Future<Output = Result<T, ExchangeError>>,
{
    const PORTS: usize = 4;
    for _ in 1..PORTS {
        match ask().await {
            Err(error) if is_refused_here(&error) => (),
            result => return result,
        }
    }
    ask().await
}

/// By this machine, before anything was sent.
fn is_refused_here(error: &ExchangeError) -> bool {
    let error = match error {
        ExchangeError::Io(error) => error,
        ExchangeError::Transport(hickory_net::NetError::Io(error)) => error,
        _ => return false,
    };
    error.kind() == io::ErrorKind::PermissionDenied
}

async fn ask_listed<P: RuntimeProvider>(
    request: &Message,
    protocol: Protocol,
    (sockets, server): (P, SocketAddr),
) -> Result<Vec<u8>, ExchangeError> {
    match protocol {
        Protocol::Tcp => {
            let reply = exchange(sockets, server, protocol, request.clone()).await?;
            Ok(reply.as_buffer().to_vec())
        }
        Protocol::Udp => {
            let ask = || exchange_whole(sockets.clone(), server, request.clone());
            let reply = from_a_free_port(ask).await?;
            fit(reply, request.max_payload())
        }
    }
}

/// The next server is asked only when one can't be reached or is silent. What one says counts, also
/// that there is no such name.
async fn ask_listed_in_order<P: RuntimeProvider>(
    request: &Message,
    protocol: Protocol,
    servers: Vec<(P, SocketAddr)>,
    deadline: &HomeDeadline,
) -> Result<Vec<u8>, ExchangeError> {
    let count = servers.len();
    for (index, server) in servers.into_iter().enumerate() {
        let asked = ask_listed(request, protocol, server);
        match timeout(deadline.share(count - index), asked).await {
            Ok(Err(error)) if retryable(&error) => (),
            Ok(result) => return result,
            Err(_) => (),
        }
    }
    Err(ExchangeError::Closed)
}

/// Question and answer are passed on as they are. The next server is asked only when one can't be
/// reached.
async fn ask_in_order<P: RuntimeProvider>(
    request: &Message,
    protocol: Protocol,
    bytes: &[u8],
    servers: impl Iterator<Item = (P, SocketAddr)>,
) -> Result<Vec<u8>, ExchangeError> {
    let ask = async |(sockets, server): (P, SocketAddr)| {
        let bytes = || bytes.to_vec();
        let ask = || exchange_wire(sockets.clone(), server, protocol, None, bytes(), request);
        from_a_free_port(ask).await
    };
    let reply = ordered_exchange(servers, || true, ask).await?;
    let reply = reply.ok_or(ExchangeError::Closed)?;
    Ok(reply.as_buffer().to_vec())
}

#[cfg(test)]
mod tests;
