//! Per-message TCP DNS service. The capture reactor polls all sessions; there
//! is no listener, extra packet reader or independent route classifier.
use super::{
    dot,
    home_path::{HomeDeadline, HomeDnsPath, HomeDnsQuery},
    managed::{DotAttempt, ManagedResolvers, SYSTEM_DEADLINE},
    response::failure,
    tcp_egress::{MullvadDns, OwnedTcp, Registry, Upstream},
    tcp_io::CodecIo,
    transport::{ExchangeError, Protocol, decode_message},
};
use crate::local_delivery::{DeliveryAuthority, home_dns::DnsInput};
use futures::StreamExt;
use hickory_net::{tcp::TcpStream, xfer::DnsStreamHandle};
use hickory_proto::op::{Message, MessageType, ResponseCode, SerialMessage};
use krtek_private_paths::{TcpVerdict, tcp_verdict};
use std::{
    collections::{HashMap, LinkedList},
    future::Future,
    io,
    net::{IpAddr, SocketAddr},
    pin::Pin,
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicBool, Ordering},
    },
    task::{Context, Poll},
    time::Duration,
};
use talpid_lan_forwarder::{
    Disposition, Flow, Forwarder, LocalAuthority, ReceiveScope, Refused,
    tcp_service::{ServiceStream, TcpChannel, TcpService},
};
use talpid_types::relay_flow::{
    RelayBufferAllocator, RelayBufferReservation, RelayCapture, RelaySink,
};
use tokio::time::{Instant, Sleep};

const DEADLINE: Duration = Duration::from_secs(5);
type Work = Pin<Box<dyn Future<Output = Result<(), ExchangeError>> + Send>>;

enum Guard {
    Home(Arc<dyn HomeDnsQuery>),
    Ordinary(Arc<OwnedTcp>),
    System(Arc<super::system::SystemQuery>),
    ManagedSystem(Arc<super::system::ManagedSystem>),
    ManagedMullvad(Arc<MullvadDns>),
}
impl Guard {
    fn current(&self) -> bool {
        match self {
            Self::Home(home) => home.current(),
            Self::Ordinary(socket) => socket.current(),
            Self::System(query) => query.current(),
            Self::ManagedSystem(query) => query.current(),
            Self::ManagedMullvad(query) => query.current(),
        }
    }

    fn output_fence(
        &self,
    ) -> Option<(&talpid_types::relay_flow::RelaySocketContext, &ReceiveScope)> {
        match self {
            Self::Home(lease) => lease.output_fence(),
            Self::ManagedMullvad(lease) => Some(lease.output_fence()),
            _ => None,
        }
    }
}
struct Reply {
    end: u64,
    guard: Option<Guard>,
    _charge: Arc<dyn RelayBufferReservation>,
}
struct Replies {
    end: u64,
    pending: LinkedList<Reply>,
}
struct Session {
    live: AtomicBool,
    flow: Flow,
    input: DnsInput,
    capture: RelayCapture,
    sink: RelaySink,
    system: Option<Arc<super::system::SystemIo>>,
    partial: bool,
    managed: Option<Arc<ManagedResolvers>>,
    dot_guard: Option<Guard>,
    deadline: Mutex<Option<Instant>>,
    replies: Mutex<Replies>,
    _storage: Arc<dyn RelayBufferReservation>,
}
impl Session {
    async fn run_until<T>(&self, at: Instant, work: impl Future<Output = T>) -> Option<T> {
        *self.deadline.lock().unwrap() = Some(at);
        let mut work = std::pin::pin!(work);
        let result = std::future::poll_fn(|cx| {
            if Instant::now() >= at {
                Poll::Ready(None)
            } else {
                match work.as_mut().poll(cx) {
                    Poll::Ready(result) => Poll::Ready((Instant::now() < at).then_some(result)),
                    Poll::Pending => Poll::Pending,
                }
            }
        })
        .await;
        self.deadline.lock().unwrap().take();
        result
    }

