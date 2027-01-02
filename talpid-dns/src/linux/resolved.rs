//! Whom systemd-resolved can ask for which name, and which run of it that is true for.

use nix::unistd::User;
use std::{
    fmt, fs, io,
    net::{IpAddr, SocketAddr},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex, PoisonError},
    time::{Duration, SystemTime},
};
use talpid_dbus::resolved_state::{self, Encryption, ResolvedState, Servers};

const CGROUPS: &str = "/sys/fs/cgroup";
/// Where systemd-resolved writes down what programs have told it for a link, each time. Everything
/// else, such as `resolved.conf`, it gets in one piece.
const LINKS: &str = "/run/systemd/resolve/netif";
/// How long a program may take from the first to the last setting of a link.
const SETTLING: Duration = Duration::from_millis(900);
const DNS_PORT: u16 = 53;
const ENCRYPTED_DNS_PORT: u16 = 853;

#[derive(Clone, PartialEq, Eq)]
pub struct Resolved {
    /// The user that it runs as.
    pub user: u32,
    /// `None`: nothing tells it from the next run.
    pub run: Option<Run>,
    pub scopes: Vec<Scope>,
    /// It asks every server for a name with one label, whoever has a claim to it. Also when that is
    /// not known.
    pub asks_all_for_one_label: bool,
}

/// systemd makes a new control group each time it starts a service.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Run {
    /// Of its control group. It is not used again.
    pub number: u64,
    /// How far below the root that is.
    pub level: u32,
}

/// The servers of one interface, or of `resolved.conf`.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Scope {
    /// Zero for `resolved.conf`.
    pub interface: u32,
    /// Its claims: each name with everything below. `.` is every name.
    pub domains: Vec<String>,
    pub endpoints: Vec<Endpoint>,
    /// Somebody is just setting it up. Many programs tell the server first, and then its names.
    pub is_new: bool,
}

/// Where questions can go.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Endpoint {
    pub address: SocketAddr,
    pub is_encrypted: bool,
}

impl Endpoint {
    /// Whether questions can be taken on their way there: on the usual port, without encryption, and to
    /// an address that is not bound to one link. The kernel delivers those only over their link.
    pub fn can_be_redirected(&self) -> bool {
        !self.is_encrypted && self.address.port() == DNS_PORT && !self.is_on_one_link()
    }

    /// Whether questions can be looked into that go to another port than the usual one, as long as it
    /// stays like this.
    pub fn is_plain_with_own_port(&self) -> bool {
        !self.is_encrypted && self.address.port() != DNS_PORT && !self.is_on_one_link()
    }

    fn is_on_one_link(&self) -> bool {
        match self.address.ip() {
            IpAddr::V4(_) => false,
            IpAddr::V6(address) => address.is_unicast_link_local(),
        }
    }
}

/// Names and addresses stay out of logs.
impl fmt::Debug for Resolved {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Resolved")
            .field("run", &self.run)
            .field("scope_count", &self.scopes.len())
            .field("asks_all_for_one_label", &self.asks_all_for_one_label)
            .finish_non_exhaustive()
    }
}

/// The user that systemd-resolved runs as, also while it does not answer.
pub fn user_of_resolved() -> Option<u32> {
    static USER: LazyLock<Option<u32>> = LazyLock::new(|| {
        let user = User::from_name("systemd-resolve").ok()??;
        Some(user.uid.as_raw())
    });
    *USER
}

/// Everything in the answer is from the same run.
pub fn read() -> io::Result<Resolved> {
    let state = resolved_state::read().map_err(io::Error::other)?;
    let (user, run) = run_of(state.process)?;
    /// What was loaded at which time, for when the files say something else by now.
    static LOADED: Mutex<Option<(u64, Loaded)>> = Mutex::new(None);
    let mut known = LOADED.lock().unwrap_or_else(PoisonError::into_inner);
    let known_one = known.as_ref();
    let known_one = known_one.filter(|(loaded, _)| Some(*loaded) == state.loaded);
    let known_one = known_one.map(|(_, known)| known);
    let configuration = Configuration::read(Path::new("/"), state.loaded, known_one);
    if let (Some(loaded), Some(now)) = (state.loaded, &configuration.loaded) {
        *known = Some((loaded, now.clone()));
    }
    drop(known);
    Ok(Resolved {
        user,
        run,
        scopes: scopes(&state, &configuration, |interface| {
            let settings = Path::new(LINKS).join(interface.to_string());
            let changed = fs::metadata(settings).and_then(|file| file.modified());
            changed.is_ok_and(|changed| is_recent(changed, SystemTime::now()))
        }),
        asks_all_for_one_label: configuration.asks_all_for_one_label,
    })
}

