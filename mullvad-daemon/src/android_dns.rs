#![cfg(target_os = "android")]
//! See [AndroidDnsResolver].

use async_trait::async_trait;
use hickory_resolver::Resolver;
use hickory_resolver::config::*;
use mullvad_api::{DnsResolver, ResolvedDns};
use std::{
    io,
    net::SocketAddr,
    os::fd::{AsRawFd, BorrowedFd},
};
use talpid_core::connectivity_listener::ConnectivityListener;
use talpid_tunnel::packet_attachment::AttachmentBroker;
use talpid_tunnel::tun_provider::local_network::LocalNetworkPlatform;

pub(crate) use crate::android_dns_io::{DnsPhase, DnsTarget};
use crate::android_dns_io::{DnsPlatform, DnsRuntime, PhysicalDns, RouteUse};

#[derive(Clone)]
struct AndroidDnsPlatform {
    service: LocalNetworkPlatform,
    broker: AttachmentBroker,
    connectivity_listener: ConnectivityListener,
}

impl DnsPlatform for AndroidDnsPlatform {
    fn capture_broker(&self) -> &AttachmentBroker {
        &self.broker
    }

    fn with_service_capture<T>(&self, action: impl FnOnce(i64) -> io::Result<T>) -> io::Result<T> {
        self.service
            .with_dns_capture_epoch(action)
            .map_err(io::Error::other)?
    }

    fn physical_dns(&self) -> io::Result<Option<PhysicalDns>> {
        Ok(self
            .service
            .own_dns_snapshot()
            .map_err(io::Error::other)?
            .map(|snapshot| PhysicalDns {
                token: snapshot.token,
                interface: snapshot.interface_index as u32,
                servers: snapshot.dns_servers,
            }))
    }

    fn vpn_default(&self) -> io::Result<i64> {
        self.connectivity_listener
            .current_vpn_dns_handle()
            .map_err(io::Error::other)
    }

    fn own_socket(&self, epoch: i64, token: i64, fd: Option<BorrowedFd<'_>>) -> io::Result<bool> {
        self.service
            .own_dns_socket(epoch, token, fd.map(|fd| fd.as_raw_fd()))
            .map_err(io::Error::other)
    }

    fn geoip_default(&self, vpn: bool) -> io::Result<Option<(i64, u32)>> {
        self.connectivity_listener
            .current_geoip_interface(vpn)
            .map_err(io::Error::other)
    }

    fn bind_geoip_interface(&self, fd: BorrowedFd<'_>, interface: u32) -> io::Result<()> {
        let index = libc::c_int::try_from(interface)
            .ok()
            .filter(|&index| index > 0)
            .ok_or(io::ErrorKind::InvalidInput)?;
        // Linux UAPI: the socket's output ifindex applies to kernel TCP
        // retries, even after a VPN policy rule or routing table disappears.
        // SAFETY: borrowed live FD and a pointer to a correctly sized int.
        let result = unsafe {
            libc::setsockopt(
                fd.as_raw_fd(),
                libc::SOL_SOCKET,
                libc::SO_BINDTOIFINDEX,
                std::ptr::from_ref(&index).cast(),
                size_of_val(&index) as libc::socklen_t,
            )
        };
        if result == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }

    fn weather_lockdown(&self) -> io::Result<Option<bool>> {
        self.service.weather_lockdown().map_err(io::Error::other)
    }

    fn probe_plaintext_allowed(&self) -> bool {
        self.service
            .dns_probe_plaintext_allowed(true, 0)
            .unwrap_or(false)
    }
}

/// A non-blocking DNS resolver. The default resolver uses `getaddrinfo`, which often prevents the
/// tokio runtime from being dropped, since it waits indefinitely on blocking threads. This is
/// particularly bad on Android, so we use a non-blocking resolver instead.
#[derive(Clone)]
pub struct AndroidDnsResolver {
    platform: AndroidDnsPlatform,
    target: DnsTarget,
}

