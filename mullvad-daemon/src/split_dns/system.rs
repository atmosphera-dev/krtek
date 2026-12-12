//! Partial Ordinary authority, separate from both Home grants and tunnel
//! admission. Every query and I/O reads Android's current lockdown state.
use super::{
    home_io::{Capability, HomeIoOwner, HomeRuntime},
    managed::{DotAttempt, ManagedResolvers, SYSTEM_DEADLINE, ordered_exchange},
    response::failure,
    transport::{self, ExchangeError, Protocol},
};
use hickory_net::runtime::RuntimeProvider;
use hickory_proto::op::{Message, MessageType, ResponseCode};
use std::{
    io,
    net::SocketAddr,
    os::fd::AsRawFd,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use talpid_lan_forwarder::ReceiveScope;
use talpid_tunnel::android_frontend::FrontendPlatform;
use talpid_types::relay_flow::{RelayCapture, RelaySink};

#[cfg(test)]
use std::time::Duration;

pub(super) struct SystemIo {
    platform: Arc<dyn FrontendPlatform>,
    pub(super) partial: Arc<AtomicBool>,
    pub(super) io: HomeIoOwner,
}
impl SystemIo {
    pub(super) fn new(
        platform: Arc<dyn FrontendPlatform>,
        buffers: Arc<dyn talpid_types::relay_flow::RelayBufferAllocator>,
    ) -> Self {
        Self {
            platform,
            partial: Arc::new(AtomicBool::new(false)),
            io: HomeIoOwner::new(buffers),
        }
    }
    pub(super) fn is_partial(&self) -> bool {
        self.partial.load(Ordering::Acquire)
    }
    pub(super) fn authorize(
        &self,
        resolver: SocketAddr,
        tcp: bool,
        scope: ReceiveScope,
        capture: RelayCapture,
    ) -> Result<Arc<SystemQuery>, ExchangeError> {
        SystemQuery::authorize(
            self.platform.clone(),
            resolver,
            tcp,
            scope,
            capture,
            self.partial.clone(),
        )
    }

    /// The alias has no authority of its own. `resolver` must be in the
    /// current physical network's real resolver list, and the client scope
    /// must still prove the exact alias on this capture. Encrypted traffic
    /// cannot use an ambiguity token or a plaintext reply path.
    pub(super) fn authorize_managed_home(
        &self,
        endpoint: SocketAddr,
        alias: std::net::IpAddr,
        resolver: std::net::IpAddr,
        tcp: bool,
        scope: ReceiveScope,
        capture: RelayCapture,
    ) -> Result<Arc<SystemQuery>, ExchangeError> {
        let destination = managed_home_destination(endpoint, alias, resolver, tcp)?;
        SystemQuery::admit(
            self.platform.clone(),
            destination,
            tcp,
            endpoint.ip(),
            scope,
            capture,
            self.partial.clone(),
        )
    }

    pub(super) fn pin_managed_home(
        self: &Arc<Self>,
        endpoint: SocketAddr,
        tcp: bool,
        scope: ReceiveScope,
        capture: RelayCapture,
        resolvers: Arc<ManagedResolvers>,
    ) -> Result<ManagedSystem, ExchangeError> {
        if !resolvers.current() || endpoint.ip() != resolvers.alias {
            return Err(ExchangeError::Closed);
        }
        let mut anchor = resolvers
            .addresses
            .iter()
            .find_map(|&resolver| {
                self.authorize_managed_home(
                    endpoint,
                    resolvers.alias,
                    resolver,
                    tcp,
                    scope.clone(),
                    capture.clone(),
                )
                .ok()
            })
            .map(Ok)
            .unwrap_or_else(|| {
                // Preserve the distinct existing ambiguity reply even when the
                // physical snapshot supplied no addresses. There is no 853 token.
                self.authorize(endpoint, tcp, scope, capture)
                    .and_then(|query| match query.authority {
                        Authority::Ambiguous(_) => Ok(query),
                        Authority::Network(_) => Err(ExchangeError::Closed),
                    })
            })?;
        Arc::get_mut(&mut anchor).expect("new anchor").managed = Some(resolvers.clone());
        Ok(ManagedSystem {
            owner: self.clone(),
            anchor,
            resolvers,
            endpoint,
        })
    }
}

/// Holds one physical-network token and capture sink across all attempts and
/// through the final client reply, including local SERVFAIL after exhaustion.
pub(super) struct ManagedSystem {
    owner: Arc<SystemIo>,
    anchor: Arc<SystemQuery>,
    pub(super) resolvers: Arc<ManagedResolvers>,
    endpoint: SocketAddr,
}

impl ManagedSystem {
    pub(super) fn current(&self) -> bool {
        self.resolvers.current() && self.anchor.current()
    }

    fn candidate(&self, resolver: std::net::IpAddr) -> Option<Arc<SystemQuery>> {
        if !self.current() {
            return None;
        }
        let mut query = self
            .owner
            .authorize_managed_home(
                self.endpoint,
                self.resolvers.alias,
                resolver,
                self.anchor.tcp,
                self.anchor.scope.clone(),
                self.anchor.capture.clone(),
            )
            .ok()?;
        Arc::get_mut(&mut query).expect("new candidate").managed = Some(self.resolvers.clone());
        (query.authority == self.anchor.authority && query.sink.same_sink(&self.anchor.sink))
            .then_some(query)
    }

    pub(super) fn dot_resolver(&self) -> Result<(DotAttempt, Arc<SystemQuery>), ExchangeError> {
        if self.endpoint.port() != 853 {
            return Err(ExchangeError::Closed);
        }
        self.resolvers
            .dot_order()
            .find_map(|(index, resolver)| self.candidate(resolver).map(|query| (index, query)))
            .ok_or(ExchangeError::Closed)
    }

    pub(super) async fn connect_dot(
        &self,
        query: &Arc<SystemQuery>,
    ) -> io::Result<super::home_io::HomeTcp> {
        if self.endpoint.port() != 853
            || query.destination.port() != 853
            || !self.current()
            || query.authority != self.anchor.authority
            || query.scope.id() != self.anchor.scope.id()
            || !query.sink.same_sink(&self.anchor.sink)
            || !query
                .managed
                .as_ref()
                .is_some_and(|state| Arc::ptr_eq(state, &self.resolvers))
        {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        self.owner
            .io
            .with_capability(query.clone())?
            .connect_tcp(query.destination, None, None)
            .await
    }

    pub(super) async fn exchange(
        &self,
        bytes: Vec<u8>,
        request: &Message,
    ) -> Result<Vec<u8>, ExchangeError> {
        if self.endpoint.port() != 53 || !self.current() {
            return Err(ExchangeError::Closed);
        }
        if request.metadata.message_type != MessageType::Query {
            return Err(ExchangeError::Malformed);
        }
        if matches!(self.anchor.authority, Authority::Ambiguous(_)) {
            return failure(request, ResponseCode::ServFail);
        }
        let protocol = if self.anchor.tcp {
            Protocol::Tcp
        } else {
            Protocol::Udp
        };
        let candidates = self
            .resolvers
            .addresses
            .iter()
            .copied()
            .filter_map(|resolver| self.candidate(resolver));
        let answer = ordered_exchange(
            candidates,
            || self.current(),
            |query| {
                let bytes = bytes.clone();
                async move {
                    let runtime = self.owner.io.with_capability(query.clone())?;
                    transport::exchange_wire(
                        runtime,
                        query.destination,
                        protocol,
                        None,
                        bytes,
                        request,
                    )
                    .await
                }
            },
        )
        .await?;
        match answer {
            Some(answer) => Ok(answer.as_buffer().to_vec()),
            None => failure(request, ResponseCode::ServFail),
        }
    }
}

fn managed_home_destination(
    endpoint: SocketAddr,
    alias: std::net::IpAddr,
    resolver: std::net::IpAddr,
    tcp: bool,
) -> Result<SocketAddr, ExchangeError> {
    if endpoint.ip() != alias
        || resolver == alias
        || !matches!((endpoint.port(), tcp), (53, _) | (853, true))
    {
        return Err(ExchangeError::Closed);
    }
    Ok(SocketAddr::new(resolver, endpoint.port()))
}

pub(super) struct SystemQuery {
    platform: Arc<dyn FrontendPlatform>,
    authority: Authority,
    destination: SocketAddr,
    tcp: bool,
    scope: ReceiveScope,
    capture: RelayCapture,
    sink: RelaySink,
    partial: Arc<AtomicBool>,
    live: AtomicBool,
    managed: Option<Arc<ManagedResolvers>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Authority {
    Network(i64),
    Ambiguous(i64),
}
impl Capability for SystemQuery {
    fn destination(&self) -> SocketAddr {
        self.destination
    }
    fn permits(&self, tcp: bool) -> bool {
        matches!(self.authority, Authority::Network(_)) && tcp == self.tcp
    }
    fn current(&self) -> bool {
        self.current()
    }
    fn prepare(&self, socket: &socket2::Socket) -> io::Result<()> {
        let Authority::Network(token) = self.authority else {
            return Err(io::ErrorKind::PermissionDenied.into());
        };
        if !self.current() {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        self.platform
            .prepare_system_dns(socket.as_raw_fd(), token)?;
        if self.current() {
            Ok(())
        } else {
            Err(io::ErrorKind::PermissionDenied.into())
        }
    }
}
impl SystemQuery {
    pub(super) fn authorize(
        platform: Arc<dyn FrontendPlatform>,
        resolver: SocketAddr,
        tcp: bool,
        scope: ReceiveScope,
        capture: RelayCapture,
        partial: Arc<AtomicBool>,
    ) -> Result<Arc<Self>, ExchangeError> {
        if resolver.port() != 53 {
            return Err(ExchangeError::Closed);
        }
        Self::admit(
            platform,
            resolver,
            tcp,
            resolver.ip(),
            scope,
            capture,
            partial,
        )
    }

    fn admit(
        platform: Arc<dyn FrontendPlatform>,
        resolver: SocketAddr,
        tcp: bool,
        app_destination: std::net::IpAddr,
        scope: ReceiveScope,
        capture: RelayCapture,
        partial: Arc<AtomicBool>,
    ) -> Result<Arc<Self>, ExchangeError> {
        let mut destination = resolver;
        let authority = if let Some(snapshot) = platform.system_dns() {
            if !snapshot.dns_servers.contains(&resolver.ip()) {
                return Err(ExchangeError::Closed);
            }
            if let SocketAddr::V6(address) = &mut destination
                && address.ip().is_unicast_link_local()
            {
                let index = u32::try_from(snapshot.interface_index)
                    .ok()
                    .filter(|index| *index != 0)
                    .ok_or(ExchangeError::Closed)?;
                address.set_scope_id(index);
            }
            Authority::Network(snapshot.token)
        } else {
            let token = platform.system_dns_failure_token();
            if token <= 0 || resolver.port() != 53 {
                return Err(ExchangeError::Closed);
            }
            Authority::Ambiguous(token)
        };
        let sink = capture.sink().ok_or(ExchangeError::Closed)?;
        if scope.destination() != app_destination
            || !sink.identity().sources.contains(scope.source())
        {
            return Err(ExchangeError::Closed);
        }
        let query = Arc::new(Self {
            platform,
            authority,
            destination,
            tcp,
            scope,
            capture,
            sink,
            partial,
            live: AtomicBool::new(true),
            managed: None,
        });
        if query.current() {
            Ok(query)
        } else {
            Err(ExchangeError::Closed)
        }
    }
    pub(super) fn current(&self) -> bool {
        let current = self.live.load(Ordering::Acquire)
            && self.partial.load(Ordering::Acquire)
            && self.managed.as_ref().is_none_or(|state| state.current())
            && self.scope.current()
            && self.capture.current()
            && self
                .capture
                .sink()
                .is_some_and(|sink| sink.same_sink(&self.sink))
            && match self.authority {
                Authority::Network(token) => self.platform.system_dns_current(token),
                Authority::Ambiguous(token) => self.platform.system_dns_failure_token() == token,
            };
        if !current {
            self.live.store(false, Ordering::Release);
        }
        current
    }

    pub(super) fn peer(&self) -> SocketAddr {
        self.destination
    }
    pub(super) async fn exchange(
        self: &Arc<Self>,
        owner: &HomeIoOwner,
        bytes: Vec<u8>,
    ) -> Result<Vec<u8>, ExchangeError> {
        if self.destination.port() != 53 || !self.current() {
            return Err(ExchangeError::Closed);
        }
        if matches!(self.authority, Authority::Ambiguous(_)) {
            let request = transport::decode_message(&bytes)?;
            if request.metadata.message_type != MessageType::Query {
                return Err(ExchangeError::Malformed);
            }
            let bytes = failure(&request, ResponseCode::ServFail)?;
            return if self.current() {
                Ok(bytes)
            } else {
                Err(ExchangeError::Closed)
            };
        }
        let runtime: HomeRuntime = owner.with_capability(self.clone())?;
        let reply = transport::exchange_bytes(
            runtime,
            self.destination,
            if self.tcp {
                Protocol::Tcp
            } else {
                Protocol::Udp
            },
            SYSTEM_DEADLINE,
            bytes,
        )
        .await?;
        if !self.current() {
            return Err(ExchangeError::Closed);
        }
        Ok(reply.as_buffer().to_vec())
    }
}

#[cfg(test)]
#[path = "system_tests.rs"]
pub(crate) mod tests;
