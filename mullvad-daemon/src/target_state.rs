use mullvad_fs::full_disk::Access;
use mullvad_types::states::TargetState;
use std::{
    future::Future,
    ops::Deref,
    path::{Path, PathBuf},
    time::Duration,
};
use talpid_error::ErrorExt;
use tokio::{fs, io};

use crate::settings::small_file::SmallFile;

/// State to use by default if there is no cache.
const DEFAULT_TARGET_STATE: TargetState = TargetState::Unsecured;
/// How often to try to save a state that could not be saved.
const SAVE_INTERVAL: Duration = Duration::from_secs(60);
const TARGET_START_STATE_FILE: &str = "target-start-state.json";

/// Persists the target state to a file, which is only removed if the instance is dropped cleanly.
pub struct PersistentTargetState {
    state: TargetState,
    file: SmallFile,
    locked: bool,
}

impl PersistentTargetState {
    /// Initialize using the current target state (if there is one)
    ///
    /// The file uses the reserve in `settings_dir` when the disk is full.
    pub async fn new(cache_dir: &Path, settings_dir: &Path) -> Self {
        let mut file = Self::file(cache_dir, settings_dir);
        let cache_path = file.path().to_owned();
        let TargetStateInner {
            state,
            update_cache,
        } = Self::read_target_state(&cache_path, async |_| match file.read().await {
            Ok(Some(content)) => String::from_utf8(content).map_err(io::Error::other),
            Ok(None) => Err(io::ErrorKind::NotFound.into()),
            Err(error) => Err(error),
        })
        .await;
        let mut state = PersistentTargetState {
            state,
            file,
            locked: false,
        };
        if update_cache {
            state.save().await;
        }
        state
    }

    fn file(cache_dir: &Path, settings_dir: &Path) -> SmallFile {
        let path = cache_dir.join(TARGET_START_STATE_FILE);
        SmallFile::new(path, settings_dir, Access::Default)
    }

    /// Construct a [`TargetState`] from cache.
    ///
    /// `read_cache` allows the caller to decide how to read from a cache of
    /// [`TargetState`].
    ///
    /// This function will always succeed, even in the presence of IO
    /// operations. Errors are handled gracefully by defaulting to safe target
    /// states if necessary.
    async fn read_target_state<F, R>(cache: &Path, read_cache: F) -> TargetStateInner
    where
        F: FnOnce(PathBuf) -> R,
        R: Future<Output = io::Result<String>>,
    {
        match read_cache(cache.to_path_buf()).await {
            Ok(content) => serde_json::from_str(&content)
                .map(|state| {
                    log::info!(
                        "Loaded cached target state \"{}\" from {}",
                        state,
                        cache.display()
                    );
                    TargetStateInner {
                        state,
                        update_cache: false,
                    }
                })
                .unwrap_or_else(|error| {
                    log::error!(
                        "{}",
                        error.display_chain_with_msg("Failed to parse cached target tunnel state")
                    );
                    TargetStateInner {
                        state: TargetState::Secured,
                        update_cache: true,
                    }
                }),

            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                log::debug!("No cached target state to load");
                TargetStateInner {
                    state: DEFAULT_TARGET_STATE,
                    update_cache: false,
                }
            }
            Err(error) => {
                log::error!(
                    "{}",
                    error.display_chain_with_msg("Failed to read cached target tunnel state")
                );
                TargetStateInner {
                    state: TargetState::Secured,
                    update_cache: true,
                }
            }
        }
    }

    /// Force the initial target state to be 'secured'
    pub async fn new_secured(cache_dir: &Path, settings_dir: &Path) -> Self {
        let mut state = PersistentTargetState {
            state: TargetState::Secured,
            file: Self::file(cache_dir, settings_dir),
            locked: false,
        };
        state.save().await;
        state
    }

    pub async fn set(&mut self, new_state: TargetState) {
        if new_state != self.state {
            self.state = new_state;
            self.save().await;
        }
    }

    /// Prevent the file from being removed when the instance is dropped.
    pub fn lock(&mut self) {
        self.locked = true;
    }

    /// Async destructor
    pub async fn finalize(mut self) {
        if self.locked {
            return;
        }
        let _ = fs::remove_file(self.file.path()).await.map_err(|error| {
            if error.kind() != io::ErrorKind::NotFound {
                log::error!(
                    "{}",
                    error.display_chain_with_msg("Cannot delete target tunnel state cache")
                );
            }
        });
        // prevent the sync destructor from running
        self.locked = true;
    }

    async fn save(&mut self) {
        log::trace!(
            "Saving tunnel target state to {}",
            self.file.path().display()
        );
        let data = match serde_json::to_vec(&self.state) {
            Ok(data) => data,
            Err(error) => {
                log::error!(
                    "{}",
                    error.display_chain_with_msg("Failed to serialize cache target state")
                );
                return;
            }
        };
        if let Err(error) = self.file.replace(data.clone()).await {
            log::error!(
                "{}",
                error.display_chain_with_msg("Failed to write cache target state")
            );
            self.save_without_room().await;
            // There may not even be room for an empty file.
            self.file.replace_later(data, SAVE_INTERVAL);
        }
    }

    /// The last state must not stay, or Mullvad would be on or off against the user's will after
    /// the next start. An empty file is read as secured, and no file as unsecured.
    async fn save_without_room(&mut self) {
        let result = match self.state {
            TargetState::Secured => self.file.leave_empty().await,
            TargetState::Unsecured => self.file.delete().await,
        };
        if let Err(error) = result {
            log::error!(
                "{}",
                error.display_chain_with_msg("Failed to replace the last cached target state")
            );
        }
    }
}