impl AndroidDnsResolver {
    pub(crate) fn new(
        connectivity_listener: ConnectivityListener,
        service: LocalNetworkPlatform,
        broker: AttachmentBroker,
        target: DnsTarget,
    ) -> Self {
        Self {
            platform: AndroidDnsPlatform {
                service,
                broker,
                connectivity_listener,
            },
            target,
        }
    }

    fn upstream_servers(&self) -> io::Result<Vec<std::net::IpAddr>> {
        self.platform
            .connectivity_listener
            .current_dns_servers()
            .map_err(|err| io::Error::other(format!("Failed to retrieve current servers: {err}")))
    }
    pub(crate) async fn resolve_weather(&self, host: String) -> io::Result<ResolvedDns> {
        self.resolve_with_purpose(host, RouteUse::Weather).await
    }

    pub(crate) fn probe_platform(&self) -> &LocalNetworkPlatform {
        &self.platform.service
    }

    pub(crate) fn probe_default_interface(&self, vpn: bool) -> Option<(i64, u32)> {
        self.platform.geoip_default(vpn).ok().flatten()
    }

    pub(crate) async fn exchange_direct_probe(
        &self,
        snapshot: &talpid_tunnel::android_frontend::SystemDnsSnapshot,
        message: hickory_proto::op::Message,
        peer: SocketAddr,
        protocol: crate::split_dns::transport::Protocol,
        timeout: std::time::Duration,
    ) -> Result<hickory_proto::op::DnsResponse, crate::split_dns::transport::ExchangeError> {
        use crate::split_dns::transport::{ExchangeError, exchange_bytes};

        let (runtime, _) = DnsRuntime::select(
            self.platform.clone(),
            self.target.clone(),
            RouteUse::Probe,
            || Ok(snapshot.dns_servers.clone()),
        )?;
        if !snapshot.probe_plaintext_allowed
            || !snapshot.dns_servers.contains(&peer.ip())
            || !runtime.pins_physical_dns(
                snapshot.token,
                snapshot.network_handle,
                snapshot.interface_index as u32,
            )
        {
            return Err(ExchangeError::Closed);
        }
        let bytes = message.to_vec().map_err(|_| ExchangeError::Malformed)?;
        exchange_bytes(runtime, peer, protocol, timeout, bytes).await
    }

    async fn resolve_with_purpose(
        &self,
        host: String,
        purpose: RouteUse,
    ) -> io::Result<ResolvedDns> {
        let (runtime, ips) =
            DnsRuntime::select(self.platform.clone(), self.target.clone(), purpose, || {
                self.upstream_servers()
            })?;
        let group = ips.into_iter().map(NameServerConfig::udp_and_tcp).collect();
        let config = ResolverConfig::from_parts(None, vec![], group);

        let mut opts = ResolverOpts::default();
        opts.attempts = 0;
        opts.use_hosts_file = ResolveHosts::Never;

        let resolver = Resolver::builder_with_config(config, runtime.clone())
            .with_options(opts)
            .build()
            .map_err(|err| io::Error::other(format!("Failed to create DNS resolver: {err}")))?;

        let lookup = resolver
            .lookup_ip(host)
            .await
            .map_err(|err| io::Error::other(format!("lookup_ip failed: {err}")))?;

        let addresses = runtime.run(|| Ok(lookup.iter().map(|ip| (ip, 0).into()).collect()))?;
        Ok(ResolvedDns {
            addresses,
            route: Some(Box::new(runtime)),
        })
    }
}

#[async_trait]
impl DnsResolver for AndroidDnsResolver {
    async fn resolve(&self, host: String) -> io::Result<Vec<SocketAddr>> {
        Ok(self.resolve_for_connection(host).await?.addresses)
    }

    async fn resolve_for_connection(&self, host: String) -> io::Result<ResolvedDns> {
        self.resolve_with_purpose(host, RouteUse::GeoIp).await
    }
}
