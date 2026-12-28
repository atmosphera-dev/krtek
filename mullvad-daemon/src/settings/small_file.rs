//! Small files that are not the settings, but must be saved on a full disk, too: the login, the
//! last account number, and whether Mullvad is on.
//!
//! They use the reserve of the settings. There is no copy of them, so they can be lost if they are
//! damaged, but nothing that was deleted stays anywhere.

use super::{
    SETTINGS_FILE,
    storage::{self, COMPLETE_INTERVAL, Completing},
};
use mullvad_fs::full_disk::{self, Access};
use std::{
    io,
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::task::JoinHandle;

pub(crate) struct SmallFile {
    path: PathBuf,
    settings_path: PathBuf,
    access: Access,
    completing: Option<Completing>,
    /// Content that could not be saved yet.
    later: Option<Later>,
    /// Keeps other programs from reading a private file while Krtek runs.
    #[cfg(windows)]
    exclusive: Option<std::fs::File>,
}

impl SmallFile {
    pub(crate) fn new(path: PathBuf, settings_dir: &Path, access: Access) -> Self {
        Self {
            path,
            settings_path: settings_dir.join(SETTINGS_FILE),
            access,
            completing: None,
            later: None,
            #[cfg(windows)]
            exclusive: None,
        }
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// The content, or `None` if there is no file. A file that can't be read is tried again.
    pub(crate) async fn read(&mut self) -> io::Result<Option<Vec<u8>>> {
        self.release();
        storage::remove_unfinished(&self.path);
        let path = &self.path;
        let result = storage::read_patiently(async || tokio::fs::read(path).await, path).await;
        self.hold();
        match result {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Whatever happens, there is the old content or the complete new one.
    pub(crate) async fn replace(&mut self, bytes: Vec<u8>) -> io::Result<()> {
        self.later = None;
        self.release();
        let target = self.path.clone();
        let result =
            storage::save_small_file(&self.settings_path, target, bytes, self.access).await;
        self.hold();
        // The settings may have given up their copy or the reserve.
        if !matches!(result, Ok(true)) {
            let settings_path = self.settings_path.clone();
            self.completing = Some(Completing::start(settings_path, COMPLETE_INTERVAL));
        }
        result.map(drop)
    }

    /// Try to replace the content until it works, or until there is something newer.
    pub(crate) fn replace_later(&mut self, bytes: Vec<u8>, interval: Duration) {
        let mut file = Self {
            path: self.path.clone(),
            settings_path: self.settings_path.clone(),
            access: self.access,
            completing: None,
            later: None,
            #[cfg(windows)]
            exclusive: None,
        };
        self.later = Some(Later(tokio::spawn(async move {
            loop {
                tokio::time::sleep(interval).await;
                if file.replace(bytes.clone()).await.is_ok() {
                    break;
                }
            }
        })));
    }

    /// Delete the file. This needs no room.
    pub(crate) async fn delete(&mut self) -> io::Result<()> {
        self.later = None;
        self.release();
        let path = self.path.clone();
        blocking(move || full_disk::remove(&path).map(drop)).await
    }

    /// Delete the file, or at least what is in it. This needs no room.
    pub(crate) async fn erase(&mut self) -> io::Result<()> {
        self.later = None;
        self.release();
        let path = self.path.clone();
        blocking(move || {
            let unfinished = full_disk::temporary_path(&path);
            let result = storage::remove_or_empty(&unfinished);
            storage::remove_or_empty(&path)?;
            // Whoever wants it to be gone has to know if there still is one.
            if unfinished.is_file() {
                result?;
            }
            Ok(())
        })
        .await
    }

    /// Have an empty file. This needs no room if there is a file.
    pub(crate) async fn leave_empty(&mut self) -> io::Result<()> {
        self.later = None;
        self.release();
        let path = self.path.clone();
        blocking(move || std::fs::File::create(path)?.sync_all()).await
    }

    #[cfg(windows)]
    fn hold(&mut self) {
        use std::os::windows::fs::OpenOptionsExt;
        if self.access == Access::Private {
            let mut options = std::fs::OpenOptions::new();
            self.exclusive = options.read(true).share_mode(0).open(&self.path).ok();
        }
    }

    #[cfg(windows)]
    fn release(&mut self) {
        self.exclusive = None;
    }

    #[cfg(not(windows))]
    fn hold(&mut self) {}

    #[cfg(not(windows))]
    fn release(&mut self) {}
}

struct Later(JoinHandle<()>);

impl Drop for Later {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// After every save that has already begun, also if nobody waits for it any more.
async fn blocking(operation: impl FnOnce() -> io::Result<()> + Send + 'static) -> io::Result<()> {
    let files = storage::lock().await;
    let operation = move || {
        let _files = files;
        operation()
    };
    tokio::task::spawn_blocking(operation)
        .await
        .map_err(io::Error::other)
        .flatten()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    #[cfg(unix)]
    use crate::settings::SettingsPersister;
    use std::{
        fs,
        sync::{Arc, Mutex},
    };

    pub(crate) struct TestDir(pub(crate) PathBuf);

    impl TestDir {
        pub(crate) fn new() -> Self {
            Self::inside(&std::env::temp_dir())
        }

        fn inside(root: &Path) -> Self {
            let path = root.join(format!("small-file-{}", uuid::Uuid::new_v4()));
            fs::create_dir(&path).unwrap();
            Self(path)
        }

        /// Whether any file has `text`.
        pub(crate) fn has(&self, text: &str) -> bool {
            fs::read_dir(&self.0).unwrap().any(|entry| {
                let bytes = fs::read(entry.unwrap().path()).unwrap_or_default();
                String::from_utf8_lossy(&bytes).contains(text)
            })
        }

        fn file(&self, name: &str) -> SmallFile {
            SmallFile::new(self.0.join(name), &self.0, Access::Private)
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[tokio::test]
    async fn a_file_is_replaced_read_and_erased() {
        let dir = TestDir::new();
        let mut file = dir.file("file");
        assert_eq!(file.read().await.unwrap(), None);
        for content in [b"one", b"two"] {
            file.replace(content.to_vec()).await.unwrap();
            assert_eq!(file.read().await.unwrap().unwrap(), content);
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(file.path()).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        file.leave_empty().await.unwrap();
        assert_eq!(file.read().await.unwrap().unwrap(), b"");
        file.erase().await.unwrap();
        assert_eq!(file.read().await.unwrap(), None);
        file.erase().await.unwrap();
    }

    #[tokio::test]
    async fn a_failed_change_leaves_the_old_content_and_looks_for_room() {
        let dir = TestDir::new();
        let mut file = dir.file("file");
        file.replace(b"old".to_vec()).await.unwrap();
        assert!(file.completing.is_none());
        storage::block_writes(file.path());
        assert!(file.replace(b"new".to_vec()).await.is_err());
        assert!(file.completing.is_some());
        file.release();
        assert_eq!(fs::read(file.path()).unwrap(), b"old");
    }

    #[tokio::test]
    async fn a_change_is_tried_until_it_is_saved_or_there_is_a_newer_one() {
        let dir = TestDir::new();
        let interval = Duration::from_millis(5);
        let mut file = dir.file("file");
        storage::block_writes(file.path());
        file.replace_later(b"old".to_vec(), interval);
        tokio::time::sleep(10 * interval).await;
        assert!(!file.path().exists());
        storage::unblock_writes(file.path());
        let saved = async {
            while !file.path().exists() {
                tokio::time::sleep(interval).await;
            }
        };
        let limit = Duration::from_secs(30);
        tokio::time::timeout(limit, saved).await.unwrap();
        assert_eq!(fs::read(file.path()).unwrap(), b"old");

        // Long enough for the newer one to be first.
        let interval = Duration::from_millis(500);
        file.replace_later(b"old".to_vec(), interval);
        file.replace(b"new".to_vec()).await.unwrap();
        tokio::time::sleep(3 * interval).await;
        file.release();
        assert_eq!(fs::read(file.path()).unwrap(), b"new");
    }

    #[tokio::test]
    async fn nothing_is_left_of_an_interrupted_change() {
        let dir = TestDir::new();
        let mut file = dir.file("file");
        let unfinished = mullvad_fs::full_disk::temporary_path(file.path());
        fs::write(&unfinished, "secret").unwrap();
        file.read().await.unwrap();
        assert!(!dir.has("secret"));
        fs::write(&unfinished, "secret").unwrap();
        file.erase().await.unwrap();
        assert!(!dir.has("secret"));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_deletion_waits_for_a_change_that_has_begun() {
        let dir = TestDir::new();
        let mut file = dir.file("file");
        let settings_path = dir.0.join(SETTINGS_FILE);
        let path = file.path().to_owned();
        let (started, has_started) = tokio::sync::oneshot::channel();
        let change = storage::after_making_room(&settings_path, || {
            started.send(()).unwrap();
            std::thread::sleep(Duration::from_millis(100));
            fs::write(&path, "late").unwrap();
        });
        // On another thread, since the change blocks this one.
        let deletion = tokio::spawn(async move {
            has_started.await.unwrap();
            file.delete().await.unwrap();
        });
        change.await;
        deletion.await.unwrap();
        assert!(!path.exists());
    }

    /// Both would use the same reserve.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_change_waits_until_the_one_before_has_used_its_room() {
        let dir = TestDir::new();
        let settings_path = dir.0.join(SETTINGS_FILE);
        let order = Arc::new(Mutex::new(vec![]));
        let (started, has_started) = tokio::sync::oneshot::channel();
        let first = storage::after_making_room(&settings_path, || {
            started.send(()).unwrap();
            std::thread::sleep(Duration::from_millis(100));
            order.lock().unwrap().push("first");
        });
        // On another thread, since the first one blocks this one.
        let mut file = dir.file("file");
        let second_order = order.clone();
        let second = tokio::spawn(async move {
            has_started.await.unwrap();
            file.replace(vec![1]).await.unwrap();
            second_order.lock().unwrap().push("second");
        });
        first.await;
        second.await.unwrap();
        assert_eq!(*order.lock().unwrap(), ["first", "second"]);
    }

    /// Needs a small file system of its own, which it fills: `KRTEK_FULL_DISK` is a directory
    /// there.
    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "needs a small file system"]
    async fn everything_is_saved_at_once_on_a_full_disk() {
        let disk = PathBuf::from(std::env::var_os("KRTEK_FULL_DISK").unwrap());
        let everything = TestDir::inside(&disk);
        let dir = TestDir::inside(&everything.0);
        let mut settings = SettingsPersister::load(&dir.0).await;
        let settings_path = dir.0.join(SETTINGS_FILE);
        let mut files = ["login", "number", "state"].map(|name| dir.file(name));
        for round in 0..40 {
            storage::tests::fill_disk(&everything.0, round);
            let size = if round % 2 == 0 { 9000 } else { 10 };
            let content = vec![b'a' + (round % 20) as u8; size];
            let [login, number, state] = &mut files;
            let change = |settings: &mut mullvad_types::settings::Settings| {
                settings.allow_lan = !settings.allow_lan;
            };
            let (settings_saved, login_saved, number_saved, state_saved) = tokio::join!(
                settings.update(change),
                login.replace(content.clone()),
                number.replace(content.clone()),
                state.replace(content.clone()),
            );
            assert!(settings_saved.unwrap(), "round {round}");
            for saved in [login_saved, number_saved, state_saved] {
                saved.unwrap_or_else(|error| panic!("round {round}: {error}"));
            }
            for file in &mut files {
                assert_eq!(file.read().await.unwrap().unwrap(), content);
            }

            // A vault that doesn't tell why it failed, as on Android.
            let keys = dir.0.join("keys").join(round.to_string());
            storage::tests::fill_disk(&everything.0, 1000 + round);
            let staged = storage::after_making_room(&settings_path, || {
                fs::create_dir_all(keys.parent().unwrap()).ok()?;
                fs::write(&keys, [1; 100]).ok()?;
                fs::File::open(&keys).ok()?.sync_all().ok()
            });
            assert!(staged.await.is_some(), "round {round}");
            fs::remove_file(keys).unwrap();
        }
        let read = SettingsPersister::read_only(&dir.0).await;
        assert_eq!(read, settings.to_settings());
    }

    /// As above. On btrfs and f2fs the other program can win, so nobody can promise this there.
    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "needs a small file system"]
    async fn a_change_is_saved_while_another_program_takes_all_room() {
        use std::sync::atomic::{AtomicBool, Ordering};

        let disk = PathBuf::from(std::env::var_os("KRTEK_FULL_DISK").unwrap());
        let everything = TestDir::inside(&disk);
        let dir = TestDir::inside(&everything.0);
        let mut settings = SettingsPersister::load(&dir.0).await;
        let mut login = dir.file("login");
        login.replace(vec![b'a'; 500]).await.unwrap();
        storage::tests::fill_disk(&everything.0, 0);
        let stop = Arc::new(AtomicBool::new(false));
        let other = {
            let (stop, root) = (stop.clone(), everything.0.clone());
            std::thread::spawn(move || {
                let mut round = 1;
                while !stop.load(Ordering::Relaxed) {
                    storage::tests::fill_disk(&root, round);
                    round += 1;
                }
            })
        };
        let mut saved = 0;
        for round in 0..12 {
            let change = |settings: &mut mullvad_types::settings::Settings| {
                settings.allow_lan = !settings.allow_lan;
            };
            saved += usize::from(settings.update(change).await.is_ok());
            saved += usize::from(login.replace(vec![round; 500]).await.is_ok());
        }
        stop.store(true, Ordering::Relaxed);
        other.join().unwrap();
        assert_eq!(saved, 24);
    }
}
