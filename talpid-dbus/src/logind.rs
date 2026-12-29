//! When the system wakes up, as systemd-logind tells it.

use dbus::{blocking::Connection, message::MatchRule};
use std::{
    convert::Infallible,
    sync::{LazyLock, mpsc},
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

fn listen_for_ever() {
    let mut is_told = false;
    loop {
        let Err(error) = listen();
        if !std::mem::replace(&mut is_told, true) {
            log::info!("systemd-logind can't tell when the system wakes up: {error}");
        }
        thread::sleep(RETRY);
    }
}

/// Over a connection of its own, since it waits all the time.
fn listen() -> Result<Infallible, dbus::Error> {
    let connection = Connection::new_system()?;
    let rule = MatchRule::new_signal(MANAGER_INTERFACE, PREPARE_FOR_SLEEP).with_path(MANAGER_PATH);
    let (wake, senders) = mpsc::channel();
    connection.add_match(rule, move |(is_before,): (bool,), _, message| {
        if is_wake(is_before) {
            let sender = message.sender().map(|sender| sender.to_string());
            let _ = wake.send(sender);
        }
        true
    })?;
    loop {
        connection.process(LISTEN)?;
        for sender in senders.try_iter() {
            // Without an owner it can't be from there.
            if sender.is_some() && sender == owner_of(&connection, LOGIND_BUS).ok() {
                WAKES.send_modify(|wakes| *wakes += 1);
            }
        }
    }
}

/// Every program can send a signal with this name, also straight to this connection. So the match
/// rule can't tell who it comes from.
fn owner_of(connection: &Connection, name: &str) -> Result<String, dbus::Error> {
    const BUS: &str = "org.freedesktop.DBus";
    let bus = connection.with_proxy(BUS, "/org/freedesktop/DBus", RPC_TIMEOUT);
    let (owner,) = bus.method_call(BUS, "GetNameOwner", (name,))?;
    Ok(owner)
}

/// The signal comes before the sleep and after it.
fn is_wake(is_before: bool) -> bool {
    !is_before
}
