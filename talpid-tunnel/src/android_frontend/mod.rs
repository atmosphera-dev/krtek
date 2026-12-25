//! Single native owner of a packet-oriented Android capture descriptor.
//!
//! Announcements are immutable inputs. Authority changes affect delivery, never
//! interface ownership. The forwarder retains all output grants across backpressure.

#[cfg(target_os = "android")]
mod android;
mod fd_name;
pub use fd_name::interface_name;
mod fd_format;
pub use fd_format::{CaptureFormat, UnsupportedCaptureFormat};
mod config;
mod dns;
mod observation;
mod owner;
mod receiver;
pub use config::{CaptureConfig, CaptureDisposition, CaptureDropReason};
pub use dns::{DnsFuture, DnsReceiver};
use observation::Observation;
pub use receiver::LocalReceiver;
use receiver::Receiver;

use crate::packet_attachment::{
    AttachmentBroker, AttachmentError, AttachmentReply, PendingIngress,
};
use nix::fcntl::{FcntlArg, OFlag, fcntl};
use std::{
    future::{Future, poll_fn},
    io,
    os::fd::{AsFd, BorrowedFd, OwnedFd},
    pin::pin,
    sync::{Arc, Mutex},
    task::Poll,
};
use talpid_lan_forwarder::{Forwarder, LocalAuthority};
use talpid_types::capture_network::{CaptureExpectation, CaptureNetworkFeed, SetUpBlock};
use talpid_types::relay_flow::{
    RelayCapture, RelayIngressOriginal, RelaySink, RelayTargetId, RelayWriteOutcome,
};
use tokio::{
    io::{Interest, unix::AsyncFd},
    sync::{mpsc, oneshot, watch},
    task::JoinHandle,
};

pub trait FrontendPlatform: Send + Sync + 'static {
    fn set_capture_service_lifetime(&self, _wanted: bool) -> io::Result<()> {
        Ok(())
    }
    fn supports_managed_home_dns(&self) -> bool {
        false
    }
    fn system_dns(&self) -> Option<SystemDnsSnapshot> {
        None
    }
    fn system_dns_current(&self, _token: i64) -> bool {
        false
    }
    /// Reply-only ambiguity authority; never permission to prepare a socket.
    fn system_dns_failure_token(&self) -> i64 {
        0
    }
    fn prepare_system_dns(&self, _fd: i32, _token: i64) -> io::Result<()> {
        Err(io::ErrorKind::PermissionDenied.into())
    }
    fn open(
        &self,
        generation: i64,
        config: &CaptureConfig,
    ) -> io::Result<crate::tun_provider::AppliedTun>;
    /// Same owner, at most two epochs. Retention requires positive platform
    /// evidence that establish was never entered; an unknown JNI result is loss.
    fn handover(
        &self,
        predecessor: i64,
        generation: i64,
        config: &CaptureConfig,
    ) -> CaptureHandover;
    fn capture_format(&self, fd: BorrowedFd<'_>) -> io::Result<CaptureFormat> {
        fd_format::capture_format(fd)
    }
    fn capture_feed(&self) -> Arc<CaptureNetworkFeed>;
    /// Android stops apps in the background. Stay able to act while ranges wait
    /// for their interface.
    fn set_ranges_waiting(&self, _waiting: bool) {}
    /// Asking changes nothing.
    fn set_up_block(&self) -> Option<SetUpBlock> {
        None
    }
    fn expectation(
        &self,
        config: &CaptureConfig,
        interface: String,
    ) -> io::Result<CaptureExpectation>;
    fn interface_name(&self, fd: BorrowedFd<'_>) -> io::Result<String> {
        interface_name(fd)
    }
    fn bind(&self, generation: i64, interface: &str) -> io::Result<bool>;
    /// Name the interface whose loss is to be reported. Nothing depends on it.
    fn watch_loss(&self, _generation: i64, _interface: &str) {}
    /// Observe the first pending readiness poll after acquisition has joined.
    /// This grants no capture authority and must not block the owner.
    fn readiness_pending(&self, _generation: i64) {}
    /// Release platform ownership after descriptor closure. Must be idempotent:
    /// an error may mean the call never arrived, or that its acknowledgement failed.
    fn closed(&self, generation: i64) -> io::Result<()>;
}

