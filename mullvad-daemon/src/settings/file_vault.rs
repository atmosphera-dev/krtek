//! WireGuard keys in files that only the daemon's own user (root) can read.
//!
//! They stay out of `settings.json`, which other programs may read and users attach to bug
//! reports. Layout: `wireguard-keys/<profile>/<secret>` in the settings directory, so removing
//! that directory with the package also removes the keys.

use std::{
    fs::{self, DirBuilder, File, OpenOptions, Permissions},
    io::{self, Read, Write},
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
};

use super::{is_full, storage::with_settings_room};
use krtek_private_paths::{CredentialRef, Credentials, KeyError, StoreError, Unavailable, Vault};
use uuid::Uuid;
use zeroize::Zeroizing;

const DIRECTORY: &str = "wireguard-keys";
const DIRECTORY_MODE: u32 = 0o700;
const FILE_MODE: u32 = 0o600;
/// Far more than any known form of the credentials.
const SIZE_LIMIT: usize = 1024;

/// The key files below one settings directory. Errors and logs never contain key material.
pub struct FileVault {
    settings_dir: PathBuf,
}

impl FileVault {
    /// Creates nothing until a key is stored.
    pub fn new(settings_dir: impl Into<PathBuf>) -> Self {
        Self {
            settings_dir: settings_dir.into(),
        }
    }

    /// Durably delete every key, for a reset of the settings.
    pub fn clear(&self) -> io::Result<()> {
        remove_directory(&self.root())
    }

    pub(super) fn root(&self) -> PathBuf {
        self.settings_dir.join(DIRECTORY)
    }

    fn profile(&self, profile: Uuid) -> PathBuf {
        self.root().join(profile.to_string())
    }

    fn file(&self, reference: CredentialRef) -> PathBuf {
        self.profile(reference.profile)
            .join(reference.secret.to_string())
    }

    fn write(&self, reference: CredentialRef, credentials: &Credentials) -> io::Result<()> {
        let profile = self.profile(reference.profile);
        private_directory(&self.root())?;
        private_directory(&profile)?;
        let temporary = profile.join(format!(".{}", reference.secret));
        remove_file(&temporary)?;
        let written = write_private_file(&temporary, credentials.as_bytes())
            .and_then(|()| fs::rename(&temporary, self.file(reference)));
        if written.is_err() {
            let _ = remove_file(&temporary);
        }
        written?;
        sync_directory(&profile)
    }

    /// Everything in the directory is made by [`Self::write`], so what has no name of a key is one
    /// that was not stored completely.
    fn remove_unused(&self, is_used: &dyn Fn(CredentialRef) -> bool) -> io::Result<()> {
        for directory in entries(&self.root())? {
            if !fs::symlink_metadata(&directory)?.is_dir() {
                // Not made by this vault. What a link leads to is not touched.
                remove_file(&directory)?;
                continue;
            }
            let profile = id(&directory);
            let mut is_empty = true;
            for file in entries(&directory)? {
                let key = profile
                    .zip(id(&file))
                    .map(|(profile, secret)| CredentialRef { profile, secret });
                if key.is_some_and(is_used) {
                    is_empty = false;
                } else {
                    remove_file(&file)?;
                }
            }
            sync_directory(&directory)?;
            if is_empty {
                remove_directory(&directory)?;
            }
        }
        Ok(())
    }

    fn load(&self, reference: CredentialRef) -> io::Result<Zeroizing<Vec<u8>>> {
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW)
            .open(self.file(reference))?;
        let found = file.metadata()?;
        if !found.is_file() || !is_private(&found) {
            return Err(io::Error::other("others could read or change it"));
        }
        // Large enough from the start, since growing would leave a copy behind.
        let mut bytes = Zeroizing::new(Vec::with_capacity(2 * SIZE_LIMIT));
        file.take(SIZE_LIMIT as u64).read_to_end(&mut bytes)?;
        Ok(bytes)
    }
}