    fn write_output(
        &self,
        sink: &RelaySink,
        write: impl FnOnce() -> io::Result<usize>,
    ) -> io::Result<Option<usize>> {
        if !self.sink.same_sink(sink) || !self.current() {
            return Ok(None);
        }
        let replies = self.replies.lock().unwrap();
        let fence = self
            .dot_guard
            .as_ref()
            .and_then(Guard::output_fence)
            .or_else(|| {
                replies
                    .pending
                    .iter()
                    .filter_map(|reply| reply.guard.as_ref())
                    .find_map(Guard::output_fence)
            });
        // Outstanding tunnel frames in a session can only belong to one live
        // attempt: installing a successor irrevocably retires the predecessor.
        // Hold the original lease and the committed input fence until syscall
        // return, including the retry after WouldBlock.
        let result = if let Some((context, scope)) = fence {
            if !sink.same_sink(context.sink()) {
                return Ok(None);
            }
            context
                .with_current(|| scope.with_current(write))
                .ok()
                .flatten()
        } else {
            self.capture
                .with_sink(sink, || self.input.scope().with_current(write))
                .ok()
                .flatten()
        };
        if result.is_none() {
            self.live.store(false, Ordering::Release);
        }
        result.transpose()
    }

    fn current(&self) -> bool {
        let current = self.live.load(Ordering::Acquire)
            && self
                .system
                .as_ref()
                .is_none_or(|system| system.is_partial() == self.partial)
            && self.input.scope().current()
            && self.managed.as_ref().is_none_or(|state| state.current())
            && self.dot_guard.as_ref().is_none_or(Guard::current)
            && self.capture.current()
            && self
                .capture
                .sink()
                .is_some_and(|sink| sink.same_sink(&self.sink))
            && self
                .replies
                .lock()
                .unwrap()
                .pending
                .iter()
                .all(|reply| reply.guard.as_ref().is_none_or(Guard::current));
        if !current {
            self.live.store(false, Ordering::Release);
        }
        current
    }
    fn retain(
        &self,
        len: usize,
        guard: Option<Guard>,
        buffers: &dyn RelayBufferAllocator,
    ) -> Result<(), ExchangeError> {
        if !self.current() {
            return Err(ExchangeError::Closed);
        }
        let charge = buffers
            .try_reserve(size_of::<Reply>() + 512)
            .map_err(|_| io::Error::from(io::ErrorKind::OutOfMemory))?;
        let mut replies = self.replies.lock().unwrap();
        replies.end = replies
            .end
            .checked_add(u64::try_from(len + 2).map_err(|_| ExchangeError::Closed)?)
            .ok_or(ExchangeError::Closed)?;
        let end = replies.end;
        replies.pending.push_back(Reply {
            end,
            guard,
            _charge: charge,
        });
        Ok(())
    }
}

struct Application {
    stream: ServiceStream,
    session: Arc<Session>,
    read: u64,
}
impl Drop for Application {
    fn drop(&mut self) {
        self.session.live.store(false, Ordering::Release);
    }
}
impl TcpChannel for Application {
    fn current(&self) -> bool {
        self.session.current()
    }
    fn queued_output(&mut self, queued: usize) {
        if !self.session.current() {
            return;
        }
        let acked = self.read.saturating_sub(queued as u64);
        let mut replies = self.session.replies.lock().unwrap();
        while replies
            .pending
            .front()
            .is_some_and(|reply| reply.end <= acked)
        {
            replies.pending.pop_front();
        }
    }
    fn try_read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        if !self.current() {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let n = self.stream.try_read(bytes)?;
        self.read = self
            .read
            .checked_add(n as u64)
            .ok_or(io::ErrorKind::OutOfMemory)?;
        Ok(n)
    }
    fn try_write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.stream.try_write(bytes)
    }
    fn shutdown(&mut self) -> io::Result<()> {
        self.stream.shutdown()
    }
    fn abort(&mut self) {
        self.stream.abort();
    }
    fn poll_read_ready(&mut self, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.stream.poll_read_ready(cx)
    }
    fn poll_write_ready(&mut self, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.stream.poll_write_ready(cx)
    }
}

