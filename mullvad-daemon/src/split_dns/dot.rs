//! An opaque, bounded relay for Automatic Private DNS. No TLS or DNS parser.

use futures::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use std::{
    io,
    net::SocketAddr,
    sync::atomic::{AtomicU64, Ordering},
};

pub(super) const COPY_BYTES: usize = 4096;

pub(super) struct FlowLog {
    peer: SocketAddr,
    sent: AtomicU64,
    received: AtomicU64,
}

impl FlowLog {
    pub(super) fn new(peer: SocketAddr) -> Self {
        Self {
            peer,
            sent: 0.into(),
            received: 0.into(),
        }
    }

    pub(super) fn outcome(&self, outcome: &str) {
        log::debug!(
            "managed-home-dot resolver={} outcome={outcome} to_resolver={} from_resolver={}",
            self.peer,
            self.sent.load(Ordering::Relaxed),
            self.received.load(Ordering::Relaxed)
        );
    }

    pub(super) fn received(&self) -> bool {
        self.received.load(Ordering::Relaxed) != 0
    }

    fn forwarded(&self, to_resolver: bool, bytes: usize) {
        let count = if to_resolver {
            &self.sent
        } else {
            &self.received
        };
        let prior = count.fetch_add(bytes as u64, Ordering::Relaxed);
        if prior == 0 {
            self.outcome(if to_resolver {
                "first-upstream-bytes"
            } else {
                "first-downstream-bytes"
            });
        }
    }
}

impl Drop for FlowLog {
    fn drop(&mut self) {
        self.outcome("released");
    }
}

pub(super) async fn relay(
    client: impl AsyncRead + AsyncWrite + Unpin,
    upstream: impl AsyncRead + AsyncWrite + Unpin,
    current: impl Fn() -> bool,
    flow: &FlowLog,
) -> io::Result<()> {
    let (client_read, client_write) = client.split();
    let (upstream_read, upstream_write) = upstream.split();
    futures::try_join!(
        copy(client_read, upstream_write, &current, flow, true),
        copy(upstream_read, client_write, &current, flow, false),
    )?;
    Ok(())
}

async fn copy(
    mut reader: impl AsyncRead + Unpin,
    mut writer: impl AsyncWrite + Unpin,
    current: impl Fn() -> bool,
    flow: &FlowLog,
    to_resolver: bool,
) -> io::Result<()> {
    let check = || {
        current()
            .then_some(())
            .ok_or(io::ErrorKind::PermissionDenied)
    };
    let mut bytes = [0; COPY_BYTES];
    loop {
        check()?;
        let len = reader.read(&mut bytes).await?;
        check()?;
        if len == 0 {
            return writer.close().await;
        }
        let mut remaining = &bytes[..len];
        while !remaining.is_empty() {
            check()?;
            let count = writer.write(remaining).await?;
            if count == 0 {
                return Err(io::ErrorKind::WriteZero.into());
            }
            flow.forwarded(to_resolver, count);
            remaining = &remaining[count..];
        }
        writer.flush().await?;
    }
}

#[cfg(test)]
#[path = "dot_tests.rs"]
mod tests;
