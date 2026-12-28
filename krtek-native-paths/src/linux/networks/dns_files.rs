//! Notices when a DNS manager has set other servers. None of them tells it in a way that they all
//! have, but each one writes a file.

use inotify::{EventMask, Inotify, WatchDescriptor, WatchMask};
use std::{
    collections::HashMap,
    ffi::{OsStr, OsString},
    future::pending,
    io::{self, ErrorKind},
    path::{Path, PathBuf},
};
use tokio::io::{Interest, unix::AsyncFd};

const RESOLV_CONF: &str = "resolv.conf";
/// What the user says to systemd-resolved, which it can load at any moment.
const RESOLVED_CONF: &str = "resolved.conf";
/// Where they are, and whether only those with one of these two in their name count.
const FOLDERS: [(&str, bool); 16] = [
    ("/etc", true),
    ("/run/systemd/resolve", true),
    // What was set for a link. A name that is only for routing is in no other file.
    ("/run/systemd/resolve/netif", false),
    ("/run/systemd/netif/links", false),
    ("/run/NetworkManager", true),
    ("/run/resolvconf/interface", false),
    ("/run/resolvconf/interfaces", false),
    ("/run/resolvconf/keys", false),
    ("/etc/systemd", true),
    ("/etc/systemd/resolved.conf.d", false),
    ("/run/systemd", true),
    ("/run/systemd/resolved.conf.d", false),
    ("/usr/local/lib/systemd", true),
    ("/usr/local/lib/systemd/resolved.conf.d", false),
    ("/usr/lib/systemd", true),
    ("/usr/lib/systemd/resolved.conf.d", false),
];

pub struct DnsFiles {
    inotify: AsyncFd<Inotify>,
    /// Those to follow, also while they are not there.
    wanted: Vec<(PathBuf, bool)>,
    folders: HashMap<WatchDescriptor, Folder>,
}

/// What counts in one folder.
#[derive(Debug, Default)]
struct Folder {
    every_file: bool,
    resolv_conf: bool,
    /// Other names: the file that `/etc/resolv.conf` is a link to, and folders that are still to
    /// come.
    names: Vec<OsString>,
}

impl Folder {
    fn counts(&self, name: &OsStr) -> bool {
        self.every_file
            || (self.resolv_conf && is_resolv_conf(name))
            || self.names.iter().any(|one| one == name)
    }
}

impl DnsFiles {
    pub fn new() -> io::Result<Self> {
        let folders = FOLDERS.map(|(folder, is_named)| (PathBuf::from(folder), is_named));
        Self::following(folders.into())
    }

    fn following(wanted: Vec<(PathBuf, bool)>) -> io::Result<Self> {
        let inotify = AsyncFd::with_interest(Inotify::init()?, Interest::READABLE)?;
        let mut files = DnsFiles {
            inotify,
            wanted,
            folders: HashMap::new(),
        };
        files.follow();
        Ok(files)
    }

    /// Has to be called again after every change. Following a folder again changes nothing.
    pub fn follow(&mut self) {
        self.folders.clear();
        for (folder, is_named) in self.wanted.clone() {
            if let Some(found) = self.watch_or_await(&folder) {
                found.resolv_conf |= is_named;
                found.every_file |= !is_named;
            }
        }
        // It can be anywhere.
        let target = Path::new("/etc").join(RESOLV_CONF).canonicalize().ok();
        if let Some(target) = &target
            && let (Some(folder), Some(name)) = (target.parent(), target.file_name())
            && let Some(found) = self.watch(folder)
        {
            found.names.push(name.to_owned());
        }
    }

    /// Folders come with the program that uses them. Until then the last one on the way there is
    /// watched for the next.
    fn watch_or_await(&mut self, folder: &Path) -> Option<&mut Folder> {
        while !folder.is_dir() {
            let missing = folder.ancestors().take_while(|one| !one.is_dir());
            let Some(next) = missing.last() else {
                // It has come just now.
                continue;
            };
            let parent = self.watch(next.parent()?)?;
            parent.names.push(next.file_name()?.to_owned());
            // It may have come before it was watched for.
            if !next.is_dir() {
                return None;
            }
        }
        self.watch(folder)
    }

    fn watch(&mut self, folder: &Path) -> Option<&mut Folder> {
        let written =
            WatchMask::CLOSE_WRITE | WatchMask::MOVED_TO | WatchMask::CREATE | WatchMask::DELETE;
        let watch = self.inotify.get_ref().watches().add(folder, written).ok()?;
        Some(self.folders.entry(watch).or_default())
    }