struct Pending {
    session: Arc<Session>,
    work: Work,
    done: bool,
}
struct Owner {
    delivery: Arc<DeliveryAuthority>,
    capture: RelayCapture,
    path: Arc<dyn HomeDnsPath>,
    registry: Arc<Registry>,
    system: Option<Arc<super::system::SystemIo>>,
    buffers: Arc<dyn RelayBufferAllocator>,
    sessions: Mutex<HashMap<Flow, Weak<Session>>>,
    pending: Mutex<LinkedList<Pending>>,
    managed: Mutex<Option<Arc<ManagedResolvers>>>,
}

impl Owner {
    fn input(&self, source: IpAddr, destination: IpAddr) -> Result<DnsInput, Refused> {
        if self
            .managed
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|state| destination == state.alias)
        {
            self.delivery
                .managed_home_dns_input(source, destination, &*self.buffers)
        } else {
            self.delivery.dns_input(source, destination, &*self.buffers)
        }
    }
}

impl LocalAuthority for Owner {
    type Grant = Arc<Session>;
    fn disposition(&self, _: IpAddr) -> Disposition {
        Disposition::Local
    }
    fn receive(
        &self,
        source: IpAddr,
        destination: IpAddr,
        _buffers: &dyn RelayBufferAllocator,
    ) -> Result<ReceiveScope, Refused> {
        self.input(source, destination)
            .map(|input| input.scope().clone())
    }
    fn authorize_received(&self, flow: Flow, scope: &ReceiveScope) -> Result<Self::Grant, Refused> {
        let managed = self
            .managed
            .lock()
            .unwrap()
            .as_ref()
            .filter(|state| flow.destination.ip() == state.alias)
            .cloned();
        let dot = managed.is_some() && flow.destination.port() == 853;
        if flow.transport != talpid_lan_forwarder::Transport::Tcp
            || !(flow.destination.port() == 53 || dot)
            || !scope.current()
        {
            return Err(Refused::Denied);
        }
        let input = self.input(flow.source.ip(), flow.destination.ip())?;
        if input.scope().id() != scope.id() {
            return Err(Refused::Stale);
        }
        let sink = self.capture.sink().ok_or(Refused::Stale)?;
        let dot_guard = if dot {
            let resolvers = managed.as_ref().expect("DoT requires alias");
            Some(
                if let Some(system) = self.system.as_ref().filter(|system| system.is_partial()) {
                    if !input.system_allowed() {
                        return Err(Refused::Denied);
                    }
                    Guard::ManagedSystem(Arc::new(
                        system
                            .pin_managed_home(
                                flow.destination,
                                true,
                                scope.clone(),
                                self.capture.clone(),
                                resolvers.clone(),
                            )
                            .map_err(|_| Refused::Denied)?,
                    ))
                } else {
                    Guard::ManagedMullvad(
                        MullvadDns::pin(&input, &self.capture, resolvers.clone())
                            .map_err(|_| Refused::Denied)?,
                    )
                },
            )
        } else {
            None
        };
        // One framing/message/exchange peak per serial session, not per packet
        // and not an unbounded future/response queue. Ring credit is separate.
        let storage = self
            .buffers
            .try_reserve(if dot {
                2 * dot::COPY_BYTES + 16 * 1024
            } else {
                6 * (usize::from(u16::MAX) + 1) + 16 * 1024
            })
            .map_err(|_| Refused::Full)?;
        let session = Arc::new(Session {
            live: AtomicBool::new(true),
            flow,
            input,
            capture: self.capture.clone(),
            sink,
            system: self.system.clone(),
            partial: self
                .system
                .as_ref()
                .is_some_and(|system| system.is_partial()),
            managed,
            dot_guard,
            deadline: Mutex::default(),
            replies: Mutex::new(Replies {
                end: 0,
                pending: LinkedList::new(),
            }),
            _storage: storage,
        });
        let mut sessions = self.sessions.lock().unwrap();
        sessions.retain(|_, session| session.strong_count() != 0);
        sessions.insert(flow, Arc::downgrade(&session));
        Ok(session)
    }
    fn prepare(&self, _: &socket2::Socket, _: &Self::Grant) -> Result<(), Refused> {
        Err(Refused::Denied)
    }
    fn current(&self, grant: &Self::Grant) -> bool {
        grant.current()
    }
    fn physical_destination(&self, _: &Self::Grant, flow: Flow) -> SocketAddr {
        flow.destination
    }
}
impl TcpService for Owner {
    fn open(
        &self,
        flow: Flow,
        scope: &ReceiveScope,
        buffers: &dyn RelayBufferAllocator,
    ) -> Result<Box<dyn TcpChannel>, Refused> {
        let session = self
            .sessions
            .lock()
            .unwrap()
            .get(&flow)
            .and_then(Weak::upgrade)
            .ok_or(Refused::Stale)?;
        if !session.current() || session.input.scope().id() != scope.id() {
            return Err(Refused::Stale);
        }
        // Same ring size as the shared endpoint. This is backpressure, not a
        // message-length limit; Hickory accumulates complete protocol frames.
        let (application, codec) = ServiceStream::pair(buffers, 4096)?;
        let work: Work = if session.dot_guard.is_some() {
            Box::pin(serve_dot(
                session.clone(),
                codec,
                self.registry.clone(),
                self.buffers.clone(),
            ))
        } else {
            Box::pin(serve(
                session.clone(),
                codec,
                self.path.clone(),
                self.registry.clone(),
                self.buffers.clone(),
            ))
        };
        self.pending.lock().unwrap().push_back(Pending {
            session: session.clone(),
            work,
            done: false,
        });
        Ok(Box::new(Application {
            stream: application,
            session,
            read: 0,
        }))
    }
}

