//! One Android-facing DNS alias without upstream or physical authority.

use super::AndroidTunConfig;
use ipnetwork::IpNetwork;
use std::net::{IpAddr, Ipv4Addr};

/// This endpoint is routed to the capture, not assigned as a TUN source.
pub const MANAGED_HOME_DNS: IpAddr = IpAddr::V4(Ipv4Addr::new(198, 18, 0, 53));

#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
#[error("the fixed Home DNS endpoint is unavailable in this capture")]
pub struct ManagedHomeDnsUnavailable;

/// The app-facing configuration and independent real resolver list.
/// The capture owner must install forwarding before advertising `capture`.
pub struct ManagedHomeDnsProjection {
    pub capture: AndroidTunConfig,
    pub original_dns: Vec<IpAddr>,
}

impl ManagedHomeDnsProjection {
    /// Supply actual policy and target reservations, not the capture's broad
    /// routes. Do not replace a real resolver or loop back to the alias.
    pub fn new(
        mut capture: AndroidTunConfig,
        reserved: &[IpNetwork],
    ) -> Result<Self, ManagedHomeDnsUnavailable> {
        if !capture.addresses.iter().any(IpAddr::is_ipv4)
            || capture.addresses.contains(&MANAGED_HOME_DNS)
            || capture.dns_servers.contains(&MANAGED_HOME_DNS)
            || reserved
                .iter()
                .any(|network| network.contains(MANAGED_HOME_DNS))
        {
            return Err(ManagedHomeDnsUnavailable);
        }
        let original_dns = std::mem::replace(&mut capture.dns_servers, vec![MANAGED_HOME_DNS]);
        capture.routes.push(MANAGED_HOME_DNS.into());
        Ok(Self {
            capture: capture.normalized(),
            original_dns,
        })
    }
}
