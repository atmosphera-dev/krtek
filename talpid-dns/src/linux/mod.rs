mod in_use;
mod interface;
mod network_manager;
mod resolvconf;
mod resolved;
mod static_resolv_conf;
mod systemd_resolved;

pub use resolved::{Endpoint, Resolved, Run, Scope, user_of_resolved};

pub use in_use::{
    DnsServersInUse, NoAnswer, dns_server_of_apps, dns_servers_in_use, is_managed_by_resolved,
};

use std::env;
use std::fmt;
use std::net::IpAddr;
use talpid_error::ErrorExt;

use self::network_manager::NetworkManager;
use self::resolvconf::Resolvconf;
use self::static_resolv_conf::StaticResolvConf;
use self::systemd_resolved::SystemdResolved;
use crate::{ClaimedNames, ResolvedDnsConfig};

pub type Result<T> = std::result::Result<T, Error>;

/// Errors that can happen in the Linux DNS monitor
#[derive(thiserror::Error, Debug)]
pub enum Error {
    /// Error in systemd-resolved DNS monitor
    #[error("Error in systemd-resolved DNS monitor")]
    SystemdResolved(#[from] systemd_resolved::Error),

    /// Error in NetworkManager DNS monitor
    #[error("Error in NetworkManager DNS monitor")]
    NetworkManager(#[from] network_manager::Error),

    /// Error in resolvconf DNS monitor
    #[error("Error in resolvconf DNS monitor")]
    Resolvconf(#[from] resolvconf::Error),

    /// Error in static /etc/resolv.conf DNS monitor
    #[error("Error in static /etc/resolv.conf DNS monitor")]
    StaticResolvConf(#[from] static_resolv_conf::Error),

    /// No suitable DNS monitor implementation detected
    #[error("No suitable DNS monitor implementation detected")]
    NoDnsMonitor,
}

pub struct DnsMonitor {
    handle: tokio::runtime::Handle,
    inner: Option<DnsMonitorHolder>,
}

impl super::DnsMonitorT for DnsMonitor {
    type Error = Error;

    fn new(handle: tokio::runtime::Handle) -> Result<Self> {
        Ok(DnsMonitor {
            handle,
            inner: None,
        })
    }

    fn set(&mut self, interface: &str, config: ResolvedDnsConfig) -> Result<()> {
        let servers = config.tunnel_config();
        if let (Some(names), Some(inner)) = (&config.claimed, &mut self.inner)
            && inner.claims_on(interface)
        {
            // Without a moment in which the names belong to nobody.
            return inner.claim(&self.handle, interface, servers, names);
        }
        self.reset()?;
        // Creating a new DNS monitor for each set, in case the system changed how it manages DNS.
        let mut inner = DnsMonitorHolder::new()?;
        if let Some(names) = &config.claimed {
            // Kept also after an error, so that a reset takes back what was set until then.
            let inner = self.inner.insert(inner);
            inner.claim(&self.handle, interface, servers, names)?;
        } else if !servers.is_empty() {
            inner.set(&self.handle, interface, servers)?;
            self.inner = Some(inner);
        }
        Ok(())
    }

    fn reset(&mut self) -> Result<()> {
        if let Some(mut inner) = self.inner.take() {
            inner.reset(&self.handle)?;
        }
        Ok(())
    }
}

pub enum DnsMonitorHolder {
    SystemdResolved(SystemdResolved),
    NetworkManager(NetworkManager),
    Resolvconf(Resolvconf),
    StaticResolvConf(StaticResolvConf),
}

impl fmt::Display for DnsMonitorHolder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use self::DnsMonitorHolder::*;
        let name = match self {
            Resolvconf(..) => "resolvconf",
            StaticResolvConf(..) => "/etc/resolv.conf",
            SystemdResolved(..) => "systemd-resolved",
            NetworkManager(..) => "NetworkManager",
        };
        f.write_str(name)
    }
}

impl DnsMonitorHolder {
    fn new() -> Result<Self> {
        let dns_module = env::var_os("TALPID_DNS_MODULE");

        let manager = match dns_module.as_ref().and_then(|value| value.to_str()) {
            Some("static-file") => DnsMonitorHolder::StaticResolvConf(StaticResolvConf::new()?),
            Some("resolvconf") => DnsMonitorHolder::Resolvconf(Resolvconf::new()?),
            Some("systemd") => DnsMonitorHolder::SystemdResolved(SystemdResolved::new()?),
            Some("network-manager") => DnsMonitorHolder::NetworkManager(NetworkManager::new()?),
            Some(_) | None => Self::with_detected_dns_manager()?,
        };
        log::debug!("Managing DNS via {}", manager);
        Ok(manager)
    }

    fn with_detected_dns_manager() -> Result<Self> {
        fn log_err<E: std::error::Error>(method: &'static str) -> impl Fn(&E) {
            move |err: &E| {
                log::debug!(
                    "{}",
                    err.display_chain_with_msg(&format!("Can't manage DNS using {method}"))
                );
            }
        }

        SystemdResolved::new()
            .map(DnsMonitorHolder::SystemdResolved)
            .inspect_err(log_err("systemd-resolved"))
            .or_else(|_| {
                NetworkManager::new()
                    .map(DnsMonitorHolder::NetworkManager)
                    .inspect_err(log_err("NetworkManager"))
            })
            .or_else(|_| {
                Resolvconf::new()
                    .map(DnsMonitorHolder::Resolvconf)
                    .inspect_err(log_err("resolveconf"))
            })
            .or_else(|_| {
                StaticResolvConf::new()
                    .map(DnsMonitorHolder::StaticResolvConf)
                    .inspect_err(log_err("/etc/resolv.conf"))
            })
            .map_err(|_| Error::NoDnsMonitor)
    }

    fn set(
        &mut self,
        handle: &tokio::runtime::Handle,
        interface: &str,
        servers: &[IpAddr],
    ) -> Result<()> {
        use self::DnsMonitorHolder::*;
        match self {
            Resolvconf(resolvconf) => resolvconf.set_dns(interface, servers)?,
            StaticResolvConf(static_resolv_conf) => static_resolv_conf.set_dns(servers.to_vec())?,
            SystemdResolved(systemd_resolved) => {
                handle.block_on(systemd_resolved.set_dns(interface, servers))?
            }
            NetworkManager(network_manager) => network_manager.set_dns(interface, servers)?,
        }
        Ok(())
    }

    /// Whether the system still tells names apart, and has some for this interface from here.
    fn claims_on(&self, interface: &str) -> bool {
        match self {
            DnsMonitorHolder::SystemdResolved(resolved) => {
                resolved.claims_on(interface) && SystemdResolved::new().is_ok()
            }
            _ => false,
        }
    }

    /// Only systemd-resolved tells names apart. All others ask the servers for every name.
    fn claim(
        &mut self,
        handle: &tokio::runtime::Handle,
        interface: &str,
        servers: &[IpAddr],
        names: &ClaimedNames,
    ) -> Result<()> {
        match self {
            DnsMonitorHolder::SystemdResolved(resolved) => {
                Ok(handle.block_on(resolved.claim(interface, servers, names))?)
            }
            _ => self.set(handle, interface, servers),
        }
    }

    fn reset(&mut self, handle: &tokio::runtime::Handle) -> Result<()> {
        use self::DnsMonitorHolder::*;
        match self {
            Resolvconf(resolvconf) => resolvconf.reset()?,
            StaticResolvConf(static_resolv_conf) => static_resolv_conf.reset()?,
            SystemdResolved(systemd_resolved) => handle.block_on(systemd_resolved.reset())?,
            NetworkManager(network_manager) => network_manager.reset()?,
        }
        Ok(())
    }
}

/// Take `server` out of the system's DNS settings, for when the process that set it was killed.
/// Changes nothing if it is not there.
///
/// systemd-resolved and NetworkManager attach it to a link, and forget it together with that.
pub fn restore_after(server: IpAddr) -> Result<()> {
    if in_use::is_in_record(resolvconf::LOCAL_RECORD, server) {
        Resolvconf::new()?.remove_left_record(resolvconf::LOCAL_RECORD.to_owned())?;
    }
    Ok(static_resolv_conf::restore_after(server)?)
}

/// Where NetworkManager manages DNS, Mullvad's servers belong to a connection that it keeps when the process
/// that added it is killed. Remove that one. Not while Mullvad is on.
pub fn remove_left_connection() -> Result<()> {
    Ok(talpid_dbus::network_manager::remove_left_dns_device()?)
}

/// Returns true if DnsMonitor will use NetworkManager to manage DNS.
pub fn will_use_nm() -> bool {
    SystemdResolved::new().is_err() && NetworkManager::new().is_ok()
}
