//! Notices when a DNS manager has set other servers. None of them tells it in a way that they all
//! have, but each one writes a file.

use inotify::{Inotify, WatchDescriptor, WatchMask};
use std::{
    collections::HashMap,
    ffi::{OsStr, OsString},
    future::pending,
    io::{self, ErrorKind},
    path::Path,
};
use tokio::io::{Interest, unix::AsyncFd};

const RESOLV_CONF: &str = "resolv.conf";
/// Where they are, and whether only those with [`RESOLV_CONF`] in their name count.
const FOLDERS: [(&str, bool); 6] = [
    ("/etc", true),
    ("/run/systemd/resolve", true),
    ("/run/NetworkManager", true),
    ("/run/resolvconf/interface", false),
    ("/run/resolvconf/interfaces", false),
    ("/run/resolvconf/keys", false),
];

pub struct DnsFiles {
    inotify: AsyncFd<Inotify>,
    /// Whether only some names count there.
    folders: HashMap<WatchDescriptor, bool>,
    /// The name of the file that `/etc/resolv.conf` is a link to.
    target: Option<OsString>,
}

impl DnsFiles {
    pub fn new() -> io::Result<Self> {
        let inotify = AsyncFd::with_interest(Inotify::init()?, Interest::READABLE)?;
        let mut files = DnsFiles {
            inotify,
            folders: HashMap::new(),
            target: None,
        };
        files.follow();
        Ok(files)
    }

    /// Folders come with the program that uses them. Following one again changes nothing.
    pub fn follow(&mut self) {
        let written =
            WatchMask::CLOSE_WRITE | WatchMask::MOVED_TO | WatchMask::CREATE | WatchMask::DELETE;
        let mut watches = self.inotify.get_ref().watches();
        for (folder, is_named) in FOLDERS {
            if let Ok(watch) = watches.add(folder, written) {
                self.folders.insert(watch, is_named);
            }
        }
        // It can be anywhere.
        let target = Path::new("/etc").join(RESOLV_CONF).canonicalize().ok();
        if let Some(folder) = target.as_deref().and_then(Path::parent)
            && let Ok(watch) = watches.add(folder, written)
        {
            self.folders.entry(watch).or_insert(true);
        }
        self.target = target.and_then(|target| Some(target.file_name()?.to_owned()));
    }

    /// Ends when one of the files was written. Can be dropped and called again.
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
            let counts = |watch: &WatchDescriptor, name: Option<&OsStr>| {
                // Without a folder, some events were lost.
                let folder = self.folders.get(watch);
                let is_meant =
                    |name: &OsStr| is_resolv_conf(name) || self.target.as_deref() == Some(name);
                folder.is_none_or(|is_named| !is_named || name.is_some_and(is_meant))
            };
            // All of them, or the rest would be lost.
            if events.filter(|event| counts(&event.wd, event.name)).count() > 0 {
                return;
            }
        }
    }
}

/// Also those with something before or after it.
fn is_resolv_conf(name: &OsStr) -> bool {
    name.to_string_lossy().contains(RESOLV_CONF)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_files_of_dns_managers_count() {
        for name in ["resolv.conf", "stub-resolv.conf", "resolv.conf.1A2B"] {
            assert!(is_resolv_conf(name.as_ref()), "{name}");
        }
        for name in ["passwd", "resolved.conf", "hosts"] {
            assert!(!is_resolv_conf(name.as_ref()), "{name}");
        }
    }
}
