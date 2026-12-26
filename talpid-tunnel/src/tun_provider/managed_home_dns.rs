//! One Android-facing DNS alias without upstream or physical authority.

use super::{AndroidTunConfig, PartialConfig, TunConfig};
use ipnetwork::IpNetwork;
use std::net::{IpAddr, Ipv4Addr};

const MANAGED_HOME_DNS_V4: Ipv4Addr = Ipv4Addr::new(198, 18, 0, 53);
/// Preferred capture endpoint, not assigned as a TUN source.
pub const MANAGED_HOME_DNS: IpAddr = IpAddr::V4(MANAGED_HOME_DNS_V4);

#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
#[error("a managed Home DNS endpoint is unavailable in this capture")]
pub struct ManagedHomeDnsUnavailable;

/// The app-facing configuration and independent real resolver list.
/// The capture owner must install forwarding before advertising `capture`.
pub struct ManagedHomeDnsProjection {
    pub capture: AndroidTunConfig,
    pub alias: IpAddr,
    pub original_dns: Vec<IpAddr>,
}

impl ManagedHomeDnsProjection {
    pub fn from_partial(
        partial: &PartialConfig,
        reserved: &[IpNetwork],
    ) -> Result<Self, ManagedHomeDnsUnavailable> {
        Self::new(
            partial.android_config().ok_or(ManagedHomeDnsUnavailable)?,
            reserved,
        )
    }

    pub fn from_full(
        full: &TunConfig,
        reserved: &[IpNetwork],
    ) -> Result<Self, ManagedHomeDnsUnavailable> {
        Self::new(AndroidTunConfig::new(full), reserved)
    }

    /// Supply actual policy and target reservations, not the capture's broad
    /// routes. Do not replace a real resolver or loop back to the alias.
    pub fn new(
        mut capture: AndroidTunConfig,
        reserved: &[IpNetwork],
    ) -> Result<Self, ManagedHomeDnsUnavailable> {
        if !capture.addresses.iter().any(IpAddr::is_ipv4) {
            return Err(ManagedHomeDnsUnavailable);
        }
        let alias =
            select_managed_home_dns_alias(&capture.dns_servers, &capture.addresses, reserved)?;
        let original_dns = std::mem::replace(&mut capture.dns_servers, vec![alias]);
        let mut capture = capture.normalized();
        // Coverage normalization may drop redundant routes, but Android must
        // receive the alias host route explicitly even under a covering route.
        let route = alias.into();
        if let Err(index) = capture.routes.binary_search(&route) {
            capture.routes.insert(index, route);
        }
        Ok(Self {
            capture,
            alias,
            original_dns,
        })
    }
}

/// Whether these reservations leave an address for the endpoint.
pub fn managed_home_dns_available(reserved: &[IpNetwork]) -> bool {
    select_managed_home_dns_alias(&[], &[], reserved).is_ok()
}

fn select_managed_home_dns_alias(
    advertised: &[IpAddr],
    addresses: &[IpAddr],
    reserved: &[IpNetwork],
) -> Result<IpAddr, ManagedHomeDnsUnavailable> {
    let first = Ipv4Addr::new(198, 18, 0, 0).to_bits();
    let last = Ipv4Addr::new(198, 19, 255, 255).to_bits();
    let preferred = MANAGED_HOME_DNS_V4.to_bits();
    for (mut candidate, end) in [(preferred, last), (first, preferred - 1)] {
        loop {
            let address = Ipv4Addr::from_bits(candidate);
            let blocked_through = reserved
                .iter()
                .filter_map(|prefix| match prefix {
                    IpNetwork::V4(prefix) if prefix.contains(address) => {
                        Some(prefix.broadcast().to_bits())
                    }
                    _ => None,
                })
                .max();
            let alias = IpAddr::V4(address);
            let Some(blocked_through) = blocked_through.or_else(|| {
                (advertised.contains(&alias) || addresses.contains(&alias)).then_some(candidate)
            }) else {
                return Ok(alias);
            };
            if blocked_through >= end {
                break;
            }
            candidate = blocked_through + 1;
        }
    }
    Err(ManagedHomeDnsUnavailable)
}
