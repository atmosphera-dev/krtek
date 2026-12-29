//! When the system wakes up, as systemd-logind tells it.

use dbus::{blocking::Connection, message::MatchRule};
use std::{convert::Infallible, sync::LazyLock, thread, time::Duration};
use tokio::sync::watch;

const MANAGER_PATH: &str = "/org/freedesktop/login1";
const MANAGER_INTERFACE: &str = "org.freedesktop.login1.Manager";
const PREPARE_FOR_SLEEP: &str = "PrepareForSleep";

/// Before another try to listen, after D-Bus was not there or has gone.
const RETRY: Duration = Duration::from_secs(60);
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
    connection.add_match(rule, |(is_before,): (bool,), _, _| {
        if is_wake(is_before) {
            WAKES.send_modify(|wakes| *wakes += 1);
        }
        true
    })?;
    loop {
        connection.process(LISTEN)?;
    }
}

/// The signal comes before the sleep and after it.
fn is_wake(is_before: bool) -> bool {
    !is_before
}
