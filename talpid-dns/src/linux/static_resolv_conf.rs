use futures::StreamExt;
use inotify::{EventMask, Inotify, WatchMask, Watches};
use nix::libc;
use parking_lot::Mutex;
use resolv_conf::{Config, ScopedIp};
use std::{
    ffi::OsStr,
    fs,
    future::pending,
    io::{self, Write},
    net::IpAddr,
    os::fd::AsRawFd,
    path::Path,
    sync::Arc,
    time::Duration,
};
use talpid_error::ErrorExt;
use tokio::time::{Instant, sleep_until};
use triggered::{Listener, Trigger, trigger};

pub const RESOLV_CONF_BACKUP_PATH: &str = "/etc/resolv.conf.krtekbackup";
pub const RESOLV_CONF_PATH: &str = "/etc/resolv.conf";

/// Krtek's addition: how long nothing may have happened to a file that was removed or has come, before it is
/// taken for what it is. Until then somebody can be about to replace it.
const QUIET_TIME: Duration = Duration::from_secs(1);

pub type Result<T> = std::result::Result<T, Error>;

#[derive(thiserror::Error, Debug)]
pub enum Error {
    #[error("Failed to watch /etc/resolv.conf for changes")]
    WatchResolvConf(#[source] std::io::Error),

    #[error("Failed to write to {0}")]
    WriteResolvConf(&'static str, #[source] io::Error),

    #[error("Failed to read from {0}")]
    ReadResolvConf(String, #[source] io::Error),

    #[error("resolv.conf at {0} could not be parsed")]
    Parse(String, #[source] resolv_conf::ParseError),

    #[error("Failed to remove stale resolv.conf backup at {0}")]
    RemoveBackup(&'static str, #[source] io::Error),
}

/// Krtek's addition: the file, and where its contents are kept from before Krtek's servers.
#[derive(Clone, Copy)]
struct Files {
    conf: &'static str,
    backup: &'static str,
}

const SYSTEMS_FILES: Files = Files {
    conf: RESOLV_CONF_PATH,
    backup: RESOLV_CONF_BACKUP_PATH,
};

pub struct StaticResolvConf {
    files: Files,
    state: Arc<Mutex<Option<State>>>,
    _watcher: DnsWatcher,
}

impl StaticResolvConf {
    pub fn new() -> Result<Self> {
        Self::with(SYSTEMS_FILES)
    }

    fn with(files: Files) -> Result<Self> {
        files.restore_from_backup()?;

        let state = Arc::new(Mutex::new(None));
        let watched = state.clone();
        let watcher = DnsWatcher::start(Path::new(files.conf), move |is_quiet| {
            let state = &mut *watched.lock();
            if let Err(error) = DnsWatcher::update(files, state.as_mut(), is_quiet) {
                log::error!(
                    "{}",
                    error.display_chain_with_msg(
                        "Failed to update DNS state after DNS settings changed"
                    )
                );
            }
        })?;

        Ok(StaticResolvConf {
            files,
            state,
            _watcher: watcher,
        })
    }

    pub fn set_dns(&mut self, servers: Vec<IpAddr>) -> Result<()> {
        let mut state = self.state.lock();
        let new_state = match state.take() {
            None => {
                let backup = self.files.read_config()?.unwrap_or_default();
                self.files.write_backup(&backup)?;

                State {
                    backup,
                    desired_dns: servers,
                }
            }
            Some(previous_state) => State {
                backup: previous_state.backup,
                desired_dns: servers,
            },
        };

        let new_config = new_state.desired_config();

        *state = Some(new_state);

        self.files.write_config(&new_config)
    }

    /// Krtek's change: what somebody else has written since, or is writing, stays as it is.
    pub fn reset(&mut self) -> Result<()> {
        if let Some(state) = self.state.lock().take() {
            if !self.files.is_somebody_elses(&state) {
                self.files.write_config(&state.backup)?;
            }
            let _ = fs::remove_file(self.files.backup);
        }

        Ok(())
    }
}

struct State {
    backup: Config,
    desired_dns: Vec<IpAddr>,
}

impl State {
    fn desired_config(&self) -> Config {
        let mut config = self.backup.clone();

        config.nameservers = self.desired_nameservers();

        config
    }

    fn desired_nameservers(&self) -> Vec<ScopedIp> {
        let servers = self.desired_dns.iter();
        servers.map(|&address| ScopedIp::from(address)).collect()
    }
}

struct DnsWatcher {
    cancel_trigger: Trigger,
}

impl Drop for DnsWatcher {
    fn drop(&mut self) {
        self.cancel_trigger.trigger();
    }
}

impl DnsWatcher {
    /// Krtek's change: `on_change` is called after every change of `file`, also after somebody has put another
    /// file in its place, however often. Not while somebody is writing it or may be about to: whoever replaces
    /// a file in several steps would find another one there, or contents that are mixed with their own. It is
    /// told whether nothing has happened for a while, so that a file that is missing was only removed.
    fn start(file: &'static Path, on_change: impl FnMut(bool) + Send + 'static) -> Result<Self> {
        let watcher = Inotify::init().map_err(Error::WatchResolvConf)?;
        follow(&mut watcher.watches(), file).map_err(Error::WatchResolvConf)?;

        let (cancel_trigger, cancel_listener) = trigger();

        tokio::spawn(Self::event_loop(watcher, cancel_listener, file, on_change));

        Ok(DnsWatcher { cancel_trigger })
    }

    async fn event_loop(
        watcher: Inotify,
        mut cancel_listener: Listener,
        file: &'static Path,
        mut on_change: impl FnMut(bool),
    ) {
        const EVENT_BUFFER_SIZE: usize = 1024;
        let mut buffer = [0; EVENT_BUFFER_SIZE];
        let mut watches = watcher.watches();
        let mut events = watcher
            .into_event_stream(&mut buffer)
            .expect("Could not read events for resolv.conf");

        // When to look at it, if nothing more happens until then.
        let mut look_at: Option<Instant> = None;
        loop {
            let is_quiet = tokio::select! {
                _ = &mut cancel_listener => {
                    break;
                },
                Some(event) = events.next() => {
                    if matches!(&event, Ok(event) if !is_about(event.name.as_deref(), file)) {
                        continue;
                    }
                    // Before it is read, so that no change is missed. Where there is none now, its folder
                    // tells when there is.
                    let _ = follow(&mut watches, file);
                    if !event.is_ok_and(|event| is_complete(event.mask, file)) {
                        look_at = Some(Instant::now() + QUIET_TIME);
                        continue;
                    }
                    false
                }
                () = until(look_at) => true,
            };
            look_at = None;
            // Otherwise there is an event when that ends.
            if !is_being_written(file) {
                on_change(is_quiet);
            }
        }
    }

    fn update(files: Files, state: Option<&mut State>, is_quiet: bool) -> Result<()> {
        if let Some(state) = state {
            let found = files.read_config()?;
            if found.is_none() && !is_quiet {
                // Somebody has just removed it, and that is an event too.
                return Ok(());
            }
            let is_there = found.is_some();
            let mut new_config = found.unwrap_or_default();
            let desired_nameservers = state.desired_nameservers();

            if new_config.nameservers != desired_nameservers {
                state.backup = new_config.clone();
                new_config.nameservers = desired_nameservers;

                match is_there {
                    true => files.change_config(&new_config),
                    false => files.write_config(&new_config),
                }
            } else {
                new_config.nameservers.clear();
                new_config.nameservers.append(&mut state.backup.nameservers);
                state.backup = new_config;

                files.write_backup(&state.backup)
            }
        } else {
            Ok(())
        }
    }
}

/// Krtek's addition: be told about `file` itself, which can be a link to somewhere else, and about every other
/// one that comes in its place. A watch belongs to a file and not to its name. Can be repeated.
fn follow(watches: &mut Watches, file: &Path) -> io::Result<()> {
    // Documentation for the meaning of these masks can be found in `man inotify`
    //
    // We do not watch for writes but instead for when a file opened for writing is closed.
    // This way we don't have collisions.
    let in_folder =
        WatchMask::CLOSE_WRITE | WatchMask::MOVED_TO | WatchMask::CREATE | WatchMask::DELETE;
    watches.add(file.parent().unwrap_or(Path::new("/")), in_folder)?;
    // DELETE_SELF is generated if the file watched is itself deleted
    let of_file = WatchMask::CLOSE_WRITE | WatchMask::DELETE_SELF | WatchMask::MOVE_SELF;
    watches.add(file, of_file)?;
    Ok(())
}

/// Whether an event is about `file`. One that has no name is about the watched file itself.
fn is_about(name: Option<&OsStr>, file: &Path) -> bool {
    name.is_none_or(|name| file.file_name() == Some(name))
}

/// Whether an event says that `file` is as somebody wants it: they have closed it, or it has come as a whole.
/// Another one only says that something is going on. A hard link has come as a whole too, but looks like a file
/// that somebody is about to write.
fn is_complete(event: EventMask, file: &Path) -> bool {
    let has_come = event.intersects(EventMask::CLOSE_WRITE | EventMask::MOVED_TO)
        || (event.contains(EventMask::CREATE) && file.is_symlink());
    // It may have gone again since.
    has_come && file.exists()
}

async fn until(time: Option<Instant>) {
    match time {
        Some(time) => sleep_until(time).await,
        None => pending().await,
    }
}

/// Of `fcntl`, for which signal to send. The `libc` crate does not have it.
const F_SETSIG: libc::c_int = 10;

/// Whether somebody has `file` open for writing, however long they take.
///
/// The kernel gives nobody a read lease on such a file. It is given back at once. Where a file system knows no
/// leases, the answer is no.
fn is_being_written(file: &Path) -> bool {
    let Ok(file) = fs::File::open(file) else {
        return false;
    };
    let set = |what, value: libc::c_int| {
        // SAFETY: The descriptor is open until the end of the function, and both commands take a number.
        match unsafe { libc::fcntl(file.as_raw_fd(), what, value) } {
            -1 => Err(io::Error::last_os_error()),
            _ => Ok(()),
        }
    };
    // Whoever opens it in this moment for writing waits until the lease is back, and the signal that tells of
    // them would end this process. This one is ignored by default.
    if set(F_SETSIG, libc::SIGURG).is_err() {
        return false;
    }
    match set(libc::F_SETLEASE, libc::F_RDLCK) {
        Ok(()) => {
            let _ = set(libc::F_SETLEASE, libc::F_UNLCK);
            false
        }
        Err(error) => error.kind() == io::ErrorKind::WouldBlock,
    }
}

impl Files {
    /// Read the config. If there is no file, return [`None`].
    fn read_config(self) -> Result<Option<Config>> {
        read_config_at(self.conf)
    }

    /// Read the config from before Krtek's servers. If there is none, return [`None`].
    fn read_backup(self) -> Result<Option<Config>> {
        read_config_at(self.backup)
    }

    fn write_config(self, config: &Config) -> Result<()> {
        fs::write(self.conf, config.to_string().as_bytes())
            .map_err(|e| Error::WriteResolvConf(self.conf, e))
    }

    /// The same, but if somebody has removed the file since, there still is none.
    fn change_config(self, config: &Config) -> Result<()> {
        let file = fs::OpenOptions::new()
            .write(true)
            .truncate(true)
            .open(self.conf);
        let written = file.and_then(|mut file| file.write_all(config.to_string().as_bytes()));
        match written {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            written => written.map_err(|e| Error::WriteResolvConf(self.conf, e)),
        }
    }

    fn write_backup(self, backup: &Config) -> Result<()> {
        fs::write(self.backup, backup.to_string().as_bytes())
            .map_err(|e| Error::WriteResolvConf(self.backup, e))
    }

    /// Whether the file is not what `state` has made of it. Without any server it can also be from a write of
    /// Krtek's that has failed.
    fn is_somebody_elses(self, state: &State) -> bool {
        if is_being_written(Path::new(self.conf)) {
            return true;
        }
        // Krtek writes nothing that it can't read.
        self.read_config().map_or(true, |config| {
            let servers = config.unwrap_or_default().nameservers;
            !servers.is_empty() && servers != state.desired_nameservers()
        })
    }

    /// Swap the backup to the config, deleting the backup upon completion.
    fn restore_from_backup(self) -> Result<()> {
        let Some(config) = self.read_backup()? else {
            log::debug!("No DNS state backup to restore");
            return Ok(());
        };
        log::info!("Restoring DNS state from backup");
        self.write_config(&config)?;
        fs::remove_file(self.backup).map_err(|e| Error::RemoveBackup(self.backup, e))
    }
}

fn read_config_at(path: impl AsRef<Path>) -> Result<Option<Config>> {
    match fs::read(&path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Error::ReadResolvConf(
            path.as_ref().display().to_string(),
            e,
        )),
        Ok(buf) => Config::parse(buf)
            .map_err(|e| Error::Parse(path.as_ref().display().to_string(), e))
            .map(Some),
    }
}

/// Restore the file if it names only `server`, which a process that is gone has set, or no server at
/// all, as after a write that failed. Another program may have written it since, and then it stays.
pub fn restore_after(server: IpAddr) -> Result<()> {
    let config = SYSTEMS_FILES.read_config()?.unwrap_or_default();
    match is_left_over(&config, server) {
        true => SYSTEMS_FILES.restore_from_backup(),
        false => Ok(()),
    }
}

fn is_left_over(config: &Config, server: IpAddr) -> bool {
    match &config.nameservers[..] {
        [] => true,
        [only] => IpAddr::from(only) == server,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{os::unix::fs::symlink, path::PathBuf, process::Command};

    #[test]
    fn a_file_that_somebody_else_wrote_is_told_apart() {
        let is_left_over = |contents: &str| {
            let config = Config::parse(contents).unwrap();
            is_left_over(&config, [127, 0, 10, 53].into())
        };
        assert!(is_left_over("search lan\nnameserver 127.0.10.53\n"));
        assert!(is_left_over(""));
        for contents in [
            "nameserver 192.168.1.1\n",
            "nameserver 127.0.10.53\nnameserver 192.168.1.1\n",
        ] {
            assert!(!is_left_over(contents), "{contents}");
        }
    }

    #[test]
    fn only_events_about_the_file_count() {
        let file = Path::new(RESOLV_CONF_PATH);
        assert!(is_about(None, file));
        assert!(is_about(Some("resolv.conf".as_ref()), file));
        for other in ["hosts", "resolv.conf.new", "resolv.conf.krtekbackup"] {
            assert!(!is_about(Some(other.as_ref()), file), "{other}");
        }
    }

    /// Most programs write another file and give it the name.
    #[tokio::test]
    async fn a_file_is_followed_however_often_another_one_takes_its_place() {
        let folder = std::env::temp_dir().join(format!("krtek-resolv-conf-{}", std::process::id()));
        fs::create_dir_all(folder.join("elsewhere")).unwrap();
        let file: &'static Path = Box::leak(folder.join("resolv.conf").into_boxed_path());
        let (new, target) = (folder.join("new"), folder.join("elsewhere/target"));
        fs::write(file, "0").unwrap();
        fs::write(&target, "target").unwrap();
        let (seen, mut contents) = tokio::sync::watch::channel(String::new());
        let on_change = move |_| drop(seen.send(fs::read_to_string(file).unwrap_or_default()));
        let _watcher = DnsWatcher::start(file, on_change).unwrap();
        let mut is_seen = async |wanted: &str| {
            let seen = contents.wait_for(|contents| contents == wanted);
            let seen = tokio::time::timeout(std::time::Duration::from_secs(10), seen).await;
            assert!(seen.is_ok_and(|seen| seen.is_ok()), "{wanted}");
        };
        for number in ["1", "2", "3"] {
            fs::write(&new, number).unwrap();
            fs::rename(&new, file).unwrap();
            is_seen(number).await;
        }
        fs::remove_file(file).unwrap();
        is_seen("").await;
        symlink(&target, file).unwrap();
        is_seen("target").await;
        fs::write(&target, "another").unwrap();
        is_seen("another").await;
        fs::remove_dir_all(&folder).unwrap();
    }

    const KRTEKS: [u8; 4] = [10, 64, 0, 1];
    const KRTEKS_LINE: &str = "nameserver 10.64.0.1\n";
    const OLD: &str = "search old.test\nnameserver 192.0.2.1\n";
    /// Longer than what Krtek makes of it, and in two parts, so that a mixture is noticed.
    const NEW: [&str; 2] = [
        "search new.test and.more.test\n",
        "nameserver 192.0.2.77\nnameserver 192.0.2.78\n",
    ];

    /// A file with [`KRTEKS`] in it instead of what was in there before.
    struct Place {
        folder: PathBuf,
        files: Files,
        dns: StaticResolvConf,
    }

    impl Place {
        fn new(name: &str) -> Self {
            let name = format!("krtek-resolv-conf-{name}-{}", std::process::id());
            let folder = std::env::temp_dir().join(name);
            let _ = fs::remove_dir_all(&folder);
            fs::create_dir_all(&folder).unwrap();
            let path =
                |name| -> &'static str { folder.join(name).to_str().unwrap().to_owned().leak() };
            let files = Files {
                conf: path("resolv.conf"),
                backup: path("backup"),
            };
            fs::write(files.conf, OLD).unwrap();
            let mut dns = StaticResolvConf::with(files).unwrap();
            dns.set_dns(vec![KRTEKS.into()]).unwrap();
            Place { folder, files, dns }
        }

        fn other(&self) -> PathBuf {
            self.folder.join("other")
        }

        /// Krtek's servers are in the file, and what somebody else wants is the backup.
        async fn settles_with(&self, others: &str) {
            let config = |text: &str| Config::parse(text).unwrap();
            let mut wanted = config(others);
            wanted.nameservers = config(KRTEKS_LINE).nameservers;
            let is_settled = || {
                let now = self.files.read_config().ok().flatten();
                let backup = self.files.read_backup().ok().flatten();
                now.as_ref() == Some(&wanted) && backup == Some(config(others))
            };
            for _ in 0..200 {
                if is_settled() {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            let read = |path| fs::read_to_string(path);
            let (now, backup) = (read(self.files.conf), read(self.files.backup));
            panic!("it is {now:?}, and the backup {backup:?}");
        }

        fn ends_with(mut self, others: &str) {
            self.dns.reset().unwrap();
            let now = self.files.read_config().unwrap().unwrap_or_default();
            assert_eq!(now, Config::parse(others).unwrap());
            assert!(!Path::new(self.files.backup).exists());
            fs::remove_dir_all(&self.folder).unwrap();
        }
    }

    /// Somebody puts another file in the place of the one with Krtek's servers, the way that `replace` does it.
    async fn replaced(name: &str, others: &str, replace: impl AsyncFn(&Path, &Path)) {
        let place = Place::new(name);
        // Twice, since the first one has another history.
        for _ in 0..2 {
            fs::write(place.other(), NEW.concat()).unwrap();
            replace(Path::new(place.files.conf), &place.other()).await;
            place.settles_with(others).await;
        }
        place.ends_with(others);
    }

    /// Long enough for Krtek to notice, and shorter than the quiet time.
    async fn pause() {
        tokio::time::sleep(QUIET_TIME / 4).await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_file_that_is_created_anew_is_written_by_nobody_else_meanwhile() {
        for (name, pause) in [("new", QUIET_TIME / 4), ("slow", QUIET_TIME * 2)] {
            replaced(name, &NEW.concat(), async |file, _| {
                fs::remove_file(file).unwrap();
                tokio::time::sleep(QUIET_TIME / 4).await;
                let mut new = fs::File::create_new(file).unwrap();
                let mut written = String::new();
                for part in NEW {
                    tokio::time::sleep(pause).await;
                    assert_eq!(fs::read_to_string(file).unwrap(), written);
                    new.write_all(part.as_bytes()).unwrap();
                    written += part;
                }
                tokio::time::sleep(pause).await;
                assert_eq!(fs::read_to_string(file).unwrap(), written);
            })
            .await;
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_symbolic_link_can_take_the_place_of_a_file() {
        replaced("ln-s", &NEW.concat(), async |file, other| {
            fs::remove_file(file).unwrap();
            pause().await;
            symlink(other, file).unwrap();
        })
        .await;
        replaced("ln-sf", &NEW.concat(), async |file, other| {
            let mut ln = Command::new("ln");
            assert!(
                ln.arg("-sf")
                    .args([other, file])
                    .status()
                    .unwrap()
                    .success()
            );
        })
        .await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_whole_file_can_take_the_place_of_another_one() {
        replaced("rename", &NEW.concat(), async |file, other| {
            fs::rename(other, file).unwrap();
        })
        .await;
        replaced("hard-link", &NEW.concat(), async |file, other| {
            fs::remove_file(file).unwrap();
            pause().await;
            fs::hard_link(other, file).unwrap();
            fs::remove_file(other).unwrap();
        })
        .await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_file_that_is_only_removed_comes_back_with_krteks_servers() {
        replaced("removed", "", async |file, _| {
            fs::remove_file(file).unwrap();
        })
        .await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_reset_leaves_what_somebody_is_writing() {
        let place = Place::new("reset");
        fs::remove_file(place.files.conf).unwrap();
        let mut new = fs::File::create_new(place.files.conf).unwrap();
        new.write_all(NEW[0].as_bytes()).unwrap();
        let mut dns = place.dns;
        dns.reset().unwrap();
        new.write_all(NEW[1].as_bytes()).unwrap();
        assert_eq!(fs::read_to_string(place.files.conf).unwrap(), NEW.concat());
        drop((new, dns));
        fs::remove_dir_all(&place.folder).unwrap();
    }

    /// Of a whole one that has come a moment ago, nobody may have heard yet.
    #[test]
    fn only_what_krtek_has_written_is_taken_back() {
        let folder = std::env::temp_dir().join(format!("krtek-taken-back-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let conf: &'static str = folder.join("conf").to_str().unwrap().to_owned().leak();
        let files = Files { conf, backup: conf };
        let state = State {
            backup: Config::parse(OLD).unwrap(),
            desired_dns: vec![KRTEKS.into()],
        };
        let is_somebody_elses = || files.is_somebody_elses(&state);
        assert!(!is_somebody_elses(), "there is none");
        // The second one as after a write that has failed.
        for (contents, expected) in [
            (KRTEKS_LINE, false),
            ("", false),
            (OLD, true),
            ("nameserver nowhere\n", true),
        ] {
            fs::write(conf, contents).unwrap();
            assert_eq!(is_somebody_elses(), expected, "{contents}");
        }
        fs::remove_dir_all(&folder).unwrap();
    }

    /// The event about it comes later.
    #[test]
    fn a_file_that_is_gone_is_made_anew_only_when_it_was_only_removed() {
        let folder = std::env::temp_dir().join(format!("krtek-gone-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let path = |name| -> &'static str { folder.join(name).to_str().unwrap().to_owned().leak() };
        let files = Files {
            conf: path("conf"),
            backup: path("backup"),
        };
        let mut state = State {
            backup: Config::parse(OLD).unwrap(),
            desired_dns: vec![KRTEKS.into()],
        };
        let exists = || Path::new(files.conf).exists();
        files.change_config(&state.backup).unwrap();
        DnsWatcher::update(files, Some(&mut state), false).unwrap();
        assert!(!exists());
        DnsWatcher::update(files, Some(&mut state), true).unwrap();
        assert!(exists());
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_file_is_being_written_as_long_as_somebody_has_it_open_for_that() {
        let file = std::env::temp_dir().join(format!("krtek-being-written-{}", std::process::id()));
        assert!(!is_being_written(&file), "there is none");
        let writer = fs::File::create(&file).unwrap();
        assert!(is_being_written(&file));
        drop(writer);
        let _reader = fs::File::open(&file).unwrap();
        assert!(!is_being_written(&file));
        // Nothing of the question is left.
        drop(fs::OpenOptions::new().append(true).open(&file).unwrap());
        fs::remove_file(&file).unwrap();
    }
}
