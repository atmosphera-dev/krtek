//! NetworkManager is the one-stop-shop of network configuration on Linux.
use super::systemd_resolved;
pub use dbus::arg::{RefArg, Variant};
use dbus::{
    arg,
    blocking::{Proxy, SyncConnection, stdintf::org_freedesktop_dbus::Properties},
    message::MatchRule,
};
use std::{
    collections::HashMap,
    fs,
    net::IpAddr,
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
    time::{Duration, Instant},
};

const NM_BUS: &str = "org.freedesktop.NetworkManager";
const NM_MANAGER: &str = "org.freedesktop.NetworkManager";
const NM_MANAGER_PATH: &str = "/org/freedesktop/NetworkManager";
const CONNECTIVITY_CHECK_KEY: &str = "ConnectivityCheckEnabled";

const NM_DNS_MANAGER: &str = "org.freedesktop.NetworkManager.DnsManager";
const NM_DNS_MANAGER_PATH: &str = "/org/freedesktop/NetworkManager/DnsManager";
const NM_DEVICE: &str = "org.freedesktop.NetworkManager.Device";

const NM_IP4_CONFIG: &str = "org.freedesktop.NetworkManager.IP4Config";
const NM_IP6_CONFIG: &str = "org.freedesktop.NetworkManager.IP6Config";
const DEVICE_READY_TIMEOUT: Duration = Duration::from_secs(15);
const RC_MANAGEMENT_MODE_KEY: &str = "RcManager";
const DEVICE_GONE_TIMEOUT: Duration = Duration::from_secs(5);
const DEVICE_GONE_PAUSE: Duration = Duration::from_millis(50);
const DNS_MODE_KEY: &str = "Mode";
const DNS_FIRST_PRIORITY: i32 = -2147483647;

const NM_DEVICE_STATE_IP_CHECK: u32 = 80;
const NM_DEVICE_STATE_SECONDARY: u32 = 90;
const NM_DEVICE_STATE_ACTIVATED: u32 = 100;

const NM_SETTINGS_INTERFACE: &str = "org.freedesktop.NetworkManager.Settings";
const NM_SETTINGS_CONNECTION_INTERFACE: &str = "org.freedesktop.NetworkManager.Settings.Connection";
const NM_SETTINGS_PATH: &str = "/org/freedesktop/NetworkManager/Settings";
const NM_CONNECTION_ACTIVE: &str = "org.freedesktop.NetworkManager.Connection.Active";

const NM_ADD_CONNECTION_VOLATILE: u32 = 0x2;
/// Krtek's addition: as the one above, it stays in /run.
const NM_UPDATE_CONNECTION_IN_MEMORY: u32 = 0x2;

const RPC_TIMEOUT: std::time::Duration = Duration::from_secs(3);

/// Krtek's addition: the one connection that Krtek adds, for DNS. Only this tells it from all others. After a
/// restart of NetworkManager its D-Bus path can be the one of somebody else's connection, and Mullvad's own
/// app gives the same name to its own.
pub const DNS_CONNECTION_UUID: &str = "0f202743-485e-41e4-9fb0-c7c1cde710ac";

/// What NetworkManager says when nobody has a UUID.
const NM_NO_SUCH_CONNECTION: &str = "org.freedesktop.NetworkManager.Settings.InvalidConnection";

const DBUS: &str = "org.freedesktop.DBus";
const DBUS_PATH: &str = "/org/freedesktop/DBus";
const DBUS_NO_OWNER: &str = "org.freedesktop.DBus.Error.NameHasNoOwner";
/// The socket of the bus is not there.
const DBUS_NOT_RUNNING: &str = "org.freedesktop.DBus.Error.FileNotFound";

const DBUS_UNKNOWN_METHOD: &str = "org.freedesktop.DBus.Error.UnknownMethod";

const NM_DEVICE_STATE_CHANGED: &str = "StateChanged";

pub type Result<T> = std::result::Result<T, Error>;
type NetworkSettings<'a> = HashMap<String, HashMap<String, Variant<Box<dyn RefArg + 'a>>>>;

#[derive(thiserror::Error, Debug)]
pub enum Error {
    #[error("Error while communicating over Dbus")]
    Dbus(#[from] dbus::Error),

    #[error("Failed to match the returned D-Bus object with expected type")]
    MatchDBusTypeError(#[from] dbus::arg::TypeMismatchError),

    #[error(
        "NM is configured to manage DNS via systemd-resolved but systemd-resolved is not managing /etc/resolv.conf: {0}"
    )]
    SystemdResolvedNotManagingResolvconf(systemd_resolved::Error),

