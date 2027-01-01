//! Which entries there are, how they are called, and what they look like in NetworkManager.

use super::rules::{Krtek, Refusal};
use crate::cmds::status::connections::{
    Contact, Line, Login, Mullvad, MullvadState, OwnTunnel, OwnTunnelState, Protocol,
};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

/// The type of these VPNs. The program takes names on the bus below it.
pub(super) const SERVICE: &str = "org.freedesktop.NetworkManager.krtek";

/// The entries are the same after each start. The one for Mullvad has this ID.
const MULLVAD: Uuid = Uuid::from_u128(0x6b727465_6b00_4000_8000_000000000000);

/// Whose entry it is.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(super) enum Key {
    Mullvad,
    /// With the ID that the tunnel has in Krtek.
    Tunnel(String),
}

impl Key {
    pub(super) fn uuid(&self) -> Uuid {
        match self {
            Key::Mullvad => MULLVAD,
            Key::Tunnel(id) => Uuid::new_v5(&MULLVAD, id.as_bytes()),
        }
    }

    /// For the log, without names of the user.
    pub(super) fn describe(&self) -> &'static str {
        match self {
            Key::Mullvad => "Mullvad",
            Key::Tunnel(_) => "a tunnel",
        }
    }
}

/// One entry as it should be.
#[derive(Debug, PartialEq)]
pub(super) struct Wanted {
    pub key: Key,
    pub name: String,
    pub krtek: Krtek,
}

/// Nothing while the service doesn't say what there is.
pub(super) fn wanted(line: &Line) -> Option<Vec<Wanted>> {
    if line.service != Contact::Connected {
        return None;
    }
    let login = line.login?;
    let mullvad = line.mullvad.as_ref()?;
    let tunnels = line.tunnels.as_ref()?;
    let mut entries = vec![];
    let krtek = mullvad_entry(mullvad, login);
    // Off and without a login it could only fail, and a menu shows just a number then.
    if login == Login::LoggedIn || krtek.is_on {
        entries.push(Wanted {
            key: Key::Mullvad,
            name: "Krtek: Mullvad".to_owned(),
            krtek,
        });
    }
    entries.extend(tunnels.iter().map(|tunnel| Wanted {
        key: Key::Tunnel(tunnel.id.clone()),
        name: format!("Krtek: {}", tunnel_name(tunnel)),
        krtek: tunnel_entry(tunnel),
    }));
    tell_apart(&mut entries);
    Some(entries)
}

fn mullvad_entry(mullvad: &Mullvad, login: Login) -> Krtek {
    use MullvadState::*;
    let is_on = match mullvad.state {
        Connected | Connecting | Reconnecting | Blocking | Blocked | Failed => true,
        Disconnected | Disconnecting => false,
    };
    let refusal = match login {
        Login::LoggedIn => Refusal::Other,
        Login::LoggedOut | Login::Revoked => Refusal::Login,
    };
    Krtek {
        is_on,
        is_settled: matches!(mullvad.state, Connected | Blocked | Failed),
        refusal: (!mullvad.can_connect).then_some(refusal),
        // Also on the way to an error, where `can_disconnect` waits for the error.
        can_switch_off: is_on,
    }
}

fn tunnel_entry(tunnel: &OwnTunnel) -> Krtek {
    Krtek {
        is_on: tunnel.enabled,
        is_settled: tunnel.state != OwnTunnelState::Connecting,
        refusal: (!tunnel.can_connect).then_some(Refusal::Other),
        can_switch_off: tunnel.can_disconnect,
    }
}

fn tunnel_name(tunnel: &OwnTunnel) -> &str {
    match (tunnel.name.as_deref(), tunnel.protocol) {
        (Some(name), _) if !name.trim().is_empty() => name.trim(),
        (_, Protocol::WireGuard) => "WireGuard",
        (_, Protocol::AmneziaWg) => "AmneziaWG",
    }
}

/// Of equal names the second one gets " 2".
fn tell_apart(entries: &mut [Wanted]) {
    let mut names = HashSet::new();
    for entry in entries {
        let name = entry.name.clone();
        let mut number = 1;
        while !names.insert(entry.name.clone()) {
            number += 1;
            entry.name = format!("{name} {number}");
        }
    }
}

/// A saved connection as NetworkManager has it: sections with values.
pub(super) type Settings = HashMap<String, HashMap<String, OwnedValue>>;

