use krtek_private_paths::{StoreError, replace_policy};
use mullvad_types::settings::local_network_access::{
    LocalNetworkAccess, PolicyError, status::SettingsSource,
};
use mullvad_types::{
    access_method::Error as ApiAccessMethodError,
    custom_list::Error as CustomListError,
    relay_constraints::{Multihop, RelayConstraints, RelaySettings, WireguardConstraints},
    settings::{DnsState, Settings, SettingsKey, SettingsKeyList},
};
use std::{
    fmt::{self, Display},
    future::ready,
    ops::Deref,
    path::{Path, PathBuf},
    pin::Pin,
};
use storage::{COMPLETE_INTERVAL, Completing};
use talpid_core::firewall::is_local_address;
use talpid_error::ErrorExt;
use tokio::{
    fs,
    io::{self, AsyncWriteExt},
};

#[cfg(target_os = "linux")]
pub mod file_vault;
#[cfg(any(target_os = "android", target_os = "linux", test))]
pub(crate) mod home_import;
pub mod home_tunnel;
pub mod patch;
pub(crate) mod small_file;
pub(crate) mod storage;

#[cfg(test)]
mod local_network_access_tests;

const SETTINGS_FILE: &str = "settings.json";

#[derive(thiserror::Error, Debug)]
pub enum Error {
    #[error("Unable to read settings file {0}")]
    ReadError(String, #[source] io::Error),

    #[error("Unable to parse settings file")]
    ParseError(#[source] serde_json::Error),

    #[error("Unable to remove settings file {0}")]
    DeleteError(String, #[source] io::Error),

    #[error("Unable to serialize settings to JSON")]
    SerializeError(#[source] serde_json::Error),

    #[error("Unable to write settings to {0}")]
    WriteError(String, #[source] io::Error),

    #[error("Failed to apply settings update")]
    UpdateFailed(Box<dyn std::error::Error + Send + Sync>),

    #[error("Failed to parse IP network from string: {0}")]
    ParseIp(String),
}

/// Converts an [Error] to a management interface status
impl From<Error> for mullvad_management_interface::Status {
    fn from(error: Error) -> mullvad_management_interface::Status {
        use mullvad_management_interface::{Code, Status};
        let details = error.not_saved_because().unwrap_or_default();
        match error {
            Error::DeleteError(..) | Error::WriteError(..) | Error::ReadError(..) => {
                Status::with_details(Code::FailedPrecondition, error.to_string(), details.into())
            }
            Error::UpdateFailed(err)
                if err
                    .downcast_ref::<mullvad_types::custom_list::Error>()
                    .is_some() =>
            {
                let custom_list_err = *err.downcast::<CustomListError>().unwrap();
                handle_custom_list_error(custom_list_err)
            }
            Error::UpdateFailed(err) if err.downcast_ref::<ApiAccessMethodError>().is_some() => {
                let api_access_method_err = *err.downcast::<ApiAccessMethodError>().unwrap();
                handle_api_access_method_error(api_access_method_err)
            }
            Error::UpdateFailed(err) if err.downcast_ref::<PolicyError>().is_some() => {
                let error = *err.downcast::<PolicyError>().unwrap();
                let code = if error == PolicyError::Conflict {
                    Code::Aborted
                } else {
                    Code::InvalidArgument
                };
                Status::with_details(code, error.to_string(), details.into())
            }
            Error::SerializeError(..)
            | Error::ParseError(..)
            | Error::UpdateFailed(..)
            | Error::ParseIp(..) => {
                Status::with_details(Code::Internal, error.to_string(), details.into())
            }
        }
    }
}

impl Error {
    /// The reason as the word that the apps know, if there is one for it.
    pub(crate) fn not_saved_because(&self) -> Option<&'static [u8]> {
        use mullvad_management_interface::{
            NOT_SAVED_DISK_FULL_DETAILS as FULL,
            NOT_SAVED_DISK_NOT_WRITABLE_DETAILS as NOT_WRITABLE, RANGE_USED_TWICE_DETAILS as TWICE,
        };
        match self {
            Self::WriteError(_, error) | Self::DeleteError(_, error) if is_full(error) => {
                Some(FULL)
            }
            // Nothing was tried, since the file has other settings. See `storage::save`.
            Self::WriteError(_, error) if error.kind() == io::ErrorKind::Other => None,
            Self::WriteError(..) | Self::DeleteError(..) => Some(NOT_WRITABLE),
            Self::UpdateFailed(error) => match error.downcast_ref::<StoreError>() {
                Some(StoreError::Full) => Some(FULL),
                Some(StoreError::NotWritable) => Some(NOT_WRITABLE),
                Some(StoreError::Unknown) => None,
                None => matches!(
                    error.downcast_ref::<PolicyError>(),
                    Some(PolicyError::HomeTunnel(
                        home_tunnel::PolicyError::LocalCollision
                    ))
                )
                .then_some(TWICE),
            },
            _ => None,
        }
    }
}

/// Whether it helps to free some space.
fn is_full(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded
    )
}

fn handle_api_access_method_error(
    api_access_method_err: ApiAccessMethodError,
) -> mullvad_management_interface::Status {
    use mullvad_management_interface::{Code, Status};
    match api_access_method_err {
        error @ ApiAccessMethodError::DuplicateName => Status::with_details(
            Code::AlreadyExists,
            error.to_string(),
            mullvad_management_interface::API_ACCESS_METHOD_EXISTS_DETAILS.into(),
        ),
        error => Status::unknown(error.to_string()),
    }
}

fn handle_custom_list_error(
    custom_list_err: CustomListError,
) -> mullvad_management_interface::Status {
    use mullvad_management_interface::{Code, Status};
    match custom_list_err {
        error @ CustomListError::ListExists | error @ CustomListError::DuplicateName => {
            Status::with_details(
                Code::AlreadyExists,
                error.to_string(),
                mullvad_management_interface::CUSTOM_LIST_LIST_EXISTS_DETAILS.into(),
            )
        }
        error @ CustomListError::NameTooLong => Status::with_details(
            Code::InvalidArgument,
            error.to_string(),
            mullvad_management_interface::CUSTOM_LIST_LIST_NAME_TOO_LONG_DETAILS.into(),
        ),
        error @ CustomListError::ListNotFound => Status::with_details(
            Code::NotFound,
            error.to_string(),
            mullvad_management_interface::CUSTOM_LIST_LIST_NOT_FOUND_DETAILS.into(),
        ),
    }
}

type ChangeListener =
    Box<dyn FnMut(&Settings) -> Pin<Box<dyn Future<Output = ()> + Send + Sync>> + Send + Sync>;

/// Whether the daemon should enable lockdown mode as a safety measure if
/// it fails to parse the settings file. Defaults to true.
///
/// Setting the `KRTEK_LOCKDOWN_ON_INVALID_SETTINGS` environment
/// variable to `false` disables the fallback, causing the daemon to disconnect
/// and leak. As we do not support downgrading settings to older formats,
/// this can be useful for developers that frequently run different builds.
static LOCKDOWN_ON_INVALID_SETTINGS: std::sync::LazyLock<bool> =
    std::sync::LazyLock::new(
        || match std::env::var("KRTEK_LOCKDOWN_ON_INVALID_SETTINGS") {
            Ok(value) => value != "false" && value != "0",
            Err(_) => true,
        },
    );

pub struct SettingsPersister {
    settings: Settings,
    path: PathBuf,
    on_change_listeners: Vec<ChangeListener>,
    storage: storage::State,
}

pub type MadeChanges = bool;

impl SettingsPersister {
    /// Loads user settings from file, or else from their copy. If both fail, it returns the
    /// defaults. The old file is kept under another name.
    pub async fn load(settings_dir: &Path) -> Self {
        Self::load_impl(
            settings_dir,
            #[cfg(any(target_os = "android", target_os = "linux", test))]
            None,
        )
        .await
    }

    /// Resume durable credential retirement before any startup settings rewrite.
    #[cfg(any(target_os = "android", target_os = "linux", test))]
    pub(crate) async fn load_with_home_retirement(
        settings_dir: &Path,
        vault: &dyn home_tunnel::Vault,
    ) -> Self {
        Self::load_impl(settings_dir, Some(vault)).await
    }

    async fn load_impl(
        settings_dir: &Path,
        #[cfg(any(target_os = "android", target_os = "linux", test))] vault: Option<
            &dyn home_tunnel::Vault,
        >,
    ) -> Self {
        let path = settings_dir.join(SETTINGS_FILE);
        let loaded = storage::load(&path).await;
        let source = loaded.source;
        let unreadable = loaded.unreadable;
        // `test` must not stand in for Linux. Its tests would pass without this in the daemon.
        #[cfg(any(
            target_os = "android",
            target_os = "linux",
            all(test, not(target_os = "linux"))
        ))]
        let was_read = source == SettingsSource::File && loaded.settings.is_ok();
        let LoadSettingsResult {
            settings,
            mut should_save,
        } = Self::with_safety_measure(loaded).await;

        let mut persister = SettingsPersister {
            settings,
            path,
            on_change_listeners: vec![],
            storage: storage::State {
                source,
                unreadable,
                completing: None,
                #[cfg(not(target_os = "android"))]
                rollout_seed: None,
            },
        };
        let complete = storage::tidy(&persister.path).await;
        persister.complete_later(complete);

        // The copy is as good as the file, so it is no loss of evidence to write it back.
        if source == SettingsSource::Copy {
            should_save = false;
            persister.save_at_start().await;
        }

        #[cfg(any(target_os = "android", target_os = "linux", test))]
        if let Some(vault) = vault
            && let Err(error) = persister.finish_home_retirement(vault).await
        {
            // Keep the journal for retry. Do not turn a missing/unreadable
            // settings file into evidence of a committed deletion on restart.
            log::warn!(
                "{}",
                error.display_chain_with_msg("Failed to resume Home tunnel retirement")
            );
            should_save = false;
        }

        if should_save {
            persister.save_at_start().await;
        }

        // If the settings were damaged or missing, somebody may still bring the old ones back.
        #[cfg(any(
            target_os = "android",
            target_os = "linux",
            all(test, not(target_os = "linux"))
        ))]
        if let Some(vault) = vault
            && was_read
        {
            persister.delete_orphaned_keys(vault).await;
        }

        persister
    }

    async fn save_at_start(&mut self) {
        if let Err(error) = self.save().await {
            log::error!(
                "{}",
                error.display_chain_with_msg("Failed to save updated settings")
            );
        }
    }

    /// Block the internet if the settings file was damaged, whatever its copy says.
    async fn with_safety_measure(loaded: storage::Loaded) -> LoadSettingsResult {
        let mut result = Self::load_inner(|| ready(loaded.settings)).await;
        result.should_save |= loaded.should_save;
        if loaded.damaged && *LOCKDOWN_ON_INVALID_SETTINGS {
            log::warn!("Enabling lockdown mode as a safety measure");
            // Android has its own, which Krtek can't turn on.
            #[cfg(not(target_os = "android"))]
            {
                result.settings.lockdown_mode = true;
            }
        }
        result
    }

    /// Where the settings of this run came from.
    pub(crate) fn source(&self) -> SettingsSource {
        self.storage.source
    }

    /// Loads user settings from file. The only difference between this and [Self::load] is that
    /// it is read-only.
    pub async fn read_only(settings_dir: &Path) -> Settings {
        let path = settings_dir.join(SETTINGS_FILE);
        Self::with_safety_measure(storage::load(&path).await)
            .await
            .settings
    }

    /// Loads user settings, returning default settings if it should fail.
    ///
    /// `load_settings` allows the caller to decide how to load [`Settings`]
    /// from an bitrary resource.
    ///
    /// `load_inner` will always succeed, even in the presence of IO operations.
    /// Errors are handled gracefully by returning the default [`Settings`] if
    /// necessary.
    async fn load_inner<F, R>(load_settings: F) -> LoadSettingsResult
    where
        F: FnOnce() -> R,
        R: Future<Output = Result<Settings, Error>>,
    {
        let mut result = match load_settings().await {
            Ok(settings) => LoadSettingsResult {
                settings,
                should_save: false,
            },
            Err(Error::ReadError(_, err)) if err.kind() == io::ErrorKind::NotFound => {
                log::info!("No settings were found. Using defaults.");
                LoadSettingsResult {
                    settings: Self::default_settings(),
                    should_save: true,
                }
            }
            Err(error) => {
                log::warn!(
                    "Failed to parse settings. Resetting to default. {}",
                    error.display_chain()
                );

                let settings = if *LOCKDOWN_ON_INVALID_SETTINGS {
                    log::warn!("Enabling lockdown mode as a safety measure");
                    Settings {
                        // Protect the user by blocking the internet by default. Previous settings
                        // may not have caused the daemon to enter the non-blocking disconnected
                        // state. On android lockdown mode is handled by the OS so setting this to
                        // true has no effect.
                        #[cfg(not(target_os = "android"))]
                        lockdown_mode: true,
                        ..Self::default_settings()
                    }
                } else {
                    Self::default_settings()
                };

                LoadSettingsResult {
                    settings,
                    should_save: true,
                }
            }
        };

        result.should_save |= Self::adjust(&mut result.settings);
        result
    }

    /// What is the same for every user of this system or version. Tells whether to save it.
    fn adjust(settings: &mut Settings) -> bool {
        if cfg!(target_os = "android") {
            // Auto-connect is managed by Android itself.
            settings.auto_connect = false;
        }
        if crate::version::is_beta_version() {
            let should_save = !settings.show_beta_releases;
            settings.show_beta_releases = true;
            return should_save;
        }
        false
    }

    async fn load_from_file<P>(path: P) -> Result<Settings, Error>
    where
        P: AsRef<Path> + Clone,
    {
        let display = path.clone();
        let settings_bytes = fs::read(path)
            .await
            .map_err(|error| Error::ReadError(display.as_ref().display().to_string(), error))?;
        storage::parse(&settings_bytes)
            .await
            .map(|(settings, _)| settings)
    }

    fn load_from_bytes(bytes: &[u8]) -> Result<Settings, Error> {
        serde_json::from_slice(bytes).map_err(Error::ParseError)
    }

    async fn save(&mut self) -> Result<(), Error> {
        let result = self.save_settings(&self.settings).await;
        let complete = self.or_complete_later(result)?;
        self.saved(complete);
        Ok(())
    }

    /// Serializes the settings and saves them to disk. Tells whether the copy is complete, too.
    async fn save_settings(&self, settings: &Settings) -> Result<bool, Error> {
        log::debug!("Writing settings to {}", self.path.display());
        let buffer = serde_json::to_vec_pretty(settings).map_err(Error::SerializeError)?;
        storage::save(&self.path, buffer, |stored| self.may_replace(stored)).await
    }

    fn saved(&mut self, complete: bool) {
        self.storage.unreadable = false;
        self.complete_later(complete);
    }

    /// A save that failed may have given up the copy.
    fn or_complete_later(&mut self, result: Result<bool, Error>) -> Result<bool, Error> {
        if result.is_err() {
            self.complete_later(false);
        }
        result
    }

    fn complete_later(&mut self, complete: bool) {
        self.storage.completing =
            (!complete).then(|| Completing::start(self.path.clone(), COMPLETE_INTERVAL));
    }

    /// Whether nothing is lost when the settings in use, with a change, replace the stored ones.
    fn may_replace(&self, stored: &Settings) -> bool {
        let mut stored = stored.clone();
        Self::adjust(&mut stored);
        // The safety measure of a start without a usable file.
        #[cfg(not(target_os = "android"))]
        {
            stored.lockdown_mode |= self.settings.lockdown_mode;
        }
        !self.storage.unreadable || stored == self.settings
    }

    /// The user has logged out or deleted something. Nothing of it may stay in a damaged settings
    /// file that was kept. Tells whether nothing of it can come back.
    pub(crate) async fn forget_damaged(&mut self) -> bool {
        let harmless = storage::forget_damaged(&self.path).await;
        if !harmless || storage::has_forget_note(&self.path) {
            // The note may have used the reserve.
            self.complete_later(false);
        }
        harmless
    }

    /// Save content to disk at `path`.
    pub(crate) async fn save_bytes(
        path: impl AsRef<Path>,
        bytes: impl AsRef<[u8]>,
    ) -> Result<(), Error> {
        let write_err = |e| Error::WriteError(path.as_ref().display().to_string(), e);
        let mut file = mullvad_fs::AtomicFile::new(path.as_ref())
            .await
            .map_err(write_err)?;
        file.write_all(bytes.as_ref()).await.map_err(write_err)?;
        file.finalize().await.map_err(write_err)?;
        Ok(())
    }

    /// Resets to default settings
    /// `preserved` is a list of settings that will not be reset to their default value
    /// during reset.
    pub async fn reset(&mut self, preserved: SettingsKeyList) -> Result<(), Error> {
        let old_settings = std::mem::replace(&mut self.settings, Self::default_settings());

        for key in preserved.keys {
            match key {
                SettingsKey::RelaySettings => {
                    self.settings.relay_settings = old_settings.relay_settings.clone()
                }
                SettingsKey::ObfuscationSettings => {
                    self.settings.obfuscation_settings = old_settings.obfuscation_settings.clone()
                }
                SettingsKey::CustomLists => {
                    self.settings.custom_lists = old_settings.custom_lists.clone()
                }
                SettingsKey::ApiAccessMethods => {
                    self.settings.api_access_methods = old_settings.api_access_methods.clone()
                }
                SettingsKey::UpdateDefaultLocation => {
                    self.settings.update_default_location = old_settings.update_default_location
                }
                SettingsKey::AllowLan => self.settings.allow_lan = old_settings.allow_lan,
                SettingsKey::LocalNetworkAccess => {
                    self.settings.local_network_access = old_settings.local_network_access.clone()
                }
                #[cfg(not(target_os = "android"))]
                SettingsKey::LockdownMode => {
                    self.settings.lockdown_mode = old_settings.lockdown_mode
                }
                SettingsKey::AutoConnect => self.settings.auto_connect = old_settings.auto_connect,
                SettingsKey::TunnelOptions => {
                    self.settings.tunnel_options = old_settings.tunnel_options.clone()
                }
                SettingsKey::RelayOverrides => {
                    self.settings.relay_overrides = old_settings.relay_overrides.clone()
                }
                SettingsKey::ShowBetaReleases => {
                    self.settings.show_beta_releases = old_settings.show_beta_releases
                }
                #[cfg(any(windows, target_os = "android", target_os = "macos"))]
                SettingsKey::SplitTunnel => {
                    self.settings.split_tunnel = old_settings.split_tunnel.clone()
                }
                SettingsKey::Recents => self.settings.recents = old_settings.recents.clone(),
            }
        }

        self.forget_damaged().await;
        // The user wants the stored settings to go, whatever they are.
        self.storage.unreadable = false;
        if let Err(error) = self.save().await {
            log::error!(
                "{}",
                error.display_chain_with_msg("Unable to save default settings")
            );
            log::info!("Will attempt to remove settings file");
            storage::delete(&self.path).await?;
        }
        // Saving keeps a file that was damaged since the start.
        let is_forgotten = self.forget_damaged().await;

        self.notify_listeners().await;

        if !is_forgotten {
            return Err(storage::still_damaged(&self.path));
        }

        // Only now that no profile refers to them, also not on disk.
        #[cfg(target_os = "linux")]
        if self.settings.local_network_access.home_tunnels.is_empty()
            && let Some(settings_dir) = self.path.parent()
        {
            self.delete_unused_keys(&file_vault::FileVault::new(settings_dir))
                .await?;
        }

        Ok(())
    }

    /// Only once the settings that no longer name a profile would survive a power failure.
    #[cfg(target_os = "linux")]
    async fn delete_unused_keys(&self, vault: &file_vault::FileVault) -> Result<(), Error> {
        self.sync_home_settings_directory().await?;
        vault
            .clear()
            .map_err(|error| Error::DeleteError(vault.root().display().to_string(), error))
    }

    pub const fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn to_settings(&self) -> Settings {
        self.settings.clone()
    }

    /// Modifies `Settings::default()` somewhat, e.g. depending on whether a beta version
    /// is being run or not.
    fn default_settings() -> Settings {
        let mut settings = Settings::default();

        if crate::version::is_beta_version() {
            settings.show_beta_releases = true;
        }

        settings
    }

    /// Edit the settings in a closure and write the changes to disk.
    ///
    /// # On success
    ///
    /// Returns a boolean indicating whether any settings were changed.
    ///
    /// # On failure
    ///
    /// If the settings could not be written to disk, all changes are rolled
    /// back, and an error is returned.
    ///
    /// # Note
    ///
    /// If no settings were changed, no I/O will be performed.
    pub async fn update(
        &mut self,
        update_fn: impl FnOnce(&mut Settings),
    ) -> Result<MadeChanges, Error> {
        self.try_update(|settings| -> Result<(), Error> {
            update_fn(settings);
            Ok(())
        })
        .await
    }

    /// Edit the settings in a closure, and write the changes to disk.
    ///
    /// # On success
    ///
    /// Returns a boolean indicating whether any settings were changed.
    ///
    /// # On failure
    ///
    /// `try_update` may fail in two scenarios
    ///
    /// ## The settings could not be written to disk
    ///
    /// In this case, all changes are rolled back and an error is returned.
    ///
    /// ## `update_fn` failed
    ///
    /// If `update_fn` were to fail the error will be propagated through the
    /// [`Error::UpdateFailed`] error variant. Since the error will be boxed, it
    /// has to be downcasted at runtime using [`Box::downcast`] in case you want
    /// to inspect the error closer.
    ///
    /// ```ignore
    /// #[derive(Debug, thiserror::Error)]
    /// pub enum MyError {
    ///   #[error("Failed for this reason: {0:?}")]
    ///   Failed(String),
    /// }
    ///
    /// let settings = Settings::default_settings();
    /// let err = settings.try_update(|settings| {
    ///   // Perform some update on the settings
    ///   settings.allow_lan = !settings.allow_lan;
    ///   // Fail the update procedure due to some error
    ///   Err(MyError::Failed("No particular reason".to_string()))
    /// });
    ///
    /// matches!(err, Error::UpdateFailed(_)) ;
    /// assert_eq!(settings, Settings::default_settings())
    /// ```
    pub async fn try_update<E>(
        &mut self,
        update_fn: impl FnOnce(&mut Settings) -> Result<(), E>,
    ) -> Result<MadeChanges, Error>
    where
        E: std::error::Error + Send + Sync + 'static,
    {
        let mut new_settings = self.settings.clone();

        update_fn(&mut new_settings)
            .map_err(Box::from)
            .map_err(Error::UpdateFailed)?;

        if self.settings == new_settings {
            return Ok(false);
        }

        let result = self.save_settings(&new_settings).await;
        let complete = self.or_complete_later(result)?;
        self.saved(complete);
        self.settings = new_settings;

        self.notify_listeners().await;

        Ok(true)
    }

    /// Replace the policy atomically, optionally requiring the caller's last
    /// observed value. Persistence and notification use the ordinary settings path.
    pub async fn set_local_network_access(
        &mut self,
        policy: LocalNetworkAccess,
        expected: Option<LocalNetworkAccess>,
    ) -> Result<MadeChanges, Error> {
        self.try_update(move |settings| {
            settings.local_network_access =
                replace_policy(&settings.local_network_access, policy, expected.as_ref())?;
            Ok::<_, PolicyError>(())
        })
        .await
    }

    /// The seed that decides when this installation gets an update. A new one is saved, but the
    /// daemon also starts if that is not possible.
    #[cfg(not(target_os = "android"))]
    pub(crate) async fn rollout_seed(&mut self) -> u32 {
        if let Some(seed) = self.settings.rollout_threshold_seed {
            return seed;
        }
        // The same one as long as this runs.
        let new_seed = mullvad_update::version::rollout::Rollout::seed;
        let seed = *self.storage.rollout_seed.get_or_insert_with(new_seed);
        let change = |settings: &mut Settings| settings.rollout_threshold_seed = Some(seed);
        if let Err(error) = self.update(change).await {
            log::warn!(
                "{}",
                error.display_chain_with_msg("Failed to save a new rollout seed")
            );
        }
        seed
    }

    /// Return a compact summary of important settings
    pub fn summary(&self) -> SettingsSummary<'_> {
        SettingsSummary {
            settings: &self.settings,
        }
    }

    pub fn register_change_listener(
        &mut self,
        mut change_listener: impl FnMut(&Settings) + Send + Sync + 'static,
    ) {
        self.on_change_listeners.push(Box::new(move |settings| {
            change_listener(settings);
            // lord forgive me
            Box::pin(async move {})
        }));
    }

    pub fn register_change_listener_async<
        F: FnMut(&Settings) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = ()> + Send + Sync + 'static,
    >(
        &mut self,
        mut change_listener: F,
    ) {
        self.on_change_listeners.push(Box::new(move |settings| {
            Box::pin(change_listener(settings))
        }));
    }

    async fn notify_listeners(&mut self) {
        for listener in &mut self.on_change_listeners {
            listener(&self.settings).await;
        }
    }
}

