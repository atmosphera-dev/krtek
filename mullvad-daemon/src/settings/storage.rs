//! The files that hold the settings. They survive damage, a full disk and a kill at any moment.
//!
//! | File                     | What it is                                                         |
//! |--------------------------|--------------------------------------------------------------------|
//! | `settings.json`          | The settings                                                       |
//! | `settings.json.copy`     | The same once more. Only written from settings that were read or   |
//! |                          | saved successfully                                                 |
//! | `settings.json.damaged`  | The newest settings file that could not be used. Only kept, never  |
//! |                          | used again                                                         |
//! | `settings.json.reserve`  | Room for a change when the disk is full, a directory               |
//! | `settings.json.forget`   | A note that the damaged file still has to be deleted               |
//!
//! At least one of the first two is complete at every moment.

use super::{Error, SettingsPersister};
use mullvad_fs::full_disk::{
    Access, fill_reserve, is_full, remove, replace_file, temporary_path, with_room, with_suffix,
};
use mullvad_types::settings::{Settings, local_network_access::status::SettingsSource as Source};
use serde::de::Error as _;
use std::{
    io,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock},
    time::Duration,
};
use talpid_error::ErrorExt;
use tokio::{
    sync::{Mutex, OwnedMutexGuard},
    task::JoinHandle,
};

/// Waits before a file that can't be read is tried again.
const READ_PAUSES: [Duration; 4] = [
    Duration::from_millis(200),
    Duration::from_millis(500),
    Duration::from_secs(1),
    Duration::from_secs(2),
];

/// The room that is held for a change on a full disk. Tried on file systems that were filled to the
/// last block, as root and as another user: ext4, f2fs and btrfs need less than 64 KiB, xfs needs
/// 256 KiB, and btrfs with data and metadata in one place 4 MiB. The room of the copy alone is
/// often not enough, on xfs never.
///
/// It is in many parts. On ext4 and xfs, a change is written into the blocks of one of them, so no
/// other program that waits for room can take them in between. On the others the room has to be
/// given back first. In both cases only as many parts are given up as needed.
const RESERVE_PARTS: usize = 32;
const RESERVE_PART_SIZE: u64 = 128 * 1024;

/// Enough for the keys of a tunnel, with their directories.
const ROOM: u64 = 64 * 1024;

/// How often to look for room for a missing copy or reserve.
pub(super) const COMPLETE_INTERVAL: Duration = Duration::from_secs(60);

pub(super) fn copy_path(path: &Path) -> PathBuf {
    with_suffix(path, "copy")
}

pub(super) fn damaged_path(path: &Path) -> PathBuf {
    with_suffix(path, "damaged")
}

/// The directory of the reserve.
pub(super) fn reserve_path(path: &Path) -> PathBuf {
    with_suffix(path, "reserve")
}

/// In the order in which they are given up.
fn reserve_parts(path: &Path) -> Vec<PathBuf> {
    let directory = reserve_path(path);
    let part = |number: usize| directory.join(format!("{number:02}"));
    (1..=reserve_size().0).map(part).collect()
}

fn forget_path(path: &Path) -> PathBuf {
    with_suffix(path, "forget")
}

/// What the settings in memory have to do with the files.
#[derive(Default)]
pub(super) struct State {
    pub(super) source: Source,
    /// The settings file could neither be read nor moved away. It may still be good, so it is only
    /// replaced if it has the settings that are in use.
    pub(super) unreadable: bool,
    pub(super) completing: Option<Completing>,
    /// One that could not be saved.
    #[cfg(not(target_os = "android"))]
    pub(super) rollout_seed: Option<u32>,
}

/// The settings that were found on the disk.
pub(super) struct Loaded {
    /// An error if there are none. Missing files are only reported for a new installation.
    pub(super) settings: Result<Settings, Error>,
    pub(super) source: Source,
    /// The settings file is damaged, so the internet has to be blocked as a safety measure.
    pub(super) damaged: bool,
    /// The settings file could not be read. It may still be good.
    pub(super) unreadable: bool,
    /// The settings file has something else.
    pub(super) should_save: bool,
}