async fn serve_dot(
    session: Arc<Session>,
    stream: ServiceStream,
    registry: Arc<Registry>,
    buffers: Arc<dyn RelayBufferAllocator>,
) -> Result<(), ExchangeError> {
    let guard = session.dot_guard.as_ref().ok_or(ExchangeError::Closed)?;
    match guard {
        Guard::ManagedSystem(system) => {
            let (index, query) = system.dot_resolver()?;
            relay_dot(
                &session,
                stream,
                &system.resolvers,
                index,
                query.peer(),
                system.connect_dot(&query),
            )
            .await
        }
        Guard::ManagedMullvad(mullvad) => {
            let (index, peer) = mullvad.dot_resolver().ok_or(ExchangeError::Closed)?;
            relay_dot(&session, stream, &mullvad.resolvers, index, peer, async {
                mullvad
                    .connect(&registry, peer, &*buffers)
                    .await
                    .map(|socket| CodecIo(Upstream(socket)))
            })
            .await
        }
        _ => Err(ExchangeError::Closed),
    }
}

async fn relay_dot<S: futures::io::AsyncRead + futures::io::AsyncWrite + Unpin>(
    session: &Session,
    stream: ServiceStream,
    resolvers: &ManagedResolvers,
    index: DotAttempt,
    peer: SocketAddr,
    connect: impl Future<Output = io::Result<S>>,
) -> Result<(), ExchangeError> {
    let flow = dot::FlowLog::new(peer);
    // Use the reactor alarm for setup only; Android owns the opaque stream's
    // TLS and DNS timing once connected.
    let result = session
        .run_until(Instant::now() + SYSTEM_DEADLINE, connect)
        .await
        .unwrap_or_else(|| Err(io::ErrorKind::TimedOut.into()));
    let upstream = match result {
        Ok(upstream) => upstream,
        Err(error) => {
            flow.outcome("connect-failed");
            if session.current() && super::managed::retryable_io(&error) {
                resolvers.dot_failed(index);
            }
            return Err(error.into());
        }
    };
    let result = dot::relay(CodecIo(stream), upstream, || session.current(), &flow).await;
    flow.outcome(if result.is_ok() { "eof" } else { "io-failed" });
    if !flow.received() && session.current() {
        // The next distinct stream can use another eligible resolver. Never
        // reconnect this stream or replay its opaque bytes.
        resolvers.dot_failed(index);
    }
    result.map_err(Into::into)
}

