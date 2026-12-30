//! A connection that only hears what the kernel tells by itself.

use netlink_sys::{Socket, SocketAddr};
use std::io;
use tokio::io::{Interest, unix::AsyncFd};

/// The kernel drops what doesn't fit. That is an error of [`Listener::receive`].
pub struct Listener(AsyncFd<Socket>);

impl Listener {
    /// An overflow alone is one, too: the kernel can report it when nothing is left to be read, and it
    /// tells nothing more until somebody reads. `TokioSocket` would wait for ever then.
    const EVENTS: Interest = Interest::READABLE.add(Interest::ERROR);

    /// `protocol` is one of `netlink_sys::protocols`, and `groups` has a bit for each group.
    ///
    /// Has to be called inside a Tokio runtime.
    pub fn new(protocol: isize, groups: u32) -> io::Result<Self> {
        let mut socket = Socket::new(protocol)?;
        socket.bind(&SocketAddr::new(0, groups))?;
        socket.set_non_blocking(true)?;
        AsyncFd::with_interest(socket, Self::EVENTS).map(Self)
    }

    pub fn socket_mut(&mut self) -> &mut Socket {
        self.0.get_mut()
    }

    /// The next datagram. After an error, messages may have been dropped. Those from before it are
    /// thrown away, so nothing older comes after it.
    pub async fn receive(&self) -> io::Result<Vec<u8>> {
        loop {
            let mut events = self.0.ready(Self::EVENTS).await?;
            match events.try_io(|socket| socket.get_ref().recv_from_full()) {
                Ok(Ok((datagram, _))) => return Ok(datagram),
                Ok(Err(error)) => {
                    self.discard();
                    return Err(error);
                }
                Err(_nothing_there) => (),
            }
        }
    }

    /// The kernel reports a loss before it gives what was there already, and adds nothing until all
    /// of that is read.
    fn discard(&self) {
        loop {
            match self.0.get_ref().recv_from_full() {
                Ok(_) => (),
                Err(error) if error.raw_os_error() == Some(libc::ENOBUFS) => (),
                Err(_) => return,
            }
        }
    }
}
