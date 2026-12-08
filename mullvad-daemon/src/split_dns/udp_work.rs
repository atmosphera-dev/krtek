//! Capture-owned UDP work. No task or TUN descriptor is created here. Home and
//! Ordinary retain separate capabilities through their checked writes.

use std::{
    collections::LinkedList,
    future::Future,
    io,
    pin::Pin,
    sync::Arc,
    task::{Context, Poll},
};

use talpid_lan_forwarder::packet_receiver::{CompletedDatagram, IpError, PacketReceiver};
use talpid_tunnel::{
    packet_attachment::AttachmentBroker, tun_provider::managed_home_dns::MANAGED_HOME_DNS,
};
use talpid_types::relay_flow::{
    BUFFER_OVERHEAD, RelayBufferAllocator, RelayBufferReservation, RelayCapture, RelaySink,
};

use crate::local_delivery::home_dns::DnsInput;

use super::{
    home_path::{HomeDeadline, HomeDnsPath},
    managed::ManagedResolvers,
    tcp_egress::MullvadDns,
    transport::ExchangeError,
    udp::{HomeUdpOutput, HomeUdpReply, UdpQuery},
};

type Answer = Pin<Box<dyn Future<Output = Result<HomeUdpReply, ExchangeError>> + Send>>;

struct Pending {
    input: CompletedDatagram,
    answer: Answer,
    result: Option<Result<HomeUdpReply, ExchangeError>>,
    charge: Arc<dyn RelayBufferReservation>,
    mullvad: Option<Arc<MullvadDns>>,
}

struct Output {
    reply: HomeUdpOutput,
    _charge: Arc<dyn RelayBufferReservation>,
}

pub(super) struct HomeUdpWork {
    path: Option<Arc<dyn HomeDnsPath>>,
    capture: RelayCapture,
    buffers: Arc<dyn RelayBufferAllocator>,
    replies: Arc<dyn RelayBufferAllocator>,
    pending: LinkedList<Pending>,
    output: LinkedList<Output>,
    closed: bool,
}

impl HomeUdpWork {
    /// A profile change may reuse the exact capture. Retire the old alias's
    /// fragments, exchange work and replies without touching stock DNS items.
    pub(super) fn retire_alias(&mut self) {
        for _ in 0..self.pending.len() {
            let work = self.pending.pop_front().expect("owned pending work");
            if work
                .input
                .packet()
                .is_ok_and(|packet| packet.flow.destination.ip() != MANAGED_HOME_DNS)
            {
                self.pending.push_back(work);
            }
        }
        for _ in 0..self.output.len() {
            let work = self.output.pop_front().expect("owned output work");
            if !work.reply.managed_alias() {
                self.output.push_back(work);
            }
        }
    }

    pub(super) fn submit_managed(
        &mut self,
        system: &Arc<super::system::SystemIo>,
        resolvers: Arc<ManagedResolvers>,
        input: CompletedDatagram,
        scope: talpid_lan_forwarder::ReceiveScope,
    ) -> Result<(), IpError> {
        self.revalidate();
        if self.closed || !self.capture.current() {
            return Err(IpError::Stale);
        }
        let packet = input.packet()?;
        let flow = packet.flow;
        let query = system
            .pin_managed_home(
                flow.destination,
                false,
                scope,
                self.capture.clone(),
                resolvers,
            )
            .map_err(|_| IpError::Stale)?;
        let storage = self
            .buffers
            .try_reserve(5 * (usize::from(u16::MAX) + 1) + 4096)
            .map_err(|_| IpError::Full)?;
        let bytes = packet.payload.to_vec();
        self.enqueue(input, None, async move {
            UdpQuery::managed_answer(flow, bytes, query, storage).await
        })
    }

    pub(super) fn submit_mullvad(
        &mut self,
        broker: &AttachmentBroker,
        resolvers: Arc<ManagedResolvers>,
        input: CompletedDatagram,
        context: &DnsInput,
    ) -> Result<(), IpError> {
        self.revalidate();
        if self.closed
            || !context.mullvad_allowed()
            || input.parent_scope_id() != context.scope().id()
        {
            return Err(IpError::Stale);
        }
        let packet = input.packet()?;
        let flow = packet.flow;
        if flow.transport != talpid_lan_forwarder::Transport::Udp
            || flow.destination != std::net::SocketAddr::new(MANAGED_HOME_DNS, 53)
        {
            return Err(IpError::Malformed);
        }
        let query =
            MullvadDns::pin(context, &self.capture, resolvers).map_err(|_| IpError::Stale)?;
        let storage = self
            .buffers
            .try_reserve(5 * (usize::from(u16::MAX) + 1) + 4096)
            .map_err(|_| IpError::Full)?;
        let bytes = packet.payload.to_vec();
        let broker = broker.clone();
        self.enqueue(input, Some(query.clone()), async move {
            UdpQuery::mullvad_answer(flow, bytes, query, &broker, storage).await
        })
    }