struct LoadSettingsResult {
    settings: Settings,
    should_save: bool,
}

impl Deref for SettingsPersister {
    type Target = Settings;

    fn deref(&self) -> &Self::Target {
        &self.settings
    }
}

/// A compact summary of important settings
pub struct SettingsSummary<'a> {
    settings: &'a Settings,
}

impl Display for SettingsSummary<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let bool_to_label = |state| {
            if state { "on" } else { "off" }
        };

        let relay_settings = self.settings.get_relay_settings();

        write!(f, "wg mtu: ")?;
        Self::fmt_option(f, self.settings.tunnel_options.wireguard.mtu)?;

        if let RelaySettings::Normal(RelayConstraints {
            wireguard_constraints: WireguardConstraints { ip_version, .. },
            ..
        }) = relay_settings
        {
            write!(f, ", wg ip version: {ip_version}")?;
        }

        let multihop = match relay_settings {
            RelaySettings::Normal(RelayConstraints {
                wireguard_constraints,
                ..
            }) => wireguard_constraints.multihop,
            _ => Multihop::Never,
        };

        write!(
            f,
            ", multihop: {}, ipv6 (tun): {}, lan: {}, pq: {}, obfs: {}",
            multihop,
            bool_to_label(self.settings.tunnel_options.generic.enable_ipv6),
            bool_to_label(self.settings.allow_lan),
            self.settings.tunnel_options.wireguard.quantum_resistant,
            self.settings.obfuscation_settings.selected_obfuscation,
        )?;

        write!(
            f,
            ", local network: {}, local rules: {}",
            bool_to_label(self.settings.local_network_access.enabled),
            self.settings.local_network_access.rules.len(),
        )?;

        // Print DNS options

        write!(f, ", dns: ")?;

        match self.settings.tunnel_options.dns_options.state {
            DnsState::Default => {
                let mut content = vec![];
                let default_options = &self.settings.tunnel_options.dns_options.default_options;

                if default_options.block_ads {
                    content.push("ads");
                }
                if default_options.block_trackers {
                    content.push("trackers");
                }
                if default_options.block_malware {
                    content.push("malware");
                }
                if default_options.block_adult_content {
                    content.push("adult");
                }
                if default_options.block_gambling {
                    content.push("gambling");
                }
                if default_options.block_social_media {
                    content.push("social media");
                }
                if content.is_empty() {
                    content.push("default");
                }
                write!(f, "{}", content.join(" "))?;
            }
            DnsState::Custom => {
                // NOTE: Technically inaccurate, as the gateway IP is a local IP but isn't treated
                // as one.
                let contains_local = self
                    .settings
                    .tunnel_options
                    .dns_options
                    .custom_options
                    .addresses
                    .iter()
                    .copied()
                    .any(is_local_address);
                let contains_public = self
                    .settings
                    .tunnel_options
                    .dns_options
                    .custom_options
                    .addresses
                    .iter()
                    .copied()
                    .any(|addr| !is_local_address(addr));

                match (contains_public, contains_local) {
                    (true, true) => f.write_str("custom, public, local")?,
                    (true, false) => f.write_str("custom, public")?,
                    (false, false) => f.write_str("custom, no addrs")?,
                    (false, true) => f.write_str("custom, local")?,
                }
            }
        }
        Ok(())
    }
}

