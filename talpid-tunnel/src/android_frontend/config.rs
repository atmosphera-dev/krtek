use crate::{
    packet_attachment::{AttachmentBroker, PendingCaptureRequest},
    tun_provider::{
        AndroidTunConfig, TunConfig,
        managed_home_dns::{
            MANAGED_HOME_DNS, MANAGED_HOME_DNS_ROUTE, ManagedHomeDnsProjection,
            ManagedHomeDnsUnavailable,
        },
    },
};
use ipnetwork::IpNetwork;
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
    /// An observed app projection separate from both carrier config and DNS mode.
    ManagedHome(ManagedHomeCapture),
}

#[derive(Clone)]
pub struct ManagedHomeCapture {
    intent: Box<CaptureConfig>,
    profile: TunConfig,
    resolvers: Vec<IpAddr>,
}

impl CaptureConfig {
    pub fn with_managed_home_dns(
        self,
        reserved: &[IpNetwork],
    ) -> Result<Self, ManagedHomeDnsUnavailable> {
        let (base, projection) = match &self {
            Self::ManagedHome(_) => return Err(ManagedHomeDnsUnavailable),
            Self::Partial(partial, _) => (
                crate::tun_provider::blocking_config(
                    #[cfg(target_os = "windows")]
                    std::path::PathBuf::new(),
                ),
                partial.android_config().ok_or(ManagedHomeDnsUnavailable)?,
            ),
            _ => {
                let base = self.secured_config().expect("full capture profile");
                (base.clone(), AndroidTunConfig::new(base))
            }
        };
        let ManagedHomeDnsProjection {
            capture,
            original_dns: resolvers,
        } = ManagedHomeDnsProjection::new(projection, reserved)?;
        let mut profile = base;
        profile.addresses = capture.addresses;
        profile.routes = capture.routes;
        profile.dns_servers = Some(capture.dns_servers);
        profile.excluded_packages = capture.excluded_packages;
        profile.mtu = capture.mtu;
        profile.allow_lan = false;
        Ok(Self::ManagedHome(ManagedHomeCapture {
            intent: Box::new(self),
            profile,
            resolvers,
        }))
    }

    pub(super) fn is_partial(&self) -> bool {
        match self {
            Self::Partial(..) => true,
            Self::ManagedHome(managed) => managed.intent.is_partial(),
            _ => false,
        }
    }

    pub(super) fn required_managed_route(&self) -> Option<IpNetwork> {
        matches!(self, Self::ManagedHome(_)).then_some(MANAGED_HOME_DNS_ROUTE)
    }

    pub(super) fn managed_home_resolvers(&self, advertised: &[IpAddr]) -> Option<&[IpAddr]> {
        match self {
            Self::ManagedHome(managed) if advertised == [MANAGED_HOME_DNS] => {
                Some(&managed.resolvers)
            }
            _ => None,
        }
    }

    /// Keep the stock resolver-destination route for a real resolver whose
    /// packet enters the full capture. This does not add routes or bypass the
    /// existing exact target/family admission.
    pub(super) fn ordinary_resolver_destination(
        &self,
        advertised: &[IpAddr],
        address: IpAddr,
    ) -> bool {
        advertised.contains(&address)
            || (!self.is_partial()
                && self
                    .managed_home_resolvers(advertised)
                    .is_some_and(|real| real.contains(&address)))
    }

    #[cfg(test)]
    pub(super) fn local_only(config: crate::tun_provider::PartialConfig) -> Self {
        Self::Partial(config, Arc::new(|_, _| CaptureDisposition::Local))
    }

    pub(super) fn disposition(&self, source: IpAddr, destination: IpAddr) -> CaptureDisposition {
        match self {
            Self::Partial(_, disposition)
            | Self::Router { disposition, .. }
            | Self::Secured { disposition, .. } => disposition(source, destination),
            Self::ManagedHome(managed) => managed.intent.disposition(source, destination),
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
        if let Self::ManagedHome(managed) = self {
            return Self::ManagedHome(ManagedHomeCapture {
                profile: config,
                ..managed.clone()
            });
        }
        let disposition = match self {
            Self::Router { disposition, .. } | Self::Secured { disposition, .. } => {
                disposition.clone()
            }
            Self::Partial(..) | Self::ManagedHome(_) => unreachable!(),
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
        self.operation().map(|(_, request)| request)
    }

    pub(super) fn operation(&self) -> Option<(&AttachmentBroker, &PendingCaptureRequest)> {
        match self {
            Self::Partial(..) | Self::Router { .. } => None,
            Self::Secured {
                broker, request, ..
            } => Some((broker, request)),
            Self::ManagedHome(managed) => managed.intent.operation(),
        }
    }

    pub fn secured_config(&self) -> Option<&TunConfig> {
        match self {
            Self::Partial(..) => None,
            Self::Router { config, .. } => Some(config),
            Self::Secured { request, .. } => Some(request.config()),
            Self::ManagedHome(managed) => Some(&managed.profile),
        }
    }
}