impl Drop for PersistentTargetState {
    fn drop(&mut self) {
        if self.locked {
            return;
        }
        let _ = std::fs::remove_file(self.file.path()).map_err(|error| {
            if error.kind() != io::ErrorKind::NotFound {
                log::error!(
                    "{}",
                    error.display_chain_with_msg("Cannot delete target tunnel state cache")
                );
            }
        });
    }
}

impl Deref for PersistentTargetState {
    type Target = TargetState;

    fn deref(&self) -> &Self::Target {
        &self.state
    }
}

/// The result of calling `read_target_state`.
struct TargetStateInner {
    state: TargetState,
    /// In some circumstances, the target state cache should be updated on disk
    /// upon initialization a [`PersistentTargetState`]. This is signaled to the
    /// constructor of [`PersistentTargetState`] by setting this value to
    /// `true`.
    update_cache: bool,
}

impl Deref for TargetStateInner {
    type Target = TargetState;

    fn deref(&self) -> &Self::Target {
        &self.state
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::settings::{small_file::tests::TestDir, storage};

    static DUMMY_CACHE_DIR: &str = "target-state-test";

    #[tokio::test]
    async fn the_state_is_there_after_a_restart_also_without_room() {
        let dir = TestDir::new();
        let next = async || *PersistentTargetState::new(&dir.0, &dir.0).await;
        for blocked in [false, true] {
            // Whatever was there last must not come back.
            for state in [
                TargetState::Secured,
                TargetState::Unsecured,
                TargetState::Secured,
                TargetState::Unsecured,
            ] {
                let mut target = PersistentTargetState::new(&dir.0, &dir.0).await;
                let path = target.file.path().to_owned();
                if blocked {
                    storage::block_writes(&path);
                }
                target.set(state).await;
                // As after a kill.
                target.lock();
                drop(target);
                if blocked {
                    storage::unblock_writes(&path);
                }
                assert_eq!(next().await, state, "blocked: {blocked}");
                std::fs::write(&path, serde_json::to_string(&state).unwrap()).unwrap();
            }
        }
    }

    /// If no target state cache exist, the default target state is used. This
    /// is the most basic check.
    #[tokio::test]
    async fn test_target_state_initialization_empty() {
        let target_state =
            PersistentTargetState::read_target_state(Path::new(DUMMY_CACHE_DIR), |_| async {
                // A completely blank slate. No target state cache file has been created yet.
                Err(io::ErrorKind::NotFound.into())
            })
            .await;
        assert_eq!(*target_state, DEFAULT_TARGET_STATE);
    }

    /// If a target state cache exist with some target state, the state can be
    /// read-back successfully.
    #[tokio::test]
    async fn test_target_state_initialization_existing() {
        for cached_state in [TargetState::Secured, TargetState::Unsecured] {
            let target_state =
                PersistentTargetState::read_target_state(Path::new(DUMMY_CACHE_DIR), |_| async {
                    Ok(serde_json::to_string(&cached_state).unwrap())
                })
                .await;
            assert_eq!(*target_state, cached_state);
        }
    }

    /// The state can not be read-back successfully if the state file has become
    /// corrupt. In such cases, initializing a [`PersistentTargetState`] should
    /// yield a "better safe than sorry"-target state of `Secured`.
    #[tokio::test]
    async fn test_target_corrupt_state_cache() {
        let target_state =
            PersistentTargetState::read_target_state(Path::new(DUMMY_CACHE_DIR), |_| async {
                // Intentionally corrupt the target state cache.
                Ok("Not a valid target state".to_string())
            })
            .await;
        // Reading back a corrupt target state cache should yield `TargetState::Secured`.
        assert_eq!(*target_state, TargetState::Secured);
    }
}