fn run_of(process: u32) -> io::Result<(u32, Option<Run>)> {
    let folder = PathBuf::from(format!("/proc/{process}"));
    let user = fs::metadata(&folder)?.uid();
    if user == 0 {
        // Then nothing would tell its packets from those of all other services.
        return Err(io::Error::other("systemd-resolved runs as root"));
    }
    let groups = fs::read_to_string(folder.join("cgroup"))?;
    let run = control_group(&groups).and_then(|group| {
        let number = fs::metadata(Path::new(CGROUPS).join(group)).ok()?.ino();
        let level = group.split('/').count().try_into().ok()?;
        Some(Run { number, level })
    });
    Ok((user, run))
}

/// The path below the root of the second version. The first version has lines of its own.
fn control_group(groups: &str) -> Option<&str> {
    let group = groups.lines().find_map(|line| line.strip_prefix("0::/"));
    group.filter(|group| !group.is_empty())
}

/// If the clock was set back since, it is not.
fn is_recent(changed: SystemTime, now: SystemTime) -> bool {
    let age = now.duration_since(changed);
    age.unwrap_or_else(|error| error.duration()) < SETTLING
}

fn scopes(
    state: &ResolvedState,
    configuration: &Configuration,
    is_new: impl Fn(u32) -> bool,
) -> Vec<Scope> {
    let mut scopes = vec![];
    for Servers {
        interface,
        encryption,
        addresses,
    } in &state.servers
    {
        let own = addresses.iter().copied();
        let is_global = *interface == 0;
        let fallback = state.fallback.iter().copied().filter(|_| is_global);
        let servers = own.chain(fallback);
        let domains = state.domains.iter();
        let domains = domains.filter(|(of, _)| of == interface);
        let domains = domains.map(|(_, domain)| domain.clone());
        // It may load these at any moment, and then they count before anybody hears of it.
        let next = configuration.next_domains.iter().cloned();
        let next = next.filter(|_| is_global);
        scopes.push(Scope {
            interface: *interface,
            is_new: is_new(*interface),
            domains: domains.chain(next).collect(),
            endpoints: servers
                .flat_map(|server| endpoints(server, *encryption))
                .collect(),
        });
    }
    scopes
}

/// A server without a port of its own has two, one for each kind.
fn endpoints(server: SocketAddr, encryption: Encryption) -> Vec<Endpoint> {
    let at = |usual, is_encrypted| Endpoint {
        address: match server.port() {
            0 => SocketAddr::new(server.ip(), usual),
            _ => server,
        },
        is_encrypted,
    };
    let plain = at(DNS_PORT, false);
    let encrypted = at(ENCRYPTED_DNS_PORT, true);
    match encryption {
        Encryption::No => vec![plain],
        Encryption::IfPossible => vec![encrypted, plain],
        Encryption::Always => vec![encrypted],
    }
}

/// What the files say that systemd-resolved does not tell.
#[derive(Debug, Default, PartialEq, Eq)]
struct Configuration {
    /// What systemd-resolved has read, if that is what is in the files.
    loaded: Option<Loaded>,
    asks_all_for_one_label: bool,
    /// `Domains=`, if the files have changed since they were loaded.
    next_domains: Vec<String>,
}

/// What the files said when they were loaded.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Loaded {
    asks_all_for_one_label: bool,
    /// One that has gone leaves no trace in the others.
    paths: Vec<PathBuf>,
}

/// Where the later ones replace files of the same name in the earlier ones.
const FOLDERS: [&str; 4] = [
    "usr/lib/systemd",
    "usr/local/lib/systemd",
    "run/systemd",
    "etc/systemd",
];
const FILE: &str = "resolved.conf";
const DROP_INS: &str = "resolved.conf.d";

