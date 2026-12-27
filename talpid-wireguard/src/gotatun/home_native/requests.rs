//! Whether the server is still there.
//!
//! The engine only tells when a handshake succeeds, never that nobody answers any more. But a
//! server that is there answers every request for a handshake, so the time that a request has
//! been waiting says it.

use std::{
    io,
    net::SocketAddr,
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

use gotatun::{
    packet::Packet,
    udp::{UdpSend, UdpTransportFactory, UdpTransportFactoryParams},
};

/// The engine repeats a request about every five seconds. One that gets lost is no reason to
/// doubt the server.
const DOUBT_AFTER: Duration = Duration::from_secs(12);
/// The engine stops asking after 90 seconds, and only starts again with a packet to send.
const GIVEN_UP_AFTER: Duration = Duration::from_secs(90);

const REQUEST_TYPE: [u8; 4] = [1, 0, 0, 0];
const REQUEST_SIZE: usize = 148;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Server {
    /// Nothing says that it is gone. It may not have been asked for a long time.
    Answers,
    IsSilent,
    /// It is silent, and the engine no longer asks.
    IsGivenUp,
}

/// Since when a request has been waiting for its answer.
#[derive(Clone, Default)]
pub(super) struct Requests(Arc<Mutex<Option<Instant>>>);

impl Requests {
    fn sent(&self, now: Instant) {
        self.waiting_since(|since| *since.get_or_insert(now));
    }

    /// There was a new handshake.
    pub(super) fn answered(&self) {
        self.waiting_since(|since| *since = None);
    }

    pub(super) fn server(&self, now: Instant) -> Server {
        let waiting = self.waiting_since(|since| since.map(|since| now.duration_since(since)));
        match waiting {
            Some(waiting) if waiting >= GIVEN_UP_AFTER => Server::IsGivenUp,
            Some(waiting) if waiting >= DOUBT_AFTER => Server::IsSilent,
            _ => Server::Answers,
        }
    }

    fn waiting_since<T>(&self, use_it: impl FnOnce(&mut Option<Instant>) -> T) -> T {
        use_it(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// `packet` as the engine makes it, before AmneziaWG changes how it looks.
pub(super) fn is_request(packet: &[u8]) -> bool {
    packet.len() == REQUEST_SIZE && packet.starts_with(&REQUEST_TYPE)
}

/// A transport that notes the requests which go through it.
pub(super) struct NotesRequests<U> {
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
            self.requests.sent(Instant::now());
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
        let requests = Requests::default();
        let start = Instant::now();
        let after = |seconds| start + Duration::from_secs(seconds);
        assert_eq!(requests.server(after(1000)), Server::Answers, "not asked");

        for seconds in [0, 5, 10, 15] {
            requests.sent(after(seconds));
        }
        assert_eq!(requests.server(after(11)), Server::Answers);
        assert_eq!(requests.server(after(12)), Server::IsSilent);
        assert_eq!(requests.server(after(89)), Server::IsSilent);
        assert_eq!(requests.server(after(90)), Server::IsGivenUp);

        requests.answered();
        assert_eq!(requests.server(after(1000)), Server::Answers);
        requests.sent(after(1000));
        assert_eq!(requests.server(after(1011)), Server::Answers);
        assert_eq!(requests.server(after(1012)), Server::IsSilent);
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
            requests: Requests::default(),
        };
        let server = || {
            let later = Instant::now() + DOUBT_AFTER;
            transport.requests.server(later)
        };
        let to = SocketAddr::from(([127, 0, 0, 1], 9));
        for (packet, expected) in [
            (b"data".to_vec(), Server::Answers),
            (request(), Server::IsSilent),
        ] {
            let packet = Packet::copy_from(packet.as_slice());
            transport.clone().send_to(packet, to).await.unwrap_err();
            assert_eq!(server(), expected);
        }
    }
}