/// NetworkManager gets a switch and a lamp, but no address, route or DNS server.
pub(super) fn settings(name: &str, uuid: Uuid) -> Settings {
    let ip = || {
        section([
            ("method", "auto".into()),
            ("never-default", true.into()),
            ("ignore-auto-dns", true.into()),
            ("ignore-auto-routes", true.into()),
            // Otherwise it adds a route to the gateway, and it insists on having one.
            ("auto-route-ext-gw", 0_i32.into()),
        ])
    };
    let connection = section([
        ("id", name.into()),
        ("uuid", uuid.to_string().into()),
        ("type", "vpn".into()),
        ("autoconnect", false.into()),
    ]);
    let vpn = section([
        ("service-type", SERVICE.into()),
        // It stays when the network changes.
        ("persistent", true.into()),
    ]);
    let sections = [
        ("connection", connection),
        ("vpn", vpn),
        ("ipv4", ip()),
        ("ipv6", ip()),
    ];
    sections
        .map(|(name, values)| (name.to_owned(), values))
        .into()
}

fn section<const N: usize>(values: [(&str, Value<'_>); N]) -> HashMap<String, OwnedValue> {
    let owned = |value: Value<'_>| {
        let value = value.try_to_owned();
        value.expect("only file descriptors can't be copied")
    };
    values
        .map(|(name, value)| (name.to_owned(), owned(value)))
        .into()
}

/// A saved connection of the type of these entries.
#[derive(Debug, PartialEq)]
pub(super) struct Saved {
    pub path: OwnedObjectPath,
    pub uuid: Option<Uuid>,
    pub settings: Settings,
    pub is_on_disk: bool,
}

impl Saved {
    /// Nothing if it is a connection of somebody else.
    pub(super) fn new(path: OwnedObjectPath, mut settings: Settings, file: &str) -> Option<Self> {
        let text = |section: &str, name: &str| {
            let value = settings.get(section)?.get(name)?;
            value.downcast_ref::<&str>().ok().map(str::to_owned)
        };
        if text("vpn", "service-type")? != SERVICE {
            return None;
        }
        let uuid = text("connection", "uuid").and_then(|uuid| uuid.parse().ok());
        forget_use(&mut settings);
        Some(Saved {
            path,
            uuid,
            settings,
            is_on_disk: !file.is_empty() && !file.starts_with("/run/"),
        })
    }
}

/// The time of the last use is not a setting.
pub(super) fn forget_use(settings: &mut Settings) {
    if let Some(connection) = settings.get_mut("connection") {
        connection.remove("timestamp");
    }
}

/// What has to be done with the saved connections.
#[derive(Debug, PartialEq)]
pub(super) enum Repair {
    Add(Key),
    Update(Key, OwnedObjectPath),
    Delete(OwnedObjectPath),
}

/// An entry that is on its way out is left alone, or a menu would report a failure.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Stay {
    Wanted,
    Ending,
}

/// Compares what is saved with the names that it should have. `written` is what NetworkManager made
/// of it when this program wrote it.
pub(super) fn repairs(
    saved: &[Saved],
    names: &HashMap<Key, (String, Stay)>,
    written: &HashMap<Key, Settings>,
) -> Vec<Repair> {
    let mut missing: Vec<_> = names
        .iter()
        .filter(|(_, (_, stay))| *stay == Stay::Wanted)
        .map(|(key, _)| key)
        .collect();
    missing.sort();
    let mut repairs = vec![];
    for connection in saved {
        let owner = names
            .iter()
            .find(|(key, _)| connection.uuid == Some(key.uuid()));
        let Some((key, (name, stay))) = owner else {
            // Of a tunnel that is gone, or a copy that somebody has made.
            repairs.push(Repair::Delete(connection.path.clone()));
            continue;
        };
        missing.retain(|other| *other != key);
        let is_right = !connection.is_on_disk
            && has_all(&connection.settings, &settings(name, key.uuid()))
            && written.get(key) == Some(&connection.settings);
        if *stay == Stay::Wanted && !is_right {
            repairs.push(Repair::Update(key.clone(), connection.path.clone()));
        }
    }
    repairs.extend(missing.into_iter().cloned().map(Repair::Add));
    repairs
}

fn has_all(settings: &Settings, wanted: &Settings) -> bool {
    wanted.iter().all(|(section, values)| {
        let there = settings.get(section);
        let mut values = values.iter();
        there.is_some_and(|there| values.all(|(name, value)| there.get(name) == Some(value)))
    })
}

#[cfg(test)]
mod tests;