/// Runtime-only non-VPN resolver snapshot. The token is retired before a
/// changed/default-lost network can publish a successor with identical values.
#[derive(Clone, Eq, PartialEq)]
#[cfg_attr(target_os = "android", derive(jnix::FromJava))]
#[cfg_attr(target_os = "android", jnix(package = "net.mullvad.talpid.model"))]
pub struct SystemDnsSnapshot {
    pub token: i64,
    pub dns_servers: Vec<std::net::IpAddr>,
    pub interface_index: i32,
    pub probe_plaintext_allowed: bool,
    pub network_handle: i64,
    pub transport: Option<String>,
}

pub struct CaptureHandover {
    pub descriptor: io::Result<crate::tun_provider::AppliedTun>,
    pub predecessor_retained: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FrontendState {
    Running,
    Stopped,
    Failed,
}

pub struct FrontendOwner {
    stop: Option<oneshot::Sender<()>>,
    task: Option<JoinHandle<io::Result<()>>>,
    ready: Option<oneshot::Receiver<io::Result<()>>>,
    state: watch::Receiver<FrontendState>,
    platform: Arc<dyn FrontendPlatform>,
    releases: Arc<owner::Releases>,
    commands: mpsc::Sender<owner::Command>,
}

impl FrontendOwner {
    /// Obtain ownership before awaiting `ready`. Keep this handle through startup
    /// errors and cancellation, then join `stop` before any replacement or Connect.
    pub fn start<A: LocalAuthority>(
        platform: Arc<dyn FrontendPlatform>,
        config: CaptureConfig,
        forwarder: impl Into<LocalReceiver<A>>,
        revalidate: watch::Receiver<u64>,
        broker: AttachmentBroker,
    ) -> io::Result<Self> {
        owner::start(platform, config, forwarder.into(), revalidate, broker)
    }

    /// Enqueue one configuration change; `ready` awaits this exact epoch. The
    /// actor remains responsive to Stop and joins platform work on cancellation.
    pub fn handover(&mut self, config: CaptureConfig) -> io::Result<()> {
        self.command(|ready| owner::Command::Handover(config, ready))
    }

    pub fn retry_handover_release(&mut self) -> io::Result<()> {
        self.command(owner::Command::RetryRelease)
    }

