//! What the DNS forwarder does with each name. How its queries leave the machine is up to the
//! system.

use crate::InterfaceIndex;
use futures::{StreamExt, stream::FuturesUnordered};
use hickory_net::runtime::RuntimeProvider;
use hickory_proto::{
    op::{DnsResponse, Message, ResponseCode},
    rr::Name,
};
use krtek_dns::{
    attempts::{HomeDeadline, ordered_exchange},
    response::{failure, fit},
    transport::{ExchangeError, Protocol, decode_message, exchange, exchange_wire},
};
use krtek_private_paths::{TcpVerdict, UdpVerdict, tcp_verdict, udp_verdict};
use mullvad_types::settings::local_network_access::split_dns::SuffixMatcher;
use std::{
    fmt,
    future::pending,
    net::{IpAddr, SocketAddr},
    sync::Arc,
};
use tokio::sync::watch;

pub(crate) const DNS_PORT: u16 = 53;

/// The DNS servers of one network or VPN. The next one is asked when the one before can't be reached.
pub type ServersOfLink = Vec<Upstream>;

/// Whom the forwarder asks, complete each time. The default is nobody.
#[derive(Clone, Debug, Default)]
pub struct DnsPlan {
    /// The names that go over a private path or fail.
    pub listed: Arc<SuffixMatcher>,
    /// The one server for them. `None`: they fail.
    pub listed_server: Option<Upstream>,
    /// The servers that some of the other names have, by a name that they are below or equal to.
    /// The closest one counts. Links with the same one are asked at once.
    pub servers_of_names: Vec<(Name, ServersOfLink)>,
    /// For all the rest. All these links are asked at once. None: they fail.
    pub other_servers: Vec<ServersOfLink>,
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
    /// This tunnel, Mullvad's or the WireGuard one. By name, since it may come later.
    Tunnel(String),
}

impl Upstream {
    /// An address that is only valid on one link needs the number of that link.
    pub(crate) fn endpoint(&self) -> SocketAddr {
        let mut endpoint = SocketAddr::new(self.server, DNS_PORT);
        if let SocketAddr::V6(address) = &mut endpoint
            && address.ip().is_unicast_link_local()
            && let Way::Network(interface) | Way::Local(interface) = &self.way
        {
            address.set_scope_id(interface.0);
        }
        endpoint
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
    Listed(Option<Upstream>),
    Other(Vec<ServersOfLink>),
}

impl DnsPlan {
    /// Whom to ask for a name that is not listed. See [`first_positive`] for several links.
    pub fn servers_for(&self, name: &Name) -> Vec<ServersOfLink> {
        let fitting = self.servers_of_names.iter();
        let fitting: Vec<_> = fitting.filter(|(above, _)| above.zone_of(name)).collect();
        // All of them are above the same name, so those of the same length are the same.
        let Some(closest) = fitting.iter().map(|(above, _)| above.num_labels()).max() else {
            return self.other_servers.clone();
        };
        let closest = fitting
            .into_iter()
            .filter(|(above, _)| above.num_labels() == closest);
        closest.map(|(_, servers)| servers.clone()).collect()
    }

    /// Every server that may be asked for names that are not listed.
    pub fn servers_for_unlisted(&self) -> impl Iterator<Item = &Upstream> {
        let of_names = self.servers_of_names.iter();
        let of_names = of_names.flat_map(|(_, servers)| servers);
        self.other_servers.iter().flatten().chain(of_names)
    }

    fn decide(&self, request: &Message, protocol: Protocol) -> Decision {
        let listed = || Decision::Listed(self.listed_server.clone());
        let other = || {
            let servers = match &request.queries[..] {
                [only] => self.servers_for(only.name()),
                _ => self.other_servers.clone(),
            };
            Decision::Other(servers)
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
/// what the first one says no longer counts.
pub(crate) async fn answer<P: RuntimeProvider>(
    mut plan: watch::Receiver<DnsPlan>,
    protocol: Protocol,
    bytes: &[u8],
    connect: impl Fn(&Upstream) -> (P, SocketAddr),
) -> Option<Vec<u8>> {
    let request = decode_message(bytes).ok()?;
    let deadline = HomeDeadline::new();
    loop {
        let decision = plan.borrow_and_update().decide(&request, protocol);
        let ask = async {
            match &decision {
                Decision::Ignore => None,
                Decision::Refuse(code) => Some(failure(&request, *code)),
                Decision::Listed(server) => {
                    let server = server.as_ref().ok_or(ExchangeError::Closed);
                    let answer = async { ask_listed(&request, protocol, connect(server?)).await };
                    Some(deadline.run(answer).await.or_else(|_| no_answer(&request)))
                }
                Decision::Other(links) => {
                    let links = links.iter().map(|servers| {
                        let servers = servers.iter().map(&connect);
                        ask_in_order(&request, protocol, bytes, servers)
                    });
                    let reply = first_positive(links, is_positive).await;
                    let reply = reply.and_then(Result::ok);
                    let answer = reply.map(|reply| Ok(reply.as_buffer().to_vec()));
                    Some(answer.unwrap_or_else(|| no_answer(&request)))
                }
            }
        };
        tokio::select! {
            biased;
            () = replaced(&mut plan, &decision, &request, protocol) => (),
            answer = ask => return answer?.ok(),
        }
    }
}

/// Ends when the plan says something else about this message.
async fn replaced(
    plan: &mut watch::Receiver<DnsPlan>,
    decision: &Decision,
    request: &Message,
    protocol: Protocol,
) {
    while plan.changed().await.is_ok() {
        if plan.borrow_and_update().decide(request, protocol) != *decision {
            return;
        }
    }
    // The forwarder is ending, and this with it.
    pending().await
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
            let reply = exchange_whole(sockets, server, request.clone()).await?;
            fit(reply, request.max_payload())
        }
    }
}

/// Question and answer are passed on as they are. The next server is asked only when one can't be
/// reached.
async fn ask_in_order<P: RuntimeProvider>(
    request: &Message,
    protocol: Protocol,
    bytes: &[u8],
    servers: impl Iterator<Item = (P, SocketAddr)>,
) -> Result<DnsResponse, ExchangeError> {
    let ask =
        |(sockets, server)| exchange_wire(sockets, server, protocol, None, bytes.to_vec(), request);
    let reply = ordered_exchange(servers, || true, ask).await?;
    reply.ok_or(ExchangeError::Closed)
}

/// Asks links that have the same claim to a name at once, like `dns_query_ready` in
/// systemd-resolved: the first positive answer counts. Any other result only counts when all links
/// have one, and then it is that of the first link. `None` without any link.
pub async fn first_positive<T>(
    links: impl IntoIterator<Item = impl Future<Output = T>>,
    is_positive: impl Fn(&T) -> bool,
) -> Option<T> {
    let links = links.into_iter().enumerate();
    let mut asked: FuturesUnordered<_> = links
        .map(|(number, link)| async move { (number, link.await) })
        .collect();
    let mut of_first = None;
    while let Some((number, result)) = asked.next().await {
        if is_positive(&result) {
            return Some(result);
        }
        if number == 0 {
            of_first = Some(result);
        }
    }
    of_first
}

/// Also when the name is there without a record of the kind that was asked for.
pub fn is_positive<E>(reply: &Result<DnsResponse, E>) -> bool {
    let code = reply.as_ref().map(|reply| reply.metadata.response_code);
    matches!(code, Ok(ResponseCode::NoError))
}

#[cfg(test)]
mod tests;