    #[error("Configuration has no device associated to it")]
    NoDevice,

    #[error("NetworkManager is too old: {0}.{1}")]
    NMTooOld(u32, u32),

    #[error("NetworkManager is too new to manage DNS: {0}.{1}")]
    NMTooNewFroDns(u32, u32),

    #[error("Failed to parse NetworkManager version string: {0}")]
    ParseNmVersionError(String),

    #[error("Device inactive: {0}")]
    DeviceNotReady(u32),

    #[error("Device not found")]
    DeviceNotFound,

    #[error("NetworkManager not detected")]
    NetworkManagerNotDetected,

    #[error("NetworkManager is using dnsmasq to manage DNS")]
    UsingDnsmasq,

    #[error("NetworkManager is too old: {0}")]
    TooOldNetworkManager(String),

    #[error("NetworkManager is not managing DNS")]
    NetworkManagerNotManagingDns,

    #[error("Failed to get devices from NetworkManager object")]
    ObtainDevices,
}

pub type VariantRefArg = Variant<Box<dyn RefArg>>;
pub type VariantMap = HashMap<String, VariantRefArg>;
// settings are a{sa{sv}}
pub type DeviceConfig = HashMap<String, VariantMap>;

/// Krtek's addition: remove what [`NetworkManager::create_dns_device`] of another process has left. Where
/// there is no system bus, there is no NetworkManager either, and nothing is left.
pub fn remove_left_dns_device() -> Result<()> {
    match NetworkManager::new() {
        Ok(network_manager) => network_manager.remove_dns_device().map(drop),
        Err(Error::Dbus(error)) if error.name() == Some(DBUS_NOT_RUNNING) => Ok(()),
        Err(error) => Err(error),
    }
}

/// Implements functionality to control NetworkManager over DBus.
pub struct NetworkManager {
    connection: Arc<SyncConnection>,
}

impl NetworkManager {
    pub fn new() -> Result<Self> {
        Ok(Self {
            connection: crate::get_connection()?,
        })
    }

    /// With a connection of its own, for reading without holding up whoever changes something.
    pub fn new_connection() -> Result<Self> {
        Ok(Self {
            connection: Arc::new(SyncConnection::new_system()?),
        })
    }

    /// Krtek's change: add and activate the connection with [`DNS_CONNECTION_UUID`], for the link `interface`.
    /// There is one at a time: what an earlier process has left is removed.
    pub fn create_dns_device(&self, interface: &str, mut config: DeviceConfig) -> Result<NMDevice> {
        if self.remove_dns_device()? {
            self.wait_until_device_is_gone(interface);
        }
        let uuid = Variant(Box::new(DNS_CONNECTION_UUID.to_owned()) as Box<dyn RefArg>);
        let connection = config.entry("connection".to_owned()).or_default();
        connection.insert("uuid".to_owned(), uuid);
        let device = self.create_network_device_inner(&config)?;
        if let Err(err) = self.wait_until_device_is_ready(&device.device_path) {
            if let Err(removal_error) = self.remove_dns_device() {
                log::error!(
                    "Failed to remove network device after it not becoming ready fast enough: {}",
                    removal_error
                );
            }
            return Err(err);
        }

        Ok(device)
    }

    pub fn get_interface_name(&self, network_device: &NMDevice) -> Result<String> {
        network_device
            .device_proxy(&self.connection)
            .get(NM_DEVICE, "Interface")
            .map_err(Error::Dbus)
    }

    /// The current state of the device.
    ///
    /// <https://networkmanager.pages.freedesktop.org/NetworkManager/NetworkManager/gdbus-org.freedesktop.NetworkManager.Device.html#gdbus-property-org-freedesktop-NetworkManager-Device.State>
    pub fn get_device_state(&self, device: &dbus::Path<'_>) -> Result<u32> {
        self.as_path(device)
            .get(NM_DEVICE, "State")
            .map_err(Error::Dbus)
    }

    fn create_network_device_inner(&self, config: &DeviceConfig) -> Result<NMDevice> {
        let config_path: dbus::Path<'static> = match self.add_connection_2(config) {
            Ok((path, _result)) => path,
            Err(Error::Dbus(dbus_error)) if dbus_error.name() == Some(DBUS_UNKNOWN_METHOD) => {
                self.add_connection_unsaved(config)?.0
            }
            Err(err) => {
                log::error!(
                    "Failed to create a new interface via AddConnection2: {}",
                    err
                );
                return Err(err);
            }
        };

