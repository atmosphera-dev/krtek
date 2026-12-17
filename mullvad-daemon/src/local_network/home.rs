//! Reconcile committed Home policy with one joined carrier at a time.
use crate::settings::home_tunnel::Vault;
use mullvad_types::settings::local_network_access::{
    LocalNetworkAccess,
    home_tunnel::{HomeTunnel, HomeTunnelState, HomeTunnelStatus},
    split_dns::TunnelDnsAssociation,
};
use std::{
    io,
    net::IpAddr,
    sync::{Arc, Mutex},
};
use talpid_netstack::{home_tcp_ports::HomeTcpPorts, home_udp_ports::HomeUdpPorts};
use talpid_tunnel::{
    packet_attachment::{AttachmentBroker, MullvadCarrierAdmission},
    tun_provider::local_network::LocalNetworkPlatform,
};
use talpid_types::relay_flow::RelayCapture;
use talpid_wireguard::home_tunnel::{HomeCarrierStatus, HomeRoaming, HomeUdpConfig, HomeUdpLease};
use tokio::{sync::Notify, task::JoinHandle};

#[derive(Default)]
struct Intent {
    profile: Option<HomeTunnel>,
    resolver: Option<IpAddr>,
    revision: u64,
    stopped: bool,
    carrier: Option<HomeRoaming>,
    credentials_unavailable: bool,
    status: Option<HomeTunnelStatus>,
}

#[derive(Default)]
pub(crate) struct HomePolicy {
    intent: Mutex<Intent>,
    changed: Notify,
    pub(super) status_changed: Arc<Notify>,
}

impl HomePolicy {
    pub(super) fn sample_status(&self, broker: &AttachmentBroker) -> (HomeTunnelStatus, bool) {
        let mut intent = self.intent.lock().unwrap();
        let state = if intent.stopped || intent.profile.is_none() {
            HomeTunnelState::Inactive
        } else if intent
            .profile
            .as_ref()
            .is_some_and(|profile| profile.route_through_mullvad)
            && !broker
                .mullvad_carrier_changes()
                .borrow()
                .as_ref()
                .is_some_and(MullvadCarrierAdmission::current)
        {
            // The committed policy is visible while its new worker is still
            // loading credentials or joining the previous carrier.
            HomeTunnelState::WaitingForMullvad
        } else if intent.credentials_unavailable {
            HomeTunnelState::CredentialsUnavailable
        } else {
            match intent.carrier.as_ref().map(HomeRoaming::status) {
                Some(HomeCarrierStatus::Connected(last_handshake_unix_seconds)) => {
                    HomeTunnelState::Connected {
                        last_handshake_unix_seconds,
                    }
                }
                Some(HomeCarrierStatus::Failed) => HomeTunnelState::CarrierFailed,
                Some(HomeCarrierStatus::WaitingForMullvad) => HomeTunnelState::WaitingForMullvad,
                Some(HomeCarrierStatus::Connecting) | None => HomeTunnelState::Connecting,
            }
        };
        if let Some(previous) = intent.status
            && previous.state == state
        {
            return (previous, false);
        }
        let status = HomeTunnelStatus {
            revision: intent.status.map_or(1, |previous| {
                previous
                    .revision
                    .checked_add(1)
                    .expect("Home status revision")
            }),
            state,
        };
        intent.status = Some(status);
        (status, true)
    }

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
            state.credentials_unavailable = false;
            state.revision = state.revision.checked_add(1).expect("Home policy revision");
            self.changed.notify_one();
            self.status_changed.notify_one();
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
        self.status_changed.notify_one();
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
        // Restart also needs the currently committed intent, which can be unchanged.
        self.changed.notify_one();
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
                                policy.status_changed.clone(),
                            ))
                        }
                        Err(_) => {
                            state.credentials_unavailable = true;
                            policy.status_changed.notify_one();
                            log::warn!("Home tunnel credentials unavailable");
                        }
                    }
                }
            }
        })
    }
}
