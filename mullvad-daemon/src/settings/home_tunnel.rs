//! Credential custody for the daemon's single settings owner.

use super::{Error, MadeChanges, SettingsPersister};
use krtek_private_paths::import_candidate;
pub use krtek_private_paths::{
    CredentialRef, Credentials, KeyError, StoreError, Unavailable, Vault,
};
#[cfg(any(target_os = "android", target_os = "linux", test))]
use krtek_private_paths::{DeletionRefusal, deletable_profile};
pub use mullvad_types::settings::local_network_access::home_tunnel::PolicyError;
use mullvad_types::settings::local_network_access::{
    LocalNetworkAccess, home_tunnel::HomeTunnel, split_dns::SplitDnsPolicy,
};
#[cfg(any(target_os = "android", target_os = "linux", test))]
use talpid_error::ErrorExt;
use uuid::Uuid;
#[cfg(any(target_os = "android", target_os = "linux"))]
use {
    ipnetwork::IpNetwork,
    mullvad_types::settings::local_network_access::home_tunnel::HomeAmnezia,
    talpid_types::{
        net::{
            amnezia::{AmneziaConfig, HeaderProtectionKey},
            wireguard::{PresharedKey, PrivateKey},
        },
        relay_flow::RelaySources,
    },
};

/// Keys and addresses as the WireGuard engine takes them.
#[cfg(any(target_os = "android", target_os = "linux"))]
pub(super) struct RuntimeParts {
    pub(super) private_key: PrivateKey,
    pub(super) psk: Option<PresharedKey>,
    /// One address per family: the last one of the profile.
    pub(super) assigned: RelaySources,
    /// `None` is plain WireGuard.
    pub(super) amnezia: Option<(AmneziaConfig, Option<HeaderProtectionKey>)>,
}

#[cfg(any(target_os = "android", target_os = "linux"))]
pub(super) fn runtime_parts(
    credentials: &Credentials,
    addresses: &[IpNetwork],
    amnezia: Option<&HomeAmnezia>,
) -> Result<RuntimeParts, Unavailable> {
    let mut assigned = RelaySources {
        ipv4: None,
        ipv6: None,
    };
    for address in addresses {
        match address.ip() {
            std::net::IpAddr::V4(ip) => assigned.ipv4 = Some(ip),
            std::net::IpAddr::V6(ip) => assigned.ipv6 = Some(ip),
        }
    }
    Ok(RuntimeParts {
        private_key: (*credentials.private_key()).into(),
        psk: credentials
            .preshared_key()
            .map(|key| PresharedKey::from(Box::new(*key))),
        assigned,
        amnezia: credentials.amnezia(amnezia)?,
    })
}

/// Fails if the keys and the AmneziaWG settings cannot be read or do not match. The tunnel
/// must not start then.
#[cfg(any(target_os = "android", target_os = "linux"))]
pub(crate) fn into_runtime(
    credentials: Credentials,
    profile: HomeTunnel,
) -> Result<talpid_wireguard::home_carrier::HomeRoamingConfig, Unavailable> {
    use talpid_wireguard::home_carrier::{Amnezia, HomeRoamingConfig};

    let parts = runtime_parts(&credentials, &profile.addresses, profile.amnezia.as_ref())?;
    let amnezia = parts
        .amnezia
        .map(|(config, header_key)| Amnezia::new(config, header_key))
        .transpose()
        .map_err(|_| Unavailable)?;
    Ok(HomeRoamingConfig {
        endpoint_host: profile.endpoint_host,
        endpoint_port: profile.endpoint_port,
        private_key: parts.private_key,
        public_key: profile.peer_public_key.into(),
        psk: parts.psk,
        allowed_ips: profile.peer_allowed_ips,
        keepalive: profile.persistent_keepalive,
        configured_mtu: profile.mtu,
        route_through_mullvad: profile.route_through_mullvad,
        assigned: parts.assigned,
        amnezia,
    })
}