        let manager = self.nm_manager();
        let (connection_path,): (dbus::Path<'static>,) = manager
            .method_call(
                NM_MANAGER,
                "ActivateConnection",
                (
                    &config_path,
                    &dbus::Path::new("/").unwrap(),
                    &dbus::Path::new("/").unwrap(),
                ),
            )
            .map_err(Error::Dbus)?;

        let connection = Proxy::new(NM_BUS, &connection_path, RPC_TIMEOUT, &*self.connection);
        let device_paths: Vec<dbus::Path<'static>> = connection
            .get(NM_CONNECTION_ACTIVE, "Devices")
            .map_err(Error::Dbus)?;
        let device_path = device_paths.into_iter().next().ok_or(Error::NoDevice)?;

        Ok(NMDevice { device_path })
    }

    pub fn version_string(&self) -> Result<String> {
        let manager = self.nm_manager();
        manager.get(NM_MANAGER, "Version").map_err(Error::Dbus)
    }

    fn add_connection_2(
        &self,
        settings_map: &DeviceConfig,
    ) -> Result<(dbus::Path<'static>, DeviceConfig)> {
        let args: VariantMap = HashMap::new();

        Proxy::new(NM_BUS, NM_SETTINGS_PATH, RPC_TIMEOUT, &*self.connection)
            .method_call(
                NM_SETTINGS_INTERFACE,
                "AddConnection2",
                (settings_map, NM_ADD_CONNECTION_VOLATILE, args),
            )
            .map_err(Error::Dbus)
    }

    fn add_connection_unsaved(
        &self,
        settings_map: &DeviceConfig,
    ) -> Result<(dbus::Path<'static>,)> {
        Proxy::new(NM_BUS, NM_SETTINGS_PATH, RPC_TIMEOUT, &*self.connection)
            .method_call(
                NM_SETTINGS_INTERFACE,
                "AddConnectionUnsaved",
                (settings_map,),
            )
            .map_err(Error::Dbus)
    }

    fn wait_until_device_is_ready(&self, device: &dbus::Path<'_>) -> Result<()> {
        let device_state = self.get_device_state(device)?;

        if !device_is_ready(device_state) {
            let deadline = Instant::now() + DEVICE_READY_TIMEOUT;

            let mut match_rule = MatchRule::new_signal(NM_DEVICE, NM_DEVICE_STATE_CHANGED);

            match_rule.path = Some(device.clone().into_static());
            let device_state = Arc::new(AtomicU32::new(device_state));

            {
                let shared_device_state = device_state.clone();
                let device_matcher = self
                    .connection
                    .add_match(
                        match_rule,
                        move |state_change: DeviceStateChange, _connection, _message| {
                            log::debug!("Received new tunnel state change: {:?}", state_change);
                            let new_state = state_change.new_state;
                            shared_device_state.store(new_state, Ordering::Release);
                            true
                        },
                    )
                    .map_err(Error::Dbus)?;
                while Instant::now() < deadline
                    && !device_is_ready(device_state.load(Ordering::Acquire))
                {
                    if let Err(err) = self.connection.process(RPC_TIMEOUT) {
                        log::error!(
                            "DBus connection failed while waiting for device to be ready: {}",
                            err
                        );
                    }
                }

                if let Err(err) = self.connection.remove_match(device_matcher) {
                    log::error!("Failed to remove match from DBus connection: {}", err);
                }
            }

            let final_device_state = device_state.load(Ordering::Acquire);
            if !device_is_ready(final_device_state) {
                return Err(Error::DeviceNotReady(final_device_state));
            }
        }
        Ok(())
    }

    /// Krtek's change: remove the connection with [`DNS_CONNECTION_UUID`], whoever has added it and however
    /// often NetworkManager was restarted since. Its device goes with it, a moment later. Returns whether
    /// there was one.
    pub fn remove_dns_device(&self) -> Result<bool> {
        let Some(connection) = self.dns_connection()? else {
            return Ok(false);
        };
        let (): () = connection.method_call(NM_SETTINGS_CONNECTION_INTERFACE, "Delete", ())?;
        Ok(true)
    }