async fn serve(
    session: Arc<Session>,
    codec: ServiceStream,
    path: Arc<dyn HomeDnsPath>,
    registry: Arc<Registry>,
    buffers: Arc<dyn RelayBufferAllocator>,
) -> Result<(), ExchangeError> {
    let (mut stream, mut sender) = TcpStream::from_stream(CodecIo(codec), session.flow.source);
    loop {
        let Some(input) = stream.next().await else {
            return Ok(());
        };
        let (bytes, _) = input?.into_parts();
        if !session.current() {
            return Err(ExchangeError::Closed);
        }
        let request = decode_message(&bytes)?;
        let result = match tcp_verdict(session.input.matcher(), &request) {
            TcpVerdict::Close => return Err(ExchangeError::Malformed),
            TcpVerdict::Refuse(code) => (failure(&request, code)?, None),
            TcpVerdict::Listed => {
                let admitted = path
                    .pin_tcp(&session.input, session.flow.source, &session.capture)
                    .unwrap_or_else(|| {
                        path.authorize(&session.input, session.flow.source, Protocol::Tcp)
                    });
                match admitted {
                    Err(_) => (failure(&request, ResponseCode::ServFail)?, None),
                    Ok(lease) => {
                        let lease: Arc<dyn HomeDnsQuery> = lease.into();
                        let result = session
                            .run_until(HomeDeadline::new().instant(), async {
                                tokio::select! {
                                    biased;
                                    _ = lease.retired() => Err(ExchangeError::Closed),
                                    result = lease.exchange(request.clone()) => result,
                                }
                            })
                            .await
                            .unwrap_or_else(
                                || Err(io::Error::from(io::ErrorKind::TimedOut).into()),
                            );
                        if lease.current() {
                            let reply = match result {
                                Ok(reply) => {
                                    check(&reply, &request)?;
                                    reply.as_buffer().to_vec()
                                }
                                Err(_) => failure(&request, ResponseCode::ServFail)?,
                            };
                            (reply, Some(Guard::Home(lease)))
                        } else if lease.output_fence().is_some() {
                            return Err(ExchangeError::Closed);
                        } else {
                            // Only locally generated bytes may outlive this lease.
                            // retain still requires the input and capture to be current.
                            (failure(&request, ResponseCode::ServFail)?, None)
                        }
                    }
                }
            }
            TcpVerdict::Unlisted => {
                if let Some(resolvers) = &session.managed {
                    if session.partial {
                        if !session.input.system_allowed() {
                            continue;
                        }
                        let Some(system) = &session.system else {
                            continue;
                        };
                        let Ok(query) = system.pin_managed_home(
                            session.flow.destination,
                            true,
                            session.input.scope().clone(),
                            session.capture.clone(),
                            resolvers.clone(),
                        ) else {
                            continue;
                        };
                        let Ok(reply) = query.exchange(bytes, &request).await else {
                            continue;
                        };
                        (reply, Some(Guard::ManagedSystem(Arc::new(query))))
                    } else {
                        let Ok(query) =
                            MullvadDns::pin(&session.input, &session.capture, resolvers.clone())
                        else {
                            continue;
                        };
                        let Ok(reply) = query.exchange(&registry, bytes, &request, &*buffers).await
                        else {
                            continue;
                        };
                        (reply, Some(Guard::ManagedMullvad(query)))
                    }
                } else if session.partial {
                    let system = session.system.as_ref().ok_or(ExchangeError::Closed)?;
                    // Lockdown denies this message, not Home on the same stream.
                    let Ok(query) = system.authorize(
                        session.flow.destination,
                        true,
                        session.input.scope().clone(),
                        session.capture.clone(),
                    ) else {
                        continue;
                    };
                    let Ok(reply) = query.exchange(&system.io, bytes).await else {
                        continue;
                    };
                    (reply, Some(Guard::System(query)))
                } else {
                    // This branch receives original bytes, not request.to_vec().
                    // It never uses Home preparation or a protected retry.
                    match session
                        .run_until(
                            Instant::now() + DEADLINE,
                            ordinary(&session, &registry, bytes, &request, &*buffers),
                        )
                        .await
                    {
                        Some(Ok((reply, socket))) => (reply, Some(Guard::Ordinary(socket))),
                        _ => (failure(&request, ResponseCode::ServFail)?, None),
                    }
                }
            }
        };
        session.retain(result.0.len(), result.1, &*buffers)?;
        sender.send(SerialMessage::new(result.0, session.flow.source))?;
        // TcpStream flushes the queued reply before reading the next frame,
        // including a half-close. No hand-written DNS framing or ID rewriting.
    }
}
async fn ordinary(
    session: &Session,
    registry: &Registry,
    bytes: Vec<u8>,
    request: &Message,
    buffers: &dyn RelayBufferAllocator,
) -> Result<(Vec<u8>, Arc<OwnedTcp>), ExchangeError> {
    let socket = registry
        .connect(
            session.flow.source,
            session.flow.destination,
            session.input.scope().clone(),
            session.capture.clone(),
            buffers,
        )
        .await?;
    let (mut stream, mut sender) =
        TcpStream::from_stream(CodecIo(Upstream(socket.clone())), session.flow.destination);
    sender.send(SerialMessage::new(bytes, session.flow.destination))?;
    let (bytes, _) = stream
        .next()
        .await
        .ok_or(ExchangeError::Closed)??
        .into_parts();
    let reply = decode_message(&bytes)?;
    check(&reply, request)?;
    Ok((bytes, socket))
}
pub(super) fn check(reply: &Message, request: &Message) -> Result<(), ExchangeError> {
    if reply.metadata.message_type != MessageType::Response
        || reply.metadata.id != request.metadata.id
        || reply.metadata.op_code != request.metadata.op_code
        || reply.queries != request.queries
    {
        return Err(ExchangeError::Identity);
    }
    Ok(())
}
pub(super) struct TcpWork {
    forwarder: Forwarder<Owner>,
    owner: Arc<Owner>,
    alarm: WorkerAlarm,
}