    /// Ends when one of the files was written, or a folder has come or gone. Can be dropped and
    /// called again.
    pub async fn changed(&mut self) {
        let mut buffer = [0; 4096];
        loop {
            let Ok(mut ready) = self.inotify.readable_mut().await else {
                return pending().await;
            };
            let events = match ready.get_inner_mut().read_events(&mut buffer) {
                Ok(events) => events,
                Err(error) if error.kind() == ErrorKind::WouldBlock => {
                    ready.clear_ready();
                    continue;
                }
                // Whatever is missing is found with the next look.
                Err(_) => return pending().await,
            };
            let counts = |mask: EventMask, watch: &WatchDescriptor, name: Option<&OsStr>| {
                // Some events were lost.
                if mask.contains(EventMask::Q_OVERFLOW) {
                    return true;
                }
                let Some(folder) = self.folders.get(watch) else {
                    return false;
                };
                // The folder itself is gone.
                mask.contains(EventMask::IGNORED) || name.is_some_and(|name| folder.counts(name))
            };
            // All of them, or the rest would be lost.
            let changes = events.filter(|event| counts(event.mask, &event.wd, event.name));
            if changes.count() > 0 {
                return;
            }
        }
    }
}

/// Also those with something before or after it.
fn is_resolv_conf(name: &OsStr) -> bool {
    let name = name.to_string_lossy();
    [RESOLV_CONF, RESOLVED_CONF]
        .iter()
        .any(|one| name.contains(one))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, time::Duration};
    use tokio::time::timeout;

    #[test]
    fn only_the_files_of_dns_managers_count() {
        for name in [
            "resolv.conf",
            "stub-resolv.conf",
            "resolv.conf.1A2B",
            "resolved.conf",
        ] {
            assert!(is_resolv_conf(name.as_ref()), "{name}");
        }
        for name in ["passwd", "journald.conf", "hosts"] {
            assert!(!is_resolv_conf(name.as_ref()), "{name}");
        }
    }

    /// Of this process alone, and gone at the end.
    struct Place(PathBuf);

    impl Place {
        fn new(name: &str) -> Self {
            let name = format!("krtek-{name}-{}", std::process::id());
            let place = std::env::temp_dir().join(name);
            let _ = fs::remove_dir_all(&place);
            fs::create_dir(&place).unwrap();
            Place(place)
        }
    }

    impl Drop for Place {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// Long enough for the kernel to tell what has happened already.
    async fn is_quiet(files: &mut DnsFiles) -> bool {
        let changed = timeout(Duration::from_millis(200), files.changed());
        changed.await.is_err()
    }

    async fn has_changed(files: &mut DnsFiles, what: &str) {
        let changed = timeout(Duration::from_secs(10), files.changed());
        changed
            .await
            .unwrap_or_else(|_| panic!("not noticed: {what}"));
        files.follow();
    }

    /// As when resolvconf or NetworkManager starts for the first time.
    #[tokio::test]
    async fn a_folder_that_comes_later_is_followed_from_then_on() {
        let place = Place::new("dns-files");
        let every = place.0.join("resolvconf/interface");
        let named = place.0.join("manager");
        let wanted = vec![(every.clone(), false), (named.clone(), true)];
        let mut files = DnsFiles::following(wanted).unwrap();

        fs::create_dir(place.0.join("resolvconf")).unwrap();
        has_changed(&mut files, "the first folder on the way").await;
        fs::create_dir(&every).unwrap();
        has_changed(&mut files, "the folder").await;
        fs::write(every.join("eth0.dhcp"), "nameserver 192.0.2.1").unwrap();
        has_changed(&mut files, "a file").await;

        fs::create_dir(&named).unwrap();
        has_changed(&mut files, "the other folder").await;
        fs::write(named.join("state"), "").unwrap();
        fs::write(place.0.join("something"), "").unwrap();
        assert!(is_quiet(&mut files).await);
        fs::write(named.join("resolv.conf"), "").unwrap();
        has_changed(&mut files, "resolv.conf").await;

        // The program was stopped, and starts again.
        fs::remove_dir_all(&named).unwrap();
        has_changed(&mut files, "the folder is gone").await;
        while !is_quiet(&mut files).await {
            files.follow();
        }
        fs::create_dir(&named).unwrap();
        has_changed(&mut files, "the folder is back").await;
    }
}
