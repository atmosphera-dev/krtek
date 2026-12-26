//! Capture-owned projection state. The alias and ordered list confer no I/O authority.

use std::{
    net::IpAddr,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
};

pub(super) use krtek_dns::attempts::{SYSTEM_DEADLINE, ordered_exchange, retryable_io};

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

#[cfg(test)]
#[path = "managed_tests.rs"]
mod tests;
