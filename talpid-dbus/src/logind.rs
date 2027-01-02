//! When the system goes to sleep and wakes up, as systemd-logind tells it.

use dbus::{arg::OwnedFd, blocking::Connection, message::MatchRule};
use std::{
    convert::Infallible,
    sync::{LazyLock, Mutex, mpsc},
    thread,
    time::Duration,
};
use tokio::sync::watch;

const LOGIND_BUS: &str = "org.freedesktop.login1";
const MANAGER_PATH: &str = "/org/freedesktop/login1";
const MANAGER_INTERFACE: &str = "org.freedesktop.login1.Manager";
const PREPARE_FOR_SLEEP: &str = "PrepareForSleep";

/// Before another try to listen, after D-Bus was not there or has gone.
const RETRY: Duration = Duration::from_secs(60);
const RPC_TIMEOUT: Duration = Duration::from_secs(5);
/// Only for how long one call waits. Nothing happens after it.
const LISTEN: Duration = Duration::from_secs(60 * 60);

static WAKES: LazyLock<watch::Sender<u64>> = LazyLock::new(|| {
    let started = thread::Builder::new()
        .name("logind-sleep".to_owned())
        .spawn(listen_for_ever);
    if let Err(error) = started {
        log::error!("Nobody listens for the system's sleep: {error}");
    }
    watch::Sender::default()
});

/// Another number each time that the system has woken up, after every kind of sleep. Without
/// systemd-logind it stays as it is.
pub fn wakes() -> watch::Receiver<u64> {
    WAKES.subscribe()
}

type Hook = Box<dyn Fn(bool) + Send>;

static AROUND_SLEEP: Mutex<Vec<Hook>> = Mutex::new(vec![]);

/// `hook` gets `true` before the system sleeps, which waits for that, and `false` after it. Nothing
/// without systemd-logind.
pub fn around_sleep(hook: impl Fn(bool) + Send + 'static) {
    AROUND_SLEEP.lock().unwrap().push(Box::new(hook));
    LazyLock::force(&WAKES);
}

fn tell_hooks(is_before: bool) {
    for hook in AROUND_SLEEP.lock().unwrap().iter() {
        hook(is_before);
    }
}

fn listen_for_ever() {
    let mut is_told = false;
    loop {
        let mut is_asleep = false;
        let Err(error) = listen(&mut is_asleep);
        if is_asleep {
            // Nobody will tell that this sleep is over.
            tell_hooks(false);
        }
        if !std::mem::replace(&mut is_told, true) {
            log::info!("systemd-logind can't tell when the system wakes up: {error}");
        }
        thread::sleep(RETRY);
    }
}

/// Over a connection of its own, since it waits all the time.
fn listen(is_asleep: &mut bool) -> Result<Infallible, dbus::Error> {
    let connection = Connection::new_system()?;
    let rule = MatchRule::new_signal(MANAGER_INTERFACE, PREPARE_FOR_SLEEP).with_path(MANAGER_PATH);
    let (told, signals) = mpsc::channel();
    connection.add_match(rule, move |(is_before,): (bool,), _, message| {
        let sender = message.sender().map(|sender| sender.to_string());
        let _ = told.send((is_before, sender));
        true
    })?;
    let mut awake = stay_awake(&connection);
    loop {
        connection.process(LISTEN)?;
        for (is_before, sender) in signals.try_iter() {
            // Without an owner it can't be from there.
            if sender.is_none() || sender != owner_of(&connection, LOGIND_BUS).ok() {
                continue;
            }
            tell_hooks(is_before);
            *is_asleep = is_before;
            if is_before {
                drop(awake.take());
            } else {
                WAKES.send_modify(|wakes| *wakes += 1);
                awake = stay_awake(&connection);
            }
        }
    }
}

/// The system doesn't sleep until this is dropped, or until logind has waited for five seconds.
fn stay_awake(connection: &Connection) -> Option<OwnedFd> {
    let manager = connection.with_proxy(LOGIND_BUS, MANAGER_PATH, RPC_TIMEOUT);
    let what = ("sleep", "Krtek", "Prepares for the sleep", "delay");
    let lock = manager.method_call(MANAGER_INTERFACE, "Inhibit", what);
    lock.map(|(lock,): (OwnedFd,)| lock)
        .inspect_err(|error| log::debug!("The system will not wait before it sleeps: {error}"))
        .ok()
}

/// Every program can send a signal with this name, also straight to this connection. So the match
/// rule can't tell who it comes from.
fn owner_of(connection: &Connection, name: &str) -> Result<String, dbus::Error> {
    const BUS: &str = "org.freedesktop.DBus";
    let bus = connection.with_proxy(BUS, "/org/freedesktop/DBus", RPC_TIMEOUT);
    let (owner,) = bus.method_call(BUS, "GetNameOwner", (name,))?;
    Ok(owner)
}
