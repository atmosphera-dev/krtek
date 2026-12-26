//! Run 11's Home path: existing eligible Local delivery, never an Ordinary exit.

use std::{io, net::SocketAddr, sync::Arc};

use hickory_proto::op::{DnsResponse, Message};
#[cfg(any(target_os = "android", test))]
use krtek_private_paths::{ListedPath, listed_path};
#[cfg(any(target_os = "android", test))]
use mullvad_types::settings::local_network_access::split_dns::TunnelDnsAssociation;
use talpid_lan_forwarder::{Refused, Transport};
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

    #[cfg(any(target_os = "android", test))]
    fn pin_configured(
        &self,
        input: &DnsInput,
        client: SocketAddr,
        protocol: Protocol,
        pin_tunnel: impl FnOnce(
            TunnelDnsAssociation,
            std::net::IpAddr,
        ) -> Result<Box<dyn HomeDnsQuery>, ExchangeError>,
    ) -> Option<Result<Box<dyn HomeDnsQuery>, ExchangeError>> {
        let (mode, association, resolver) = input.tunnel()?;
        let path = listed_path(
            mode,
            || self.local_grant(input, client, protocol),
            |refusal| *refusal == Refused::Denied,
        );
        Some(match path {
            ListedPath::Local(grant) => self.local_query(grant),
            ListedPath::WireGuard => pin_tunnel(association, resolver),
            ListedPath::Failed(refusal) => Err(local_refusal(refusal)),
        })
    }

    #[cfg(target_os = "android")]
    fn pin(
        &self,
        input: &DnsInput,
        client: SocketAddr,
        capture: &talpid_types::relay_flow::RelayCapture,
        protocol: Protocol,
    ) -> Option<Result<Box<dyn HomeDnsQuery>, ExchangeError>> {
        self.pin_configured(input, client, protocol, |association, resolver| {
            let scope = input.scope();
            if !scope.current() || scope.source() != client.ip() {
                return Err(ExchangeError::Closed);
            }
            // Do not take Home intent while holding DeliveryAuthority inputs
            // or the scope fence: committed publication takes the reverse order.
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
        })
    }

    fn local_grant(
        &self,
        input: &DnsInput,
        client: SocketAddr,
        protocol: Protocol,
    ) -> Result<HomeDnsGrant, Refused> {
        let transport = match protocol {
            Protocol::Udp => Transport::Udp,
            Protocol::Tcp => Transport::Tcp,
        };
        self.authority
            .home_dns_authorize_configured(input, client, transport, &*self.buffers)
    }

    fn local_query(&self, grant: HomeDnsGrant) -> Result<Box<dyn HomeDnsQuery>, ExchangeError> {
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
}

fn local_refusal(error: Refused) -> ExchangeError {
    io::Error::other(format!("Home path refused: {error:?}")).into()
}

impl HomeDnsPath for LocalHomeDnsPath {
    #[cfg(target_os = "android")]
    fn pin_udp(
        &self,
        input: &DnsInput,
        client: SocketAddr,
        capture: &talpid_types::relay_flow::RelayCapture,
    ) -> Option<Result<Box<dyn HomeDnsQuery>, ExchangeError>> {
        self.pin(input, client, capture, Protocol::Udp)
    }

    #[cfg(target_os = "android")]
    fn pin_tcp(
        &self,
        input: &DnsInput,
        client: SocketAddr,
        capture: &talpid_types::relay_flow::RelayCapture,
    ) -> Option<Result<Box<dyn HomeDnsQuery>, ExchangeError>> {
        self.pin(input, client, capture, Protocol::Tcp)
    }

    fn authorize(
        &self,
        input: &DnsInput,
        client: SocketAddr,
        protocol: Protocol,
    ) -> Result<Box<dyn HomeDnsQuery>, ExchangeError> {
        let grant = self
            .local_grant(input, client, protocol)
            .map_err(local_refusal)?;
        self.local_query(grant)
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
    fn probe_path(
        &self,
    ) -> Option<(
        SocketAddr,
        Option<&mullvad_types::settings::local_network_access::eligibility::NetworkLease>,
    )> {
        Some((self.lease.peer(), None))
    }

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

    fn exchange(&self, message: Message) -> PathFuture<'_, Result<DnsResponse, ExchangeError>> {
        match self.protocol {
            Protocol::Udp => Box::pin(super::transport::exchange_home_udp(
                message,
                self.lease.udp_payload_limit(),
                |bytes| self.lease.exchange(bytes, &*self.buffers),
            )),
            Protocol::Tcp => self.tcp(message),
        }
    }

    fn retry_tcp(&self, message: Message) -> PathFuture<'_, Result<DnsResponse, ExchangeError>> {
        self.tcp(message)
    }
}

#[cfg(target_os = "android")]
impl TunnelQuery {
    fn tcp(&self, message: Message) -> PathFuture<'_, Result<DnsResponse, ExchangeError>> {
        Box::pin(super::transport::exchange_home_tcp(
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
    #[cfg(target_os = "android")]
    fn probe_path(
        &self,
    ) -> Option<(
        SocketAddr,
        Option<&mullvad_types::settings::local_network_access::eligibility::NetworkLease>,
    )> {
        Some((self.grant.destination(), Some(self.grant.physical())))
    }

    fn retry_on_pinned_lease(&self) -> bool {
        false
    }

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

    fn exchange(&self, message: Message) -> PathFuture<'_, Result<DnsResponse, ExchangeError>> {
        Box::pin(async move {
            let protocol = match self.grant.transport() {
                Transport::Udp => Protocol::Udp,
                Transport::Tcp => Protocol::Tcp,
            };
            self.runtime.exchange(protocol, message).await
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