    /// Krtek's addition: what [`Self::set_dns`] does ends with this run of NetworkManager. Its next one reads
    /// the connection, so the servers have to be there too. Without `servers` they are removed from it.
    ///
    /// Only of the connection with [`DNS_CONNECTION_UUID`], if that one is for the link `interface`.
    pub fn keep_dns(&self, interface: &str, servers: &[IpAddr]) -> Result<()> {
        let Some(connection) = self.dns_connection()? else {
            return Ok(());
        };
        let (mut settings,): (NetworkSettings<'_>,) =
            connection.method_call(NM_SETTINGS_CONNECTION_INTERFACE, "GetSettings", ())?;
        if !is_for_link(&settings, interface) {
            return Ok(());
        }
        Self::forget_dns_config(&mut settings);
        Self::add_dns_config(&mut settings, servers);
        let arguments = VariantMap::new();
        let (_result,): (VariantMap,) = connection.method_call(
            NM_SETTINGS_CONNECTION_INTERFACE,
            "Update2",
            (settings, NM_UPDATE_CONNECTION_IN_MEMORY, arguments),
        )?;
        Ok(())
    }

    /// Krtek's addition: the connection with [`DNS_CONNECTION_UUID`]. All calls to it go to the run of
    /// NetworkManager that runs now. For the next one the path means something else.
    fn dns_connection(&self) -> Result<Option<Proxy<'static, &SyncConnection>>> {
        let Some(manager) = self.running_manager()? else {
            return Ok(None);
        };
        let settings = Proxy::new(&manager, NM_SETTINGS_PATH, RPC_TIMEOUT, &*self.connection);
        let found: std::result::Result<(dbus::Path<'static>,), _> = settings.method_call(
            NM_SETTINGS_INTERFACE,
            "GetConnectionByUuid",
            (DNS_CONNECTION_UUID,),
        );
        match found {
            Ok((path,)) => Ok(Some(Proxy::new(
                manager,
                path,
                RPC_TIMEOUT,
                &*self.connection,
            ))),
            Err(error) if error.name() == Some(NM_NO_SUCH_CONNECTION) => Ok(None),
            Err(error) => Err(Error::Dbus(error)),
        }
    }

    /// Krtek's addition: NetworkManager refuses a new connection for a link that it is still taking down.
    fn wait_until_device_is_gone(&self, interface: &str) {
        let deadline = Instant::now() + DEVICE_GONE_TIMEOUT;
        // Any other error can come from a device that has gone while it was asked.
        while !matches!(self.fetch_device(interface), Err(Error::DeviceNotFound)) {
            if Instant::now() >= deadline {
                log::warn!("NetworkManager has not removed the earlier link {interface}");
                return;
            }
            std::thread::sleep(DEVICE_GONE_PAUSE);
        }
    }

    /// Krtek's addition: the D-Bus address that only the NetworkManager has which runs now. It is not
    /// started for this.
    fn running_manager(&self) -> Result<Option<String>> {
        let bus = Proxy::new(DBUS, DBUS_PATH, RPC_TIMEOUT, &*self.connection);
        match bus.method_call(DBUS, "GetNameOwner", (NM_BUS,)) {
            Ok((owner,)) => Ok(Some(owner)),
            Err(error) if error.name() == Some(DBUS_NO_OWNER) => Ok(None),
            Err(error) => Err(Error::Dbus(error)),
        }
    }

    /// Ensures NetworkManager's connectivity check is disabled and returns the connectivity check
    /// previous state. Returns true only if the connectivity check was enabled and is now
    /// disabled. Disabling the connectivity check should be done before a firewall is applied
    /// due to the fact that blocking DNS requests can make it hang:
    /// <https://gitlab.freedesktop.org/NetworkManager/NetworkManager/-/issues/404>
    pub fn disable_connectivity_check(&self) -> Option<bool> {
        let nm_manager = self.nm_manager();
        match nm_manager.get(NM_MANAGER, CONNECTIVITY_CHECK_KEY) {
            Ok(true) => {
                if let Err(err) = nm_manager.set(NM_MANAGER, CONNECTIVITY_CHECK_KEY, false) {
                    log::error!(
                        "Failed to disable NetworkManager connectivity check: {}",
                        err
                    );
                    Some(false)
                } else {
                    Some(true)
                }
            }
            Ok(false) => Some(false),
            Err(_) => None,
        }
    }

    /// Enabled NetworkManager's connectivity check. Fails silently.
    pub fn enable_connectivity_check(&self) {
        if let Err(err) = self
            .nm_manager()
            .set(NM_MANAGER, CONNECTIVITY_CHECK_KEY, true)
        {
            log::error!("Failed to reset NetworkManager connectivity check: {}", err);
        }
    }

