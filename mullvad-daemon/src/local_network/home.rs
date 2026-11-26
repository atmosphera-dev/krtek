//! Reconcile committed Home policy with one joined carrier at a time.
use crate::settings::home_tunnel::Vault;
use mullvad_types::settings::local_network_access::{
    LocalNetworkAccess, home_tunnel::HomeTunnel, split_dns::TunnelDnsAssociation,
};
use std::{
    io,
    net::IpAddr,
    sync::{Arc, Mutex},
};
use talpid_netstack::{home_tcp_ports::HomeTcpPorts, home_udp_ports::HomeUdpPorts};
use talpid_tunnel::{
    packet_attachment::AttachmentBroker, tun_provider::local_network::LocalNetworkPlatform,
};
use talpid_types::relay_flow::RelayCapture;
use talpid_wireguard::home_tunnel::{HomeRoaming, HomeUdpConfig, HomeUdpLease};
use tokio::{sync::Notify, task::JoinHandle};

#[derive(Default)]
struct Intent {
    profile: Option<HomeTunnel>,
    resolver: Option<IpAddr>,
    revision: u64,
    stopped: bool,
    carrier: Option<HomeRoaming>,
}

#[derive(Default)]
pub(crate) struct HomePolicy {
    intent: Mutex<Intent>,
    changed: Notify,
}

impl HomePolicy {
    pub(crate) fn pin_dns(
        &self,
        association: TunnelDnsAssociation,
        resolver: IpAddr,
        capture: &RelayCapture,
    ) -> Option<HomeUdpLease> {
        let state = self.intent.lock().unwrap();
        if state.stopped
            || state.resolver != Some(resolver)
            || Some(state.profile.as_ref()?.id) != association.profile_id
        {
            return None;
        }
        state.carrier.as_ref()?.dns()?.pin(capture, resolver)
    }

    pub(super) fn commit(&self, policy: &LocalNetworkAccess, publish_routes: impl FnOnce()) {
        let mut state = self.intent.lock().unwrap();
        let enabled = policy
            .home_tunnels
            .first()
            .filter(|profile| profile.enabled && policy.validate().is_ok());
        let dns = &policy.split_dns;
        let resolver = enabled.and_then(|profile| {
            (dns.enabled
                && dns.local_rule_id.is_none()
                && dns
                    .home_tunnel
                    .is_some_and(|a| a.profile_id == Some(profile.id)))
            .then_some(dns.home_resolver)
            .flatten()
        });
        if !state.stopped && (state.profile.as_ref() != enabled || state.resolver != resolver) {
            if let Some(carrier) = &state.carrier {
                carrier.revoke();
            }
            state.profile = enabled.cloned();
            state.resolver = resolver;
            state.revision = state.revision.checked_add(1).expect("Home policy revision");
            self.changed.notify_one();
        }
        // The successor cannot activate until routing policy is published.
        publish_routes();
    }

    pub(super) fn revoke(&self) {
        let mut state = self.intent.lock().unwrap();
        state.stopped = true;
        if let Some(carrier) = &state.carrier {
            carrier.revoke();
        }
        self.changed.notify_one();
    }

    pub(super) fn start(
        self: &Arc<Self>,
        vault: Arc<dyn Vault>,
        broker: AttachmentBroker,
        platform: LocalNetworkPlatform,
    ) -> JoinHandle<io::Result<()>> {
        let policy = self.clone();
        // Allocate once per policy owner, not per resolver or roaming attempt.
        let ports =
            HomeUdpPorts::new(&*broker.control_buffers()).expect("fixed Home UDP ledger storage");
        let tcp =
            HomeTcpPorts::new(&*broker.control_buffers()).expect("fixed Home TCP ledger storage");
        tokio::spawn(async move {
            let mut processed = None;
            loop {
                policy.changed.notified().await;
                let (revision, profile, resolver, previous) = {
                    let mut state = policy.intent.lock().unwrap();
                    if !state.stopped && processed == Some(state.revision) {
                        continue;
                    }
                    processed = Some(state.revision);
                    (
                        state.revision,
                        state.profile.clone(),
                        state.resolver,
                        state.carrier.take(),
                    )
                };
                if let Some(previous) = previous {
                    previous.stop().await.map_err(io::Error::other)?;
                }
                {
                    let state = policy.intent.lock().unwrap();
                    if state.stopped {
                        return Ok(());
                    }
                    if state.revision != revision {
                        continue;
                    }
                }
                let Some(profile) = profile else { continue };
                let vault = vault.clone();
                let config = tokio::task::spawn_blocking(move || {
                    vault
                        .read((&profile).into())
                        .map(|credentials| credentials.into_runtime(profile))
                })
                .await
                .map_err(io::Error::other)?;
                let mut state = policy.intent.lock().unwrap();
                if !state.stopped && state.revision == revision {
                    match config {
                        Ok(config) => {
                            state.carrier = Some(HomeRoaming::spawn_android(
                                broker.clone(),
                                config,
                                platform.clone(),
                                HomeUdpConfig {
                                    ports: ports.clone(),
                                    tcp: tcp.clone(),
                                    resolver,
                                },
                            ))
                        }
                        Err(_) => log::warn!("Home tunnel credentials unavailable"),
                    }
                }
            }
        })
    }
}
