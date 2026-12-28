//! Whether the server is still there.
//!
//! The engine only tells when a handshake succeeds, never that nobody answers any more. But a
//! server that is there answers every request for a handshake, so the time that a request has
//! been waiting says it.

use std::{
    io,
    net::SocketAddr,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use gotatun::{
    packet::Packet,
    udp::{UdpSend, UdpTransportFactory, UdpTransportFactoryParams},
};
use talpid_time::Instant;

/// The engine repeats a request about every five seconds. One that gets lost is no reason to
/// doubt the server.
const DOUBT_AFTER: Duration = Duration::from_secs(12);

const REQUEST_TYPE: [u8; 4] = [1, 0, 0, 0];
const REQUEST_SIZE: usize = 148;

/// Since when a request has been waiting for its answer. The clock also counts while the
/// system sleeps, as the engine's does.
#[derive(Clone)]
pub(in crate::gotatun) struct Requests {
    started: Instant,
    waiting_since: Arc<Mutex<Option<Duration>>>,
}

impl Requests {
    pub(in crate::gotatun) fn new() -> Self {
        Self {
            started: Instant::now(),
            waiting_since: Arc::default(),
        }
    }

    /// Time since this connection began.
    pub(in crate::gotatun) fn now(&self) -> Duration {
        Instant::now().duration_since(self.started)
    }

    fn sent(&self, now: Duration) {
        self.waiting_since(|since| *since.get_or_insert(now));
    }

    /// There was a new handshake, or the engine was told to stop asking.
    pub(in crate::gotatun) fn clear(&self) {
        self.waiting_since(|since| *since = None);
    }

    /// How long the first unanswered request has been waiting.
    pub(in crate::gotatun) fn waiting(&self, now: Duration) -> Option<Duration> {
        self.waiting_since(|since| since.map(|since| now.saturating_sub(since)))
    }

    fn waiting_since<T>(&self, use_it: impl FnOnce(&mut Option<Duration>) -> T) -> T {
        use_it(
            &mut self
                .waiting_since
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
        )
    }
}

/// Has a request been waiting for so long that the server must be gone?
pub(in crate::gotatun) fn is_silent(waiting: Option<Duration>) -> bool {
    waiting.is_some_and(|waiting| waiting >= DOUBT_AFTER)
}

/// `packet` as the engine makes it, before AmneziaWG changes how it looks.
pub(in crate::gotatun) fn is_request(packet: &[u8]) -> bool {
    packet.len() == REQUEST_SIZE && packet.starts_with(&REQUEST_TYPE)
}

/// A transport that notes the requests which go through it.
pub(in crate::gotatun) struct NotesRequests<U> {
    pub inner: U,
    pub requests: Requests,
}

impl<U: UdpTransportFactory> UdpTransportFactory for NotesRequests<U> {
    type Send = NotesRequests<U::Send>;
    type Recv = U::Recv;

    async fn bind(
        &mut self,
        params: &UdpTransportFactoryParams,
    ) -> io::Result<(Self::Send, Self::Recv)> {
        let (inner, receive) = self.inner.bind(params).await?;
        let requests = self.requests.clone();
        Ok((NotesRequests { inner, requests }, receive))
    }
}

impl<S: Clone> Clone for NotesRequests<S> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
            requests: self.requests.clone(),
        }
    }
}

impl<S: UdpSend> UdpSend for NotesRequests<S> {
    type SendManyBuf = ();

    async fn send_to(&self, packet: Packet, destination: SocketAddr) -> io::Result<()> {
        // One that can't be sent gets no answer either.
        if is_request(packet.as_ref()) {
            self.requests.sent(self.requests.now());
        }
        self.inner.send_to(packet, destination).await
    }

    fn local_addr(&self) -> io::Result<Option<SocketAddr>> {
        self.inner.local_addr()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> Vec<u8> {
        let mut request = vec![7; REQUEST_SIZE];
        request[..4].copy_from_slice(&REQUEST_TYPE);
        request
    }

    #[test]
    fn a_server_is_silent_when_the_first_request_has_waited_for_too_long() {
        let requests = Requests::new();
        let silent = |seconds| is_silent(requests.waiting(Duration::from_secs(seconds)));
        assert!(!silent(1000), "not asked");

        for seconds in [0, 5, 10, 15] {
            requests.sent(Duration::from_secs(seconds));
        }
        assert!(!silent(11));
        assert!(silent(12));

        requests.clear();
        assert!(!silent(1000));
        requests.sent(Duration::from_secs(1000));
        assert!(!silent(1011));
        assert!(silent(1012));
    }

    #[test]
    fn only_a_request_for_a_handshake_is_one() {
        assert!(is_request(&request()));
        for other in [2, 3, 4] {
            let mut packet = request();
            packet[0] = other;
            assert!(!is_request(&packet), "type {other}");
        }
        assert!(!is_request(&request()[1..]));
        assert!(!is_request(&[]));
    }

    #[tokio::test]
    async fn a_request_is_noted_when_it_is_sent() {
        #[derive(Clone)]
        struct Nowhere;
        impl UdpSend for Nowhere {
            type SendManyBuf = ();
            async fn send_to(&self, _: Packet, _: SocketAddr) -> io::Result<()> {
                Err(io::ErrorKind::NetworkUnreachable.into())
            }
        }
        let transport = NotesRequests {
            inner: Nowhere,
            requests: Requests::new(),
        };
        let waits = || {
            transport
                .requests
                .waiting(transport.requests.now())
                .is_some()
        };
        let to = SocketAddr::from(([127, 0, 0, 1], 9));
        for (packet, expected) in [(b"data".to_vec(), false), (request(), true)] {
            let packet = Packet::copy_from(packet.as_slice());
            transport.clone().send_to(packet, to).await.unwrap_err();
            assert_eq!(waits(), expected);
        }
    }
}