    fn nm_manager(&self) -> Proxy<'_, &SyncConnection> {
        Proxy::new(NM_BUS, NM_MANAGER_PATH, RPC_TIMEOUT, &*self.connection)
    }

    pub fn ensure_network_manager_exists(&self) -> Result<()> {
        match self
            .as_manager()
            .get::<Box<dyn RefArg>>(NM_MANAGER, "Version")
        {
            Ok(_) => Ok(()),
            Err(err) => {
                log::error!("Failed to read version of NetworkManager {}", err);
                Err(Error::NetworkManagerNotDetected)
            }
        }
    }

    pub fn ensure_can_be_used_to_manage_dns(&self) -> Result<()> {
        self.ensure_resolv_conf_is_managed()?;
        self.ensure_network_manager_exists()?;
        Ok(())
    }
    pub fn ensure_resolv_conf_is_managed(&self) -> Result<()> {
        // check if NM is set to manage resolv.conf
        let management_mode: String = self
            .as_dns_manager()
            .get(NM_DNS_MANAGER, RC_MANAGEMENT_MODE_KEY)?;
        if management_mode == "unmanaged" {
            return Err(Error::NetworkManagerNotManagingDns);
        }

        if management_mode == "systemd-resolved" {
            return match systemd_resolved::SystemdResolved::new() {
                Ok(_) => Ok(()),
                Err(err) => Err(Error::SystemdResolvedNotManagingResolvconf(err)),
            };
        }

        let dns_mode: String = self
            .as_dns_manager()
            .get(NM_DNS_MANAGER, DNS_MODE_KEY)
            .map_err(Error::Dbus)?;

        match dns_mode.as_ref() {
            // NM can't setup config for multiple interfaces with dnsmasq
            "dnsmasq" => return Err(Error::UsingDnsmasq),
            // If NetworkManager isn't managing DNS for us, it's useless.
            "none" => return Err(Error::NetworkManagerNotManagingDns),
            _ => (),
        };

        if !verify_etc_resolv_conf_contents() {
            log::debug!(
                "/etc/resolv.conf differs from reference resolv.conf, therefore NM is not managing DNS"
            );
            return Err(Error::NetworkManagerNotManagingDns);
        }

        Ok(())
    }

    fn as_manager(&'_ self) -> Proxy<'_, &SyncConnection> {
        Proxy::new(NM_BUS, NM_MANAGER_PATH, RPC_TIMEOUT, &*self.connection)
    }

    fn as_dns_manager(&'_ self) -> Proxy<'_, &SyncConnection> {
        Proxy::new(NM_BUS, NM_DNS_MANAGER_PATH, RPC_TIMEOUT, &*self.connection)
    }

    fn as_path<'a>(&'a self, device: &'a dbus::Path<'a>) -> Proxy<'a, &'a SyncConnection> {
        Proxy::new(NM_BUS, device, RPC_TIMEOUT, &*self.connection)
    }

    pub fn set_dns(&mut self, interface_name: &str, servers: &[IpAddr]) -> Result<DeviceConfig> {
        let device_path = self.fetch_device(interface_name)?;
        self.wait_until_device_is_ready(&device_path)?;

        let device = self.as_path(&device_path);
        // Get the last applied connection
        let (mut settings, version_id): (NetworkSettings<'_>, u64) =
            device.method_call(NM_DEVICE, "GetAppliedConnection", (0u32,))?;

        // Krtek's addition: those are only there if NetworkManager has restarted since [`Self::keep_dns`]. They
        // are Krtek's own, so nothing may put them back.
        if is_krteks(&settings) {
            Self::forget_dns_config(&mut settings);
        }

        // Keep changed routes.
        // These routes were modified outside NM, likely by RouteManager.
        if let Some(ipv4_settings) = settings.get_mut("ipv4") {
            let device_ip4_config: dbus::Path<'_> =
                device.get(NM_DEVICE, "Ip4Config").map_err(Error::Dbus)?;

            let device_routes: Vec<Vec<u32>> = self
                .as_path(&device_ip4_config)
                .get(NM_IP4_CONFIG, "Routes")
                .map_err(Error::Dbus)?;

            let device_route_data: Vec<HashMap<String, Variant<Box<dyn RefArg>>>> = self
                .as_path(&device_ip4_config)
                .get(NM_IP4_CONFIG, "RouteData")
                .map_err(Error::Dbus)?;

            ipv4_settings.insert("route-metric".to_string(), Variant(Box::new(0u32)));
            ipv4_settings.insert("routes".to_string(), Variant(Box::new(device_routes)));
            ipv4_settings.insert(
                "route-data".to_string(),
                Variant(Box::new(device_route_data)),
            );
        }

        if let Some(ipv6_settings) = settings.get_mut("ipv6") {
            let device_ip6_config: dbus::Path<'_> =
                device.get(NM_DEVICE, "Ip6Config").map_err(Error::Dbus)?;

            let device_addresses6: Vec<(Vec<u8>, u32, Vec<u8>)> = self
                .as_path(&device_ip6_config)
                .get(NM_IP6_CONFIG, "Addresses")
                .map_err(Error::Dbus)?;

            let device_routes6: Vec<(Vec<u8>, u32, Vec<u8>, u32)> = self
                .as_path(&device_ip6_config)
                .get(NM_IP6_CONFIG, "Routes")
                .map_err(Error::Dbus)?;

            let device_route6_data: Vec<HashMap<String, Variant<Box<dyn RefArg>>>> = self
                .as_path(&device_ip6_config)
                .get(NM_IP6_CONFIG, "RouteData")
                .map_err(Error::Dbus)?;

            ipv6_settings.insert("route-metric".to_string(), Variant(Box::new(0u32)));
            ipv6_settings.insert("routes".to_string(), Variant(Box::new(device_routes6)));
            ipv6_settings.insert(
                "route-data".to_string(),
                Variant(Box::new(device_route6_data)),
            );
            // if the link contains link local addresses, addresses shouldn't be reset
            if ipv6_settings
                .get("method")
                .map(|method| {
                    // if IPv6 isn't enabled, IPv6 method will be set to "ignore", in which case we
                    // shouldn't reapply any config for ipv6
                    method.as_str() != Some("link-local") && method.as_str() != Some("ignore")
                })
                .unwrap_or(true)
            {
                ipv6_settings.insert(
                    "addresses".to_string(),
                    Variant(Box::new(device_addresses6)),
                );
            }
        }

        let mut settings_backup =
            HashMap::<String, HashMap<String, Variant<Box<dyn RefArg>>>>::new();
        for (top_key, map) in settings.iter() {
            let mut inner_dict = HashMap::<String, Variant<Box<dyn RefArg>>>::new();
            for (key, variant) in map.iter() {
                inner_dict.insert(key.clone(), Variant(variant.0.box_clone()));
            }
            settings_backup.insert(top_key.clone(), inner_dict);
        }

        Self::add_dns_config(&mut settings, servers);

        self.reapply_settings(&device_path, settings, version_id)?;
        Ok(settings_backup)
    }

    /// The DNS servers that a device has now, from its network or from its settings.
    pub fn get_dns(&self, interface_name: &str) -> Result<Vec<IpAddr>> {
        let device_path = self.fetch_device(interface_name)?;
        let device = self.as_path(&device_path);
        let mut servers = vec![];

        let ip4_config: dbus::Path<'_> = device.get(NM_DEVICE, "Ip4Config")?;
        // This is the path when there is none.
        if &*ip4_config != "/" {
            let nameservers: Vec<HashMap<String, Variant<Box<dyn RefArg>>>> = self
                .as_path(&ip4_config)
                .get(NM_IP4_CONFIG, "NameserverData")?;
            let addresses = nameservers
                .iter()
                .filter_map(|nameserver| nameserver.get("address")?.0.as_str()?.parse().ok());
            servers.extend(addresses.map(IpAddr::V4));
        }

        let ip6_config: dbus::Path<'_> = device.get(NM_DEVICE, "Ip6Config")?;
        if &*ip6_config != "/" {
            let nameservers: Vec<Vec<u8>> = self
                .as_path(&ip6_config)
                .get(NM_IP6_CONFIG, "Nameservers")?;
            let addresses = nameservers
                .into_iter()
                .filter_map(|address| <[u8; 16]>::try_from(address).ok());
            servers.extend(addresses.map(IpAddr::from));
        }
        Ok(servers)
    }

    /// Attempts to update the configuration of a device without deactivating it.
    ///
    /// <https://networkmanager.pages.freedesktop.org/NetworkManager/NetworkManager/gdbus-org.freedesktop.NetworkManager.Device.html#gdbus-method-org-freedesktop-NetworkManager-Device.Reapply>
    pub fn reapply_settings<Settings: arg::Append>(
        &self,
        device: &dbus::Path<'_>,
        settings: Settings,
        version_id: u64,
    ) -> Result<()> {
        self.as_path(device).method_call::<(), _, _, _>(
            NM_DEVICE,
            "Reapply",
            (settings, version_id, 0u32),
        )?;
        Ok(())
    }

    /// For each kind of address that `servers` has.
    fn add_dns_config(settings: &mut NetworkSettings<'_>, servers: &[IpAddr]) {
        let v4_dns: Vec<u32> = servers
            .iter()
            .filter_map(|server| {
                match server {
                    // Network-byte order
                    IpAddr::V4(server) => Some(u32::to_be((*server).into())),
                    IpAddr::V6(_) => None,
                }
            })
            .collect();
        if !v4_dns.is_empty() {
            Self::update_dns_config(settings, "ipv4", v4_dns);
        }

        let v6_dns: Vec<Vec<u8>> = servers
            .iter()
            .filter_map(|server| match server {
                IpAddr::V4(_) => None,
                IpAddr::V6(server) => Some(server.octets().to_vec()),
            })
            .collect();
        if !v6_dns.is_empty() {
            Self::update_dns_config(settings, "ipv6", v6_dns);
        }
    }

    /// Krtek's addition: what [`Self::add_dns_config`] has set.
    fn forget_dns_config(settings: &mut NetworkSettings<'_>) {
        for protocol in ["ipv4", "ipv6"] {
            if let Some(settings) = settings.get_mut(protocol) {
                // NetworkManager tells the servers in both ways, and believes the second one.
                for key in ["dns", "dns-data", "dns-priority", "dns-search"] {
                    settings.remove(key);
                }
            }
        }
    }

    fn update_dns_config<'a, T>(
        settings: &mut NetworkSettings<'a>,
        ip_protocol: &'static str,
        servers: T,
    ) where
        T: RefArg + 'a,
    {
        let settings = match settings.get_mut(ip_protocol) {
            Some(ip_protocol) => ip_protocol,
            None => {
                settings.insert(ip_protocol.to_string(), HashMap::new());
                settings.get_mut(ip_protocol).unwrap()
            }
        };

        settings.insert(
            "method".to_string(),
            Variant(Box::new("manual".to_string())),
        );
        settings.insert(
            "dns-priority".to_string(),
            Variant(Box::new(DNS_FIRST_PRIORITY)),
        );
        settings.insert("dns".to_string(), Variant(Box::new(servers)));
        settings.insert(
            "dns-search".to_string(),
            Variant(Box::new(vec!["~.".to_string()])),
        );
    }

    pub fn fetch_device(&self, interface_name: &str) -> Result<dbus::Path<'static>> {
        let devices: Box<dyn RefArg> = self
            .as_manager()
            .get(NM_MANAGER, "Devices")
            .map_err(Error::Dbus)?;
        let iter = devices
            .as_iter()
            .ok_or(Error::ObtainDevices)?
            .map(|device| device.box_clone());

        for device_item in iter {
            // Copy due to lifetime weirdness
            let device_path = device_item
                .as_any()
                .downcast_ref::<dbus::Path<'_>>()
                .ok_or(Error::ObtainDevices)?;

            let device_name: String = self
                .as_path(device_path)
                .get(NM_DEVICE, "Interface")
                .map_err(Error::Dbus)?;

            if device_name != interface_name {
                continue;
            }

            return Ok(device_path.clone());
        }
        Err(Error::DeviceNotFound)
    }

    pub fn convert_address_to_dbus(address: &IpAddr) -> VariantMap {
        let mut map: VariantMap = HashMap::new();
        map.insert(
            "address".to_string(),
            Variant(Box::new(address.to_string())),
        );
        let prefix: u32 = if address.is_ipv4() { 32 } else { 128 };
        map.insert("prefix".to_string(), Variant(Box::new(prefix)));

        map
    }
}

