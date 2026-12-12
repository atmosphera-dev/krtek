//! A selected Home path, independent of how that path reaches the user's DNS.
//!
//! Message routing has no Local grant, physical network or socket-preparation
//! capability. A path issues one irreversible query lease;
//! the consumer retains it through final emission and checks `current` there.
//! No available path is an error, never permission to use ordinary DNS.

use std::{future::Future, io, net::SocketAddr, pin::Pin, time::Duration};

use hickory_proto::op::{DnsResponse, Message};
use talpid_lan_forwarder::ReceiveScope;
use talpid_types::relay_flow::{RelayCapture, RelaySocketContext};

use super::transport::{ExchangeError, Protocol};
use crate::local_delivery::home_dns::DnsInput;

pub(crate) type PathFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

pub(crate) trait HomeDnsPath: Send + Sync {
    /// Only paths needing an exact carrier pin override this. `Some(Err)` is
    /// an admitted failure, never a request to try the direct path later.
    fn pin_udp(
        &self,
        _: &DnsInput,
        _: SocketAddr,
        _: &RelayCapture,
    ) -> Option<Result<Box<dyn HomeDnsQuery>, ExchangeError>> {
        None
    }

    /// Selected tunnel TCP pins one attempt for each classified message.
    fn pin_tcp(
        &self,
        _: &DnsInput,
        _: SocketAddr,
        _: &RelayCapture,
    ) -> Option<Result<Box<dyn HomeDnsQuery>, ExchangeError>> {
        None
    }

    /// `client` is the original captured source, not an upstream bind request.
    /// The path selects its configured Home resolver and authorizes the request.
    fn authorize(
        &self,
        input: &DnsInput,
        client: SocketAddr,
        protocol: Protocol,
    ) -> Result<Box<dyn HomeDnsQuery>, ExchangeError>;

    /// Join path-owned preparation work before releasing the capture owner.
    /// Cancelling this future must not lose that ownership.
    fn close(&self) -> PathFuture<'_, io::Result<()>>;
}

pub(crate) trait HomeDnsQuery: Send + Sync {
    fn output_fence(&self) -> Option<(&RelaySocketContext, &ReceiveScope)> {
        None
    }
    fn current(&self) -> bool;
    fn retired(&self) -> PathFuture<'_, ()>;
    fn exchange(
        &self,
        timeout: Duration,
        message: Message,
    ) -> PathFuture<'_, Result<DnsResponse, ExchangeError>>;

    /// Only a pinned UDP lease can start TCP recovery without a new admission.
    fn retry_tcp(
        &self,
        _: Duration,
        _: Message,
    ) -> PathFuture<'_, Result<DnsResponse, ExchangeError>> {
        Box::pin(std::future::ready(Err(ExchangeError::Closed)))
    }
}