    fn command(
        &mut self,
        make: impl FnOnce(oneshot::Sender<io::Result<()>>) -> owner::Command,
    ) -> io::Result<()> {
        if self.ready.is_some() || self.stop.is_none() {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        let (sender, receiver) = oneshot::channel();
        self.commands
            .try_send(make(sender))
            .map_err(io::Error::other)?;
        self.ready = Some(receiver);
        Ok(())
    }

    /// Cancellation-safe. An error does not consume the cleanup/release owner.
    pub async fn ready(&mut self) -> io::Result<()> {
        let ready = self
            .ready
            .as_mut()
            .ok_or_else(|| io::Error::other("Readiness already received"))?;
        let result = ready.await.map_err(io::Error::other)?;
        self.ready.take();
        result
    }

    pub fn state(&self) -> watch::Receiver<FrontendState> {
        self.state.clone()
    }

    pub fn release_failed(&self) -> bool {
        self.releases.failed()
            || self.releases.pending() && self.task.as_ref().is_none_or(JoinHandle::is_finished)
    }

    /// Join physical cleanup and the initial platform release attempt. Cancellation
    /// and errors retain this owner. Release errors require explicit `retry_release`.
    pub async fn stop(&mut self) -> io::Result<()> {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(task) = self.task.as_mut() {
            let result = task.await;
            self.task.take();
            result.map_err(io::Error::other)??;
        }
        if self.releases.pending() {
            return Err(io::Error::other("Frontend platform release is pending"));
        }
        Ok(())
    }

    /// Explicit external-event retry after `stop` has joined. A successful retry
    /// cannot call the platform again, including after a replacement has opened.
    /// `Failed` stays historical; successful `stop` is the handoff acknowledgement.
    pub fn retry_release(&mut self) -> io::Result<()> {
        if self.task.is_some() {
            return Err(io::Error::other("Join frontend before retrying release"));
        }
        self.releases.retry(self.platform.as_ref())
    }
}

impl Drop for FrontendOwner {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
    }
}

#[cfg(test)]
async fn drive<A: LocalAuthority>(
    capture: &AsyncFd<BorrowedFd<'_>>,
    forwarder: &mut Forwarder<A>,
    mut revalidate: watch::Receiver<u64>,
    mut stop: oneshot::Receiver<()>,
    session: Option<(&CaptureConfig, &Observation)>,
    packet: talpid_types::relay_flow::RelayBuffer,
) -> FrontendState {
    let (_sender, mut commands) = mpsc::channel(1);
    let mut buffers = DriveBuffers {
        packet,
        reply: None,
        pending: None,
        raw_first: false,
    };
    match drive_epoch(
        capture,
        forwarder,
        (&mut revalidate, &mut stop),
        session,
        &mut buffers,
        &mut commands,
        &mut None,
    )
    .await
    {
        owner::Event::Terminal(state) => state,
        _ => unreachable!("no owner commands in standalone reactor"),
    }
}

struct DriveBuffers {
    packet: talpid_types::relay_flow::RelayBuffer,
    reply: Option<AttachmentReply>,
    pending: Option<PendingIngress>,
    raw_first: bool,
}

fn read_buffer(
    buffers: &dyn talpid_types::relay_flow::RelayBufferAllocator,
) -> Result<talpid_types::relay_flow::RelayBuffer, talpid_types::relay_flow::RelayFlowError> {
    use talpid_types::relay_flow::{BUFFER_OVERHEAD, MAX_RELAY_PACKET_SIZE, RelayBuffer};
    let charge = buffers.try_reserve(MAX_RELAY_PACKET_SIZE + BUFFER_OVERHEAD)?;
    RelayBuffer::from_reservation(vec![0; MAX_RELAY_PACKET_SIZE], charge)
}

async fn drive_epoch<A: LocalAuthority>(
    capture: &AsyncFd<BorrowedFd<'_>>,
    forwarder: &mut impl Receiver<A>,
    signals: (&mut watch::Receiver<u64>, &mut oneshot::Receiver<()>),
    session: Option<(&CaptureConfig, &Observation)>,
    buffers: &mut DriveBuffers,
    commands: &mut mpsc::Receiver<owner::Command>,
    cleanup: &mut Option<JoinHandle<io::Result<()>>>,
) -> owner::Event {
    let (revalidate, stop) = signals;
    let DriveBuffers {
        packet,
        reply,
        pending,
        raw_first,
    } = buffers;
    let mut updates_open = true;
    let mut observation_updates = session.and_then(|(_, o)| o.updates.clone());
    let mut broker_updates = session.map(|(_, observation)| observation.lease.changes());
    let lease = session.map(|(_, o)| o.lease.as_ref());
    let local_capture = lease.and_then(|lease| lease.capability());
    // One future for the whole epoch: packets must not restart its deadline.
    let lost = async {
        match session {
            Some((_, observation)) => observation.lost().await,
            None => std::future::pending().await,
        }
    };
    tokio::pin!(lost);
    loop {
        if let Some((_, observation)) = session
            && !observation.current()
        {
            tokio::select! {
                _ = &mut *stop => return owner::Event::Terminal(FrontendState::Stopped),
                resumed = observation.wait_for_agent(*capture.get_ref()) => {
                    if !resumed { return owner::Event::Terminal(FrontendState::Failed); }
                }
            }
        }
        let wants_write = forwarder.has_output() || reply.is_some();
        tokio::select! {
            _ = &mut *stop => return owner::Event::Terminal(FrontendState::Stopped),
            _ = &mut lost => return owner::Event::Terminal(FrontendState::Failed),
            _ = async {}, if pending.is_none() && forwarder.has_original() => {
                *pending = checked_capture(session, || {
                    let original = forwarder.original()?;
                    dispatch(forwarder, Ingress::Original(original), session)
                }).flatten();
            },
            command = commands.recv() => match command {
                Some(command) => return owner::Event::Command(command),
                None => return owner::Event::Terminal(FrontendState::Stopped),
            },
            result = async { match cleanup { Some(task) => task.await, None => std::future::pending().await } } => {
                return owner::Event::Released(result.map_err(io::Error::other).and_then(|result| result));
            },
            _ = async { match &mut observation_updates { Some(updates) => { let _ = updates.changed().await; }, None => std::future::pending().await } } => {},
            _ = async { match &mut broker_updates { Some(updates) => { let _ = updates.changed().await; }, None => std::future::pending().await } } => { forwarder.revalidate(); },
            _ = async { match pending { Some(packet) => send_pending(packet, session).await, None => std::future::pending().await } } => { pending.take(); },
            result = async { match lease { Some(lease) => lease.reply().await, None => std::future::pending().await } }, if reply.is_none() => {
                match result { Ok(packet) => *reply = Some(packet), Err(_) => return owner::Event::Terminal(FrontendState::Failed) }
            },
            result = revalidate.changed(), if updates_open => {
                if result.is_ok() { forwarder.revalidate(); }
                else { updates_open = false; }
            }
            result = capture.readable(), if pending.is_none() && !forwarder.has_original() => {
                let Ok(mut ready) = result else { return owner::Event::Terminal(FrontendState::Failed); };
                // A continuously readable interface cannot monopolize stop or
                // authority updates. Readiness is retained when this allowance ends.
                for _ in 0..64 {
                    let Some(read) = checked_capture(session, || {
                        ready.try_io(|fd| nix::unistd::read(fd.get_ref(), packet).map_err(io::Error::from))
                    }) else { break; };
                    match read {
                        Ok(Ok(0)) => return owner::Event::Terminal(FrontendState::Failed),
                        Ok(Ok(len)) => {
                            let Some(admitted) = checked_capture(session, || ingest(forwarder, &packet[..len], session)) else { break; };
                            *pending = admitted;
                            if pending.is_some() || forwarder.has_original() { break; }
                        },
                        Ok(Err(error)) if error.kind() == io::ErrorKind::Interrupted => continue,
                        Err(_) => break,
                        Ok(Err(_)) => return owner::Event::Terminal(FrontendState::Failed),
                    }
                }
            }
            _ = forwarder.wait() => {}
            ready = capture.writable(), if wants_write => {
                if ready.is_err() { return owner::Event::Terminal(FrontendState::Failed); }
            }
        }
        if session.is_some_and(|(_, observation)| !observation.current()) {
            continue;
        }
        forwarder.process();
        // Rotate priority after actual progress. Blocked/spurious wakes cannot
        // reset the next class; every owned pending class gets one checked write.
        let output = match session {
            Some((_, observation)) => drain_fair(
                capture,
                forwarder,
                observation,
                local_capture.as_ref(),
                reply,
                raw_first,
            ),
            None => drain_output(capture, forwarder),
        };
        if output.is_err() {
            return owner::Event::Terminal(FrontendState::Failed);
        }
    }
}

fn checked_capture<T>(
    session: Option<(&CaptureConfig, &Observation)>,
    operation: impl FnOnce() -> T,
) -> Option<T> {
    match session {
        Some((_, observation)) => observation.checked(operation),
        None => Some(operation()),
    }
}

async fn send_pending(
    packet: &mut PendingIngress,
    session: Option<(&CaptureConfig, &Observation)>,
) -> Result<(), AttachmentError> {
    let mut send = pin!(packet.send());
    poll_fn(|cx| checked_capture(session, || send.as_mut().poll(cx)).unwrap_or(Poll::Pending)).await
}

fn drain_checked_local<A: LocalAuthority>(
    capture: &AsyncFd<BorrowedFd<'_>>,
    forwarder: &mut impl Receiver<A>,
    session: Option<(&RelayCapture, &RelaySink)>,
) -> io::Result<bool> {
    let write = |bytes: &[u8]| {
        #[cfg(feature = "r06-diagnostics")]
        talpid_lan_forwarder::diagnostics::tcp_packet("checked-tun-write-attempt", bytes);
        let result = capture.try_io(Interest::WRITABLE, |fd| {
            nix::unistd::write(fd, bytes).map_err(io::Error::from)
        });
        #[cfg(feature = "r06-diagnostics")]
        talpid_lan_forwarder::diagnostics::observe(
            "checked-tun-write-result",
            format_args!(
                "bytes={} result={result:?} errno={:?} sink={:?}",
                bytes.len(),
                result.as_ref().err().and_then(io::Error::raw_os_error),
                session.map(|(_, sink)| sink.identity())
            ),
        );
        result
    };
    match forwarder.write_output(session, write) {
        Ok(written) => Ok(written),
        Err(error) if error.kind() == io::ErrorKind::WouldBlock => Ok(false),
        Err(error) => Err(error),
    }
}

fn ingest<A: LocalAuthority>(
    forwarder: &mut impl Receiver<A>,
    bytes: &[u8],
    session: Option<(&CaptureConfig, &Observation)>,
) -> Option<PendingIngress> {
    if let Some((config, observation)) = session {
        let advertised = &observation.dns_servers;
        if let Some(capture) = observation.lease.capability()
            && talpid_netstack::raw_packet::inspect(bytes).is_ok_and(|ip| {
                ip.source()
                    .is_some_and(|source| observation.sources.contains(source))
            })
            && forwarder.intercept(bytes, advertised, &capture, config.mtu())
        {
            return None;
        }
    }
    dispatch(forwarder, Ingress::New(bytes), session)
}

enum Ingress<'a> {
    New(&'a [u8]),
    Original(RelayIngressOriginal),
}

fn dispatch<A: LocalAuthority>(
    forwarder: &mut impl Receiver<A>,
    ingress: Ingress<'_>,
    session: Option<(&CaptureConfig, &Observation)>,
) -> Option<PendingIngress> {
    let bytes = match &ingress {
        Ingress::New(bytes) => bytes,
        Ingress::Original(original) => original.bytes(),
    };
    let Some((config, observation)) = session else {
        forwarder.ingest(bytes);
        return None;
    };
    let Ok(ip) = talpid_netstack::raw_packet::inspect(bytes) else {
        return None;
    };
    #[cfg(feature = "r06-diagnostics")]
    {
        talpid_lan_forwarder::diagnostics::observe(
            "capture-ingress",
            format_args!(
                "logical_generation={} epoch={} source={:?} destination={:?} bytes={}",
                observation.lease.generation(),
                observation.generation,
                ip.source(),
                ip.destination(),
                bytes.len()
            ),
        );
        talpid_lan_forwarder::diagnostics::tcp_packet("capture-tcp-ingress", bytes);
    }
    let Some(source) = ip.source().filter(|ip| observation.sources.contains(*ip)) else {
        #[cfg(feature = "r06-diagnostics")]
        talpid_lan_forwarder::diagnostics::observe(
            "capture-source-refused",
            format_args!("epoch={} source={:?}", observation.generation, ip.source()),
        );
        return None;
    };
    let destination = ip.destination()?;
    // A managed alias is a capture-owned service endpoint, not an IP path.
    // A declined or unsupported packet must not reach either carrier or Local.
    if config.managed_home_alias() == Some(destination) {
        return None;
    }
    // Split DNS releases a checked Ordinary original, not a new route lookup.
    let selected = if matches!(ingress, Ingress::Original(_))
        || route_to_ordinary_resolver(
            config.ordinary_resolver_destination(&observation.dns_servers, destination),
            bytes,
        ) {
        CaptureDisposition::Tunnel(RelayTargetId::MULLVAD)
    } else {
        config.disposition(source, destination)
    };
    let partial = config.is_partial();
    let selected = if partial && selected == CaptureDisposition::Tunnel(RelayTargetId::MULLVAD) {
        CaptureDisposition::Drop(CaptureDropReason::NoTarget)
    } else {
        selected
    };
    #[cfg(feature = "r06-diagnostics")]
    talpid_lan_forwarder::diagnostics::observe(
        match selected {
            CaptureDisposition::Local if partial => "capture-select-local-partial",
            CaptureDisposition::Local => "capture-select-local",
            CaptureDisposition::Tunnel(_) => "capture-select-tunnel",
            CaptureDisposition::Drop(_) => "capture-select-drop",
        },
        format_args!("epoch={} destination={destination}", observation.generation),
    );
    match selected {
        CaptureDisposition::Local => forwarder.ingest(bytes),
        CaptureDisposition::Tunnel(target) => {
            let pending = match ingress {
                Ingress::New(bytes) => observation.lease.ingress_packet(target, source, bytes),
                Ingress::Original(original) => observation.lease.ingress_original(source, original),
            };
            if let Ok(mut packet) = pending
                && packet.try_send() == Err(AttachmentError::Full)
                && target == RelayTargetId::MULLVAD
            {
                // Preserve Ordinary backpressure. A full Home lane must
                // not stop this reader from admitting unrelated packets.
                return Some(packet);
            }
        }
        CaptureDisposition::Drop(_) => {}
    }
    None
}

fn route_to_ordinary_resolver(advertised_resolver: bool, bytes: &[u8]) -> bool {
    use talpid_lan_forwarder::{Transport, packet, packet_receiver::dns_endpoints};

    if !advertised_resolver {
        return false;
    }
    if let Ok(packet) = packet::parse(bytes) {
        return matches!(
            (packet.flow.transport, packet.flow.destination.port()),
            (_, 53) | (Transport::Tcp, 853)
        );
    }
    // Preserve the Ordinary path when the port can't be proven, including for
    // all fragments of a possible DNS packet. Don't split a datagram by path.
    !matches!(dns_endpoints(bytes), Ok(None))
}

fn drain_reply(
    capture: &AsyncFd<BorrowedFd<'_>>,
    sink: &RelaySink,
    reply: &mut Option<AttachmentReply>,
) -> io::Result<bool> {
    let Some(packet) = reply.as_mut() else {
        return Ok(false);
    };
    match packet.write_to(sink, |bytes| {
        capture.try_io(Interest::WRITABLE, |fd| {
            nix::unistd::write(fd, bytes).map_err(io::Error::from)
        })
    }) {
        RelayWriteOutcome::Written => {
            reply.take();
            Ok(true)
        }
        RelayWriteOutcome::Stale => {
            reply.take();
            Ok(false)
        }
        RelayWriteOutcome::Retry => Ok(false),
        RelayWriteOutcome::Fatal(error) => Err(error),
    }
}

fn drain_fair<A: LocalAuthority>(
    capture: &AsyncFd<BorrowedFd<'_>>,
    forwarder: &mut impl Receiver<A>,
    observation: &Observation,
    local_capture: Option<&RelayCapture>,
    reply: &mut Option<AttachmentReply>,
    raw_first: &mut bool,
) -> io::Result<()> {
    let sink = observation
        .sink()
        .ok_or_else(|| io::Error::other("Capture sink unavailable"))?;
    for raw in if *raw_first {
        [true, false]
    } else {
        [false, true]
    } {
        let written = if raw {
            observation
                .checked(|| drain_reply(capture, &sink, reply))
                .unwrap_or(Ok(false))?
        } else {
            match local_capture {
                None => Ok(false),
                Some(session) => observation
                    .checked(|| drain_checked_local(capture, forwarder, Some((session, &sink))))
                    .unwrap_or(Ok(false)),
            }?
        };
        if written {
            *raw_first = !raw;
        }
    }
    Ok(())
}

fn drain_output<A: LocalAuthority>(
    capture: &AsyncFd<BorrowedFd<'_>>,
    forwarder: &mut impl Receiver<A>,
) -> io::Result<()> {
    for _ in 0..256 {
        if !drain_checked_local(capture, forwarder, None)? {
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;

#[cfg(all(test, target_os = "linux"))]
mod kernel_pmtu_tests;