#[derive(Debug)]
struct DeviceStateChange {
    new_state: u32,
    _old_state: u32,
    _reason: u32,
}

impl arg::ReadAll for DeviceStateChange {
    fn read(i: &mut arg::Iter<'_>) -> std::result::Result<Self, arg::TypeMismatchError> {
        Ok(DeviceStateChange {
            new_state: i.read()?,
            _old_state: i.read()?,
            _reason: i.read()?,
        })
    }
}

impl dbus::message::SignalArgs for DeviceStateChange {
    const NAME: &'static str = NM_DEVICE_STATE_CHANGED;
    const INTERFACE: &'static str = NM_DEVICE;
}

#[derive(Debug)]
pub struct NMDevice {
    device_path: dbus::Path<'static>,
}

impl NMDevice {
    fn device_proxy<'a>(&'a self, connection: &'a SyncConnection) -> Proxy<'a, &'a SyncConnection> {
        Proxy::new(NM_BUS, &self.device_path, RPC_TIMEOUT, connection)
    }
}

/// Krtek's addition: whether a connection is for the link with this name.
fn is_for_link(settings: &NetworkSettings<'_>, interface: &str) -> bool {
    connection_setting(settings, "interface-name") == Some(interface)
}

/// Krtek's addition: whether it is the connection with [`DNS_CONNECTION_UUID`].
fn is_krteks(settings: &NetworkSettings<'_>) -> bool {
    connection_setting(settings, "uuid") == Some(DNS_CONNECTION_UUID)
}