/// Read the settings, or else their copy. Changes nothing on the disk.
pub(super) async fn load(path: &Path) -> Loaded {
    log::info!("Loading settings from {}", path.display());
    let error = match read_settings(path).await {
        Ok((settings, migrated)) => {
            return Loaded {
                settings: Ok(settings),
                source: Source::File,
                damaged: false,
                unreadable: false,
                should_save: migrated,
            };
        }
        Err(error) => error,
    };
    let copy_path = copy_path(path);
    let copy = read_settings(&copy_path).await;
    let missing = is_missing(&error);
    // One that still has to be deleted doesn't count.
    let kept = exists(&damaged_path(path)) && !exists(&forget_path(path));
    // Without a settings file, the others tell that this is no new installation.
    let damaged = !missing || kept || copy.as_ref().is_err_and(|error| !is_missing(error));
    let unreadable = !missing && matches!(error, Error::ReadError(..));
    if damaged {
        log::error!(
            "{}",
            error.display_chain_with_msg("The settings file can't be used")
        );
    }
    let (settings, source) = match copy {
        Ok((settings, _)) => {
            log::warn!("Using the copy of the settings");
            (Ok(settings), Source::Copy)
        }
        Err(copy_error) if damaged => {
            log::error!(
                "{}",
                copy_error.display_chain_with_msg("The copy of the settings can't be used")
            );
            let error = if missing { lost(path) } else { error };
            (Err(error), Source::Defaults)
        }
        Err(_) => (Err(error), Source::File),
    };
    Loaded {
        settings,
        source,
        damaged,
        unreadable,
        should_save: true,
    }
}

fn lost(path: &Path) -> Error {
    let reason = io::Error::other("the settings file was damaged before");
    Error::ReadError(path.display().to_string(), reason)
}

pub(super) fn is_missing(error: &Error) -> bool {
    matches!(error, Error::ReadError(_, error) if error.kind() == io::ErrorKind::NotFound)
}

async fn is_unusable(path: &Path) -> bool {
    let read = SettingsPersister::load_from_file(path).await;
    read.is_err_and(|error| !is_missing(&error))
}

/// In doubt there is one.
fn exists(path: &Path) -> bool {
    path.try_exists().unwrap_or(true)
}

async fn read_settings(path: &Path) -> Result<(Settings, bool), Error> {
    let bytes = read_patiently(async || tokio::fs::read(path).await, path)
        .await
        .map_err(|error| Error::ReadError(path.display().to_string(), error))?;
    parse(&bytes).await
}

/// Try again if the file is there and can't be read.
pub(crate) async fn read_patiently(
    mut read: impl AsyncFnMut() -> io::Result<Vec<u8>>,
    path: &Path,
) -> io::Result<Vec<u8>> {
    let mut pauses = READ_PAUSES.into_iter();
    loop {
        let error = match read().await {
            Ok(bytes) => return Ok(bytes),
            Err(error) => error,
        };
        match pauses.next() {
            Some(pause) if error.kind() != io::ErrorKind::NotFound => {
                log::warn!("Could not read {}, trying again: {error}", path.display());
                tokio::time::sleep(pause).await;
            }
            _ => return Err(error),
        }
    }
}

/// The settings in `bytes`, and whether they had an older format. The copy is not migrated with
/// the settings file, so it can have one.
pub(super) async fn parse(bytes: &[u8]) -> Result<(Settings, bool), Error> {
    let stored: serde_json::Value = serde_json::from_slice(bytes).map_err(Error::ParseError)?;
    // Every field has a default, so this would pass for settings.
    if stored.as_object().is_none_or(|fields| fields.is_empty()) {
        let error = serde_json::Error::custom("there are no settings in it");
        return Err(Error::ParseError(error));
    }
    let mut current = stored.clone();
    if crate::migrations::migrate_format(&mut current)
        .await
        .is_err()
        || current == stored
    {
        return SettingsPersister::load_from_bytes(bytes).map(|settings| (settings, false));
    }
    let settings = serde_json::from_value(current).map_err(Error::ParseError)?;
    Ok((settings, true))
}

