//! Replace small files, also when the disk is full.
//!
//! A replacement needs room for a second copy before the old one can go. When there is none, files
//! that can be made again are given up for it, like a reserve that only holds room.

use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
};

/// Who can use a new file.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Access {
    /// As the system creates files for this process.
    Default,
    /// Only the user of this process. Windows takes the rights of the directory.
    Private,
}

/// Do something that needs room. When the disk is full, give up one of `spare` after the other
/// and do it again, in this order and only as far as needed.
///
/// The operation gets each of them before it is deleted. It may use the blocks of that file, which
/// nobody else can take in between. If it can't, it is called again without.
pub fn with_room<T>(
    spare: &[PathBuf],
    mut operation: impl FnMut(Option<&Path>) -> io::Result<T>,
) -> io::Result<T> {
    let mut result = operation(None);
    for path in spare {
        match &result {
            Err(error) if is_full(error) => (),
            _ => break,
        }
        if !path.try_exists().unwrap_or(true) {
            continue;
        }
        log::info!("The disk is full. Using the room of {}", path.display());
        let without_room = |result: &io::Result<T>| matches!(result, Err(e) if is_full(e));
        result = operation(Some(path));
        if without_room(&result) {
            remove(path)?;
            result = operation(None);
        }
        if without_room(&result) {
            // Some file systems only have the room once the deletion is on the disk.
            sync_file_system(path)?;
            result = operation(None);
        }
    }
    result
}

/// Put `bytes` in the place of the file at `path`. Whatever happens, there is the old file or the
/// complete new one.
///
/// The old file is kept as `keep_old`, if given. If that is not possible, nothing is replaced.
///
/// `prepared` is a file that already has the blocks for the new content. It is used up.
pub fn replace_file(
    path: &Path,
    bytes: &[u8],
    access: Access,
    keep_old: Option<&Path>,
    prepared: Option<&Path>,
) -> io::Result<()> {
    let temporary = temporary_path(path);
    let written = match prepared {
        Some(prepared) => write_over(prepared, &temporary, bytes, access, path),
        None => write_new(&temporary, bytes, access),
    };
    let result = written.and_then(|()| {
        if let Some(old) = keep_old {
            ignore_missing(keep(path, old))?;
        }
        fs::rename(&temporary, path)
    });
    if result.is_err() {
        let _ = remove(&temporary);
    }
    result?;
    sync_directory(path);
    Ok(())
}

/// Give the file at `path` the name `kept` as well, so that it is never missing. Not every file
/// system can do that, and Android forbids it. The file only has the new name then.
fn keep(path: &Path, kept: &Path) -> io::Result<()> {
    let link = temporary_path(kept);
    if path.is_file() {
        ignore_missing(fs::remove_file(&link))?;
        if fs::hard_link(path, &link).is_ok() {
            return fs::rename(&link, kept).inspect_err(|_| {
                let _ = fs::remove_file(&link);
            });
        }
    }
    fs::rename(path, kept)
}

/// Where [`replace_file`] writes first. A killed process can leave this file behind.
pub fn temporary_path(path: &Path) -> PathBuf {
    with_suffix(path, "new")
}

/// `settings.json` and `copy` give `settings.json.copy`, in the same directory.
pub fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".");
    name.push(suffix);
    name.into()
}

