//! The WireGuard carrier behind the Home policy on Android.
use super::HomeCarrier;
use crate::settings::home_tunnel::{Credentials, into_runtime};
use mullvad_types::settings::local_network_access::home_tunnel::{HomeTunnel, HomeTunnelState};
use std::{io, net::IpAddr, sync::Arc};
use talpid_netstack::{home_tcp_ports::HomeTcpPorts, home_udp_ports::HomeUdpPorts};
use talpid_tunnel::{
    packet_attachment::AttachmentBroker, tun_provider::local_network::LocalNetworkPlatform,
};
use talpid_types::relay_flow::{RelayCapture, RelayTargetId};
use talpid_wireguard::home_tunnel::{
    HomeCarrierStatus, HomeRoaming, HomeRoamingConfig, HomeUdpConfig, HomeUdpLease,
};
use tokio::sync::Notify;

#[derive(Clone)]
pub(crate) struct RoamingRuntime {
    broker: AttachmentBroker,
    platform: LocalNetworkPlatform,
    ports: Arc<HomeUdpPorts>,
    tcp: Arc<HomeTcpPorts>,
}

impl RoamingRuntime {
    pub(crate) fn new(broker: AttachmentBroker, platform: LocalNetworkPlatform) -> Self {
        // Allocate once per policy owner, not per resolver or roaming attempt.
        let ports =
            HomeUdpPorts::new(&*broker.control_buffers()).expect("fixed Home UDP ledger storage");
        let tcp =
            HomeTcpPorts::new(&*broker.control_buffers()).expect("fixed Home TCP ledger storage");
        Self {
            broker,
            platform,
            ports,
            tcp,
        }
    }
}

impl HomeCarrier for HomeRoaming {
    type Runtime = RoamingRuntime;
    type Config = HomeRoamingConfig;
    type DnsLease = HomeUdpLease;

    fn configure(credentials: Credentials, profile: HomeTunnel) -> HomeRoamingConfig {
        into_runtime(credentials, profile)
    }

    fn spawn(
        runtime: &RoamingRuntime,
        target: RelayTargetId,
        config: HomeRoamingConfig,
        resolver: Option<IpAddr>,
        status_changed: Arc<Notify>,
    ) -> Self {
        Self::spawn_target_android(
            runtime.broker.clone(),
            target,
            config,
            runtime.platform.clone(),
            HomeUdpConfig {
                ports: runtime.ports.clone(),
                tcp: runtime.tcp.clone(),
                resolver,
            },
            status_changed,
        )
    }

    fn revoke(&self) {
        HomeRoaming::revoke(self);
    }

    async fn stop(self) -> io::Result<()> {
        HomeRoaming::stop(self).await.map_err(io::Error::other)
    }

    fn state(&self) -> HomeTunnelState {
        match self.status() {
            HomeCarrierStatus::Connected(last_handshake_unix_seconds) => {
                HomeTunnelState::Connected {
                    last_handshake_unix_seconds,
                }
            }
            HomeCarrierStatus::Failed => HomeTunnelState::CarrierFailed,
            HomeCarrierStatus::WaitingForMullvad => HomeTunnelState::WaitingForMullvad,
            HomeCarrierStatus::Connecting => HomeTunnelState::Connecting,
        }
    }

    fn pin_dns(&self, capture: &RelayCapture, resolver: IpAddr) -> Option<HomeUdpLease> {
        self.dns()?.pin(capture, resolver)
    }
}
