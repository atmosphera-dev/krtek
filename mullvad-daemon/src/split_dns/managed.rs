//! Capture-owned projection state. The alias and ordered list confer no I/O authority.

use std::{
    future::Future,
    io,
    net::IpAddr,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
    time::Duration,
};

use super::transport::ExchangeError;

pub(super) const SYSTEM_DEADLINE: Duration = Duration::from_secs(5);

pub(super) struct ManagedResolvers {
    pub(super) alias: IpAddr,
    pub(super) addresses: Box<[IpAddr]>,
    live: AtomicBool,
    dot_first: AtomicUsize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct DotAttempt {
    cursor: usize,
    offset: usize,
}

impl ManagedResolvers {
    pub(super) fn new(alias: IpAddr, addresses: &[IpAddr]) -> Self {
        Self {
            alias,
            addresses: addresses.into(),
            live: AtomicBool::new(true),
            dot_first: AtomicUsize::new(0),
        }
    }

    pub(super) fn current(&self) -> bool {
        self.live.load(Ordering::Acquire)
    }

    pub(super) fn retire(&self) {
        self.live.store(false, Ordering::Release);
    }

    pub(super) fn dot_order(&self) -> impl Iterator<Item = (DotAttempt, IpAddr)> + '_ {
        let cursor = self.dot_first.load(Ordering::Acquire);
        let count = self.addresses.len();
        let first = cursor.checked_rem(count).unwrap_or_default();
        self.addresses
            .iter()
            .copied()
            .cycle()
            .skip(first)
            .take(count)
            .enumerate()
            .map(move |(offset, peer)| (DotAttempt { cursor, offset }, peer))
    }

    pub(super) fn dot_failed(&self, attempt: DotAttempt) {
        // Skip any earlier ineligible entries. An old concurrent failure cannot
        // move a newer cursor, even once it wraps around the real resolver list.
        if let Some(next) = attempt.cursor.checked_add(attempt.offset + 1) {
            let _ = self.dot_first.compare_exchange(
                attempt.cursor,
                next,
                Ordering::AcqRel,
                Ordering::Acquire,
            );
        }
    }
}

fn retryable(error: &ExchangeError) -> bool {
    match error {
        ExchangeError::Io(error) => retryable_io(error),
        ExchangeError::Transport(hickory_net::NetError::Io(error)) => retryable_io(error),
        ExchangeError::Closed | ExchangeError::Transport(hickory_net::NetError::Timeout) => true,
        _ => false,
    }
}

pub(super) fn retryable_io(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::TimedOut
            | io::ErrorKind::ConnectionRefused
            | io::ErrorKind::ConnectionReset
            | io::ErrorKind::ConnectionAborted
            | io::ErrorKind::HostUnreachable
            | io::ErrorKind::NetworkUnreachable
            | io::ErrorKind::UnexpectedEof
    )
}

/// An answer (including a negative answer, SERVFAIL or TC) is terminal. A bad
/// reply or local admission failure is not evidence that a resolver timed out.
/// Keep one serial attempt in flight and test the pinned lane after every await.
pub(super) async fn ordered_exchange<T, R, F: Future<Output = Result<R, ExchangeError>>>(
    candidates: impl IntoIterator<Item = T>,
    current: impl Fn() -> bool,
    mut exchange: impl FnMut(T) -> F,
) -> Result<Option<R>, ExchangeError> {
    for candidate in candidates {
        if !current() {
            return Err(ExchangeError::Closed);
        }
        let result = tokio::time::timeout(SYSTEM_DEADLINE, exchange(candidate)).await;
        if !current() {
            return Err(ExchangeError::Closed);
        }
        match result {
            Ok(Ok(reply)) => return Ok(Some(reply)),
            Ok(Err(error)) if !retryable(&error) => return Err(error),
            Ok(Err(_)) | Err(_) => {}
        }
    }
    if current() {
        Ok(None)
    } else {
        Err(ExchangeError::Closed)
    }
}

#[cfg(test)]
#[path = "managed_tests.rs"]
mod tests;
