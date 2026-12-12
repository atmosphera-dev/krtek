//! Run 11's Home path: existing eligible Local delivery, never an Ordinary exit.

use std::{io, net::SocketAddr, sync::Arc, time::Duration};

use hickory_proto::op::{DnsResponse, Message};
use talpid_lan_forwarder::Transport;
use talpid_types::relay_flow::RelayBufferAllocator;

use crate::local_delivery::{
    DeliveryAuthority,
    home_dns::{DnsInput, HomeDnsGrant},
};

use super::{
    home_io::HomeIoOwner,
    home_path::{HomeDnsPath, HomeDnsQuery, PathFuture},
    transport::{ExchangeError, Protocol},
};

pub(super) struct LocalHomeDnsPath {
    authority: Arc<DeliveryAuthority>,
    buffers: Arc<dyn RelayBufferAllocator>,
    io: HomeIoOwner,
    #[cfg(target_os = "android")]
    tunnel: Option<Arc<crate::local_network::home::HomePolicy>>,
}

impl LocalHomeDnsPath {
    pub(super) fn new(
        authority: Arc<DeliveryAuthority>,
        buffers: Arc<dyn RelayBufferAllocator>,
    ) -> Self {
        Self {
            authority,
            io: HomeIoOwner::new(buffers.clone()),
            buffers,
            #[cfg(target_os = "android")]
            tunnel: None,
        }
    }

    #[cfg(target_os = "android")]
    pub(super) fn with_tunnel(
        mut self,
        tunnel: Arc<crate::local_network::home::HomePolicy>,
    ) -> Self {
        self.tunnel = Some(tunnel);
        self
    }
    #[cfg(target_os = "android")]
    fn pin_tunnel(
        &self,
        input: &DnsInput,
        client: SocketAddr,
        capture: &talpid_types::relay_flow::RelayCapture,
        protocol: Protocol,
    ) -> Option<Result<Box<dyn HomeDnsQuery>, ExchangeError>> {
        let (association, resolver) = input.tunnel()?;
        Some((|| {
            let scope = input.scope();
            if !scope.current() || scope.source() != client.ip() {
                return Err(ExchangeError::Closed);
            }
            // Do not take Home intent while holding DeliveryAuthority inputs
            // or the scope fence: committed publication takes the reverse order.
            let resolver = resolver.ok_or(ExchangeError::Closed)?;
            let lease = self
                .tunnel
                .as_ref()
                .and_then(|home| home.pin_dns(association, resolver, capture))
                .ok_or(ExchangeError::Closed)?;
            let storage = self
                .buffers
                .try_reserve(size_of::<TunnelQuery>() + 4096)
                .map_err(|_| io::Error::from(io::ErrorKind::OutOfMemory))?;
            if !scope.current() || !lease.context().current() {
                return Err(ExchangeError::Closed);
            }
            Ok(Box::new(TunnelQuery {
                lease,
                protocol,
                scope: scope.clone(),
                authority: self.authority.clone(),
                buffers: self.buffers.clone(),
                _storage: storage,
            }) as Box<dyn HomeDnsQuery>)
        })())
    }
}

impl HomeDnsPath for LocalHomeDnsPath {
    #[cfg(target_os = "android")]
    fn pin_udp(
        &self,
        input: &DnsInput,
        client: SocketAddr,
        capture: &talpid_types::relay_flow::RelayCapture,
    ) -> Option<Result<Box<dyn HomeDnsQuery>, ExchangeError>> {
        self.pin_tunnel(input, client, capture, Protocol::Udp)
    }

    #[cfg(target_os = "android")]
    fn pin_tcp(
        &self,
        input: &DnsInput,
        client: SocketAddr,
        capture: &talpid_types::relay_flow::RelayCapture,
    ) -> Option<Result<Box<dyn HomeDnsQuery>, ExchangeError>> {
        self.pin_tunnel(input, client, capture, Protocol::Tcp)
    }

