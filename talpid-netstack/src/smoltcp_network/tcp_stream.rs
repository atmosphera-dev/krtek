//! A TCP stream backed by a smoltcp TCP socket, surfaced to async consumers as
//! [`AsyncRead`]/[`AsyncWrite`].

use bytes::{Buf, BytesMut};
use std::{
    io,
    pin::Pin,
    sync::{Arc, Mutex},
    task::{Context, Poll, ready},
    time::Instant,
};
use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    sync::{Notify, mpsc},
};
use tokio_util::sync::PollSender;

/// A TCP stream backed by a smoltcp TCP socket.
///
/// Implements [`AsyncRead`] and [`AsyncWrite`]
pub struct SmoltcpTcpStream {
    /// Channel on which data from upstream TCP peer is delivered
    pub(super) upstream_rx: mpsc::Receiver<io::Result<BytesMut>>,
    /// Channel used to deliver data to upstream TCP peer
    // PollSender's reservation future is Send but not Sync. Keep exclusive
    // access even when Hickory requires sharing the enclosing stream type.
    upstream_tx: Mutex<PollSender<Vec<u8>>>,
    /// Notifies smoltcp's _device_ about new writes to [`Self::upstream_tx`]
    notify: Arc<Notify>,
    /// Buffer received bytes
    read_buf: BytesMut,
    /// Traffic counters. Enabled by [`Self::log_stats_on_drop`].
    stats: Option<Stats>,
    storage: super::Storage,
}

/// Traffic counters for a stream, logged when it is dropped.
struct Stats {
    rx_bytes: u64,
    tx_bytes: u64,
    start_time: Instant,
}

impl SmoltcpTcpStream {
    /// Create a stream over the channels wired to an active smoltcp TCP socket.
    pub(super) fn new(
        read_rx: mpsc::Receiver<io::Result<BytesMut>>,
        write_tx: mpsc::Sender<Vec<u8>>,
        notify: Arc<Notify>,
        storage: super::Storage,
    ) -> Self {
        Self {
            upstream_rx: read_rx,
            upstream_tx: Mutex::new(PollSender::new(write_tx)),
            notify,
            read_buf: BytesMut::new(),
            stats: None,
            storage,
        }
    }

    /// Begin counting bytes received and sent on this stream. Log when dropped.
    pub(crate) fn log_stats_on_drop(mut self) -> Self {
        self.stats = Some(Stats {
            rx_bytes: 0,
            tx_bytes: 0,
            start_time: Instant::now(),
        });
        self
    }
}

impl Drop for SmoltcpTcpStream {
    fn drop(&mut self) {
        if self.storage.is_some() {
            self.upstream_rx.close();
            self.notify.notify_one();
        }
        if let Some(stats) = &self.stats {
            log::debug!(
                "smoltcp TCP stream closed. RX: {} bytes, TX: {} bytes, duration: {:?}",
                stats.rx_bytes,
                stats.tx_bytes,
                stats.start_time.elapsed(),
            );
        }
    }
}

impl AsyncRead for SmoltcpTcpStream {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let this = self.get_mut();

        // Return buffered data first
        if !this.read_buf.is_empty() {
            let n = std::cmp::min(buf.remaining(), this.read_buf.len());
            buf.put_slice(&this.read_buf.split_to(n));
            return Poll::Ready(Ok(()));
        }

        match this.upstream_rx.poll_recv(cx) {
            Poll::Ready(Some(Ok(mut data))) => {
                // Freed a slot in the read channel; wake the poll loop so it can
                // promptly refill it from smoltcp's receive buffer rather than
                // waiting for the next inbound packet or poll-delay tick.
                this.notify.notify_one();
                if let Some(stats) = &mut this.stats {
                    stats.rx_bytes += u64::try_from(data.len()).unwrap();
                }
                let n = std::cmp::min(buf.remaining(), data.len());
                buf.put_slice(&data[..n]);
                // `read_buf` is empty here (we only poll the channel once it is),
                // so retain any tail by moving the buffer rather than copying it.
                data.advance(n);
                if !data.is_empty() {
                    this.read_buf = data;
                }
                Poll::Ready(Ok(()))
            }
            Poll::Ready(Some(Err(e))) => Poll::Ready(Err(e)),
            Poll::Ready(None) => Poll::Ready(Err(broken_pipe())),
            Poll::Pending => Poll::Pending,
        }
    }
}

impl AsyncWrite for SmoltcpTcpStream {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let this = self.get_mut();

        if buf.is_empty() {
            return Poll::Ready(Ok(0));
        }
        let sender = this
            .upstream_tx
            .get_mut()
            .expect("exclusive TCP write access");
        ready!(sender.poll_reserve(cx)).map_err(|_| broken_pipe())?;
        let n = if this.storage.is_some() {
            buf.len().min(super::poll_loop::HOME_TCP_CHUNK)
        } else {
            buf.len()
        };
        sender
            .send_item(buf[..n].to_vec())
            .map_err(|_| broken_pipe())?;
        this.notify.notify_one();
        if let Some(stats) = &mut this.stats {
            stats.tx_bytes += u64::try_from(n).unwrap();
        }
        Poll::Ready(Ok(n))
    }

    fn poll_flush(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        // Writes are handed off to the channel synchronously in `poll_write`;
        // there is nothing buffered in the stream itself to flush.
        Poll::Ready(Ok(()))
    }

    fn poll_shutdown(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        // Dropping the sender closes the write half; the poll loop observes the
        // closed channel and closes the smoltcp socket.
        self.get_mut()
            .upstream_tx
            .get_mut()
            .expect("exclusive TCP shutdown access")
            .close();
        Poll::Ready(Ok(()))
    }
}

fn broken_pipe() -> io::Error {
    io::Error::new(io::ErrorKind::BrokenPipe, "connection closed")
}
