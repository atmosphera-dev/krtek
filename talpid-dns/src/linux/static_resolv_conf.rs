use futures::StreamExt;
use inotify::{Inotify, WatchMask, Watches};
use parking_lot::Mutex;
use resolv_conf::{Config, ScopedIp};
use std::{ffi::OsStr, fs, io, net::IpAddr, path::Path, sync::Arc};
use talpid_error::ErrorExt;
use triggered::{Listener, Trigger, trigger};

pub const RESOLV_CONF_BACKUP_PATH: &str = "/etc/resolv.conf.krtekbackup";
pub const RESOLV_CONF_PATH: &str = "/etc/resolv.conf";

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

pub struct StaticResolvConf {
    state: Arc<Mutex<Option<State>>>,
    _watcher: DnsWatcher,
}

impl StaticResolvConf {
    pub fn new() -> Result<Self> {
        restore_from_backup()?;

        let state = Arc::new(Mutex::new(None));
        let watched = state.clone();
        let watcher = DnsWatcher::start(Path::new(RESOLV_CONF_PATH), move || {
            if let Err(error) = DnsWatcher::update(watched.lock().as_mut()) {
                log::error!(
                    "{}",
                    error.display_chain_with_msg(
                        "Failed to update DNS state after DNS settings changed"
                    )
                );
            }
        })?;

        Ok(StaticResolvConf {
            state,
            _watcher: watcher,
        })
    }

    pub fn set_dns(&mut self, servers: Vec<IpAddr>) -> Result<()> {
        let mut state = self.state.lock();
        let new_state = match state.take() {
            None => {
                let backup = read_config()?.unwrap_or_default();
                write_backup(&backup)?;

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

        write_config(&new_config)
    }

    pub fn reset(&mut self) -> Result<()> {
        if let Some(state) = self.state.lock().take() {
            write_config(&state.backup)?;
            let _ = fs::remove_file(RESOLV_CONF_BACKUP_PATH);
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

        config.nameservers = self
            .desired_dns
            .iter()
            .map(|&address| ScopedIp::from(address))
            .collect();

        config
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
    /// file in its place, however often.
    fn start(file: &'static Path, on_change: impl FnMut() + Send + 'static) -> Result<Self> {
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
        mut on_change: impl FnMut(),
    ) {
        const EVENT_BUFFER_SIZE: usize = 1024;
        let mut buffer = [0; EVENT_BUFFER_SIZE];
        let mut watches = watcher.watches();
        let mut events = watcher
            .into_event_stream(&mut buffer)
            .expect("Could not read events for resolv.conf");

        loop {
            tokio::select! {
                _ = &mut cancel_listener => {
                    break;
                },
                Some(event) = events.next() => {
                    if event.is_ok_and(|event| !is_about(event.name.as_deref(), file)) {
                        continue;
                    }
                    // Before it is read, so that no change is missed. Where there is none now, its folder
                    // tells when there is.
                    let _ = follow(&mut watches, file);
                    on_change();
                }
            }
        }
    }

    fn update(state: Option<&mut State>) -> Result<()> {
        if let Some(state) = state {
            let mut new_config = read_config()?.unwrap_or_default();
            let desired_nameservers = state
                .desired_dns
                .iter()
                .map(|&address| ScopedIp::from(address))
                .collect();

            if new_config.nameservers != desired_nameservers {
                state.backup = new_config.clone();
                new_config.nameservers = desired_nameservers;

                write_config(&new_config)
            } else {
                new_config.nameservers.clear();
                new_config.nameservers.append(&mut state.backup.nameservers);
                state.backup = new_config;

                write_backup(&state.backup)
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

/// Read `resolv.conf` config from [RESOLV_CONF_PATH]. If [RESOLV_CONF_PATH] does not exist, return
/// [`None`].
fn read_config() -> Result<Option<Config>> {
    read_config_at(RESOLV_CONF_PATH)
}

/// Read `resolv.conf` config from [RESOLV_CONF_BACKUP_PATH]. If [RESOLV_CONF_BACKUP_PATH] does not
/// exist, return [`None`].
fn read_backup() -> Result<Option<Config>> {
    read_config_at(RESOLV_CONF_BACKUP_PATH)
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

fn write_config(config: &Config) -> Result<()> {
    fs::write(RESOLV_CONF_PATH, config.to_string().as_bytes())
        .map_err(|e| Error::WriteResolvConf(RESOLV_CONF_PATH, e))
}

fn write_backup(backup: &Config) -> Result<()> {
    fs::write(RESOLV_CONF_BACKUP_PATH, backup.to_string().as_bytes())
        .map_err(|e| Error::WriteResolvConf(RESOLV_CONF_BACKUP_PATH, e))
}

/// Restore the file if it names only `server`, which a process that is gone has set, or no server at
/// all, as after a write that failed. Another program may have written it since, and then it stays.
pub fn restore_after(server: IpAddr) -> Result<()> {
    let config = read_config()?.unwrap_or_default();
    match is_left_over(&config, server) {
        true => restore_from_backup(),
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

/// Swap `resolv.conf` config at [RESOLV_CONF_BACKUP_PATH] to [RESOLV_CONF_PATH], deleting file at
/// [RESOLV_CONF_BACKUP_PATH] upon completion.
fn restore_from_backup() -> Result<()> {
    let Some(config) = read_backup()? else {
        log::debug!("No DNS state backup to restore");
        return Ok(());
    };
    log::info!("Restoring DNS state from backup");
    write_config(&config)?;
    fs::remove_file(RESOLV_CONF_BACKUP_PATH)
        .map_err(|e| Error::RemoveBackup(RESOLV_CONF_BACKUP_PATH, e))
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let on_change = move || drop(seen.send(fs::read_to_string(file).unwrap_or_default()));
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
        std::os::unix::fs::symlink(&target, file).unwrap();
        is_seen("target").await;
        fs::write(&target, "another").unwrap();
        is_seen("another").await;
        fs::remove_dir_all(&folder).unwrap();
    }
}
