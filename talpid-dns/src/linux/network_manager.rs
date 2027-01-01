use std::net::IpAddr;
pub use talpid_dbus::network_manager::Error;
use talpid_dbus::network_manager::{self, DeviceConfig, NetworkManager as DBus};
use talpid_error::ErrorExt;

pub type Result<T> = std::result::Result<T, Error>;

pub struct NetworkManager {
    pub connection: DBus,
    /// Network manager device (network interface).
    device: Option<String>,
    settings_backup: Option<DeviceConfig>,
}

impl NetworkManager {
    pub fn new() -> Result<Self> {
        let connection = DBus::new()?;
        connection.ensure_can_be_used_to_manage_dns()?;
        let manager = NetworkManager {
            connection,
            device: None,
            settings_backup: None,
        };
        Ok(manager)
    }

    pub fn set_dns(&mut self, interface_name: &str, servers: &[IpAddr]) -> Result<()> {
        // First, so that there is no moment in which a restart of NetworkManager would forget them.
        self.keep_dns(interface_name, servers);
        let old_settings = self.connection.set_dns(interface_name, servers)?;
        self.settings_backup = Some(old_settings);
        self.device = Some(interface_name.to_string());
        Ok(())
    }

    /// Names resolve without it, until NetworkManager restarts.
    fn keep_dns(&self, interface: &str, servers: &[IpAddr]) {
        if let Err(error) = self.connection.keep_dns(interface, servers) {
            let message = "NetworkManager will not know the DNS servers after a restart";
            log::warn!("{}", error.display_chain_with_msg(message));
        }
    }

    pub fn reset(&mut self) -> Result<()> {
        let Some(settings_backup) = self.settings_backup.take() else {
            log::trace!("No DNS settings to reset");
            return Ok(());
        };

        let Some(device) = self.device.take() else {
            log::trace!("No NetworkManager device set");
            return Ok(());
        };
        self.keep_dns(&device, &[]);
        let device_path = match self.connection.fetch_device(&device) {
            Ok(device_path) => device_path,
            Err(Error::DeviceNotFound) => {
                log::debug!("NetworkManager device ({device}) does not exist");
                return Ok(());
            }
            Err(error) => return Err(error),
        };

        if network_manager::device_is_ready(self.connection.get_device_state(&device_path)?) {
            self.connection
                .reapply_settings(&device_path, settings_backup, 0u64)?;
        }
        Ok(())
    }
}
