use crate::{
    packet_attachment::{AttachmentBroker, PendingCaptureRequest},
    tun_provider::TunConfig,
};
use std::{net::IpAddr, sync::Arc};
use talpid_types::relay_flow::{RelaySources, RelayTargetId};

/// Destination policy is supplied by the daemon, before the Local parser runs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CaptureDisposition {
    Local,
    Tunnel(RelayTargetId),
    Drop(CaptureDropReason),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CaptureDropReason {
    Policy,
    NoTarget,
}

pub type CaptureClassifier = Arc<dyn Fn(IpAddr, IpAddr) -> CaptureDisposition + Send + Sync>;

#[derive(Clone)]
pub enum CaptureConfig {
    Partial(crate::tun_provider::PartialConfig, CaptureClassifier),
    /// Capture owned independently of any tunnel's configuration request.
    Router {
        config: TunConfig,
        disposition: CaptureClassifier,
    },
    Secured {
        broker: AttachmentBroker,
        request: PendingCaptureRequest,
        disposition: CaptureClassifier,
    },
}

impl CaptureConfig {
    #[cfg(test)]
    pub(super) fn local_only(config: crate::tun_provider::PartialConfig) -> Self {
        Self::Partial(config, Arc::new(|_, _| CaptureDisposition::Local))
    }

    pub(super) fn disposition(&self, source: IpAddr, destination: IpAddr) -> CaptureDisposition {
        match self {
            Self::Partial(_, disposition)
            | Self::Router { disposition, .. }
            | Self::Secured { disposition, .. } => disposition(source, destination),
        }
    }

    pub(super) fn applied(&self, profile: crate::tun_provider::AndroidTunConfig) -> Self {
        let mut config = self.secured_config().expect("full applied profile").clone();
        config.addresses = profile.addresses;
        config.routes = profile.routes;
        config.dns_servers = Some(profile.dns_servers);
        config.excluded_packages = profile.excluded_packages;
        config.mtu = profile.mtu;
        config.allow_lan = false;
        let disposition = match self {
            Self::Router { disposition, .. } | Self::Secured { disposition, .. } => {
                disposition.clone()
            }
            Self::Partial(..) => unreachable!(),
        };
        Self::Router {
            config,
            disposition,
        }
    }
    pub fn sources(&self) -> RelaySources {
        match self.secured_config() {
            Some(config) => RelaySources {
                ipv4: config.addresses.iter().find_map(|ip| match ip {
                    IpAddr::V4(ip) => Some(*ip),
                    _ => None,
                }),
                ipv6: config.addresses.iter().find_map(|ip| match ip {
                    IpAddr::V6(ip) => Some(*ip),
                    _ => None,
                }),
            },
            None => RelaySources {
                ipv4: Some(crate::tun_provider::transport::ROUTER_IPV4),
                ipv6: Some(crate::tun_provider::transport::ROUTER_IPV6),
            },
        }
    }

    pub fn mtu(&self) -> u16 {
        self.secured_config()
            .map_or(crate::tun_provider::transport::LOCAL_ONLY_MTU, |config| {
                config.mtu
            })
    }

    pub(super) fn request(&self) -> Option<&PendingCaptureRequest> {
        match self {
            Self::Partial(..) | Self::Router { .. } => None,
            Self::Secured { request, .. } => Some(request),
        }
    }

    pub fn secured_config(&self) -> Option<&TunConfig> {
        match self {
            Self::Partial(..) => None,
            Self::Router { config, .. } => Some(config),
            Self::Secured { request, .. } => Some(request.config()),
        }
    }
}
