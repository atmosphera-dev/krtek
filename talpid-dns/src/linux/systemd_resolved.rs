use std::net::IpAddr;
use talpid_dbus::systemd_resolved::{AsyncHandle, SystemdResolved as DbusInterface};
use talpid_error::ErrorExt;

pub(crate) use talpid_dbus::systemd_resolved::Error as SystemdDbusError;

use crate::{
    ClaimedNames,
    imp::interface::{IfaceIndexLookupError, iface_index},
};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(thiserror::Error, Debug)]
pub enum Error {
    #[error("systemd-resolved operation failed")]
    SystemdResolvedError(#[from] SystemdDbusError),

    #[error("Failed to resolve interface index with error {0}")]
    InterfaceNameError(#[from] IfaceIndexLookupError),
}

pub struct SystemdResolved {
    pub dbus_interface: AsyncHandle,
    tunnel_index: u32,
    /// The interface has names of its own. Nothing of that may be left.
    has_claims: bool,
}

impl SystemdResolved {
    pub fn new() -> Result<Self> {
        let dbus_interface = DbusInterface::new()?.async_handle();

        let systemd_resolved = SystemdResolved {
            dbus_interface,
            tunnel_index: 0,
            has_claims: false,
        };

        Ok(systemd_resolved)
    }

    pub async fn set_dns(&mut self, interface_name: &str, servers: &[IpAddr]) -> Result<()> {
        let tunnel_index = iface_index(interface_name)?;
        self.tunnel_index = tunnel_index;

        if let Err(error) = self.dbus_interface.disable_dot(self.tunnel_index).await {
            log::error!("Failed to disable DoT: {}", error.display_chain());
        }

        if let Err(error) = self
            .dbus_interface
            .set_domains(tunnel_index, &[(".", true)])
            .await
        {
            log::error!("Failed to set search domains: {}", error.display_chain());
        }

        let _ = self
            .dbus_interface
            .set_dns(self.tunnel_index, servers.to_vec())
            .await?;

        Ok(())
    }

    pub fn claims_on(&self, interface: &str) -> bool {
        self.has_claims && iface_index(interface).is_ok_and(|index| index == self.tunnel_index)
    }

    /// Have the servers of an interface asked for these names. Can be repeated with other names: one
    /// call replaces them all.
    ///
    /// The names come first. An interface without a server is not asked, so the two count together.
    pub async fn claim(
        &mut self,
        interface: &str,
        servers: &[IpAddr],
        names: &ClaimedNames,
    ) -> Result<()> {
        let index = iface_index(interface)?;
        let had_claims = std::mem::replace(&mut self.has_claims, true);
        self.tunnel_index = index;
        // Also what was set before: it may have been forgotten.
        self.dbus_interface.disable_dot(index).await?;
        let every_name = names.all.then_some(".");
        let domains = names.listed.iter().map(String::as_str).chain(every_name);
        // Nobody appends them to a name without a dot.
        let domains: Vec<_> = domains.map(|domain| (domain, true)).collect();
        self.dbus_interface.set_domains(index, &domains).await?;
        // Without that, systemd-resolved would also take it for a reason not to use FallbackDNS=.
        let default_route = self.dbus_interface.set_default_route(index, names.all);
        default_route.await?;
        // It would be without a server for a moment.
        let known = self.dbus_interface.get_dns(index).await?.set_servers;
        if known != servers {
            let set = self.dbus_interface.set_dns(index, servers.to_vec());
            set.await?;
        } else if !had_claims {
            // An earlier process has left them. Nobody has answered since, and systemd-resolved may
            // have concluded that these servers don't know UDP. It would not try that for minutes.
            self.dbus_interface.reset_server_features().await?;
        }
        Ok(())
    }

    pub async fn reset(&mut self) -> Result<()> {
        if std::mem::take(&mut self.has_claims) {
            // It may be gone, and its settings with it.
            let state = self.dbus_interface.get_dns(self.tunnel_index).await?;
            return Ok(self.dbus_interface.revert_link(state).await?);
        }
        if let Err(error) = self
            .dbus_interface
            .set_domains(self.tunnel_index, &[])
            .await
        {
            log::error!("Failed to set search domains: {}", error.display_chain());
        }

        let _ = self
            .dbus_interface
            .set_dns(self.tunnel_index, vec![])
            .await?;

        Ok(())
    }
}