/// Put new content into the settings file, then into the copy. Tells whether the copy and the
/// reserve are complete, see [`Completing`].
///
/// A file that can't be used is moved away first. If that is not possible, nothing is written.
/// Neither if `may_replace` refuses the settings that are in the file.
pub(crate) async fn save(
    path: &Path,
    bytes: Vec<u8>,
    may_replace: impl FnOnce(&Settings) -> bool,
) -> Result<bool, Error> {
    let files = lock().await;
    let (usable, keep_old) = match SettingsPersister::load_from_file(path).await {
        Ok(stored) if !may_replace(&stored) => {
            let reason = io::Error::other("it can be read again and is used at the next start");
            return Err(Error::WriteError(path.display().to_string(), reason));
        }
        Ok(_) => (true, None),
        Err(error) if is_missing(&error) => (false, None),
        Err(_) => (false, Some(damaged_path(path))),
    };
    let target = path.to_owned();
    let last = is_unusable(&copy_path(path)).await && !usable && keep_old.is_none();
    blocking(files, move || {
        // The note is about the damaged file that is there now, not about the next one.
        if (last || keep_old.is_some()) && forget_path(&target).try_exists()? {
            remove(&damaged_path(&target))?;
            remove(&forget_path(&target))?;
        }
        // Without a settings file the copy is all there is, also if it can't be used now.
        if last && !exists(&damaged_path(&target)) {
            std::fs::rename(copy_path(&target), damaged_path(&target))?;
            make_private(&damaged_path(&target));
        }
        let (saved, completed) = with_settings(&target, usable, |prepared| {
            let keep_old = keep_old.as_deref();
            replace_file(&target, &bytes, Access::Default, keep_old, prepared)
        });
        saved?;
        if let Some(damaged) = &keep_old {
            make_private(damaged);
        }
        Ok(completed || complete(&target, &bytes))
    })
    .await
    .map_err(|error| Error::WriteError(path.display().to_string(), error))
}

/// Write a small file that is not the settings, also when the disk is full. Tells whether the
/// settings have everything back that they gave up for it.
///
/// Every save waits for the one before, so no two of them count on the same room.
pub(crate) async fn save_small_file(
    path: &Path,
    target: PathBuf,
    bytes: Vec<u8>,
    access: Access,
) -> io::Result<bool> {
    let files = lock().await;
    let usable = SettingsPersister::load_from_file(path).await.is_ok();
    let path = path.to_owned();
    blocking(files, move || {
        let write = |prepared: Option<&Path>| replace_file(&target, &bytes, access, None, prepared);
        let (written, complete) = with_settings(&path, usable, write);
        // Without good settings there is nothing to make a copy of.
        written.map(|()| complete || !usable)
    })
    .await
}

/// Do something that needs a little room, but doesn't tell when there is none.
pub(super) async fn after_making_room<T>(path: &Path, operation: impl FnOnce() -> T) -> T {
    let files = lock().await;
    let usable = SettingsPersister::load_from_file(path).await.is_ok();
    let settings_path = path.to_owned();
    let made = tokio::task::spawn_blocking(move || {
        let room = with_suffix(&settings_path, "room");
        let made = with_room(&spare(&settings_path, usable), |_| {
            let filled = fill_reserve(&room, ROOM);
            remove(&room)?;
            match filled {
                Ok(true) => Ok(()),
                Ok(false) => Err(io::ErrorKind::StorageFull.into()),
                Err(error) => Err(error),
            }
        });
        if let Err(error) = made {
            log::warn!("Could not make room: {error}");
        }
        files
    });
    // Nobody else may use the room before this has.
    let files = match made.await {
        Ok(files) => files,
        Err(_) => lock().await,
    };
    let result = operation();
    drop(files);
    complete_from_file(path).await;
    result
}

/// Do something that needs room in the settings directory, also when the disk is full. Only inside
/// of [`after_making_room`], so that nobody else uses the same room.
#[cfg(target_os = "linux")]
pub(super) fn with_settings_room<T>(
    settings_dir: &Path,
    mut operation: impl FnMut() -> io::Result<T>,
) -> io::Result<T> {
    let path = settings_dir.join(super::SETTINGS_FILE);
    let usable =
        std::fs::read(&path).is_ok_and(|bytes| SettingsPersister::load_from_bytes(&bytes).is_ok());
    with_settings(&path, usable, |_| operation()).0
}