impl Configuration {
    /// `loaded`: when systemd-resolved has read them, in microseconds. `known`: what they said then, if
    /// somebody has seen it.
    fn read(root: &Path, loaded: Option<u64>, known: Option<&Loaded>) -> Self {
        let Ok(files) = files(root, |path| fs::read_to_string(path)) else {
            return Configuration {
                asks_all_for_one_label: true,
                ..Configuration::default()
            };
        };
        let found = settings(files.contents.iter().map(String::as_str));
        let is_older = loaded.is_some_and(|loaded| files.changed < loaded);
        if is_older && known.is_none_or(|known| known.paths == files.paths) {
            return Configuration {
                loaded: Some(Loaded {
                    asks_all_for_one_label: found.asks_all_for_one_label,
                    paths: files.paths,
                }),
                next_domains: vec![],
                ..found
            };
        }
        // Both can count: what it has loaded, and what it may load at any moment.
        let was_loaded = known.is_none_or(|known| known.asks_all_for_one_label);
        Configuration {
            asks_all_for_one_label: found.asks_all_for_one_label || was_loaded,
            ..found
        }
    }
}

struct Files {
    /// In the order in which they count.
    paths: Vec<PathBuf>,
    contents: Vec<String>,
    /// When anything about them changed last, in microseconds.
    changed: u64,
}

/// Somebody may change them in between, and then what was read does not belong to the time that was seen.
fn files(root: &Path, read: impl Fn(&Path) -> io::Result<String>) -> io::Result<Files> {
    const ATTEMPTS: usize = 3;
    for _ in 0..ATTEMPTS {
        let (paths, changed) = paths_and_last_change(root)?;
        let contents: io::Result<_> = paths.iter().map(|path| read(path)).collect();
        if paths_and_last_change(root)? == (paths.clone(), changed) {
            return Ok(Files {
                contents: contents?,
                paths,
                changed,
            });
        }
    }
    Err(io::Error::other("The settings change all the time"))
}