impl Vault for FileVault {
    fn stage(&self, reference: CredentialRef, credentials: &Credentials) -> Result<(), StoreError> {
        with_settings_room(&self.settings_dir, || self.write(reference, credentials)).map_err(
            |error| {
                unavailable("store", &error);
                match is_full(&error) {
                    true => StoreError::Full,
                    false => StoreError::NotWritable,
                }
            },
        )
    }

    fn read(&self, reference: CredentialRef) -> Result<Credentials, KeyError> {
        let bytes = self.load(reference).map_err(|error| {
            unavailable("read", &error);
            match error.kind() {
                io::ErrorKind::NotFound => KeyError::Missing,
                _ => KeyError::Unreadable,
            }
        })?;
        Ok(Credentials::decode(&bytes)?)
    }

    fn discard(&self, reference: CredentialRef) {
        let removed = remove_file(&self.file(reference));
        if let Err(error) = removed.and_then(|()| sync_directory(&self.profile(reference.profile)))
        {
            unavailable("discard", &error);
        }
    }

    fn retire_profile(&self, profile: Uuid) -> Result<(), Unavailable> {
        remove_directory(&self.profile(profile)).map_err(|error| unavailable("delete", &error))
    }

    fn delete_unused(&self, is_used: &dyn Fn(CredentialRef) -> bool) -> Result<(), Unavailable> {
        self.remove_unused(is_used)
            .map_err(|error| unavailable("delete unused", &error))
    }
}

fn unavailable(action: &str, error: &io::Error) -> Unavailable {
    log::error!("Could not {action} the WireGuard keys: {error}");
    Unavailable
}

fn is_private(found: &fs::Metadata) -> bool {
    found.uid() == nix::unistd::geteuid().as_raw() && found.mode() & 0o077 == 0
}

/// Have a directory that only this user can use. One that belongs to someone else, or a link,
/// is refused.
fn private_directory(path: &Path) -> io::Result<()> {
    if let Err(error) = DirBuilder::new().mode(DIRECTORY_MODE).create(path)
        && error.kind() != io::ErrorKind::AlreadyExists
    {
        return Err(error);
    }
    let found = fs::symlink_metadata(path)?;
    if !found.is_dir() || found.uid() != nix::unistd::geteuid().as_raw() {
        return Err(io::Error::other(
            "the key directory belongs to someone else",
        ));
    }
    if found.mode() & 0o777 != DIRECTORY_MODE {
        fs::set_permissions(path, Permissions::from_mode(DIRECTORY_MODE))?;
    }
    sync_directory(parent(path))
}

/// The paths in a directory. None if it is missing. A link to one is refused.
fn entries(directory: &Path) -> io::Result<Vec<PathBuf>> {
    match fs::symlink_metadata(directory) {
        Ok(found) if !found.is_dir() => Err(io::ErrorKind::NotADirectory.into()),
        Ok(_) => fs::read_dir(directory)?
            .map(|entry| Ok(entry?.path()))
            .collect(),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(vec![]),
        Err(error) => Err(error),
    }
}

/// The ID that a file or directory has as its name, written exactly as this vault does.
fn id(path: &Path) -> Option<Uuid> {
    let name = path.file_name()?.to_str()?;
    let id: Uuid = name.parse().ok()?;
    (id.to_string() == name).then_some(id)
}

fn write_private_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(FILE_MODE)
        .open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

fn remove_file(path: &Path) -> io::Result<()> {
    ignore_missing(fs::remove_file(path))
}

fn remove_directory(path: &Path) -> io::Result<()> {
    ignore_missing(fs::remove_dir_all(path))?;
    sync_directory(parent(path))
}

/// Make the names in a directory durable. Nothing to do if it is gone.
fn sync_directory(path: &Path) -> io::Result<()> {
    ignore_missing(File::open(path).and_then(|directory| directory.sync_all()))
}