/// Do something that needs room, then make again what was given up for it. Also tells whether the
/// copy and the reserve are complete.
fn with_settings<T>(
    path: &Path,
    usable: bool,
    operation: impl FnMut(Option<&Path>) -> io::Result<T>,
) -> (io::Result<T>, bool) {
    let result = with_room(&spare(path, usable), operation);
    let complete = usable && std::fs::read(path).is_ok_and(|bytes| complete(path, &bytes));
    (result, complete)
}

/// What can be given up for room. The copy only if the settings file is good.
fn spare(path: &Path, usable: bool) -> Vec<PathBuf> {
    let mut spare = reserve_parts(path);
    if usable {
        spare.push(copy_path(path));
    }
    spare
}

/// Clean up what a killed process or an earlier failure left behind.
pub(super) async fn tidy(path: &Path) -> bool {
    // Each of them is written under another name first. The damaged file gets one by a link.
    for path in [
        path,
        &copy_path(path),
        &forget_path(path),
        &damaged_path(path),
    ] {
        remove_unfinished(path);
    }
    // In doubt keep it: it may be all that is left.
    if forget_path(path).try_exists().unwrap_or(false) {
        forget_damaged(path).await;
    }
    complete_from_file(path).await
}

/// Delete what a killed process has left of a new file.
pub(super) fn remove_unfinished(path: &Path) {
    let unfinished = temporary_path(path);
    if let Err(error) = remove(&unfinished) {
        log::warn!("Could not delete {}: {error}", unfinished.display());
    }
}

/// Make the copy and the reserve again. Tells whether they are complete.
async fn complete_from_file(path: &Path) -> bool {
    let files = lock().await;
    let Ok(bytes) = tokio::fs::read(path).await else {
        return false;
    };
    if parse(&bytes).await.is_err() {
        return false;
    }
    let path = path.to_owned();
    blocking(files, move || Ok(complete(&path, &bytes)))
        .await
        .unwrap_or(false)
}

/// `bytes` is what the settings file has.
fn complete(path: &Path, bytes: &[u8]) -> bool {
    let copy = copy_path(path);
    let reserve = reserve_parts(path);
    let copied = std::fs::read(&copy).is_ok_and(|current| current == bytes)
        || match with_room(&reserve, |prepared| {
            replace_file(&copy, bytes, Access::Private, None, prepared)
        }) {
            Ok(()) => true,
            Err(error) => {
                log::warn!("Could not copy the settings: {error}");
                // It may have what the user has deleted.
                if let Err(error) = remove_or_empty(&copy) {
                    log::error!("Could not delete the old copy of the settings: {error}");
                }
                false
            }
        };
    let reserved = fill_reserve_parts(&reserve_path(path), &reserve).unwrap_or_else(|error| {
        log::warn!("Could not reserve room for the settings: {error}");
        false
    });
    copied && reserved
}

/// Tells whether all of them are complete.
fn fill_reserve_parts(directory: &Path, parts: &[PathBuf]) -> io::Result<bool> {
    if !directory.is_dir() {
        // It was one file in a test version.
        remove(directory)?;
        match create_private_directory(directory) {
            Err(error) if is_full(&error) => return Ok(false),
            result => result?,
        }
    }
    for part in parts {
        if !fill_reserve(part, reserve_size().1)? {
            return Ok(false);
        }
    }
    Ok(true)
}

#[cfg(unix)]
fn create_private_directory(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new().mode(0o700).create(path)
}

/// It has the rights of the directory around it.
#[cfg(not(unix))]
fn create_private_directory(path: &Path) -> io::Result<()> {
    std::fs::create_dir(path)
}

/// How many parts, and their size. Many tests make a reserve, and only a few use it.
fn reserve_size() -> (usize, u64) {
    if cfg!(test) && std::env::var_os("KRTEK_FULL_DISK").is_none() {
        (2, 1)
    } else {
        (RESERVE_PARTS, RESERVE_PART_SIZE)
    }
}