    pub(super) fn submit_system(
        &mut self,
        system: Arc<super::system::SystemIo>,
        input: CompletedDatagram,
        scope: talpid_lan_forwarder::ReceiveScope,
    ) -> Result<(), IpError> {
        self.revalidate();
        if self.closed || !self.capture.current() {
            return Err(IpError::Stale);
        }
        let capture = self.capture.clone();
        let buffers = self.buffers.clone();
        let storage = buffers
            .try_reserve(4 * (usize::from(u16::MAX) + 1) + 4096)
            .map_err(|_| IpError::Full)?;
        let packet = input.packet()?;
        let flow = packet.flow;
        let bytes = packet.payload.to_vec();
        let answer = async move {
            UdpQuery::system_answer(flow, bytes, scope, &system, capture, storage).await
        };
        self.enqueue(input, None, answer)
    }
    /// `replies` is the SAME arena used by Local output, not a new root budget.
    /// Inputs must retain their original immutable capture/policy receive scope.
    pub(super) fn new(
        path: Option<Arc<dyn HomeDnsPath>>,
        capture: RelayCapture,
        buffers: Arc<dyn RelayBufferAllocator>,
        replies: Arc<dyn RelayBufferAllocator>,
    ) -> Self {
        Self {
            path,
            capture,
            buffers,
            replies,
            pending: LinkedList::new(),
            output: LinkedList::new(),
            closed: false,
        }
    }

    /// Admission never polls an exchange. In particular, a silent Home cannot
    /// hold the capture reader or prevent an unrelated query being admitted.
    pub(super) fn submit(
        &mut self,
        query: UdpQuery,
        input: CompletedDatagram,
        tcp_retry: bool,
        injection_limit: u16,
    ) -> Result<(), IpError> {
        self.revalidate();
        if self.closed || !self.capture.current() {
            return Err(IpError::Stale);
        }
        // A mismatched decoded request must not even authorize upstream I/O.
        query.check_input(&input)?;
        let deadline = HomeDeadline::new();
        let pinned = query.pin_udp(self.path.as_deref(), &self.capture);
        let path = self.path.clone();
        let buffers = self.buffers.clone();
        let answer = async move {
            query
                .answer_admitted(
                    path.as_deref(),
                    pinned,
                    deadline,
                    tcp_retry,
                    injection_limit,
                    &*buffers,
                )
                .await
        };
        // Fund the retained future, queue nodes and result metadata before any
        // poll. Input/wire/native output have their own existing reservations.
        self.enqueue(input, None, answer)
    }

    fn enqueue(
        &mut self,
        input: CompletedDatagram,
        mullvad: Option<Arc<MullvadDns>>,
        answer: impl Future<Output = Result<HomeUdpReply, ExchangeError>> + Send + 'static,
    ) -> Result<(), IpError> {
        let charge = self
            .buffers
            .try_reserve(
                std::mem::size_of_val(&answer)
                    + std::mem::size_of::<Pending>()
                    + std::mem::size_of::<Output>()
                    + 2 * BUFFER_OVERHEAD,
            )
            .map_err(|_| IpError::Full)?;
        self.pending.push_back(Pending {
            input,
            answer: Box::pin(answer),
            result: None,
            charge,
            mullvad,
        });
        Ok(())
    }

    pub(super) fn revalidate(&mut self) {
        if self.closed || !self.capture.current() {
            self.pending.clear();
            self.output.clear();
        } else {
            // Per-item nodes release their allocation with their credit, unlike
            // a growable queue retaining peak capacity after jobs are retired.
            for _ in 0..self.pending.len() {
                let work = self.pending.pop_front().expect("owned pending work");
                if work.input.current() && work.mullvad.as_ref().is_none_or(|query| query.current())
                {
                    self.pending.push_back(work);
                }
            }
            for _ in 0..self.output.len() {
                let work = self.output.pop_front().expect("owned output work");
                if work.reply.current() {
                    self.output.push_back(work);
                }
            }
        }
    }

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<()> {
        self.revalidate();
        let mut ready = false;
        for work in &mut self.pending {
            if work.result.is_none()
                && let Poll::Ready(result) = work.answer.as_mut().poll(cx)
            {
                work.result = Some(result);
            }
            ready |= work.result.is_some();
        }
        if ready {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    }

    /// Cancellation safe: even a failed completion stays owned until process.
    /// Output alone does not wake this future; select sink writability separately.
    pub(super) async fn wait(&mut self) {
        std::future::poll_fn(|cx| self.poll_ready(cx)).await;
    }

    pub(super) fn process(&mut self, receiver: &mut PacketReceiver) {
        self.revalidate();
        for _ in 0..self.pending.len() {
            let mut work = self.pending.pop_front().expect("owned pending work");
            match work.result.take() {
                None => self.pending.push_back(work),
                Some(Ok(reply)) => {
                    if let Ok(reply) = reply.into_output(
                        receiver,
                        work.input,
                        &*self.replies,
                        self.capture.clone(),
                    ) {
                        self.output.push_back(Output {
                            reply,
                            _charge: work.charge,
                        });
                    }
                }
                Some(Err(_)) => {}
            }
        }
        self.revalidate();
    }

    pub(super) fn has_output(&self) -> bool {
        !self.output.is_empty()
    }

    /// At most one synchronous packet write. A successful fragment rotates its
    /// job behind siblings; WouldBlock retains the same job/cursor and authority.
    pub(super) fn write_output(
        &mut self,
        sink: &RelaySink,
        write: impl FnOnce(&[u8]) -> io::Result<usize>,
    ) -> io::Result<bool> {
        self.revalidate();
        let Some(mut work) = self.output.pop_front() else {
            return Ok(false);
        };
        let result = work.reply.write_output(sink, write);
        if work.reply.has_output() {
            if matches!(result, Ok(true)) {
                self.output.push_back(work);
            } else {
                self.output.push_front(work);
            }
        }
        self.revalidate();
        result
    }

    /// Clear exchange futures first, then join path-owned preparations. Repeating
    /// after cancellation resumes the SAME path close, never loses the owner.
    pub(super) async fn close(&mut self) -> io::Result<()> {
        self.closed = true;
        self.revalidate();
        if let Some(path) = &self.path {
            path.close().await?;
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "udp_work_tests.rs"]
mod tests;