    fn authorize(
        &self,
        input: &DnsInput,
        client: SocketAddr,
        protocol: Protocol,
    ) -> Result<Box<dyn HomeDnsQuery>, ExchangeError> {
        let transport = match protocol {
            Protocol::Udp => Transport::Udp,
            Protocol::Tcp => Transport::Tcp,
        };
        let grant = self
            .authority
            .home_dns_authorize_configured(input, client, transport, &*self.buffers)
            .map_err(|error| io::Error::other(format!("Home path refused: {error:?}")))?;
        // Owner closure and resource admission are checked before issuing a lease,
        // not delayed until the consumer first polls its exchange future.
        let runtime = self.io.runtime(self.authority.clone(), grant.clone())?;
        Ok(Box::new(LocalQuery {
            authority: self.authority.clone(),
            grant,
            io: self.io.clone(),
            runtime,
        }))
    }

    fn close(&self) -> PathFuture<'_, io::Result<()>> {
        Box::pin(self.io.close())
    }
}

#[cfg(target_os = "android")]
struct TunnelQuery {
    lease: talpid_wireguard::home_tunnel::HomeUdpLease,
    protocol: Protocol,
    scope: talpid_lan_forwarder::ReceiveScope,
    authority: Arc<DeliveryAuthority>,
    buffers: Arc<dyn RelayBufferAllocator>,
    _storage: Arc<dyn talpid_types::relay_flow::RelayBufferReservation>,
}

#[cfg(target_os = "android")]
impl HomeDnsQuery for TunnelQuery {
    fn output_fence(
        &self,
    ) -> Option<(
        &talpid_types::relay_flow::RelaySocketContext,
        &talpid_lan_forwarder::ReceiveScope,
    )> {
        Some((self.lease.context(), &self.scope))
    }

    fn current(&self) -> bool {
        self.lease.context().current() && self.scope.current()
    }

    fn retired(&self) -> PathFuture<'_, ()> {
        Box::pin(async move {
            let mut updates = self.authority.subscribe();
            while self.current() {
                tokio::select! {
                    _ = self.lease.cancelled() => return,
                    result = updates.changed() => if result.is_err() { return; },
                }
            }
        })
    }

    fn exchange(
        &self,
        timeout: Duration,
        message: Message,
    ) -> PathFuture<'_, Result<DnsResponse, ExchangeError>> {
        match self.protocol {
            Protocol::Udp => Box::pin(super::transport::exchange_home_udp(
                timeout,
                message,
                self.lease.udp_payload_limit(),
                |bytes| self.lease.exchange(bytes, &*self.buffers),
            )),
            Protocol::Tcp => self.tcp(timeout, message),
        }
    }

    fn retry_tcp(
        &self,
        timeout: Duration,
        message: Message,
    ) -> PathFuture<'_, Result<DnsResponse, ExchangeError>> {
        self.tcp(timeout, message)
    }
}

#[cfg(target_os = "android")]
impl TunnelQuery {
    fn tcp(
        &self,
        timeout: Duration,
        message: Message,
    ) -> PathFuture<'_, Result<DnsResponse, ExchangeError>> {
        Box::pin(super::transport::exchange_home_tcp(
            timeout,
            message,
            self.lease.peer(),
            self.lease.connect_tcp(&*self.buffers),
        ))
    }
}

struct LocalQuery {
    authority: Arc<DeliveryAuthority>,
    grant: HomeDnsGrant,
    io: HomeIoOwner,
    // Retain capability admission credit for the entire issued query lifetime.
    runtime: super::home_io::HomeRuntime,
}

impl HomeDnsQuery for LocalQuery {
    fn current(&self) -> bool {
        self.runtime.current() && self.authority.home_dns_current(&self.grant)
    }

    fn retired(&self) -> PathFuture<'_, ()> {
        Box::pin(async move {
            tokio::select! {
                _ = self.io.closed() => {},
                _ = self.authority.home_dns_retired(&self.grant) => {},
            }
        })
    }

    fn exchange(
        &self,
        timeout: Duration,
        message: Message,
    ) -> PathFuture<'_, Result<DnsResponse, ExchangeError>> {
        Box::pin(async move {
            let protocol = match self.grant.transport() {
                Transport::Udp => Protocol::Udp,
                Transport::Tcp => Protocol::Tcp,
            };
            tokio::select! {
                biased;
                _ = self.retired() => Err(io::Error::new(io::ErrorKind::PermissionDenied, "Home path retired").into()),
                result = self.runtime.exchange(protocol, timeout, message) => result,
            }
        })
    }
}

impl Drop for LocalQuery {
    fn drop(&mut self) {
        self.grant.retire();
    }
}

#[cfg(test)]
#[path = "local_path_tests.rs"]
mod tests;