/// This alarm belongs to the sole-fd reactor, not a nested network future.
/// It survives cancellation of `wait` by packet, policy and other work events.
#[derive(Default)]
struct WorkerAlarm(Option<Pin<Box<Sleep>>>);

impl WorkerAlarm {
    fn poll(&mut self, earliest: Option<Instant>, cx: &mut Context<'_>) -> Poll<()> {
        let Some(earliest) = earliest else {
            self.0 = None;
            return Poll::Pending;
        };
        let timer = self
            .0
            .get_or_insert_with(|| Box::pin(tokio::time::sleep_until(earliest)));
        if timer.deadline() != earliest {
            timer.as_mut().reset(earliest);
        }
        timer.as_mut().poll(cx)
    }
}

fn poll_workers(
    pending: &mut LinkedList<Pending>,
    alarm: &mut WorkerAlarm,
    cx: &mut Context<'_>,
) -> Poll<()> {
    let mut ready = false;
    let mut visited = 0;
    for work in pending.iter_mut() {
        if !tokio::task::coop::has_budget_remaining() {
            // Register the scheduler's deferred wake, even if the worker that
            // used the last credit returned without asking for another one.
            let _ = tokio::task::coop::poll_proceed(cx);
            break;
        }
        visited += 1;
        if work.done || !work.session.current() || work.work.as_mut().poll(cx).is_ready() {
            work.done = true;
            ready = true;
        }
    }
    // Keep the first unpolled worker at the front across wakes, including
    // when an outer select cancels this wait. A busy stream cannot spend
    // the whole turn ahead of the same siblings again.
    if visited != 0 && visited < pending.len() {
        let mut unpolled = pending.split_off(visited);
        unpolled.append(pending);
        *pending = unpolled;
    }
    if ready {
        return Poll::Ready(());
    }
    let earliest = pending
        .iter()
        .filter_map(|work| *work.session.deadline.lock().unwrap())
        .min();
    alarm.poll(earliest, cx)
}

