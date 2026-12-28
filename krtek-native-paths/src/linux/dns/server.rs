//! The sockets that apps ask.

use super::{origin, upstream::Sockets};
use crate::dns::{Asker, DnsPlan, SentTo, Upstream, answer};
use futures::StreamExt;
use hickory_net::{runtime::iocompat::AsyncIoTokioAsStd, tcp, xfer::DnsStreamHandle};
use hickory_proto::op::SerialMessage;
use krtek_dns::transport::{MAX_MESSAGE_BYTES, Protocol};
use socket2::{Domain, Socket, Type};
use std::{io, net::SocketAddr, sync::Arc, time::Duration};
use tokio::{
    net::{TcpListener, TcpStream, UdpSocket},
    sync::{Semaphore, watch},
    task::JoinSet,
    time::{sleep, timeout},
};

/// Questions over UDP that wait for an answer at the same time. More wait in the kernel.
const MAX_QUESTIONS: usize = 256;
/// Open connections. Each one waits for one answer at a time.
const MAX_CONNECTIONS: usize = 64;
/// Connections that nobody has accepted yet.
const BACKLOG: i32 = 1024;
/// How long a connection may stay open without a question.
const IDLE: Duration = Duration::from_secs(30);
/// After an error that has nothing to do with one client, such as too many open files.
const PAUSE: Duration = Duration::from_millis(100);
/// How often to try an address that is still taken.
const BIND_ATTEMPTS: u32 = 50;
const BIND_PAUSE: Duration = Duration::from_millis(20);

/// Whose questions arrive at an address.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Serves {
    /// Those that were sent to it.
    Everybody,
    /// Those that the firewall has sent there.
    Redirected,
}

impl Serves {
    /// `here`: where it has arrived.
    fn sent_to(self, here: SocketAddr, origin: impl FnOnce() -> io::Result<SocketAddr>) -> SentTo {
        if self == Serves::Everybody {
            return SentTo::Forwarder;
        }
        match origin() {
            // Somebody has asked there directly.
            Ok(origin) if origin == here => SentTo::Forwarder,
            Ok(origin) => SentTo::Server(origin.ip()),
            Err(error) => {
                log::debug!("It is not known to whom a DNS question was sent: {error}");
                SentTo::Unknown
            }
        }
    }
}