/// The files in the order in which they count, and when anything about them changed last, in
/// microseconds.
fn paths_and_last_change(root: &Path) -> io::Result<(Vec<PathBuf>, u64)> {
    let mut changed = 0;
    let mut look = |path: &Path| -> io::Result<bool> {
        match fs::metadata(path) {
            Ok(found) => {
                let time = found.ctime() * 1_000_000 + found.ctime_nsec() / 1_000;
                changed = changed.max(u64::try_from(time).unwrap_or_default());
                Ok(true)
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(error),
        }
    };
    let mut main = None;
    let mut drop_ins = std::collections::BTreeMap::new();
    for folder in FOLDERS.map(|folder| root.join(folder)) {
        // It says when the main file has gone. In the one of `/run`, others come and go all the time.
        if !folder.ends_with("run/systemd") {
            look(&folder)?;
        }
        let drop_in_folder = folder.join(DROP_INS);
        if look(&folder.join(FILE))? {
            main = Some(folder.join(FILE));
        }
        // The time of a folder says when a file came or went.
        if look(&drop_in_folder)? {
            for file in fs::read_dir(drop_in_folder)? {
                let file = file?;
                let is_one = file.path().extension().is_some_and(|end| end == "conf");
                if is_one {
                    look(&file.path())?;
                    drop_ins.insert(file.file_name(), file.path());
                }
            }
        }
    }
    let paths = main.into_iter().chain(drop_ins.into_values());
    // One that is a link to nowhere hides the others of that name.
    Ok((paths.filter(|path| path.is_file()).collect(), changed))
}

fn settings<'a>(files: impl Iterator<Item = &'a str>) -> Configuration {
    let mut found = Configuration::default();
    for file in files {
        let mut is_right_section = false;
        for line in file.replace("\\\n", " ").lines() {
            let line = line.trim();
            if line.starts_with('[') {
                is_right_section = line == "[Resolve]";
            }
            let Some((name, value)) = line.split_once('=').filter(|_| is_right_section) else {
                continue;
            };
            let value = value.trim();
            match name.trim() {
                // An empty one takes back all from before.
                "Domains" if value.is_empty() => found.next_domains.clear(),
                "Domains" => {
                    let domains = value.split_whitespace();
                    let domains = domains.map(|domain| domain.trim_start_matches('~'));
                    found.next_domains.extend(domains.map(str::to_owned));
                }
                "ResolveUnicastSingleLabel" => {
                    let no = ["no", "n", "false", "f", "off", "0", ""];
                    let value = value.to_ascii_lowercase();
                    found.asks_all_for_one_label = !no.contains(&value.as_str());
                }
                _ => (),
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn servers(interface: u32, encryption: Encryption, addresses: &[&str]) -> Servers {
        let addresses = addresses.iter().map(|one| one.parse().unwrap());
        Servers {
            interface,
            encryption,
            addresses: addresses.collect(),
        }
    }

    fn state() -> ResolvedState {
        ResolvedState {
            process: 1,
            loaded: Some(1),
            servers: vec![
                servers(
                    0,
                    Encryption::IfPossible,
                    &["192.0.2.1:0", "127.0.0.1:5353"],
                ),
                servers(3, Encryption::No, &["192.168.1.1:0"]),
            ],
            fallback: vec!["192.0.2.9:0".parse().unwrap()],
            domains: vec![(0, ".".into()), (3, "lan".into()), (9, "gone".into())],
        }
    }

    #[test]
    fn each_scope_has_its_own_claims_and_every_place_that_it_can_ask() {
        let next = Configuration {
            next_domains: vec!["soon".into()],
            ..Configuration::default()
        };
        let [global, network] = &scopes(&state(), &next, |interface| interface == 3)[..] else {
            panic!("one for the system and one for the interface");
        };
        let places = |scope: &Scope| -> Vec<_> {
            let endpoints = scope.endpoints.iter();
            endpoints
                .map(|one| {
                    (
                        one.address.to_string(),
                        one.is_encrypted,
                        one.can_be_redirected(),
                    )
                })
                .collect()
        };
        assert_eq!((global.interface, network.interface), (0, 3));
        assert!(network.is_new && !global.is_new);
        assert_eq!(global.domains, [".", "soon"]);
        let at =
            |address: &str, is_encrypted, is_visible| (address.into(), is_encrypted, is_visible);
        let expected = [
            at("192.0.2.1:853", true, false),
            at("192.0.2.1:53", false, true),
            at("127.0.0.1:5353", true, false),
            at("127.0.0.1:5353", false, false),
            at("192.0.2.9:853", true, false),
            at("192.0.2.9:53", false, true),
        ];
        assert_eq!(places(global), expected);
        assert_eq!(network.domains, ["lan"]);
        assert_eq!(places(network), [at("192.168.1.1:53", false, true)]);
        let only = endpoints("192.0.2.1:0".parse().unwrap(), Encryption::Always);
        assert_eq!(only.len(), 1);
        assert!(only[0].is_encrypted);
    }

    #[test]
    fn settings_are_new_for_a_moment_whatever_the_clock_does() {
        let now = SystemTime::now();
        for (seconds, expected) in [(0.0, true), (0.5, true), (1.0, false), (5000.0, false)] {
            let age = Duration::from_secs_f64(seconds);
            assert_eq!(is_recent(now - age, now), expected, "{seconds}");
            assert_eq!(is_recent(now + age, now), expected, "{seconds} ahead");
        }
    }

    #[test]
    fn only_a_plain_server_that_is_not_bound_to_a_link_can_be_redirected() {
        for (address, is_encrypted, expected, has_own_port) in [
            ("192.0.2.1:53", false, true, false),
            ("[2001:db8::1]:53", false, true, false),
            ("192.0.2.1:53", true, false, false),
            ("192.0.2.1:5353", false, false, true),
            ("192.0.2.1:5353", true, false, false),
            ("[fe80::1]:53", false, false, false),
            ("[fe80::1]:5353", false, false, false),
        ] {
            let endpoint = Endpoint {
                address: address.parse().unwrap(),
                is_encrypted,
            };
            assert_eq!(endpoint.can_be_redirected(), expected, "{address}");
            assert_eq!(endpoint.is_plain_with_own_port(), has_own_port, "{address}");
        }
    }

    #[test]
    fn the_control_group_is_that_of_the_second_version() {
        let both = "1:net_cls:/\n0::/system.slice/systemd-resolved.service\n";
        let expected = Some("system.slice/systemd-resolved.service");
        assert_eq!(control_group(both), expected);
        assert_eq!(control_group("4:memory:/system.slice\n"), None);
        assert_eq!(control_group("0::/\n"), None);
    }

    #[test]
    fn later_settings_replace_earlier_ones_and_names_add_up() {
        let read = |files: &[&str]| settings(files.iter().copied());
        let found = read(&[
            "[Resolve]\nDomains=~. office.test\nResolveUnicastSingleLabel=yes\n",
            "# [Resolve]\n[Resolve]\n Domains = \\\n more.test\nResolveUnicastSingleLabel = no\n",
        ]);
        assert_eq!(found.next_domains, [".", "office.test", "more.test"]);
        assert!(!found.asks_all_for_one_label);
        let found = read(&[
            "[Resolve]\nDomains=~.\n",
            "[Resolve]\nDomains=\nDomains=one\nResolveUnicastSingleLabel=1\n[Other]\nDomains=two\n",
        ]);
        assert_eq!(found.next_domains, ["one"]);
        assert!(found.asks_all_for_one_label);
        assert_eq!(read(&[]), Configuration::default());
    }

    #[test]
    fn files_that_change_while_they_are_read_are_read_again() {
        use std::cell::Cell;
        let root = &std::env::temp_dir().join(format!("resolved-read-{}", std::process::id()));
        let folder = root.join("etc/systemd").join(DROP_INS);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("0.conf"), "old").unwrap();
        // Somebody adds a file after each of the first readings.
        let read_with_changes = |changes: usize| {
            let count = Cell::new(0);
            files(root, |path| {
                let contents = fs::read_to_string(path);
                count.set(count.get() + 1);
                if count.get() <= changes {
                    fs::write(
                        folder.join(format!("{changes}-{}.conf", count.get())),
                        "new",
                    )?;
                }
                contents
            })
        };
        let found = read_with_changes(1).unwrap();
        assert_eq!(found.contents, ["old", "new"]);
        assert_eq!(found.paths.len(), 2);
        assert!(read_with_changes(usize::MAX).is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn changed_files_count_from_now_on_and_the_loaded_ones_are_unknown() {
        let root = &std::env::temp_dir().join(format!("resolved-{}", std::process::id()));
        let write = |path: &str, text: &str| {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        let later = Some(u64::MAX);
        let quiet = |found: Configuration| {
            assert!(found.loaded.is_some() && found.next_domains.is_empty());
            assert!(!found.asks_all_for_one_label);
        };
        quiet(Configuration::read(root, later, None));
        write("etc/systemd/resolved.conf", "[Resolve]\nDomains=main\n");
        write(
            "usr/lib/systemd/resolved.conf",
            "[Resolve]\nDomains=hidden\n",
        );
        write(
            "usr/lib/systemd/resolved.conf.d/20.conf",
            "[Resolve]\nDomains=second\n",
        );
        write(
            "run/systemd/resolved.conf.d/10.conf",
            "[Resolve]\nDomains=first\n",
        );
        write(
            "etc/systemd/resolved.conf.d/20.conf",
            "[Resolve]\nDomains=instead\n",
        );
        write(
            "etc/systemd/resolved.conf.d/30.txt",
            "[Resolve]\nDomains=no\n",
        );
        quiet(Configuration::read(root, later, None));
        for loaded in [Some(1), None] {
            for (known, expected) in [(None, true), (Some(true), true), (Some(false), false)] {
                let was_loaded = known.map(|asks_all_for_one_label| Loaded {
                    asks_all_for_one_label,
                    paths: vec![],
                });
                let found = Configuration::read(root, loaded, was_loaded.as_ref());
                assert_eq!(found.next_domains, ["main", "first", "instead"]);
                assert_eq!(found.asks_all_for_one_label, expected, "{known:?}");
                assert_eq!(found.loaded, None);
            }
        }
        write(
            "etc/systemd/resolved.conf.d/40.conf",
            "[Resolve]\nResolveUnicastSingleLabel=yes\n",
        );
        let found = Configuration::read(root, later, None);
        assert!(found.asks_all_for_one_label && found.next_domains.is_empty());
        let said_no = Loaded::default();
        let found = Configuration::read(root, Some(1), Some(&said_no));
        assert!(
            found.asks_all_for_one_label,
            "it may load that at any moment"
        );
        // The others are older than the last loading, so only its path tells that it has gone.
        let loaded = Configuration::read(root, later, None).loaded.unwrap();
        fs::remove_file(root.join("etc/systemd/resolved.conf.d/40.conf")).unwrap();
        let found = Configuration::read(root, later, Some(&loaded));
        assert!(found.asks_all_for_one_label && found.loaded.is_none());
        fs::remove_dir_all(root).unwrap();
    }
}