/// Errors from the dedicated Home deletion transaction.
#[cfg(any(target_os = "android", target_os = "linux", test))]
#[derive(Debug, thiserror::Error)]
pub enum DeleteError {
    /// The confirmation no longer describes the current policy.
    #[error("Home tunnel settings have changed")]
    Conflict,
    /// The selected DNS path must be changed or disabled explicitly first.
    #[error("Choose another Home DNS path or turn off split DNS before deleting the home tunnel")]
    SplitDnsInUse,
    /// Metadata or retirement journal I/O failed.
    #[error("Unable to save home tunnel deletion")]
    Persistence(#[from] Error),
    /// The profile was removed but its vault cleanup still needs to be retried.
    #[error("Home tunnel credential cleanup has not completed")]
    Vault(#[from] Unavailable),
}

#[cfg(any(target_os = "android", target_os = "linux", test))]
impl From<DeletionRefusal> for DeleteError {
    fn from(refusal: DeletionRefusal) -> Self {
        match refusal {
            DeletionRefusal::Conflict => Self::Conflict,
            DeletionRefusal::SplitDnsInUse => Self::SplitDnsInUse,
        }
    }
}

impl SettingsPersister {
    /// Commit metadata only after an immutable, authenticated secret has been
    /// staged. Keep the old reference through disk persistence and publication.
    pub async fn save_home_tunnel(
        &mut self,
        vault: &dyn Vault,
        mut profile: HomeTunnel,
        credentials: &Credentials,
        expected: &LocalNetworkAccess,
        split_dns: Option<SplitDnsPolicy>,
    ) -> Result<MadeChanges, Error> {
        profile.id = Uuid::new_v4();
        profile.secret_ref = Uuid::new_v4();
        let current = &self.settings.local_network_access;
        let next = import_candidate(current, expected, profile, split_dns)
            .map_err(|err| Error::UpdateFailed(Box::new(err)))?;
        let reference = CredentialRef::from(&next.home_tunnels[0]);
        // The vault doesn't tell why it failed, so there has to be room before.
        let stage = || vault.stage(reference, credentials);
        if let Err(error) = super::storage::after_making_room(&self.path, stage).await {
            // It may have used the room of the copy.
            self.complete_later(false);
            return Err(Error::UpdateFailed(Box::new(error)));
        }
        let result = self
            .update(|settings| settings.local_network_access = next)
            .await;
        // A settings rename is atomic but its parent directory is not synced
        // by the shared persister. An older pair must survive power loss.
        if result.is_err() {
            vault.discard(reference);
        }
        #[cfg(any(target_os = "android", target_os = "linux", test))]
        if result.is_ok() {
            self.delete_orphaned_keys(vault).await;
        }
        result
    }

    pub fn read_home_credentials(
        &self,
        vault: &dyn Vault,
        id: Uuid,
    ) -> Result<Credentials, Unavailable> {
        let policy = &self.settings.local_network_access;
        if policy.home_tunnels.len() != 1 || policy.validate().is_err() {
            return Err(Unavailable);
        }
        let profile = &policy.home_tunnels[0];
        if profile.id != id {
            return Err(Unavailable);
        }
        let credentials = vault.read(profile.into())?;
        credentials.amnezia(profile.amnezia.as_ref())?;
        Ok(credentials)
    }
}

#[cfg(any(target_os = "android", target_os = "linux", test))]
impl SettingsPersister {
    /// Delete the keys that no tunnel uses: those of a replaced tunnel, and what a killed import
    /// has left. What can't be deleted now is tried again at the next start.
    pub(super) async fn delete_orphaned_keys(&self, vault: &dyn Vault) {
        if let Err(error) = self.try_delete_orphaned_keys(vault).await {
            log::warn!(
                "{}",
                error.display_chain_with_msg("Keys that no tunnel uses are deleted later")
            );
        }
    }

    /// In doubt every key stays. A tunnel must never come back without its keys, so a key is also
    /// used if only the copy or the kept damaged file has its tunnel.
    async fn try_delete_orphaned_keys(&self, vault: &dyn Vault) -> Result<(), OrphanedKeysError> {
        let bytes = tokio::fs::read(&self.path)
            .await
            .map_err(|error| Error::ReadError(self.path.display().to_string(), error))?;
        super::storage::parse(&bytes).await?;
        #[cfg(not(windows))]
        self.sync_home_settings_directory().await?;
        let mut files = vec![bytes];
        for path in [
            super::storage::copy_path(&self.path),
            super::storage::damaged_path(&self.path),
        ] {
            match tokio::fs::read(&path).await {
                Ok(bytes) => files.push(bytes),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => (),
                Err(error) => {
                    return Err(Error::ReadError(path.display().to_string(), error).into());
                }
            }
        }
        let tunnels = &self.settings.local_network_access.home_tunnels;
        vault.delete_unused(&|key| {
            tunnels.iter().any(|tunnel| key == tunnel.into())
                || files.iter().any(|file| names(file, key.secret))
        })?;
        Ok(())
    }

    #[cfg(not(windows))]
    pub(super) async fn sync_home_settings_directory(&self) -> Result<(), Error> {
        let path = self.path.parent().expect("settings directory");
        async { tokio::fs::File::open(path).await?.sync_all().await }
            .await
            .map_err(|error| Error::WriteError(path.display().to_string(), error))
    }
}

/// Why unused keys were not deleted.
#[cfg(any(target_os = "android", target_os = "linux", test))]
#[derive(Debug, thiserror::Error)]
enum OrphanedKeysError {
    /// The settings on the disk don't show which keys are unused.
    #[error("Not sure which keys are used")]
    Settings(#[from] Error),
    #[error("Unable to delete keys")]
    Vault(#[from] Unavailable),
}

#[cfg(any(target_os = "android", target_os = "linux", test))]
impl SettingsPersister {
    /// Journal the exact profile before publishing removal. Never retire its
    /// secrets until the settings rename is durable. A restart can resume
    /// cleanup, but cannot retire a profile still present in settings.
    ///
    /// Without its settings the tunnel is deleted. Secrets that cannot be
    /// deleted yet stay in the journal for the next start or deletion.
    pub(crate) async fn delete_home_tunnel(
        &mut self,
        vault: &dyn Vault,
        expected: &LocalNetworkAccess,
    ) -> Result<(), DeleteError> {
        let id = deletable_profile(&self.settings.local_network_access, expected)?;
        self.try_home_retirement(vault).await;
        let mut pending = match self.pending_retirements().await {
            Err(error) if is_damaged(&error) => {
                // Nobody could ever delete a tunnel again. Its keys are deleted when it is known
                // that nothing uses them.
                log::error!("The note about deleted tunnels is damaged, starting a new one");
                vec![]
            }
            pending => pending?,
        };
        pending.push(id);
        self.save_retirements(&pending).await?;
        // First, so that it is also gone if this is interrupted. The journal
        // is only about secrets and may outlive a newer damaged file.
        self.forget_damaged().await;
        self.update(|settings| settings.local_network_access.home_tunnels.clear())
            .await?;
        // Saving keeps a file that was damaged since the start.
        self.forget_damaged().await;
        self.try_home_retirement(vault).await;
        Ok(())
    }

    /// What fails here stays in the journal. The tunnel counts as deleted once
    /// its settings are gone.
    async fn try_home_retirement(&mut self, vault: &dyn Vault) {
        if let Err(error) = self.finish_home_retirement(vault).await {
            log::warn!(
                "{}",
                error.display_chain_with_msg("The keys of a deleted tunnel are deleted later")
            );
        }
    }

    /// The profiles in the journal.
    async fn pending_retirements(&self) -> Result<Vec<Uuid>, Error> {
        use std::io;

        let path = self.home_retirement_path();
        let read_error = |error| Error::ReadError(path.display().to_string(), error);
        let bytes = match tokio::fs::read(&path).await {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
            Err(error) => return Err(read_error(error)),
        };
        match bytes.as_chunks() {
            ([], _) | (_, [_, ..]) => Err(read_error(io::ErrorKind::InvalidData.into())),
            (ids, []) => Ok(ids.iter().copied().map(Uuid::from_bytes).collect()),
        }
    }

    async fn save_retirements(&mut self, pending: &[Uuid]) -> Result<(), Error> {
        let path = self.home_retirement_path();
        // It may use the room of the copy, also if it fails.
        self.complete_later(false);
        if pending.is_empty() {
            return tokio::fs::remove_file(&path)
                .await
                .map_err(|error| Error::DeleteError(path.display().to_string(), error));
        }
        let bytes: Vec<u8> = pending.iter().flat_map(|id| *id.as_bytes()).collect();
        #[cfg(windows)]
        replace_home_file_durably(&path, bytes).await?;
        #[cfg(not(windows))]
        {
            let access = mullvad_fs::full_disk::Access::Private;
            super::storage::save_small_file(&self.path, path.clone(), bytes, access)
                .await
                .map_err(|error| Error::WriteError(path.display().to_string(), error))?;
            self.sync_home_settings_directory().await?;
        }
        Ok(())
    }

    pub(crate) async fn finish_home_retirement(
        &mut self,
        vault: &dyn Vault,
    ) -> Result<(), DeleteError> {
        let pending = self.pending_retirements().await?;
        if pending.is_empty() {
            return Ok(());
        }
        // Check disk independently: startup may have substituted defaults
        // after a read error. Never erase on that evidence alone.
        #[cfg(not(windows))]
        let stored = {
            let stored = Self::load_from_file(&self.path).await?;
            self.sync_home_settings_directory().await?;
            stored
        };
        #[cfg(windows)]
        let stored = {
            let bytes = tokio::fs::read(&self.path)
                .await
                .map_err(|error| Error::ReadError(self.path.display().to_string(), error))?;
            let stored = Self::load_from_bytes(&bytes)?;
            // We are the sole settings writer. Replacing these exact bytes
            // makes the observed removal durable without publishing again
            // or dropping unknown fields.
            replace_home_file_durably(&self.path, bytes).await?;
            stored
        };
        // An old copy that could not be deleted may bring the profile back.
        let copy = Self::load_from_file(super::storage::copy_path(&self.path)).await;
        // One that can't be read now may still do that. A damaged one can't.
        if let Err(error @ Error::ReadError(..)) = copy.as_ref()
            && !super::storage::is_missing(error)
        {
            return Err(Unavailable.into());
        }
        let installed: Vec<Uuid> = [&self.settings, &stored]
            .into_iter()
            .chain(&copy)
            .flat_map(|settings| &settings.local_network_access.home_tunnels)
            .map(|profile| profile.id)
            .collect();
        if pending.iter().all(|id| installed.contains(id)) {
            return Ok(());
        }
        // The deletion may have been interrupted while the settings file was
        // damaged. That one still has the tunnel then.
        // One that can't be read is never used as settings either, so the
        // keys don't have to wait for it.
        let damaged = tokio::fs::read(super::storage::damaged_path(&self.path))
            .await
            .unwrap_or_default();
        let mut named = pending.clone();
        named.retain(|id| !installed.contains(id) && names(&damaged, *id));
        if named.is_empty() || self.forget_damaged().await {
            named.clear();
        }
        let mut failed = false;
        let mut left = pending.clone();
        left.retain(|id| {
            let retired =
                !installed.contains(id) && !named.contains(id) && vault.retire_profile(*id).is_ok();
            failed |= !retired && !installed.contains(id);
            !retired
        });
        if left != pending {
            self.save_retirements(&left).await?;
        }
        if failed {
            Err(Unavailable.into())
        } else {
            Ok(())
        }
    }

    fn home_retirement_path(&self) -> std::path::PathBuf {
        self.path.with_file_name("home-tunnel-retirement")
    }
}

#[cfg(any(target_os = "android", target_os = "linux", test))]
fn is_damaged(error: &Error) -> bool {
    matches!(error, Error::ReadError(_, error) if error.kind() == std::io::ErrorKind::InvalidData)
}

/// Whether a file has this ID of a tunnel or a key, also if the file is damaged, or if somebody has
/// written the ID in another way.
#[cfg(any(target_os = "android", target_os = "linux", test))]
fn names(bytes: &[u8], id: Uuid) -> bool {
    let id = id.simple().to_string();
    let mut text = bytes.to_ascii_lowercase();
    text.retain(|byte| *byte != b'-');
    text.windows(id.len()).any(|part| part == id.as_bytes())
}

/// Sync and close a sibling temp before replacing the destination on Windows.
/// Microsoft's [`MoveFileExW` flag contract] states that `MOVEFILE_WRITE_THROUGH`
/// waits until the file is moved on disk. This is a write-through replacement,
/// not a Unix-style directory sync; no copy fallback is allowed.
///
/// [`MoveFileExW` flag contract]: https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-movefileexw
#[cfg(all(windows, test))]
async fn replace_home_file_durably(path: &std::path::Path, bytes: Vec<u8>) -> Result<(), Error> {
    use std::{
        fs::{self, OpenOptions},
        io::{self, Write},
        os::windows::ffi::OsStrExt,
        path::Path,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
    };

    let destination = path.to_owned();
    tokio::task::spawn_blocking(move || {
        let basename = destination.file_name().ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "missing destination basename")
        })?;
        // Canonicalize only the parent: the destination need not exist, and
        // the absolute extended-length path can be passed directly to Win32.
        let parent = destination
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."))
            .canonicalize()?;
        let temp = parent.join(format!(".home-retirement-{}.tmp", Uuid::new_v4()));
        let encode_path = |path: &Path| {
            let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
            if wide.contains(&0) {
                return Err(io::Error::new(io::ErrorKind::InvalidInput, "NUL in path"));
            }
            wide.push(0);
            Ok(wide)
        };
        let destination_wide = encode_path(&parent.join(basename))?;
        let temp_wide = encode_path(&temp)?;

        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        let synced = file.write_all(&bytes).and_then(|()| file.sync_all());
        drop(file);
        let result = synced.and_then(|()| {
            // SAFETY: Both paths are NUL-terminated UTF-16 buffers with no
            // embedded NUL and are live for the duration of the call.
            let moved = unsafe {
                MoveFileExW(
                    temp_wide.as_ptr(),
                    destination_wide.as_ptr(),
                    MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
                )
            };
            if moved == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
        // Only clean up after create_new proved we created this file.
        if result.is_err()
            && let Err(error) = fs::remove_file(&temp)
        {
            log::warn!(
                "Failed to remove Home retirement temp {}: {error}",
                temp.display()
            );
        }
        result
    })
    .await
    .map_err(io::Error::other)
    .flatten()
    .map_err(|error| Error::WriteError(path.display().to_string(), error))
}

#[cfg(test)]
mod tests {
    use super::*;
    use mullvad_types::settings::local_network_access::{
        LocalBypassRule, PolicyError as LocalPolicyError, home_tunnel::HomeAmnezia,
        split_dns::TunnelDnsAssociation,
    };
    use std::{
        collections::HashMap,
        sync::{
            Arc, Mutex,
            atomic::{AtomicBool, Ordering},
        },
    };
    use talpid_types::net::amnezia::HeaderProtectionKey;

    #[derive(Default)]
    struct FakeVault(
        Mutex<HashMap<CredentialRef, Option<Credentials>>>,
        AtomicBool,
    );

    impl Vault for FakeVault {
        fn stage(
            &self,
            reference: CredentialRef,
            credentials: &Credentials,
        ) -> Result<(), StoreError> {
            self.0.lock().unwrap().insert(
                reference,
                Some(Credentials::decode(credentials.as_bytes()).unwrap()),
            );
            Ok(())
        }

        fn read(&self, reference: CredentialRef) -> Result<Credentials, KeyError> {
            let entries = self.0.lock().unwrap();
            let stored = entries.get(&reference).and_then(Option::as_ref);
            let stored = stored.ok_or(KeyError::Missing)?;
            Ok(Credentials::decode(stored.as_bytes())?)
        }

        fn discard(&self, reference: CredentialRef) {
            self.0.lock().unwrap().remove(&reference);
        }

        fn retire_profile(&self, profile: Uuid) -> Result<(), Unavailable> {
            if self.1.load(Ordering::Relaxed) {
                return Err(Unavailable);
            }
            self.0
                .lock()
                .unwrap()
                .retain(|key, _| key.profile != profile);
            Ok(())
        }

        fn delete_unused(
            &self,
            is_used: &dyn Fn(CredentialRef) -> bool,
        ) -> Result<(), Unavailable> {
            if self.1.load(Ordering::Relaxed) {
                return Err(Unavailable);
            }
            self.0.lock().unwrap().retain(|key, _| is_used(*key));
            Ok(())
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn runtime_parts_split_the_stored_keys_and_take_the_last_address_per_family() {
        let mut addresses = vec!["10.0.0.2/24".parse().unwrap()];
        let parts = runtime_parts(&Credentials::new(&[1; 32], None), &addresses, None).unwrap();
        assert_eq!(parts.private_key, PrivateKey::from([1; 32]));
        assert!(parts.psk.is_none());
        assert_eq!(parts.assigned.ipv4, Some("10.0.0.2".parse().unwrap()));
        assert_eq!(parts.assigned.ipv6, None);

        addresses.extend(
            ["fd00::2/64", "10.0.0.3/32", "fd00::3/128"]
                .map(|address| address.parse::<IpNetwork>().unwrap()),
        );
        // A key of zeros is still a key.
        for psk in [[2; 32], [0; 32]] {
            let credentials = Credentials::new(&[1; 32], Some(&psk));
            let parts = runtime_parts(&credentials, &addresses, None).unwrap();
            assert!(parts.amnezia.is_none());
            assert_eq!(parts.psk.unwrap().as_bytes(), &psk);
            assert_eq!(parts.assigned.ipv4, Some("10.0.0.3".parse().unwrap()));
            assert_eq!(parts.assigned.ipv6, Some("fd00::3".parse().unwrap()));
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn runtime_parts_give_the_engine_the_exact_amnezia_settings_or_nothing() {
        let header_key = HeaderProtectionKey::new([3; 32]).unwrap();
        let credentials = Credentials::for_amnezia(&[1; 32], Some(&[2; 32]), Some(&header_key));
        let settings = |parameters: &str| HomeAmnezia {
            parameters: parameters.into(),
            header_protection: true,
        };
        let text = "Jc = 5\nJmin = 10\nJmax = 50\nS1 = 12\nS2 = 13\nS3 = 14\nS4 = 15\n";
        let parts = runtime_parts(&credentials, &[], Some(&settings(text))).unwrap();
        assert_eq!(parts.private_key, PrivateKey::from([1; 32]));
        assert_eq!(parts.psk.unwrap().as_bytes(), &[2; 32]);
        let (config, key) = parts.amnezia.unwrap();
        assert_eq!(config.to_text(), text);
        assert_eq!(key.unwrap().as_bytes(), header_key.as_bytes());

        let broken = settings(&text.replace("Jc", "Later"));
        for refused in [None, Some(&broken)] {
            assert!(runtime_parts(&credentials, &[], refused).is_err());
        }
    }

    #[tokio::test]
    async fn stored_keys_that_do_not_match_the_settings_are_unavailable() {
        let work = TestSettingsDir::new();
        let mut settings = SettingsPersister::load(&work.0).await;
        let vault = FakeVault::default();
        let expected = settings.local_network_access.clone();
        let mut tunnel = profile();
        tunnel.amnezia = Some(HomeAmnezia {
            parameters: "S1 = 12\nS2 = 12\nS3 = 12\nS4 = 12\n".into(),
            header_protection: true,
        });
        let header_key = HeaderProtectionKey::new([3; 32]);
        let saved = Credentials::for_amnezia(&[1; 32], None, header_key.as_ref());
        settings
            .save_home_tunnel(&vault, tunnel, &saved, &expected, None)
            .await
            .unwrap();
        let reference = CredentialRef::from(&settings.local_network_access.home_tunnels[0]);
        let read = settings.read_home_credentials(&vault, reference.profile);
        assert_eq!(read.unwrap().as_bytes(), saved.as_bytes());
        for other in [
            Credentials::new(&[1; 32], None),
            Credentials::for_amnezia(&[1; 32], None, None),
        ] {
            vault.stage(reference, &other).unwrap();
            let read = settings.read_home_credentials(&vault, reference.profile);
            assert!(read.is_err());
        }
    }

    fn profile() -> HomeTunnel {
        HomeTunnel {
            id: Uuid::nil(),
            enabled: false,
            route_through_mullvad: false,
            conditions: Default::default(),
            routed_prefixes: vec!["192.168.100.0/24".parse().unwrap()],
            peer_allowed_ips: vec!["0.0.0.0/0".parse().unwrap()],
            addresses: vec!["10.0.0.2/24".parse().unwrap()],
            endpoint_host: "home.example".into(),
            endpoint_port: 51820,
            peer_public_key: [10; 32],
            persistent_keepalive: None,
            mtu: None,
            dns_servers: vec![],
            secret_ref: Uuid::nil(),
            amnezia: None,
        }
    }

    fn local_rule() -> LocalBypassRule {
        LocalBypassRule {
            id: Uuid::new_v4(),
            name: "Local".into(),
            enabled: false,
            cidrs: vec!["192.168.100.0/24".parse().unwrap()],
            ssid_ids: vec![],
        }
    }

    struct TestSettingsDir(std::path::PathBuf);

    impl TestSettingsDir {
        fn new() -> Self {
            let root = std::env::var_os("TMPDIR")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| std::env::current_dir().unwrap());
            let path = root.join(format!("home-tunnel-{}", Uuid::new_v4()));
            std::fs::create_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TestSettingsDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn home_tunnel_windows_durable_replace_creates_replaces_and_cleans_up() {
        let work = TestSettingsDir::new();
        let path = work.0.join("réglages.json");
        let original = b"original";
        replace_home_file_durably(&path, original.to_vec())
            .await
            .unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), original);

        let replacement = b"\x00new\xff";
        replace_home_file_durably(&path, replacement.to_vec())
            .await
            .unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), replacement);

        let blocked = work.0.join("blocked");
        std::fs::create_dir(&blocked).unwrap();
        assert!(matches!(
            replace_home_file_durably(&blocked, b"not a directory".to_vec()).await,
            Err(Error::WriteError(..))
        ));
        assert!(blocked.is_dir());
        assert_eq!(std::fs::read(&path).unwrap(), replacement);
        assert_eq!(std::fs::read_dir(&work.0).unwrap().count(), 2);
    }

    async fn install_profile(settings: &mut SettingsPersister, vault: &FakeVault) -> CredentialRef {
        let expected = settings.local_network_access.clone();
        settings
            .save_home_tunnel(
                vault,
                profile(),
                &Credentials::new(&[42; 32], None),
                &expected,
                None,
            )
            .await
            .unwrap();
        (&settings.local_network_access.home_tunnels[0]).into()
    }

    async fn save_and_read_policy(
        settings: &mut SettingsPersister,
        policy: LocalNetworkAccess,
    ) -> LocalNetworkAccess {
        let expected = settings.local_network_access.clone();
        assert!(
            settings
                .set_local_network_access(policy, Some(expected))
                .await
                .unwrap()
        );
        // A confirmation uses the daemon's post-normalization snapshot,
        // not the replacement payload (e.g. relative DNS suffixes).
        settings.local_network_access.clone()
    }

    /// Written by the last version without AmneziaWG settings, with every field of that time.
    const PLAIN_SETTINGS: &str = include_str!("home_tunnel/plain_wireguard_settings.json");

    #[test]
    fn settings_from_before_amnezia_load_and_save_unchanged() {
        let settings = SettingsPersister::load_from_bytes(PLAIN_SETTINGS.as_bytes()).unwrap();
        let policy = &settings.local_network_access;
        assert_eq!(policy.validate(), Ok(()));
        assert!(policy.home_tunnels[0].enabled);
        assert_eq!(policy.home_tunnels[0].amnezia, None);
        let stored: serde_json::Value = serde_json::from_str(PLAIN_SETTINGS).unwrap();
        assert_eq!(
            serde_json::to_value(policy).unwrap(),
            stored["local_network_access"]
        );
        // Other systems have settings of their own, and the file is from Linux.
        #[cfg(target_os = "linux")]
        assert_eq!(
            serde_json::to_string_pretty(&settings).unwrap(),
            PLAIN_SETTINGS
        );
    }

    #[tokio::test]
    async fn broken_amnezia_settings_keep_every_other_setting() {
        let original = SettingsPersister::load_from_bytes(PLAIN_SETTINGS.as_bytes()).unwrap();
        for broken in [
            serde_json::json!({ "parameters": "Jc = broken", "header_protection": false }),
            serde_json::json!({ "parameters": "Later = 1", "header_protection": true }),
            serde_json::json!({ "later": 1 }),
        ] {
            let work = TestSettingsDir::new();
            let mut stored: serde_json::Value = serde_json::from_str(PLAIN_SETTINGS).unwrap();
            stored["local_network_access"]["home_tunnels"][0]["amnezia"] = broken;
            let bytes = serde_json::to_vec(&stored).unwrap();
            tokio::fs::write(work.0.join("settings.json"), bytes)
                .await
                .unwrap();

            let settings = SettingsPersister::load(&work.0).await;
            let policy = &settings.local_network_access;
            assert_eq!(
                policy.validate(),
                Err(LocalPolicyError::HomeTunnel(PolicyError::InvalidAmnezia))
            );
            assert_eq!(policy.validate_local_rules(), Ok(()));
            let mut rest = settings.settings.clone();
            assert!(
                rest.local_network_access.home_tunnels[0]
                    .amnezia
                    .take()
                    .is_some()
            );
            // Loading itself manages these two on some platforms and versions.
            rest.auto_connect = original.auto_connect;
            rest.show_beta_releases = original.show_beta_releases;
            assert_eq!(rest, original);
        }
    }

    /// A saved tunnel that split DNS uses, with text that cannot be read, and its exact policy
    /// as a client sends it back.
    async fn install_damaged_profile(
        settings: &mut SettingsPersister,
        vault: &FakeVault,
    ) -> (CredentialRef, LocalNetworkAccess) {
        let reference = install_profile(settings, vault).await;
        settings
            .update(|settings| {
                let policy = &mut settings.local_network_access;
                policy.home_tunnels[0].amnezia = Some(HomeAmnezia {
                    parameters: "Later = 1".into(),
                    header_protection: false,
                });
                policy.split_dns = SplitDnsPolicy {
                    enabled: true,
                    suffixes: vec!["home.example.".into()],
                    home_resolver: Some("10.0.0.1".parse().unwrap()),
                    home_tunnel: Some(TunnelDnsAssociation {
                        profile_id: Some(reference.profile),
                    }),
                    ..Default::default()
                };
            })
            .await
            .unwrap();
        let read = settings.read_home_credentials(vault, reference.profile);
        assert!(read.is_err());
        (reference, sent_back(settings))
    }

    fn sent_back(settings: &SettingsPersister) -> LocalNetworkAccess {
        use mullvad_management_interface::types;
        let wire = types::LocalNetworkAccess::from(&settings.local_network_access);
        types::local_policy_for_compare_set(wire).unwrap()
    }

    #[tokio::test]
    async fn a_damaged_tunnel_can_be_deleted_after_split_dns_lets_go_of_it() {
        let work = TestSettingsDir::new();
        let mut settings = SettingsPersister::load(&work.0).await;
        let vault = FakeVault::default();
        let (reference, shown) = install_damaged_profile(&mut settings, &vault).await;
        assert!(matches!(
            settings.delete_home_tunnel(&vault, &shown).await,
            Err(DeleteError::SplitDnsInUse)
        ));
        let mut dns_off = shown.clone();
        dns_off.split_dns.enabled = false;
        settings
            .set_local_network_access(dns_off, Some(shown))
            .await
            .unwrap();
        let shown = sent_back(&settings);
        settings.delete_home_tunnel(&vault, &shown).await.unwrap();
        let reloaded = SettingsPersister::load(&work.0).await;
        assert!(reloaded.local_network_access.home_tunnels.is_empty());
        assert!(vault.read(reference).is_err());
    }

    #[tokio::test]
    async fn importing_a_tunnel_replaces_a_damaged_one_that_split_dns_uses() {
        let work = TestSettingsDir::new();
        let mut settings = SettingsPersister::load(&work.0).await;
        let vault = FakeVault::default();
        let (reference, shown) = install_damaged_profile(&mut settings, &vault).await;
        let credentials = Credentials::new(&[44; 32], None);
        settings
            .save_home_tunnel(&vault, profile(), &credentials, &shown, None)
            .await
            .unwrap();
        let reloaded = SettingsPersister::load(&work.0).await;
        let policy = &reloaded.local_network_access;
        assert_eq!(policy.validate(), Ok(()));
        assert_eq!(policy.home_tunnels[0].amnezia, None);
        assert_eq!(policy.split_dns, shown.split_dns);
        let read = reloaded.read_home_credentials(&vault, reference.profile);
        assert_eq!(read.unwrap().as_bytes(), credentials.as_bytes());
    }

    #[tokio::test]
    async fn home_tunnel_delete_persists_removal_and_retires_only_its_revisions() {
        for direct_dns_enabled in [false, true] {
            let work = TestSettingsDir::new();
            let mut settings = SettingsPersister::load(&work.0).await;
            let vault = Arc::new(FakeVault::default());
            let second = install_profile(&mut settings, &vault).await;
            // Its keys of before, which could not be deleted yet.
            let first = CredentialRef {
                secret: Uuid::new_v4(),
                ..second
            };
            vault
                .stage(first, &Credentials::new(&[41; 32], None))
                .unwrap();
            let unrelated = CredentialRef {
                profile: Uuid::new_v4(),
                secret: Uuid::new_v4(),
            };
            vault
                .stage(unrelated, &Credentials::new(&[43; 32], None))
                .unwrap();

            let mut policy = settings.local_network_access.clone();
            let mut local = local_rule();
            local.enabled = true;
            local.cidrs = vec!["172.16.0.0/24".parse().unwrap()];
            policy.enabled = true;
            policy.rules.push(local.clone());
            policy.home_tunnels[0].enabled = true;
            policy.split_dns = SplitDnsPolicy {
                enabled: direct_dns_enabled,
                suffixes: vec!["home.example".into()],
                home_resolver: Some("172.16.0.1".parse().unwrap()),
                local_rule_id: direct_dns_enabled.then_some(local.id),
                home_tunnel: (!direct_dns_enabled).then_some(TunnelDnsAssociation {
                    profile_id: Some(first.profile),
                }),
                path_mode: None,
            };
            let confirmed = save_and_read_policy(&mut settings, policy).await;
            let mut removed = confirmed.clone();
            removed.home_tunnels.clear();
            settings.register_change_listener({
                let vault = vault.clone();
                let removed = removed.clone();
                move |settings| {
                    assert_eq!(settings.local_network_access, removed);
                    assert!(
                        vault.read(second).is_ok(),
                        "publish revocation before retiring secrets"
                    );
                }
            });

            settings
                .delete_home_tunnel(vault.as_ref(), &confirmed)
                .await
                .unwrap();
            assert_eq!(settings.local_network_access, removed);
            assert_eq!(
                SettingsPersister::read_only(&work.0)
                    .await
                    .local_network_access,
                removed
            );
            assert!(!settings.home_retirement_path().exists());
            assert!(vault.read(first).is_err() && vault.read(second).is_err());
            assert!(vault.read(unrelated).is_ok());
        }
    }

    #[tokio::test]
    async fn home_tunnel_delete_rejects_stale_missing_and_enabled_tunnel_dns() {
        let work = TestSettingsDir::new();
        let mut settings = SettingsPersister::load(&work.0).await;
        let vault = FakeVault::default();
        let empty = settings.local_network_access.clone();
        assert!(matches!(
            settings.delete_home_tunnel(&vault, &empty).await,
            Err(DeleteError::Conflict)
        ));
        let reference = install_profile(&mut settings, &vault).await;
        let current = settings.local_network_access.clone();
        let mut using_dns = current.clone();
        using_dns.home_tunnels[0].enabled = true;
        using_dns.split_dns = SplitDnsPolicy {
            enabled: true,
            suffixes: vec!["home.example".into()],
            home_resolver: Some("10.0.0.1".parse().unwrap()),
            local_rule_id: None,
            home_tunnel: Some(TunnelDnsAssociation {
                profile_id: Some(reference.profile),
            }),
            path_mode: None,
        };
        let using_dns = save_and_read_policy(&mut settings, using_dns).await;
        let persisted = tokio::fs::read(&settings.path).await.unwrap();
        settings.register_change_listener(|_| panic!("refused deletion published settings"));
        assert!(matches!(
            settings.delete_home_tunnel(&vault, &current).await,
            Err(DeleteError::Conflict)
        ));
        assert!(matches!(
            settings.delete_home_tunnel(&vault, &using_dns).await,
            Err(DeleteError::SplitDnsInUse)
        ));
        assert_eq!(settings.local_network_access, using_dns);
        assert_eq!(tokio::fs::read(&settings.path).await.unwrap(), persisted);
        assert!(vault.read(reference).is_ok());
        assert!(!settings.home_retirement_path().exists());
    }

    #[tokio::test]
    async fn home_tunnel_delete_restart_retires_only_after_committed_removal() {
        let work = TestSettingsDir::new();
        let mut settings = SettingsPersister::load(&work.0).await;
        let vault = FakeVault::default();
        let reference = install_profile(&mut settings, &vault).await;
        let confirmed = settings.local_network_access.clone();
        let journal = settings.home_retirement_path();

        // Let the journal write succeed, then fail the settings rename.
        settings.path = work.0.join("block-settings-rename");
        tokio::fs::create_dir(&settings.path).await.unwrap();
        crate::settings::storage::block_writes(&settings.path);
        assert!(matches!(
            settings.delete_home_tunnel(&vault, &confirmed).await,
            Err(DeleteError::Persistence(_))
        ));
        assert_eq!(settings.local_network_access, confirmed);
        assert_eq!(
            tokio::fs::read(&journal).await.unwrap(),
            reference.profile.as_bytes()
        );
        drop(settings);
        let mut settings = SettingsPersister::load_with_home_retirement(&work.0, &vault).await;
        assert_eq!(settings.local_network_access, confirmed);
        assert!(vault.read(reference).is_ok());

        // The tunnel is deleted, and only its keys are left.
        vault.1.store(true, Ordering::Relaxed);
        settings
            .delete_home_tunnel(&vault, &confirmed)
            .await
            .unwrap();
        assert!(settings.local_network_access.home_tunnels.is_empty());
        assert!(journal.exists() && vault.read(reference).is_ok());
        let settings_path = settings.path.clone();
        drop(settings);

        // A read failure falls back in memory but cannot prove deletion to the vault.
        let deleted = tokio::fs::read(&settings_path).await.unwrap();
        let copy = crate::settings::storage::copy_path(&settings_path);
        std::fs::remove_file(&copy).unwrap();
        tokio::fs::write(&settings_path, b"invalid settings")
            .await
            .unwrap();
        vault.1.store(false, Ordering::Relaxed);
        SettingsPersister::load_with_home_retirement(&work.0, &vault).await;
        assert_eq!(
            tokio::fs::read(&settings_path).await.unwrap(),
            b"invalid settings"
        );
        assert!(journal.exists() && vault.read(reference).is_ok());
        tokio::fs::write(&settings_path, deleted).await.unwrap();

        // The copy proves it, once it is the settings file again.
        tokio::fs::rename(&settings_path, &copy).await.unwrap();
        let restarted = SettingsPersister::load_with_home_retirement(&work.0, &vault).await;
        assert!(restarted.local_network_access.home_tunnels.is_empty());
        assert!(vault.read(reference).is_err());
        assert!(!journal.exists());
    }

    #[tokio::test]
    async fn keys_that_cannot_be_deleted_do_not_keep_a_tunnel_or_the_next_one() {
        let work = TestSettingsDir::new();
        let mut settings = SettingsPersister::load(&work.0).await;
        let vault = FakeVault::default();
        vault.1.store(true, Ordering::Relaxed);
        let mut deleted = vec![];
        for _ in 0..2 {
            deleted.push(install_profile(&mut settings, &vault).await);
            let confirmed = settings.local_network_access.clone();
            settings
                .delete_home_tunnel(&vault, &confirmed)
                .await
                .unwrap();
            assert!(settings.local_network_access.home_tunnels.is_empty());
        }
        assert_ne!(deleted[0].profile, deleted[1].profile);
        let pending = settings.pending_retirements().await.unwrap();
        assert_eq!(pending, [deleted[0].profile, deleted[1].profile]);
        assert!(deleted.iter().all(|keys| vault.read(*keys).is_ok()));

        vault.1.store(false, Ordering::Relaxed);
        SettingsPersister::load_with_home_retirement(&work.0, &vault).await;
        assert!(deleted.iter().all(|keys| vault.read(*keys).is_err()));
        assert!(!settings.home_retirement_path().exists());
    }

    #[tokio::test]
    async fn an_installed_tunnel_keeps_its_keys_but_not_those_of_a_deleted_one() {
        let work = TestSettingsDir::new();
        let mut settings = SettingsPersister::load(&work.0).await;
        let vault = FakeVault::default();
        let deleted = Uuid::from_u128(7);
        let old = CredentialRef {
            profile: deleted,
            secret: Uuid::from_u128(8),
        };
        let keys = Credentials::new(&[1; 32], None);
        vault.stage(old, &keys).unwrap();
        let installed = install_profile(&mut settings, &vault).await;
        // Its deletion was noted, but then the settings could not be written.
        settings
            .save_retirements(&[deleted, installed.profile])
            .await
            .unwrap();
        settings.finish_home_retirement(&vault).await.unwrap();
        assert!(vault.read(old).is_err());
        assert!(vault.read(installed).is_ok());
        let pending = settings.pending_retirements().await.unwrap();
        assert_eq!(pending, [installed.profile]);
    }

    #[tokio::test]
    async fn keys_stay_while_a_copy_of_the_settings_has_their_tunnel() {
        let work = TestSettingsDir::new();
        let mut settings = SettingsPersister::load(&work.0).await;
        let vault = FakeVault::default();
        let installed = install_profile(&mut settings, &vault).await;
        let copy = crate::settings::storage::copy_path(&settings.path);
        let old_copy = std::fs::read(&copy).unwrap();
        settings
            .update(|settings| settings.local_network_access.home_tunnels.clear())
            .await
            .unwrap();
        settings
            .save_retirements(&[installed.profile])
            .await
            .unwrap();
        std::fs::write(&copy, old_copy).unwrap();
        settings.finish_home_retirement(&vault).await.unwrap();
        assert!(vault.read(installed).is_ok());
        std::fs::remove_file(&copy).unwrap();
        std::fs::create_dir(&copy).unwrap();
        assert!(settings.finish_home_retirement(&vault).await.is_err());
        assert!(vault.read(installed).is_ok());
        std::fs::remove_dir(&copy).unwrap();
        // The next start replaces the copy.
        SettingsPersister::load_with_home_retirement(&work.0, &vault).await;
        assert!(vault.read(installed).is_err());
        assert!(!settings.home_retirement_path().exists());
    }

    #[tokio::test]
    async fn an_interrupted_deletion_also_leaves_the_damaged_file() {
        let work = TestSettingsDir::new();
        let mut settings = SettingsPersister::load(&work.0).await;
        let vault = FakeVault::default();
        let installed = install_profile(&mut settings, &vault).await;
        let with_tunnel = std::fs::read(&settings.path).unwrap();
        settings
            .save_retirements(&[installed.profile])
            .await
            .unwrap();
        settings
            .update(|settings| settings.local_network_access.home_tunnels.clear())
            .await
            .unwrap();
        let damaged = crate::settings::storage::damaged_path(&settings.path);
        std::fs::write(&damaged, &with_tunnel[..with_tunnel.len() - 9]).unwrap();
        SettingsPersister::load_with_home_retirement(&work.0, &vault).await;
        assert!(!damaged.exists());
        assert!(vault.read(installed).is_err());
    }

    #[tokio::test]
    async fn a_deletion_or_import_that_cannot_start_looks_for_room_later() {
        struct Full;
        impl Vault for Full {
            fn stage(&self, _: CredentialRef, _: &Credentials) -> Result<(), StoreError> {
                Err(StoreError::Full)
            }
            fn read(&self, _: CredentialRef) -> Result<Credentials, KeyError> {
                Err(KeyError::Unreadable)
            }
            fn discard(&self, _: CredentialRef) {}
            fn retire_profile(&self, _: Uuid) -> Result<(), Unavailable> {
                Err(Unavailable)
            }
            fn delete_unused(&self, _: &dyn Fn(CredentialRef) -> bool) -> Result<(), Unavailable> {
                Err(Unavailable)
            }
        }

        let work = TestSettingsDir::new();
        let mut settings = SettingsPersister::load(&work.0).await;
        install_profile(&mut settings, &FakeVault::default()).await;
        assert!(settings.storage.completing.is_none());
        let expected = settings.local_network_access.clone();
        let keys = Credentials::new(&[1; 32], None);
        let imported = settings
            .save_home_tunnel(&Full, profile(), &keys, &expected, None)
            .await;
        assert!(imported.is_err());
        assert!(settings.storage.completing.take().is_some());

        // Windows writes the journal in its own way.
        #[cfg(not(windows))]
        {
            crate::settings::storage::block_writes(&settings.home_retirement_path());
            assert!(settings.delete_home_tunnel(&Full, &expected).await.is_err());
            assert!(settings.storage.completing.is_some());
        }
    }

    fn stage_orphan(vault: &dyn Vault) -> CredentialRef {
        let orphan = CredentialRef {
            profile: Uuid::new_v4(),
            secret: Uuid::new_v4(),
        };
        vault
            .stage(orphan, &Credentials::new(&[1; 32], None))
            .unwrap();
        orphan
    }

    #[tokio::test]
    async fn keys_of_a_replaced_tunnel_go_once_the_settings_have_the_new_one() {
        /// Looks at the files at the moment when keys are deleted.
        struct Watching(FakeVault, std::path::PathBuf, Mutex<Vec<(bool, bool)>>);
        impl Vault for Watching {
            fn stage(&self, key: CredentialRef, keys: &Credentials) -> Result<(), StoreError> {
                self.0.stage(key, keys)
            }
            fn read(&self, key: CredentialRef) -> Result<Credentials, KeyError> {
                self.0.read(key)
            }
            fn discard(&self, key: CredentialRef) {
                self.0.discard(key)
            }
            fn retire_profile(&self, profile: Uuid) -> Result<(), Unavailable> {
                self.0.retire_profile(profile)
            }
            fn delete_unused(
                &self,
                is_used: &dyn Fn(CredentialRef) -> bool,
            ) -> Result<(), Unavailable> {
                let copy = crate::settings::storage::copy_path(&self.1);
                let files = [&self.1, &copy].map(|path| std::fs::read(path).unwrap());
                let stored = self.0.0.lock().unwrap().keys().copied().collect::<Vec<_>>();
                self.2.lock().unwrap().extend(stored.into_iter().map(|key| {
                    let is_named = files.iter().any(|file| names(file, key.secret));
                    (is_named, is_used(key))
                }));
                self.0.delete_unused(is_used)
            }
        }

        let work = TestSettingsDir::new();
        let mut settings = SettingsPersister::load(&work.0).await;
        let vault = Watching(
            FakeVault::default(),
            settings.path.clone(),
            Mutex::default(),
        );
        let mut import = async || {
            let expected = settings.local_network_access.clone();
            let keys = Credentials::new(&[42; 32], None);
            settings
                .save_home_tunnel(&vault, profile(), &keys, &expected, None)
                .await
                .unwrap();
            CredentialRef::from(&settings.local_network_access.home_tunnels[0])
        };
        let first = import().await;
        let second = import().await;
        assert_eq!(first.profile, second.profile);
        assert!(vault.read(first).is_err());
        assert!(vault.read(second).is_ok());
        let mut seen = vault.2.lock().unwrap().split_off(1);
        seen.sort();
        assert_eq!(seen, [(false, false), (true, true)]);
    }

    #[tokio::test]
    async fn keys_of_a_replaced_tunnel_stay_while_an_older_file_has_it() {
        use crate::settings::storage::{copy_path, damaged_path};

        let work = TestSettingsDir::new();
        let mut settings = SettingsPersister::load(&work.0).await;
        let vault = FakeVault::default();
        let old = install_profile(&mut settings, &vault).await;
        let mut old_file = std::fs::read(&settings.path).unwrap();
        // Damaged, but somebody could repair it.
        old_file.pop();
        let damaged = damaged_path(&settings.path);
        std::fs::write(&damaged, &old_file).unwrap();
        let new = install_profile(&mut settings, &vault).await;
        SettingsPersister::load_with_home_retirement(&work.0, &vault).await;
        assert!(vault.read(old).is_ok());

        // Nobody knows what is in one that can't be read.
        for path in [damaged, copy_path(&settings.path)] {
            let _ = std::fs::remove_file(&path);
            std::fs::create_dir(&path).unwrap();
            settings.delete_orphaned_keys(&vault).await;
            assert!(vault.read(old).is_ok());
            std::fs::remove_dir(&path).unwrap();
        }
        std::fs::write(copy_path(&settings.path), &old_file).unwrap();
        settings.delete_orphaned_keys(&vault).await;
        assert!(vault.read(old).is_ok());

        // The next start replaces the copy.
        SettingsPersister::load_with_home_retirement(&work.0, &vault).await;
        assert!(vault.read(old).is_err());
        assert!(vault.read(new).is_ok());
    }

    #[tokio::test]
    async fn a_start_deletes_unused_keys_only_with_readable_settings() {
        let work = TestSettingsDir::new();
        let mut settings = SettingsPersister::load(&work.0).await;
        let vault = FakeVault::default();
        let installed = install_profile(&mut settings, &vault).await;
        let orphan = stage_orphan(&vault);
        let copy = crate::settings::storage::copy_path(&settings.path);
        let start = async || {
            SettingsPersister::load_with_home_retirement(&work.0, &vault).await;
            assert!(vault.read(installed).is_ok());
            vault.read(orphan).is_ok()
        };
        for damaged in ["", "[]", "damaged"] {
            std::fs::write(&settings.path, damaged).unwrap();
            assert!(start().await, "{damaged}");
        }
        // Without its copy, and then without any of them, as somebody restores a backup.
        let damaged = crate::settings::storage::damaged_path(&settings.path);
        for missing in [
            &[&settings.path, &copy][..],
            &[&settings.path, &copy, &damaged],
        ] {
            for path in missing {
                std::fs::remove_file(path).unwrap();
            }
            assert!(start().await);
        }

        settings.save().await.unwrap();
        assert!(!start().await);
    }

    #[tokio::test]
    async fn unused_keys_that_cannot_be_deleted_go_at_the_next_start() {
        let work = TestSettingsDir::new();
        let mut settings = SettingsPersister::load(&work.0).await;
        let vault = FakeVault::default();
        let old = install_profile(&mut settings, &vault).await;
        vault.1.store(true, Ordering::Relaxed);
        let new = install_profile(&mut settings, &vault).await;
        assert!(vault.read(old).is_ok() && vault.read(new).is_ok());
        vault.1.store(false, Ordering::Relaxed);
        SettingsPersister::load_with_home_retirement(&work.0, &vault).await;
        assert!(vault.read(old).is_err() && vault.read(new).is_ok());
    }

    #[test]
    fn an_id_is_found_however_it_is_written() {
        let id = Uuid::from_u128(0xabcd_ef01_2345_6789_abcd_ef01_2345_6789);
        for text in [
            id.to_string(),
            id.simple().to_string(),
            id.to_string().to_uppercase(),
        ] {
            assert!(names(
                format!("{{\"secret_ref\": \"{text}\", cut").as_bytes(),
                id
            ));
            assert!(!names(&text.as_bytes()[1..], id));
        }
        assert!(!names(b"", id));
    }

    #[tokio::test]
    async fn a_damaged_journal_does_not_keep_unused_keys() {
        let work = TestSettingsDir::new();
        let mut settings = SettingsPersister::load(&work.0).await;
        let vault = FakeVault::default();
        let installed = install_profile(&mut settings, &vault).await;
        let orphan = stage_orphan(&vault);
        std::fs::write(settings.home_retirement_path(), [1; 15]).unwrap();
        SettingsPersister::load_with_home_retirement(&work.0, &vault).await;
        assert!(vault.read(installed).is_ok() && vault.read(orphan).is_err());
    }

    #[tokio::test]
    async fn a_damaged_journal_deletes_nothing() {
        let work = TestSettingsDir::new();
        let settings = SettingsPersister::load(&work.0).await;
        for damaged in [&[][..], &[1; 15], &[1; 17]] {
            std::fs::write(settings.home_retirement_path(), damaged).unwrap();
            assert!(settings.pending_retirements().await.is_err());
        }
    }

    #[tokio::test]
    async fn a_damaged_journal_does_not_keep_a_tunnel() {
        let work = TestSettingsDir::new();
        let mut settings = SettingsPersister::load(&work.0).await;
        let vault = FakeVault::default();
        let installed = install_profile(&mut settings, &vault).await;
        std::fs::write(settings.home_retirement_path(), [1; 17]).unwrap();
        let confirmed = settings.local_network_access.clone();
        settings
            .delete_home_tunnel(&vault, &confirmed)
            .await
            .unwrap();
        assert!(settings.local_network_access.home_tunnels.is_empty());
        assert!(vault.read(installed).is_err());
        assert!(!settings.home_retirement_path().exists());
    }

    #[tokio::test]
    async fn a_deleted_tunnel_is_in_no_file() {
        let work = TestSettingsDir::new();
        let mut settings = SettingsPersister::load(&work.0).await;
        let vault = FakeVault::default();
        install_profile(&mut settings, &vault).await;
        let damaged = crate::settings::storage::damaged_path(&settings.path);
        std::fs::copy(&settings.path, &damaged).unwrap();
        let files_with_the_server = || {
            let entries = std::fs::read_dir(&work.0).unwrap();
            // One is the directory of the reserve.
            let files = entries.flat_map(|entry| std::fs::read(entry.unwrap().path()));
            files
                .filter(|bytes| String::from_utf8_lossy(bytes).contains("home.example"))
                .count()
        };
        assert_eq!(files_with_the_server(), 3);
        let confirmed = settings.local_network_access.clone();
        settings
            .delete_home_tunnel(&vault, &confirmed)
            .await
            .unwrap();
        assert_eq!(files_with_the_server(), 0);

        // Also while something keeps the keys from being deleted.
        install_profile(&mut settings, &vault).await;
        std::fs::copy(&settings.path, &damaged).unwrap();
        let copy = crate::settings::storage::copy_path(&settings.path);
        std::fs::remove_file(&copy).unwrap();
        std::fs::create_dir_all(copy.join("in the way")).unwrap();
        let confirmed = settings.local_network_access.clone();
        settings
            .delete_home_tunnel(&vault, &confirmed)
            .await
            .unwrap();
        assert!(settings.home_retirement_path().exists());
        assert!(!damaged.exists());

        // The keys can go later, but a damaged file from after that stays.
        std::fs::remove_dir_all(&copy).unwrap();
        std::fs::write(&damaged, "newer").unwrap();
        SettingsPersister::load_with_home_retirement(&work.0, &vault).await;
        assert!(!settings.home_retirement_path().exists());
        assert_eq!(std::fs::read(&damaged).unwrap(), b"newer");
    }

    #[tokio::test]
    async fn home_tunnel_old_pair_survives_failed_write_and_cas_is_exact() {
        let work = TestSettingsDir::new();
        let mut persister = SettingsPersister::load(&work.0).await;
        let vault = FakeVault::default();
        let empty = persister.local_network_access.clone();
        let key = *b"RUN12_HOME_CREDENTIAL_CANARY_012";
        let credentials = || Credentials::new(&key, None);
        assert!(
            persister
                .save_home_tunnel(&vault, profile(), &credentials(), &empty, None)
                .await
                .unwrap()
        );
        let first = persister.local_network_access.clone();
        let reference = CredentialRef::from(&first.home_tunnels[0]);
        assert_eq!(
            persister
                .read_home_credentials(&vault, reference.profile)
                .unwrap()
                .as_bytes(),
            credentials().as_bytes()
        );
        let path = persister.path.clone();
        let disk = tokio::fs::read_to_string(&path).await.unwrap();
        assert!(!disk.contains("RUN12_HOME_CREDENTIAL_CANARY"));
        assert!(!disk.contains("private_key") && !disk.contains("preshared_key"));
        assert!(!format!("{first:?}").contains("CANARY"));
        assert_eq!(
            SettingsPersister::load(&work.0).await.local_network_access,
            first
        );
        assert!(
            persister
                .save_home_tunnel(&vault, profile(), &credentials(), &empty, None)
                .await
                .is_err()
        );
        persister.path = work.0.join("does-not-exist/settings.json");
        assert!(
            persister
                .save_home_tunnel(&vault, profile(), &credentials(), &first, None)
                .await
                .is_err()
        );
        assert_eq!(persister.local_network_access, first);
        assert_eq!(vault.0.lock().unwrap().len(), 1);
        assert_eq!(tokio::fs::read_to_string(&path).await.unwrap(), disk);
        persister.path = path;
        assert!(
            persister
                .save_home_tunnel(&vault, profile(), &credentials(), &first, None)
                .await
                .unwrap()
        );
        let second = CredentialRef::from(&persister.local_network_access.home_tunnels[0]);
        assert_eq!(reference.profile, second.profile);
        assert_ne!(reference.secret, second.secret);
        vault.0.lock().unwrap().insert(second, None);
        assert!(
            persister
                .read_home_credentials(&vault, second.profile)
                .is_err()
        );
        vault.discard(second);
        assert!(
            persister
                .read_home_credentials(&vault, second.profile)
                .is_err()
        );
    }

    #[tokio::test]
    async fn home_tunnel_controls_keep_the_installed_credential_pair() {
        let work = TestSettingsDir::new();
        let mut persister = SettingsPersister::load(&work.0).await;
        let vault = FakeVault::default();
        let credentials = || Credentials::new(&[42; 32], Some(&[43; 32]));
        let empty = persister.local_network_access.clone();
        persister
            .save_home_tunnel(&vault, profile(), &credentials(), &empty, None)
            .await
            .unwrap();
        let current = persister.local_network_access.clone();
        let reference = CredentialRef::from(&current.home_tunnels[0]);
        let mut updated = current.clone();
        updated.home_tunnels[0].enabled = true;
        updated.home_tunnels[0].route_through_mullvad = true;
        updated.home_tunnels[0].routed_prefixes = vec!["192.168.101.0/24".parse().unwrap()];
        assert!(
            persister
                .set_local_network_access(updated.clone(), None)
                .await
                .is_err()
        );
        assert!(
            persister
                .set_local_network_access(updated.clone(), Some(empty))
                .await
                .is_err()
        );
        let mut replaced = updated.clone();
        replaced.home_tunnels[0].secret_ref = Uuid::new_v4();
        assert!(
            persister
                .set_local_network_access(replaced, Some(current.clone()))
                .await
                .is_err()
        );
        assert_eq!(persister.local_network_access, current);
        assert!(
            persister
                .set_local_network_access(updated.clone(), Some(current))
                .await
                .unwrap()
        );
        assert_eq!(
            SettingsPersister::load(&work.0).await.local_network_access,
            updated,
        );
        assert_eq!(vault.0.lock().unwrap().len(), 1);
        assert_eq!(
            persister
                .read_home_credentials(&vault, reference.profile)
                .unwrap()
                .as_bytes(),
            credentials().as_bytes(),
        );
    }

    #[tokio::test]
    async fn home_tunnel_equal_prefix_refused_in_both_save_orders() {
        let work = TestSettingsDir::new();
        let mut persister = SettingsPersister::load(&work.0).await;
        let vault = FakeVault::default();
        let empty = persister.local_network_access.clone();
        let mut local = empty.clone();
        local.rules.push(local_rule());
        assert!(
            persister
                .set_local_network_access(local.clone(), Some(empty.clone()))
                .await
                .unwrap()
        );
        let creds = || Credentials::new(&[42; 32], None);
        let attempt = persister
            .save_home_tunnel(&vault, profile(), &creds(), &local, None)
            .await;
        assert!(
            matches!(attempt, Err(Error::UpdateFailed(error)) if error.downcast_ref::<LocalPolicyError>() == Some(&PolicyError::LocalCollision.into()))
        );
        assert!(vault.0.lock().unwrap().is_empty());
        assert!(
            persister
                .set_local_network_access(empty.clone(), Some(local))
                .await
                .unwrap()
        );
        assert!(
            persister
                .save_home_tunnel(&vault, profile(), &creds(), &empty, None)
                .await
                .unwrap()
        );
        let current = persister.local_network_access.clone();
        let mut collision = current.clone();
        collision.rules.push(local_rule());
        let attempt = persister
            .set_local_network_access(collision, Some(current.clone()))
            .await;
        assert!(
            matches!(attempt, Err(Error::UpdateFailed(error)) if error.downcast_ref::<LocalPolicyError>() == Some(&PolicyError::LocalCollision.into()))
        );
        assert_eq!(persister.local_network_access, current);
    }
}