impl SettingsSummary<'_> {
    fn fmt_option<T: Display>(f: &mut fmt::Formatter<'_>, val: Option<T>) -> fmt::Result {
        match &val {
            Some(inner) => inner.fmt(f),
            _ => f.write_str("unset"),
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use mullvad_types::{custom_list::CustomList, settings::SettingsVersion};

    #[tokio::test]
    async fn a_rule_stays_as_the_user_left_it_when_another_one_is_deleted() {
        use mullvad_types::settings::local_network_access::LocalBypassRule;
        let rule = |number: u128, enabled| LocalBypassRule {
            id: uuid::Uuid::from_u128(number),
            name: format!("Rule {number}"),
            enabled,
            cidrs: vec![format!("10.{number}.0.0/16").parse().unwrap()],
            ssid_ids: vec![],
        };
        for enabled in [true, false] {
            // One more than the limit, and two with the same ID.
            let one_more: Vec<_> = (1..=65).map(|number| rule(number, enabled)).collect();
            let mut same_id = vec![rule(1, enabled), rule(2, enabled)];
            same_id[1].id = same_id[0].id;
            for (rules, is_replaced) in [
                (one_more.clone(), true),
                (one_more, false),
                (same_id.clone(), true),
                (same_id, false),
            ] {
                let saved = LocalNetworkAccess {
                    enabled: true,
                    rules,
                    ..Default::default()
                };
                let address = saved.rules.last().unwrap().cidrs[0].network().ip();
                assert_eq!(saved.permitting_rules(address).count(), 0);
                let mut next = saved.clone();
                next.rules.remove(0);

                let directory = local_fixture_directory("deleted-rule");
                std::fs::create_dir(&directory).unwrap();
                let settings = Settings {
                    local_network_access: saved.clone(),
                    ..Settings::default()
                };
                let bytes = serde_json::to_vec_pretty(&settings).unwrap();
                std::fs::write(directory.join(SETTINGS_FILE), bytes).unwrap();
                let mut loaded = SettingsPersister::load(&directory).await;
                let wanted = next.clone();
                if is_replaced {
                    let replaced = loaded.set_local_network_access(wanted, Some(saved));
                    replaced.await.unwrap();
                } else {
                    let updated = loaded.update(|settings| settings.local_network_access = wanted);
                    updated.await.unwrap();
                }
                let stored = SettingsPersister::read_only(&directory).await;
                assert_eq!(stored.local_network_access.rules, next.rules);
                let permitting = stored.local_network_access.permitting_rules(address);
                assert_eq!(permitting.count(), usize::from(enabled));
                std::fs::remove_dir_all(&directory).unwrap();
            }
        }
    }

    #[test]
    fn a_failed_save_gives_its_reason_as_one_word() {
        use io::ErrorKind::*;
        use mullvad_management_interface::{
            Code, NOT_SAVED_DISK_FULL_DETAILS as FULL,
            NOT_SAVED_DISK_NOT_WRITABLE_DETAILS as LOCKED, RANGE_USED_TWICE_DETAILS as TWICE,
            Status,
        };
        let write = |kind: io::ErrorKind| Error::WriteError("/secret/path".into(), kind.into());
        let refused = |error| Error::UpdateFailed(Box::new(error));
        let twice = PolicyError::from(home_tunnel::PolicyError::LocalCollision);
        let invalid = PolicyError::from(home_tunnel::PolicyError::InvalidRoute);
        for (error, code, details) in [
            (write(StorageFull), Code::FailedPrecondition, FULL),
            (write(QuotaExceeded), Code::FailedPrecondition, FULL),
            (write(ReadOnlyFilesystem), Code::FailedPrecondition, LOCKED),
            (write(PermissionDenied), Code::FailedPrecondition, LOCKED),
            (write(Other), Code::FailedPrecondition, b""),
            (refused(twice), Code::InvalidArgument, TWICE),
            (refused(invalid), Code::InvalidArgument, b""),
            (refused(PolicyError::Conflict), Code::Aborted, b""),
        ] {
            let status = Status::from(error);
            assert_eq!((status.code(), status.details()), (code, details));
        }
        for (error, details) in [
            (StoreError::Full, FULL),
            (StoreError::NotWritable, LOCKED),
            (StoreError::Unknown, b""),
        ] {
            let status = Status::from(Error::UpdateFailed(Box::new(error)));
            assert_eq!((status.code(), status.details()), (Code::Internal, details));
        }
    }

    #[test]
    #[should_panic]
    fn test_deserialization_failure_version_too_small() {
        let _version: SettingsVersion = serde_json::from_str("1").expect("Version too small");
    }

    #[test]
    #[should_panic]
    fn test_deserialization_failure_version_too_big() {
        let _version: SettingsVersion = serde_json::from_str("1000").expect("Version too big");
    }

    #[test]
    fn test_deserialization_success() {
        let _version: SettingsVersion =
            serde_json::from_str("2").expect("Failed to deserialize valid version");
    }

    #[test]
    fn test_serialization_success() {
        let version = SettingsVersion::V2;
        let s = serde_json::to_string(&version).expect("Failed to serialize");
        assert_eq!(s, "2");
    }

    #[test]
    fn test_deserialization() {
        let settings = br#"{
              "account_number": "0000000000000000",
              "relay_settings": {
                "normal": {
                  "location": {
                    "only": {
                      "location": {
                        "country": "gb"
                      }
                    }
                  },
                  "tunnel_protocol": "wireguard",
                  "wireguard_constraints": {
                    "port": "any"
                  },
                  "openvpn_constraints": {
                    "port": "any",
                    "protocol": "any"
                  }
                }
              },
              "bridge_settings": {
                "bridge_type": "normal",
                "normal": {
                  "location": "any"
                },
                "custom": {
                  "socks5_local": {
                    "local_port": 1080,
                    "remote_endpoint": {
                      "address": "1.3.3.7:22",
                      "protocol": "tcp"
                    }
                  }
                }
              },
              "bridge_state": "auto",
              "allow_lan": true,
              "lockdown_mode": false,
              "auto_connect": true,
              "tunnel_options": {
                "openvpn": {
                  "mssfix": null
                },
                "wireguard": {
                  "daita": false,
                  "mtu": null,
                  "rotation_interval": null
                },
                "generic": {
                  "enable_ipv6": true
                }
              },
              "settings_version": 18,
              "show_beta_releases": false,
              "custom_lists": {
                "custom_lists": []
              },
              "recents": {
                "exits": [
                  {
                    "custom_list": {
                      "list_id": "df612270-79a4-47e9-92e7-3405c92f7678"
                    }
                  },
                  {
                    "location": {
                      "hostname": ["be", "bru", "be-bru-wg-103"]
                    }
                  }
                ],
                "entries": [
                  {
                    "only": {
                      "location": {
                        "country": "se"
                      }
                    }
                  }
                ]
              }
            }"#;

        let _ = SettingsPersister::load_from_bytes(settings).unwrap();
    }

    #[tokio::test]
    async fn repair_missing_dns_connections_commits_the_rule_and_dns_together() {
        use mullvad_management_interface::types::{self, LocalNetworkAccess as WirePolicy};
        use mullvad_types::settings::local_network_access::{
            LocalBypassRule,
            split_dns::{SplitDnsPathMode, SplitDnsPolicy, TunnelDnsAssociation},
        };

        let directory = local_fixture_directory("split-dns-repair");
        std::fs::create_dir(&directory).unwrap();
        let path = directory.join(SETTINGS_FILE);
        let lost = LocalNetworkAccess {
            enabled: true,
            split_dns: SplitDnsPolicy {
                enabled: true,
                suffixes: vec!["home.arpa.".into()],
                home_resolver: Some("192.168.1.1".parse().unwrap()),
                path_mode: Some(SplitDnsPathMode::Automatic),
                local_rule_id: Some(uuid::Uuid::from_u128(1)),
                home_tunnel: Some(TunnelDnsAssociation {
                    profile_id: Some(uuid::Uuid::from_u128(2)),
                }),
            },
            ..LocalNetworkAccess::default()
        };
        let original = Settings {
            local_network_access: lost.clone(),
            ..Settings::default()
        };
        let bytes = serde_json::to_vec_pretty(&original).unwrap();
        std::fs::write(&path, &bytes).unwrap();
        let mut loaded = SettingsPersister::load(&directory).await;
        let expected = types::local_policy_for_compare_set(WirePolicy::from(&lost)).unwrap();
        let rule = LocalBypassRule {
            id: uuid::Uuid::from_u128(3),
            enabled: true,
            name: "Home".into(),
            cidrs: vec!["192.168.1.0/24".parse().unwrap()],
            ssid_ids: vec![],
        };
        let rule_only = LocalNetworkAccess {
            rules: vec![rule.clone()],
            ..lost.clone()
        };
        // The rule could also be saved alone. Split DNS stays damaged then.
        assert_eq!(rule_only.validate_replacement(&expected), Ok(()));

        let repaired = LocalNetworkAccess {
            split_dns: SplitDnsPolicy {
                path_mode: Some(SplitDnsPathMode::Local),
                local_rule_id: Some(rule.id),
                home_tunnel: None,
                ..lost.split_dns
            },
            ..rule_only
        };
        let replacement = LocalNetworkAccess::try_from(WirePolicy::from(&repaired)).unwrap();
        assert!(
            loaded
                .set_local_network_access(replacement, Some(expected))
                .await
                .unwrap()
        );
        let saved = Settings {
            local_network_access: repaired,
            ..original
        };
        assert_eq!(loaded.settings, saved);
        assert_eq!(SettingsPersister::read_only(&directory).await, saved);
        std::fs::remove_dir_all(directory).unwrap();
    }

    /// The [`SettingsPersister`] should always succeed when deserializing a
    /// [`Settings`] object from disk. However, there is a distinction between
    /// different error cases.
    ///
    /// If the settings file is missing, it could be because the user starts the
    /// app for the first time. As such, we should simply save the default
    /// [`Settings`] to disk.
    #[tokio::test]
    async fn test_deserialize_missing_settings() {
        let LoadSettingsResult {
            should_save,
            settings,
        } = SettingsPersister::load_inner(|| async {
            Err(Error::ReadError(
                "Settings are missing".to_string(),
                io::ErrorKind::NotFound.into(),
            ))
        })
        .await;

        assert!(
            should_save,
            "Settings should be saved to disk if they didn't exist previously"
        );

        assert!(
            !settings.lockdown_mode,
            "The daemon should not block the internet if settings are missing"
        );
    }

    // A fixture never needs a particular shell environment. When no scratch
    // root is supplied, its owned checkout is also a portable disk-backed root.
    fn local_fixture_directory(label: &str) -> std::path::PathBuf {
        std::env::var_os("TMPDIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::env::current_dir().unwrap())
            .join(format!("{label}-{}", rand::random::<u64>()))
    }

    #[tokio::test]
    async fn invalid_local_read_never_rewrites_stored_policy_or_blocks_other_settings() {
        use mullvad_types::settings::local_network_access::LocalBypassRule;
        let directory = local_fixture_directory("local-read");
        std::fs::create_dir(&directory).unwrap();
        let original = Settings {
            allow_lan: true,
            local_network_access: LocalNetworkAccess {
                enabled: false,
                skip_local_rules_for_excluded_apps: false,
                split_dns: Default::default(),
                home_tunnels: vec![],
                rules: vec![LocalBypassRule {
                    id: "00000000-0000-0000-0000-000000000001".parse().unwrap(),
                    name: "x".repeat(65),
                    enabled: true,
                    cidrs: vec![],
                    ssid_ids: vec![],
                }],
            },
            ..Default::default()
        };
        let path = directory.join(SETTINGS_FILE);
        let bytes = serde_json::to_vec_pretty(&original).unwrap();
        std::fs::write(&path, &bytes).unwrap();
        let mut loaded = SettingsPersister::load(&directory).await;
        assert_eq!(loaded.settings, original);
        let wire = mullvad_management_interface::types::Settings::from(&loaded.settings);
        let read = mullvad_management_interface::types::SettingsRead::try_from(wire).unwrap();
        assert!(read.allow_lan);
        assert_eq!(
            read.local_network_access.policy.as_ref(),
            Some(&original.local_network_access)
        );
        assert!(
            !loaded
                .set_local_network_access(
                    original.local_network_access.clone(),
                    Some(original.local_network_access.clone())
                )
                .await
                .unwrap()
        );
        let conflicting = LocalNetworkAccess {
            enabled: true,
            ..Default::default()
        };
        assert!(
            loaded
                .set_local_network_access(LocalNetworkAccess::default(), Some(conflicting))
                .await
                .is_err()
        );
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        assert_eq!(loaded.settings, original);
        assert!(
            loaded
                .update(|settings| settings.allow_lan = false)
                .await
                .unwrap()
        );
        let changed = std::fs::read(&path).unwrap();
        let reread = SettingsPersister::read_only(&directory).await;
        assert!(!reread.allow_lan);
        assert_eq!(reread.local_network_access, original.local_network_access);
        assert_eq!(std::fs::read(&path).unwrap(), changed);
        // The upstream malformed-JSON path is unchanged, on a private fixture.
        let recovered = SettingsPersister::load_inner(|| async {
            SettingsPersister::load_from_bytes(b"not JSON")
        })
        .await;
        assert!(recovered.should_save);
        assert!(recovered.settings.lockdown_mode);
        let mut valid = original.local_network_access.clone();
        valid.enabled = true;
        valid.rules[0].name = "Local".into();
        valid.rules[0].cidrs = vec!["192.168.240.0/28".parse().unwrap()];
        #[cfg(target_os = "linux")]
        crate::local_network::tests::assert_settings_drive_feed_demand(valid.clone()).await;
        // Valid read snapshots may contain repeated entries. Expected values
        // stay exact for CAS, while the new policy is still normalized.
        let prefix = valid.rules[0].cidrs[0];
        valid.rules[0].cidrs.push(prefix);
        loaded.settings.local_network_access = valid.clone();
        loaded.save().await.unwrap();
        let expected =
            mullvad_management_interface::types::local_policy_for_compare_set((&valid).into())
                .unwrap();
        let replacement = LocalNetworkAccess::try_from(
            mullvad_management_interface::types::LocalNetworkAccess::from(&valid),
        )
        .unwrap();
        assert!(
            loaded
                .set_local_network_access(replacement.clone(), Some(expected))
                .await
                .unwrap()
        );
        let after = std::fs::read(&path).unwrap();
        assert_eq!(loaded.settings.local_network_access, replacement);
        assert_eq!(
            SettingsPersister::read_only(&directory)
                .await
                .local_network_access,
            replacement
        );
        assert!(
            loaded
                .set_local_network_access(LocalNetworkAccess::default(), Some(valid))
                .await
                .is_err()
        );
        assert_eq!(std::fs::read(&path).unwrap(), after);
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[tokio::test]
    async fn exact_invalid_local_snapshot_can_be_repaired_without_changing_other_settings() {
        use mullvad_management_interface::types::{self, LocalNetworkAccess as WirePolicy};
        use mullvad_types::settings::local_network_access::LocalBypassRule;
        let directory = local_fixture_directory("local-repair");
        std::fs::create_dir(&directory).unwrap();
        let mut stored = Settings {
            allow_lan: true,
            local_network_access: LocalNetworkAccess {
                enabled: false,
                skip_local_rules_for_excluded_apps: false,
                split_dns: Default::default(),
                home_tunnels: vec![],
                rules: vec![LocalBypassRule {
                    id: "00000000-0000-0000-0000-000000000001".parse().unwrap(),
                    name: "x".repeat(65),
                    enabled: true,
                    cidrs: vec![],
                    ssid_ids: vec![],
                }],
            },
            ..Default::default()
        };
        let path = directory.join(SETTINGS_FILE);
        let original = serde_json::to_vec_pretty(&stored).unwrap();
        std::fs::write(&path, &original).unwrap();
        let mut loaded = SettingsPersister::load(&directory).await;
        let read = types::SettingsRead::try_from(types::Settings::from(&loaded.settings)).unwrap();
        let expected = types::local_policy_for_compare_set(WirePolicy::from(
            read.local_network_access.policy.as_ref().unwrap(),
        ))
        .unwrap();
        assert_eq!(expected, stored.local_network_access);
        // Nothing changes, so nothing is refused or written.
        assert!(
            !loaded
                .set_local_network_access(expected.clone(), Some(expected.clone()))
                .await
                .unwrap()
        );
        assert_eq!(std::fs::read(&path).unwrap(), original);
        let mut stale = expected.clone();
        stale.rules[0].name.push('y');
        assert!(
            loaded
                .set_local_network_access(LocalNetworkAccess::default(), Some(stale))
                .await
                .is_err()
        );
        assert_eq!(std::fs::read(&path).unwrap(), original);
        let valid = LocalNetworkAccess::default();
        assert!(
            loaded
                .set_local_network_access(valid.clone(), Some(expected))
                .await
                .unwrap()
        );
        stored.local_network_access = valid;
        assert_eq!(loaded.settings, stored);
        assert_eq!(SettingsPersister::read_only(&directory).await, stored);
        std::fs::remove_dir_all(directory).unwrap();
    }

    /// The [`SettingsPersister`] should always succeed when deserializing a
    /// [`Settings`] object from disk. However, there is a distinction between
    /// different error cases.
    ///
    /// If the settings file is corrupt, we can assume that the user has started
    /// the app previously, but we can't know what settings the user have
    /// changed. In this case, we should safeguard against leaks by locking down
    /// the network before the user initiates a connection attempt or change
    /// these settings.
    #[tokio::test]
    async fn test_deserialize_invalid_settings() {
        let LoadSettingsResult {
            should_save,
            settings,
        } = SettingsPersister::load_inner(|| async {
            SettingsPersister::load_from_bytes(b"Not a valid settings file")
        })
        .await;

        assert!(
            should_save,
            "Settings should be saved to disk if they have become corrupt"
        );

        assert!(
            settings.lockdown_mode,
            "The daemon should block the internet if settings are corrupt"
        );
    }

    #[tokio::test]
    async fn test_deserialize_recents() {
        let default: Settings = serde_json::from_str("{}").expect("Failed to deserialize");
        assert_eq!(
            default.recents,
            Some(mullvad_types::settings::Recents::default())
        );

        let disabled: Settings =
            serde_json::from_str(r#"{"recents": null}"#).expect("Failed to deserialize");
        assert_eq!(disabled.recents, None);
    }

    #[tokio::test]
    async fn test_full_reset() {
        // TODO: Make Settings::default() deterministic so that we can fully compare against a freshly generated settings struct

        let directory = local_fixture_directory("reset");
        std::fs::create_dir(&directory).unwrap();
        let mut settings = SettingsPersister {
            on_change_listeners: vec![],
            path: directory.join(SETTINGS_FILE),
            settings: Settings::default(),
            storage: Default::default(),
        };
        settings.settings.allow_lan = true;
        settings
            .settings
            .custom_lists
            .add(CustomList::new("testlist".to_string()).unwrap())
            .unwrap();

        settings.reset(SettingsKeyList::default()).await.unwrap();

        assert!(!settings.settings.allow_lan);
        assert!(settings.settings.custom_lists.is_empty());
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[tokio::test]
    async fn test_preserve_reset() {
        let custom_list = CustomList::new("testlist".to_string()).unwrap();
        let directory = local_fixture_directory("reset");
        std::fs::create_dir(&directory).unwrap();
        let mut settings = SettingsPersister {
            on_change_listeners: vec![],
            path: directory.join(SETTINGS_FILE),
            settings: Settings::default(),
            storage: Default::default(),
        };
        settings.settings.allow_lan = true;
        settings
            .settings
            .custom_lists
            .add(custom_list.clone())
            .unwrap();

        let preserved = SettingsKeyList {
            keys: vec![SettingsKey::CustomLists],
        };
        settings.reset(preserved).await.unwrap();

        assert!(!settings.settings.allow_lan);
        assert_eq!(settings.settings.custom_lists[0], custom_list);
        std::fs::remove_dir_all(directory).unwrap();
    }
}