/// Delete the kept damaged file, which may have what the user has deleted. If that does not work
/// now, it is done at the next start.
///
/// Tells whether it is deleted or empty, or will be at the next start.
pub(super) async fn forget_damaged(path: &Path) -> bool {
    let files = lock().await;
    let path = path.to_owned();
    let forgotten = blocking(files, move || {
        let note = forget_path(&path);
        remove_unfinished(&damaged_path(&path));
        let Err(error) = remove(&damaged_path(&path)) else {
            if let Err(error) = remove(&note) {
                log::warn!("Could not delete the note about damaged settings: {error}");
            }
            return Ok(());
        };
        log::warn!("Could not delete the damaged settings, trying again later: {error}");
        let emptied = if cfg!(unix) {
            empty(&damaged_path(&path))
        } else {
            Err(io::Error::other("it may be the settings file, too"))
        };
        let noted = with_room(&reserve_parts(&path), |prepared| {
            replace_file(&note, b"", Access::Private, None, prepared)
        });
        emptied.map(drop).or(noted)
    });
    let result = forgotten.await;
    if let Err(error) = &result {
        log::error!("Could not note that the damaged settings must be deleted: {error}");
    }
    result.is_ok()
}

/// Delete what is in a file, and the file if possible.
pub(super) fn remove_or_empty(path: &Path) -> io::Result<bool> {
    remove(path).or_else(|_| empty(path))
}

/// For a file that can't be deleted.
fn empty(path: &Path) -> io::Result<bool> {
    let file = std::fs::OpenOptions::new().write(true).open(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        // After an interrupted save, the damaged file and the settings can be the same one.
        if file.metadata()?.nlink() > 1 {
            return Err(io::Error::other("the file has another name"));
        }
    }
    file.set_len(0)?;
    file.sync_all().map(|()| true)
}

/// The damaged file has what the user wants to be gone, and nothing could be done about it.
pub(super) fn still_damaged(path: &Path) -> Error {
    let reason = io::Error::other("the damaged settings are still there");
    Error::DeleteError(damaged_path(path).display().to_string(), reason)
}

pub(super) fn has_forget_note(path: &Path) -> bool {
    exists(&forget_path(path))
}

/// Delete the settings and everything that was kept of them.
pub(super) async fn delete(path: &Path) -> Result<(), Error> {
    if !forget_damaged(path).await {
        return Err(still_damaged(path));
    }
    let name = path.display().to_string();
    let files = lock().await;
    let path = path.to_owned();
    // The copy first: it would be used if only the settings file were gone.
    blocking(files, move || {
        remove(&copy_path(&path))?;
        remove(&path).map(drop)
    })
    .await
    .map_err(|error| Error::DeleteError(name, error))
}

/// Looks for room for the copy and the reserve until they are complete, or this is dropped.
pub(super) struct Completing(JoinHandle<()>);

impl Completing {
    pub(super) fn start(path: PathBuf, interval: Duration) -> Self {
        Self(tokio::spawn(async move {
            loop {
                tokio::time::sleep(interval).await;
                if complete_from_file(&path).await {
                    break;
                }
            }
        }))
    }
}

impl Drop for Completing {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Only one task at a time changes the files.
pub(super) async fn lock() -> OwnedMutexGuard<()> {
    static FILES: LazyLock<Arc<Mutex<()>>> = LazyLock::new(Default::default);
    FILES.clone().lock_owned().await
}

/// Runs to its end and keeps the lock, also when nobody waits for it any more.
async fn blocking<T: Send + 'static>(
    files: OwnedMutexGuard<()>,
    operation: impl FnOnce() -> io::Result<T> + Send + 'static,
) -> io::Result<T> {
    tokio::task::spawn_blocking(move || {
        let _files = files;
        operation()
    })
    .await
    .map_err(io::Error::other)
    .flatten()
}

#[cfg(unix)]
fn make_private(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let rights = std::fs::Permissions::from_mode(0o600);
    if let Err(error) = std::fs::set_permissions(path, rights) {
        log::warn!("Could not protect {}: {error}", path.display());
    }
}

#[cfg(not(unix))]
fn make_private(_: &Path) {}

/// Make every write to this settings file fail.
#[cfg(test)]
pub(crate) fn block_writes(path: &Path) {
    let in_the_way = temporary_path(path).join("in the way");
    std::fs::create_dir_all(in_the_way).unwrap();
}

#[cfg(test)]
pub(crate) fn unblock_writes(path: &Path) {
    std::fs::remove_dir_all(temporary_path(path)).unwrap();
}

#[cfg(test)]
#[path = "storage_tests.rs"]
pub(crate) mod tests;