fn ignore_missing(result: io::Result<()>) -> io::Result<()> {
    match result {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

fn parent(path: &Path) -> &Path {
    path.parent().expect("below the settings directory")
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestDir(PathBuf);

    impl TestDir {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!("file-vault-{}", Uuid::new_v4()));
            fs::create_dir(&path).unwrap();
            Self(path)
        }

        fn vault(&self) -> FileVault {
            FileVault::new(&self.0)
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn reference(profile: u128, secret: u128) -> CredentialRef {
        CredentialRef {
            profile: Uuid::from_u128(profile),
            secret: Uuid::from_u128(secret),
        }
    }

    fn mode(path: &Path) -> u32 {
        fs::symlink_metadata(path).unwrap().mode() & 0o777
    }

    #[test]
    fn stored_keys_are_read_back_from_files_only_the_owner_can_use() {
        let dir = TestDir::new();
        let vault = dir.vault();
        for (secret, psk) in [(1, None), (2, Some([2; 32]))] {
            let stored = Credentials::new(&[secret as u8; 32], psk.as_ref());
            vault.stage(reference(1, secret), &stored).unwrap();
            // Another instance, as after a restart.
            let read = dir.vault().read(reference(1, secret)).unwrap();
            assert_eq!(read.as_bytes(), stored.as_bytes());
            assert_eq!(mode(&vault.file(reference(1, secret))), 0o600);
        }
        assert_eq!(mode(&vault.root()), 0o700);
        assert_eq!(mode(&vault.profile(Uuid::from_u128(1))), 0o700);
        let files = fs::read_dir(vault.profile(Uuid::from_u128(1))).unwrap();
        assert_eq!(files.count(), 2, "a temporary file is left");
    }

    #[test]
    fn only_used_keys_are_left() {
        let dir = TestDir::new();
        let vault = dir.vault();
        vault.delete_unused(&|_| false).unwrap();
        assert!(!vault.root().exists());
        let keys = Credentials::new(&[1; 32], None);
        for (profile, secret) in [(1, 1), (1, 2), (2, 1), (3, 3)] {
            vault.stage(reference(profile, secret), &keys).unwrap();
        }
        // Killed before these had their names.
        for profile in [1, 2] {
            let unfinished = vault.profile(Uuid::from_u128(profile)).join(".unfinished");
            fs::write(unfinished, "part of a key").unwrap();
        }
        let elsewhere = dir.0.join("elsewhere");
        fs::create_dir(&elsewhere).unwrap();
        fs::write(elsewhere.join("file"), "of somebody").unwrap();
        std::os::unix::fs::symlink(&elsewhere, vault.root().join("link")).unwrap();
        let used = [reference(1, 2), reference(3, 3)];
        vault.delete_unused(&|key| used.contains(&key)).unwrap();
        let mut left: Vec<_> = entries(&vault.root())
            .unwrap()
            .iter()
            .flat_map(|directory| entries(directory).unwrap())
            .collect();
        left.sort();
        assert_eq!(left, used.map(|key| vault.file(key)));
        assert_eq!(entries(&vault.root()).unwrap().len(), 2);

        fs::rename(vault.root(), dir.0.join("moved")).unwrap();
        std::os::unix::fs::symlink(&elsewhere, vault.root()).unwrap();
        assert!(vault.delete_unused(&|_| false).is_err());
        assert!(elsewhere.join("file").exists());
        fs::remove_file(vault.root()).unwrap();
        fs::rename(dir.0.join("moved"), vault.root()).unwrap();

        vault.delete_unused(&|_| false).unwrap();
        assert!(entries(&vault.root()).unwrap().is_empty());
    }

    #[test]
    fn a_directory_open_to_others_is_closed_before_a_key_is_stored() {
        let dir = TestDir::new();
        let vault = dir.vault();
        fs::create_dir(vault.root()).unwrap();
        fs::set_permissions(vault.root(), Permissions::from_mode(0o755)).unwrap();
        vault
            .stage(reference(1, 1), &Credentials::new(&[1; 32], None))
            .unwrap();
        assert_eq!(mode(&vault.root()), 0o700);
    }

    #[test]
    fn keys_that_others_could_have_touched_are_refused() {
        let dir = TestDir::new();
        let vault = dir.vault();
        let stored = Credentials::new(&[1; 32], None);
        vault.stage(reference(1, 1), &stored).unwrap();
        let path = vault.file(reference(1, 1));

        fs::set_permissions(&path, Permissions::from_mode(0o640)).unwrap();
        assert_eq!(
            vault.read(reference(1, 1)).err(),
            Some(KeyError::Unreadable)
        );
        fs::set_permissions(&path, Permissions::from_mode(0o600)).unwrap();
        assert!(vault.read(reference(1, 1)).is_ok());

        std::os::unix::fs::symlink(&path, vault.file(reference(1, 2))).unwrap();
        assert_eq!(
            vault.read(reference(1, 2)).err(),
            Some(KeyError::Unreadable)
        );

        let elsewhere = dir.0.join("elsewhere");
        fs::create_dir(&elsewhere).unwrap();
        std::os::unix::fs::symlink(&elsewhere, vault.profile(Uuid::from_u128(2))).unwrap();
        assert_eq!(
            vault.stage(reference(2, 1), &stored),
            Err(StoreError::NotWritable)
        );
        assert_eq!(fs::read_dir(&elsewhere).unwrap().count(), 0);
    }

    #[test]
    fn an_interrupted_write_leaves_the_old_key_and_does_not_stop_the_next() {
        let dir = TestDir::new();
        let vault = dir.vault();
        let old = Credentials::new(&[1; 32], None);
        vault.stage(reference(1, 1), &old).unwrap();
        let temporary = vault
            .profile(Uuid::from_u128(1))
            .join(format!(".{}", Uuid::from_u128(2)));
        fs::write(&temporary, b"half a key").unwrap();

        assert!(vault.read(reference(1, 1)).is_ok());
        assert_eq!(vault.read(reference(1, 2)).err(), Some(KeyError::Missing));
        let new = Credentials::new(&[2; 32], None);
        vault.stage(reference(1, 2), &new).unwrap();
        assert_eq!(
            vault.read(reference(1, 2)).unwrap().as_bytes(),
            new.as_bytes()
        );
        assert!(!temporary.exists());
    }

    #[test]
    fn damaged_keys_are_unavailable() {
        let dir = TestDir::new();
        let vault = dir.vault();
        let stored = Credentials::new(&[1; 32], None);
        vault.stage(reference(1, 1), &stored).unwrap();
        for bytes in [vec![], vec![0; 64], vec![0; SIZE_LIMIT + 1]] {
            fs::write(vault.file(reference(1, 1)), bytes).unwrap();
            assert_eq!(vault.read(reference(1, 1)).err(), Some(KeyError::Damaged));
        }
    }

    #[test]
    fn discard_removes_one_key_and_retiring_a_profile_all_of_its_keys() {
        let dir = TestDir::new();
        let vault = dir.vault();
        let stored = Credentials::new(&[1; 32], None);
        for (profile, secret) in [(1, 1), (1, 2), (2, 1)] {
            vault.stage(reference(profile, secret), &stored).unwrap();
        }
        vault.discard(reference(1, 1));
        assert!(vault.read(reference(1, 1)).is_err());
        assert!(vault.read(reference(1, 2)).is_ok());
        for _ in 0..2 {
            vault.retire_profile(Uuid::from_u128(1)).unwrap();
            assert!(!vault.profile(Uuid::from_u128(1)).exists());
        }
        assert!(vault.read(reference(2, 1)).is_ok());
    }

    fn profile() -> mullvad_types::settings::local_network_access::home_tunnel::HomeTunnel {
        let profile = serde_json::json!({
            "id": Uuid::nil(),
            "enabled": false,
            "routed_prefixes": ["192.168.100.0/24"],
            "peer_allowed_ips": ["0.0.0.0/0"],
            "addresses": ["10.0.0.2/24"],
            "endpoint_host": "home.example",
            "endpoint_port": 51820,
            "peer_public_key": vec![10; 32],
            "dns_servers": [],
            "secret_ref": Uuid::nil(),
        });
        serde_json::from_value(profile).unwrap()
    }

    /// The other tests of this also run where no daemon does it.
    #[tokio::test]
    async fn a_start_on_linux_deletes_unused_keys() {
        use crate::settings::SettingsPersister;

        let dir = TestDir::new();
        let vault = dir.vault();
        let keys = Credentials::new(&[1; 32], None);
        let mut settings = SettingsPersister::load_with_home_retirement(&dir.0, &vault).await;
        settings
            .save_home_tunnel(&vault, profile(), &keys, &Default::default(), None)
            .await
            .unwrap();
        let used = CredentialRef::from(&settings.local_network_access.home_tunnels[0]);
        // As a killed import leaves them.
        let orphan = reference(1, 1);
        vault.stage(orphan, &keys).unwrap();
        let unfinished = vault.profile(used.profile).join(".unfinished");
        fs::write(&unfinished, "part of a key").unwrap();

        SettingsPersister::load_with_home_retirement(&dir.0, &vault).await;
        assert!(vault.read(used).is_ok());
        assert!(vault.read(orphan).is_err());
        assert!(!unfinished.exists());
    }

    #[tokio::test]
    async fn a_settings_reset_deletes_the_keys_unless_it_keeps_the_profile() {
        use mullvad_types::settings::{Settings, SettingsKey, SettingsKeyList};

        let dir = TestDir::new();
        let vault = dir.vault();
        let stored = Credentials::new(&[1; 32], None);
        let mut settings = crate::settings::SettingsPersister {
            settings: Settings::default(),
            path: dir.0.join("settings.json"),
            on_change_listeners: vec![],
            storage: Default::default(),
        };
        settings
            .save_home_tunnel(&vault, profile(), &stored, &Default::default(), None)
            .await
            .unwrap();
        let saved = CredentialRef::from(&settings.local_network_access.home_tunnels[0]);
        let keep = SettingsKeyList {
            keys: vec![SettingsKey::LocalNetworkAccess],
        };
        settings.reset(keep).await.unwrap();
        assert!(vault.read(saved).is_ok());
        settings.reset(SettingsKeyList::default()).await.unwrap();
        assert!(!vault.root().exists());
    }

    /// After a power failure the old settings may be back, and still name the tunnel.
    #[tokio::test]
    async fn keys_stay_until_the_settings_without_them_are_safe_on_disk() {
        let dir = TestDir::new();
        let vault = dir.vault();
        vault
            .stage(reference(1, 1), &Credentials::new(&[1; 32], None))
            .unwrap();
        let mut settings = crate::settings::SettingsPersister {
            settings: Default::default(),
            path: dir.0.join("missing").join("settings.json"),
            on_change_listeners: vec![],
            storage: Default::default(),
        };
        assert!(settings.delete_unused_keys(&vault).await.is_err());
        assert!(vault.read(reference(1, 1)).is_ok());

        settings.path = dir.0.join("settings.json");
        settings.delete_unused_keys(&vault).await.unwrap();
        assert!(!vault.root().exists());
    }

    #[test]
    fn clearing_leaves_no_key_and_only_the_settings() {
        let dir = TestDir::new();
        let vault = dir.vault();
        vault.clear().unwrap();
        fs::write(dir.0.join("settings.json"), b"{}").unwrap();
        vault
            .stage(reference(1, 1), &Credentials::new(&[1; 32], None))
            .unwrap();
        vault.clear().unwrap();
        assert!(!vault.root().exists());
        assert!(dir.0.join("settings.json").exists());
        assert_eq!(vault.read(reference(1, 1)).err(), Some(KeyError::Missing));
    }
}
