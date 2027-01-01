//! Asking the kernel about links, addresses, routes and rules, and hearing about their changes.
//!
//! Never over the same connection. The kernel drops what doesn't fit into a connection's buffer, also
//! the answer to a request, and whoever waits for that one waits for ever. It also tells about a change
//! with the number of the request that caused it, so another program's change can be taken for the
//! answer. Nothing of that happens where only answers arrive: the kernel gives them one at a time.
#![cfg(target_os = "linux")]

mod changes;
mod listener;

pub use changes::{Change, Changes, changes};
pub use listener::Listener;

use futures::{Stream, StreamExt};
use netlink_packet_core::{ErrorMessage, NetlinkMessage, NetlinkPayload};
use netlink_packet_route::RouteNetlinkMessage;
use rtnetlink::{Error, Handle};
use std::{io, num::NonZeroI32, time::Duration};

/// The kernel answers at once, unless something else holds its network settings.
pub const LONGEST_ANSWER: Duration = Duration::from_secs(10);

/// A connection for requests. It ends with the last handle. Every request belongs into [`answer`].
///
/// Has to be called inside a Tokio runtime.
pub fn connection_for_requests() -> io::Result<Handle> {
    let (connection, handle, _) = rtnetlink::new_connection()?;
    tokio::spawn(connection);
    Ok(handle)
}

/// What the kernel answers to `request`. No answer is an error (`ETIMEDOUT`): nobody knows then whether
/// it has done what it was asked for.
pub async fn answer<T>(request: impl Future<Output = Result<T, Error>>) -> Result<T, Error> {
    let answered = tokio::time::timeout(LONGEST_ANSWER, request).await;
    answered.unwrap_or_else(|_| {
        let mut message = ErrorMessage::default();
        message.code = NonZeroI32::new(-libc::ETIMEDOUT);
        Err(Error::NetlinkError(message))
    })
}

/// For a request that is only confirmed.
pub async fn confirmation(
    mut answers: impl Stream<Item = NetlinkMessage<RouteNetlinkMessage>> + Unpin,
) -> Result<(), Error> {
    answer(async {
        while let Some(message) = answers.next().await {
            if let NetlinkPayload::Error(error) = message.payload {
                return Err(Error::NetlinkError(error));
            }
        }
        Ok(())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn no_answer_is_an_error() {
        let asked = tokio::time::Instant::now();
        let Err(Error::NetlinkError(error)) = answer::<()>(std::future::pending()).await else {
            panic!("an answer from nowhere");
        };
        assert_eq!(error.raw_code(), -libc::ETIMEDOUT);
        assert!(asked.elapsed() >= LONGEST_ANSWER);
        assert!(confirmation(futures::stream::pending()).await.is_err());
        assert!(answer(async { Ok(1) }).await.is_ok_and(|one| one == 1));
    }
}