/// Delete a file. Tells whether there was one.
pub fn remove(path: &Path) -> io::Result<bool> {
    match fs::remove_file(path) {
        Ok(()) => {
            sync_directory(path);
            Ok(true)
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

/// Make the reserve at least `size` bytes large, or as large as there is room for. Tells whether it
/// is complete.
pub fn fill_reserve(path: &Path, size: u64) -> io::Result<bool> {
    let mut options = OpenOptions::new();
    options.create(true).append(true);
    private(&mut options);
    let mut file = options.open(path)?;
    let old_size = file.metadata()?.len();
    let mut noise = Noise(old_size | 1);
    let mut result = Ok(());
    for _ in 0..size.saturating_sub(old_size).div_ceil(BLOCK as u64) {
        result = file.write_all(&noise.block());
        if result.is_err() {
            break;
        }
    }
    if let Err(error) = file.sync_all() {
        file.set_len(old_size)?;
        result = Err(error);
    }
    match result {
        Ok(()) => Ok(true),
        Err(error) if is_full(&error) => Ok(false),
        Err(error) => Err(error),
    }
}

/// Whether there was no room, or no more for this user.
pub fn is_full(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded
    )
}

const BLOCK: usize = 64 * 1024;

/// Bytes that a compressing file system can't make smaller. Zeros would hold no room there.
struct Noise(u64);

impl Noise {
    fn block(&mut self) -> Vec<u8> {
        let mut block = Vec::with_capacity(BLOCK);
        while block.len() < BLOCK {
            // xorshift64
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            block.extend_from_slice(&self.0.to_le_bytes());
        }
        block
    }
}

fn write_new(path: &Path, bytes: &[u8], access: Access) -> io::Result<()> {
    // One that was left behind can have other rights.
    ignore_missing(fs::remove_file(path))?;
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    if access == Access::Private {
        private(&mut options);
    }
    let mut file = options.open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

/// Put new content into the blocks that `prepared` already has. File systems that write to a new
/// place every time have no room for that.
fn write_over(
    prepared: &Path,
    path: &Path,
    bytes: &[u8],
    access: Access,
    replaced: &Path,
) -> io::Result<()> {
    let full = || io::Error::from(io::ErrorKind::StorageFull);
    let rights = match access {
        Access::Private => None,
        // Only a new file would show what they are.
        Access::Default => Some(fs::metadata(replaced).map_err(|_| full())?.permissions()),
    };
    if fs::metadata(prepared)?.len() < bytes.len() as u64 {
        return Err(full());
    }
    fs::rename(prepared, path)?;
    let mut file = OpenOptions::new().write(true).open(path)?;
    file.write_all(bytes)?;
    // The rest is only free for others once the content is safe.
    file.sync_all()?;
    file.set_len(bytes.len() as u64)?;
    if let Some(rights) = rights {
        file.set_permissions(rights)?;
    }
    file.sync_all()
}

#[cfg(unix)]
fn private(options: &mut OpenOptions) {
    use std::os::unix::fs::OpenOptionsExt;
    options.mode(0o600);
}

#[cfg(not(unix))]
fn private(_: &mut OpenOptions) {}

fn ignore_missing(result: io::Result<()>) -> io::Result<()> {
    match result {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

fn directory(path: &Path) -> &Path {
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    }
}

/// Make the names in the directory of `path` durable. The change is already made when this fails,
/// so that is no error. Windows can't open directories like this.
fn sync_directory(path: &Path) {
    if cfg!(windows) {
        return;
    }
    if let Err(error) = File::open(directory(path)).and_then(|directory| directory.sync_all()) {
        log::warn!(
            "Could not sync the directory of {}: {error}",
            path.display()
        );
    }
}

/// Bring everything on the file system of `path` to the disk.
#[cfg(any(target_os = "linux", target_os = "android"))]
fn sync_file_system(path: &Path) -> io::Result<()> {
    use std::os::fd::AsRawFd;
    let directory = File::open(directory(path))?;
    // SAFETY: The descriptor is open for the duration of the call.
    match unsafe { libc::syncfs(directory.as_raw_fd()) } {
        0 => Ok(()),
        _ => Err(io::Error::last_os_error()),
    }
}

#[cfg(not(any(target_os = "linux", target_os = "android")))]
fn sync_file_system(path: &Path) -> io::Result<()> {
    sync_directory(path);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestDir(PathBuf);

    impl TestDir {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!("full-disk-{}", uuid::Uuid::new_v4()));
            fs::create_dir(&path).unwrap();
            Self(path)
        }

        fn file(&self, name: &str, content: &str) -> PathBuf {
            let path = self.0.join(name);
            fs::write(&path, content).unwrap();
            path
        }

        fn names(&self) -> Vec<String> {
            let entries = fs::read_dir(&self.0).unwrap();
            let name = |entry: io::Result<fs::DirEntry>| entry.unwrap().file_name();
            let mut names: Vec<_> = entries
                .map(|entry| name(entry).into_string().unwrap())
                .collect();
            names.sort();
            names
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn full<T>() -> io::Result<T> {
        Err(io::ErrorKind::StorageFull.into())
    }

    #[test]
    fn room_is_given_up_in_order_and_only_as_far_as_needed() {
        for needed in 0..=2 {
            let dir = TestDir::new();
            let spare = ["a", "b", "c"].map(|name| dir.file(name, "spare"));
            let done = with_room(&spare, |_| match dir.names().len() {
                left if left > 3 - needed => full(),
                _ => Ok("done"),
            });
            assert_eq!(done.unwrap(), "done");
            assert_eq!(dir.names(), ["a", "b", "c"][needed..]);
        }
    }

    #[test]
    fn a_disk_that_stays_full_is_an_error_and_a_missing_spare_file_is_none() {
        let dir = TestDir::new();
        let spare = [dir.0.join("missing"), dir.file("spare", "spare")];
        let error = with_room(&spare, |_| full::<()>()).unwrap_err();
        assert!(is_full(&error));
        assert!(dir.names().is_empty());
    }

    #[test]
    fn other_errors_give_nothing_up() {
        let dir = TestDir::new();
        let spare = [dir.file("spare", "spare")];
        let refused = |_: Option<&Path>| Err::<(), _>(io::ErrorKind::PermissionDenied.into());
        let error = with_room(&spare, refused).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(dir.names(), ["spare"]);
    }

    #[test]
    fn a_file_is_replaced_and_the_old_one_kept_if_wanted() {
        let dir = TestDir::new();
        let path = dir.file("file", "one");
        // Left behind by a killed process.
        fs::write(temporary_path(&path), "half").unwrap();
        replace_file(&path, b"two", Access::Default, None, None).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"two");
        assert_eq!(dir.names(), ["file"]);

        let old = dir.0.join("old");
        replace_file(&path, b"three", Access::Private, Some(&old), None).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"three");
        assert_eq!(fs::read(&old).unwrap(), b"two");
        assert_eq!(dir.names(), ["file", "old"]);
    }

    #[test]
    fn nothing_is_replaced_if_the_old_file_cannot_be_kept() {
        let dir = TestDir::new();
        let path = dir.file("file", "one");
        // A directory with something in it is in the way.
        let old = dir.0.join("old");
        fs::create_dir_all(old.join("full")).unwrap();
        assert!(replace_file(&path, b"two", Access::Default, Some(&old), None).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"one");
        assert_eq!(dir.names(), ["file", "old"]);
    }

    #[test]
    fn a_kept_file_is_not_missing_in_between() {
        let dir = TestDir::new();
        let path = dir.file("file", "one");
        let old = dir.file("old", "zero");
        keep(&path, &old).unwrap();
        for name in [&path, &old] {
            assert_eq!(fs::read(name).unwrap(), b"one");
        }
        // What can't have two names is moved.
        let directory = dir.0.join("directory");
        fs::create_dir(&directory).unwrap();
        keep(&directory, &dir.0.join("moved")).unwrap();
        assert_eq!(dir.names(), ["file", "moved", "old"]);
    }

    #[cfg(unix)]
    #[test]
    fn a_private_file_is_only_for_its_owner() {
        use std::os::unix::fs::PermissionsExt;
        let dir = TestDir::new();
        let path = dir.file("file", "one");
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        replace_file(&path, b"two", Access::Private, None, None).unwrap();
        assert_eq!(mode(&path), 0o600);
        let reserve = dir.0.join("reserve");
        fill_reserve(&reserve, 1).unwrap();
        assert_eq!(mode(&reserve), 0o600);
    }

    #[test]
    fn the_reserve_grows_to_its_size_and_not_further() {
        let dir = TestDir::new();
        let path = dir.0.join("reserve");
        fs::write(&path, vec![1; 5000]).unwrap();
        for _ in 0..2 {
            assert!(fill_reserve(&path, 200_000).unwrap());
            let size = fs::metadata(&path).unwrap().len();
            assert!((200_000..200_000 + BLOCK as u64).contains(&size));
        }
        let first = Noise(1).block();
        assert_ne!(first[..BLOCK / 2], first[BLOCK / 2..]);
    }

    #[test]
    fn a_change_can_use_the_blocks_of_a_spare_file() {
        let dir = TestDir::new();
        let path = dir.file("file", "one");
        let spare = ["a", "b"].map(|name| dir.file(name, "much longer"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
            fs::set_permissions(&spare[0], fs::Permissions::from_mode(0o600)).unwrap();
        }
        let rights = |path: &Path| fs::metadata(path).unwrap().permissions();
        let before = rights(&path);
        // Nothing can be created, as on a full disk.
        with_room(&spare, |prepared| match prepared {
            Some(_) => replace_file(&path, b"two", Access::Default, None, prepared),
            None => full(),
        })
        .unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"two");
        assert_eq!(rights(&path), before);
        assert_eq!(dir.names(), ["b", "file"]);
    }

    #[test]
    fn a_spare_file_that_is_too_small_is_deleted_for_its_room() {
        let dir = TestDir::new();
        let path = dir.file("file", "one");
        let spare = [dir.file("spare", "x")];
        let error = replace_file(&path, b"two", Access::Private, None, Some(&spare[0]));
        assert!(is_full(&error.unwrap_err()));
        assert_eq!(dir.names(), ["file", "spare"]);
        with_room(&spare, |prepared| match prepared {
            None if spare[0].exists() => full(),
            _ => replace_file(&path, b"two", Access::Private, None, prepared),
        })
        .unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"two");
        assert_eq!(dir.names(), ["file"]);
    }

    #[cfg(unix)]
    #[test]
    fn a_new_file_does_not_get_the_rights_of_a_spare_one() {
        let dir = TestDir::new();
        let path = dir.0.join("file");
        let spare = dir.file("spare", "much longer");
        let error = replace_file(&path, b"one", Access::Default, None, Some(&spare));
        assert!(is_full(&error.unwrap_err()));
        assert_eq!(dir.names(), ["spare"]);
    }

    #[test]
    fn deleting_tells_whether_there_was_a_file() {
        let dir = TestDir::new();
        let path = dir.file("file", "one");
        assert!(remove(&path).unwrap());
        assert!(!remove(&path).unwrap());
    }
}