/// Stops when it is dropped.
pub struct Server(#[expect(dead_code, reason = "owns the tasks")] JoinSet<()>);

impl Server {
    /// Returns once every address answers. The system may get the addresses after that.
    pub async fn start(
        addresses: &[SocketAddr],
        serves: Serves,
        plan: &watch::Sender<DnsPlan>,
    ) -> io::Result<Self> {
        let mut tasks = JoinSet::new();
        let questions = Arc::new(Semaphore::new(MAX_QUESTIONS));
        let connections = Arc::new(Semaphore::new(MAX_CONNECTIONS));
        for address in addresses.iter().copied() {
            let udp = bind(|| bind_udp(address)).await?;
            let tcp = bind(|| bind_tcp(address)).await?;
            let sent_to =
                move |client| serves.sent_to(address, || origin::of_datagram(client, address));
            tasks.spawn(serve_udp(udp, plan.subscribe(), questions.clone(), sent_to));
            let sent_to =
                move |stream: &TcpStream| serves.sent_to(address, || origin::of_connection(stream));
            tasks.spawn(serve_tcp(
                tcp,
                plan.subscribe(),
                connections.clone(),
                sent_to,
            ));
        }
        Ok(Server(tasks))
    }
}

fn bind_udp(address: SocketAddr) -> io::Result<UdpSocket> {
    UdpSocket::from_std(bound(address, Type::DGRAM)?.into())
}

fn bind_tcp(address: SocketAddr) -> io::Result<TcpListener> {
    let socket = bound(address, Type::STREAM)?;
    socket.listen(BACKLOG)?;
    TcpListener::from_std(socket.into())
}

/// Also to an address that the system does not have yet.
fn bound(address: SocketAddr, kind: Type) -> io::Result<Socket> {
    let socket = Socket::new(Domain::for_address(address), kind.nonblocking(), None)?;
    match address {
        SocketAddr::V4(_) => socket.set_freebind_v4(true)?,
        SocketAddr::V6(_) => socket.set_freebind_v6(true)?,
    }
    if kind == Type::STREAM {
        // Or connections that have just ended would keep the address.
        socket.set_reuse_address(true)?;
    }
    socket.bind(&address.into())?;
    Ok(socket)
}

/// An address of a forwarder that was dropped can be used a moment after that.
async fn bind<T>(bind: impl Fn() -> io::Result<T>) -> io::Result<T> {
    let mut attempts = 1;
    loop {
        match bind() {
            Err(error) if may_pass(&error) && attempts < BIND_ATTEMPTS => {
                attempts += 1;
                sleep(BIND_PAUSE).await;
            }
            result => return result,
        }
    }
}

fn may_pass(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::AddrInUse
}

fn connect(upstream: &Upstream) -> (Sockets, SocketAddr) {
    connect_as(Asker::Forwarder, upstream)
}

pub fn connect_as(asker: Asker, upstream: &Upstream) -> (Sockets, SocketAddr) {
    let way = upstream.way.clone();
    (Sockets { way, asker }, upstream.endpoint())
}

async fn serve_udp(
    socket: UdpSocket,
    plan: watch::Receiver<DnsPlan>,
    limit: Arc<Semaphore>,
    sent_to: impl Fn(SocketAddr) -> SentTo,
) {
    let socket = Arc::new(socket);
    // The answers end together with this.
    let mut answers = JoinSet::new();
    let mut buffer = vec![0; MAX_MESSAGE_BYTES];
    while let Ok(place) = limit.clone().acquire_owned().await {
        while answers.try_join_next().is_some() {}
        let (length, client) = match socket.recv_from(&mut buffer).await {
            Ok(received) => received,
            Err(error) => {
                log::debug!("Failed to receive a DNS question: {error}");
                sleep(PAUSE).await;
                continue;
            }
        };
        let question = buffer[..length].to_vec();
        let sent_to = sent_to(client);
        let (socket, plan) = (socket.clone(), plan.clone());
        answers.spawn(async move {
            let _place = place;
            if let Some(answer) = answer(plan, Protocol::Udp, &question, sent_to, connect).await {
                // The client may be gone, or may not take an answer of this size. It asks again.
                let _ = socket.send_to(&answer, client).await;
            }
        });
    }
}

async fn serve_tcp(
    server: TcpListener,
    plan: watch::Receiver<DnsPlan>,
    limit: Arc<Semaphore>,
    sent_to: impl Fn(&TcpStream) -> SentTo,
) {
    let mut connections = JoinSet::new();
    while let Ok(place) = limit.clone().acquire_owned().await {
        while connections.try_join_next().is_some() {}
        match server.accept().await {
            Ok((stream, client)) => {
                let plan = plan.clone();
                let sent_to = sent_to(&stream);
                connections.spawn(async move {
                    let _place = place;
                    serve_connection(stream, client, sent_to, plan).await;
                });
            }
            Err(error) => {
                log::debug!("Failed to accept a DNS connection: {error}");
                sleep(PAUSE).await;
            }
        }
    }
}

/// One question after the other, each with a decision of its own.
async fn serve_connection(
    stream: TcpStream,
    client: SocketAddr,
    sent_to: SentTo,
    plan: watch::Receiver<DnsPlan>,
) {
    let (mut questions, mut answers) =
        tcp::TcpStream::from_stream(AsyncIoTokioAsStd(stream), client);
    // Waiting for the next question also sends the previous answer.
    while let Ok(Some(Ok(question))) = timeout(IDLE, questions.next()).await {
        let bytes = question.bytes();
        let answer = answer(plan.clone(), Protocol::Tcp, bytes, sent_to, connect).await;
        let Some(answer) = answer else {
            return;
        };
        if answers.send(SerialMessage::new(answer, client)).is_err() {
            return;
        }
    }
}
