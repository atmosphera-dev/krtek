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
use tokio::time::{Instant, sleep_until};

use super::transport::{ExchangeError, Protocol};
use crate::local_delivery::home_dns::DnsInput;

pub(crate) type PathFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// One upstream budget per captured Home DNS message, including any UDP-to-TCP
/// retry. Leave time for SERVFAIL to reach clients that wait only a few seconds.
pub(super) struct HomeDeadline(Instant);

impl HomeDeadline {
    pub(super) fn new() -> Self {
        Self(Instant::now() + Duration::from_secs(2))
    }

    pub(super) fn instant(&self) -> Instant {
        self.0
    }

    pub(super) async fn run<T>(
        &self,
        exchange: impl Future<Output = Result<T, ExchangeError>>,
    ) -> Result<T, ExchangeError> {
        let expired = || Err(io::Error::from(io::ErrorKind::TimedOut).into());
        if Instant::now() >= self.0 {
            return expired();
        }
        tokio::select! {
            biased;
            _ = sleep_until(self.0) => expired(),
            result = exchange => if Instant::now() < self.0 { result } else { expired() },
        }
    }
}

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
    #[cfg(target_os = "android")]
    fn probe_path(
        &self,
    ) -> Option<(
        SocketAddr,
        Option<&mullvad_types::settings::local_network_access::eligibility::NetworkLease>,
    )> {
        None
    }

    fn output_fence(&self) -> Option<(&RelaySocketContext, &ReceiveScope)> {
        None
    }
    fn current(&self) -> bool;
    fn retired(&self) -> PathFuture<'_, ()>;
    fn exchange(&self, message: Message) -> PathFuture<'_, Result<DnsResponse, ExchangeError>>;

    /// A pinned Local UDP query still needs a separate Local TCP grant. A
    /// tunnel retry must stay on the very same carrier lease.
    fn retry_on_pinned_lease(&self) -> bool {
        true
    }

    /// Only a pinned UDP lease can start TCP recovery without a new admission.
    fn retry_tcp(&self, _: Message) -> PathFuture<'_, Result<DnsResponse, ExchangeError>> {
        Box::pin(std::future::ready(Err(ExchangeError::Closed)))
    }
}