impl TcpWork {
    pub(super) fn new(
        delivery: Arc<DeliveryAuthority>,
        buffers: Arc<dyn RelayBufferAllocator>,
        path: Arc<dyn HomeDnsPath>,
        capture: RelayCapture,
        mtu: u16,
        system: Option<Arc<super::system::SystemIo>>,
    ) -> Result<Self, Refused> {
        let owner = Arc::new(Owner {
            delivery,
            capture,
            path,
            registry: Arc::default(),
            system,
            buffers: buffers.clone(),
            sessions: Mutex::default(),
            pending: Mutex::default(),
            managed: Mutex::default(),
        });
        let forwarder = Forwarder::with_mtu(owner.clone(), buffers, mtu.into())?
            .with_tcp_service(owner.clone());
        Ok(Self {
            forwarder,
            owner,
            alarm: WorkerAlarm::default(),
        })
    }
    pub(super) fn set_managed(&mut self, state: Option<Arc<ManagedResolvers>>) {
        *self.owner.managed.lock().unwrap() = state;
        self.revalidate();
    }
    pub(super) fn owns(&self, flow: Flow) -> bool {
        self.owner.registry.owns(flow)
    }
    pub(super) fn egress(&self, flow: Flow) -> Option<bool> {
        self.owner.registry.route(flow)
    }
    pub(super) fn ingest(&mut self, bytes: &[u8]) {
        self.forwarder.ingest(bytes);
    }
    pub(super) fn has_output(&self) -> bool {
        self.forwarder.has_output()
    }
    pub(super) fn set_mtu(&mut self, mtu: u16) -> Result<(), Refused> {
        self.forwarder.set_mtu(mtu.into())
    }
    pub(super) fn revalidate(&mut self) {
        self.forwarder.revalidate();
        self.owner.registry.prune();
        let mut pending = self.owner.pending.lock().unwrap();
        for _ in 0..pending.len() {
            let work = pending.pop_front().unwrap();
            if !work.done && work.session.current() {
                pending.push_back(work);
            }
        }
    }
    pub(super) fn process(&mut self) {
        self.revalidate();
        self.forwarder.process();
    }
    pub(super) async fn wait(&mut self) {
        // Split borrows: the service futures and transport endpoint are separate
        // poll owners, but both run in the same sole capture reactor.
        let owner = self.owner.clone();
        let alarm = &mut self.alarm;
        tokio::select! {
            _ = self.forwarder.wait() => {},
            _ = std::future::poll_fn(|cx| {
                poll_workers(&mut owner.pending.lock().unwrap(), alarm, cx)
            }) => {},
        }
        self.process();
    }
    pub(super) fn write_output(
        &mut self,
        sink: &RelaySink,
        write: &mut dyn FnMut(&[u8]) -> io::Result<usize>,
    ) -> io::Result<bool> {
        self.forwarder
            .write_output_authorized(|session, bytes| match session {
                Some(session) => session.write_output(sink, || write(bytes)),
                None => self
                    .owner
                    .capture
                    .with_sink(sink, || write(bytes))
                    .ok()
                    .transpose(),
            })
    }
    pub(super) async fn close(&mut self) {
        self.owner.pending.lock().unwrap().clear();
        self.forwarder.close_all().await;
        // A service-open task may have been inside its synchronous admission
        // when close began. The joined transport owner now proves every such
        // task has stopped, so retire any session it published after the first
        // clear as well. Cancellation retains both owners for the next close.
        self.owner.pending.lock().unwrap().clear();
    }
}

#[cfg(test)]
#[path = "tcp_tests.rs"]
mod tests;