fn connection_setting<'a>(settings: &'a NetworkSettings<'_>, key: &str) -> Option<&'a str> {
    settings.get("connection")?.get(key)?.0.as_str()
}

/// Any state above `NM_DEVICE_STATE_IP_CONFIG` is considered to be an OK state to change the
/// DNS config. For the enums, see <https://developer.gnome.org/NetworkManager/stable/nm-dbus-types.html#NMDeviceState>
pub fn device_is_ready(device_state: u32) -> bool {
    const READY_STATES: [u32; 3] = [
        NM_DEVICE_STATE_IP_CHECK,
        NM_DEVICE_STATE_SECONDARY,
        NM_DEVICE_STATE_ACTIVATED,
    ];
    READY_STATES.contains(&device_state)
}

// Verify that the contents of /etc/resolv.conf match what NM expects them to be.
fn verify_etc_resolv_conf_contents() -> bool {
    let parse_resolv_conf_file = |path| {
        let buf = fs::read(path).ok()?;
        resolv_conf::Config::parse(&buf).ok()
    };

    let Some(actual_resolv_conf) = parse_resolv_conf_file("/etc/resolv.conf") else {
        return false;
    };
    let Some(expected_resolv_conf) = parse_resolv_conf_file("/var/run/NetworkManager/resolv.conf")
    else {
        return false;
    };

    actual_resolv_conf == expected_resolv_conf
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(value: &str) -> VariantRefArg {
        Variant(Box::new(value.to_owned()))
    }

    /// As NetworkManager tells them.
    fn settings() -> DeviceConfig {
        let connection = VariantMap::from([("interface-name".to_owned(), text("mullvad-dns"))]);
        let manual = || VariantMap::from([("method".to_owned(), text("manual"))]);
        DeviceConfig::from([
            ("connection".to_owned(), connection),
            ("ipv4".to_owned(), manual()),
            ("ipv6".to_owned(), manual()),
        ])
    }

    fn keys(settings: &DeviceConfig, protocol: &str) -> Vec<String> {
        let mut keys: Vec<_> = settings[protocol].keys().cloned().collect();
        keys.sort_unstable();
        keys
    }

    #[test]
    fn only_the_link_of_a_connection_gets_its_servers() {
        assert!(is_for_link(&settings(), "mullvad-dns"));
        assert!(!is_for_link(&settings(), "krtek-names"));
        assert!(!is_for_link(&DeviceConfig::new(), "mullvad-dns"));
    }

    #[test]
    fn only_one_connection_is_krteks() {
        let mut settings = settings();
        assert!(!is_krteks(&settings));
        for (uuid, expected) in [
            (DNS_CONNECTION_UUID, true),
            ("7dc7c99e-e2cb-4bc8-af66-fe55be6318c3", false),
        ] {
            let connection = settings.get_mut("connection").unwrap();
            connection.insert("uuid".to_owned(), text(uuid));
            assert_eq!(is_krteks(&settings), expected);
        }
    }

    #[test]
    fn servers_replace_those_from_before_and_go_without_a_trace() {
        let ip = |text: &str| text.parse::<IpAddr>().unwrap();
        let mut settings = settings();
        NetworkManager::add_dns_config(&mut settings, &[ip("10.64.0.1"), ip("fd00::1")]);
        // NetworkManager adds this one.
        let ipv4 = settings.get_mut("ipv4").unwrap();
        ipv4.insert("dns-data".to_owned(), text("10.64.0.1"));
        let set = ["dns", "dns-priority", "dns-search", "method"];
        assert_eq!(keys(&settings, "ipv6"), set);

        NetworkManager::forget_dns_config(&mut settings);
        NetworkManager::add_dns_config(&mut settings, &[ip("192.0.2.53")]);
        assert_eq!(keys(&settings, "ipv4"), set);
        let servers = settings["ipv4"]["dns"].0.as_any().downcast_ref();
        assert_eq!(servers, Some(&vec![u32::from_ne_bytes([192, 0, 2, 53])]));
        assert_eq!(keys(&settings, "ipv6"), ["method"]);

        NetworkManager::forget_dns_config(&mut settings);
        assert_eq!(keys(&settings, "ipv4"), ["method"]);
    }
}
