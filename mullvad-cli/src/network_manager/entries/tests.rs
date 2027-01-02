use super::*;
use crate::cmds::status::connections::Ranges;

fn mullvad(state: MullvadState, can_connect: bool) -> Mullvad {
    Mullvad {
        state,
        reason: None,
        internet_blocked: false,
        country: None,
        city: None,
        hostname: None,
        can_connect,
        can_disconnect: false,
    }
}

fn tunnel(id: &str, name: Option<&str>, protocol: Protocol) -> OwnTunnel {
    OwnTunnel {
        id: id.to_owned(),
        name: name.map(str::to_owned),
        protocol,
        enabled: true,
        state: OwnTunnelState::Connected,
        problem: None,
        ranges: Ranges::Tunnel,
        paused_on: None,
        can_connect: false,
        can_disconnect: true,
    }
}

fn line(login: Login, mullvad: Mullvad, tunnels: Vec<OwnTunnel>) -> Line {
    Line {
        format: 1,
        service: Contact::Connected,
        service_version: None,
        same_version: None,
        login: Some(login),
        lockdown_mode: Some(false),
        nothing_blocked: None,
        mullvad: Some(mullvad),
        tunnels: Some(tunnels),
    }
}

fn names(line: &Line) -> Vec<String> {
    let entries = wanted(line).unwrap().into_iter();
    entries.map(|entry| entry.name).collect()
}

#[test]
fn every_state_of_mullvad_is_on_or_off() {
    use MullvadState::*;
    for (state, is_on, is_settled) in [
        (Connected, true, true),
        (Connecting, true, false),
        (Reconnecting, true, false),
        (Blocking, true, false),
        (Blocked, true, true),
        (Failed, true, true),
        (Disconnected, false, false),
        (Disconnecting, false, false),
    ] {
        let krtek = mullvad_entry(&mullvad(state, true), Login::LoggedIn);
        let expected = Krtek {
            is_on,
            is_settled,
            refusal: None,
            can_switch_off: is_on,
        };
        assert_eq!(krtek, expected, "{state:?}");
    }
}

/// K1's rule says whether it can be switched on.
#[test]
fn without_a_login_mullvad_is_never_switched_on() {
    for login in [Login::LoggedOut, Login::Revoked] {
        let krtek = mullvad_entry(&mullvad(MullvadState::Disconnected, false), login);
        assert_eq!(krtek.refusal, Some(Refusal::Login));
    }
    let krtek = mullvad_entry(&mullvad(MullvadState::Connected, false), Login::LoggedIn);
    assert_eq!(krtek.refusal, Some(Refusal::Other));
}

#[test]
fn mullvad_has_an_entry_with_a_login_or_while_it_is_on() {
    use Login::*;
    use MullvadState::*;
    for (login, state, expected) in [
        (LoggedIn, Disconnected, true),
        (LoggedIn, Connected, true),
        (LoggedOut, Disconnected, false),
        (Revoked, Disconnected, false),
        (LoggedOut, Disconnecting, false),
        // So that "Disconnect" helps.
        (LoggedOut, Blocked, true),
        (Revoked, Blocked, true),
    ] {
        let names = names(&line(login, mullvad(state, false), vec![]));
        assert_eq!(!names.is_empty(), expected, "{login:?} {state:?}");
    }
}

#[test]
fn a_tunnel_is_on_while_it_is_enabled() {
    use OwnTunnelState::*;
    for state in [
        Unknown,
        Off,
        Connecting,
        Connected,
        Paused,
        WaitingForMullvad,
        WaitingForNetwork,
        NoKeys,
        Failed,
        Damaged,
    ] {
        for enabled in [true, false] {
            let mut tunnel = tunnel("1", None, Protocol::WireGuard);
            tunnel.enabled = enabled;
            tunnel.state = state;
            let krtek = tunnel_entry(&tunnel);
            assert_eq!(krtek.is_on, enabled, "{state:?}");
            assert_eq!(krtek.is_settled, state != Connecting, "{state:?}");
        }
    }
}

/// K1 says so of a tunnel without keys, of a damaged one and of several.
#[test]
fn a_tunnel_that_cant_be_switched_is_not_switched() {
    let mut tunnel = tunnel("1", None, Protocol::WireGuard);
    tunnel.can_disconnect = false;
    let krtek = tunnel_entry(&tunnel);
    assert_eq!(krtek.refusal, Some(Refusal::Other));
    assert!(!krtek.can_switch_off);
    tunnel.can_connect = true;
    assert_eq!(tunnel_entry(&tunnel).refusal, None);
}

#[test]
fn an_old_state_makes_no_entries() {
    for service in [Contact::Away, Contact::Silent] {
        let old = Line {
            service,
            ..line(
                Login::LoggedIn,
                mullvad(MullvadState::Connected, false),
                vec![],
            )
        };
        assert_eq!(wanted(&old), None);
    }
}

#[test]
fn equal_names_are_told_apart() {
    let tunnels = vec![
        tunnel("1", None, Protocol::WireGuard),
        tunnel("2", Some("Home"), Protocol::WireGuard),
        tunnel("3", Some(" Home "), Protocol::AmneziaWg),
        tunnel("4", Some("Home 2"), Protocol::WireGuard),
        tunnel("5", Some("  "), Protocol::AmneziaWg),
        tunnel("6", Some("Home"), Protocol::WireGuard),
        tunnel("7", Some("Mullvad"), Protocol::WireGuard),
    ];
    let off = mullvad(MullvadState::Disconnected, true);
    let expected = [
        "Krtek: Mullvad",
        "Krtek: WireGuard",
        "Krtek: Home",
        "Krtek: Home 2",
        "Krtek: Home 2 2",
        "Krtek: AmneziaWG",
        "Krtek: Home 3",
        "Krtek: Mullvad 2",
    ];
    assert_eq!(names(&line(Login::LoggedIn, off, tunnels)), expected);
}

/// People tie them to a Wi-Fi by their ID.
#[test]
fn an_entry_keeps_its_id() {
    let id = "b0b28095-1f34-48e9-b432-7844a81d7ca5";
    let uuid = |key: Key| key.uuid().to_string();
    assert_eq!(uuid(Key::Mullvad), "6b727465-6b00-4000-8000-000000000000");
    let tunnel = Key::Tunnel(id.to_owned());
    assert_eq!(uuid(tunnel), "705c0308-ce21-5ba1-ae94-c525d5abb2f4");
}

const FILE: &str = "/run/NetworkManager/system-connections/krtek.nmconnection";

fn saved(path: &str, key: &Key, name: &str) -> Saved {
    let path = OwnedObjectPath::try_from(path).unwrap();
    Saved::new(path, settings(name, key.uuid()), FILE).unwrap()
}

fn repairs_of(saved: &[Saved], stay: Stay) -> Vec<Repair> {
    let names = HashMap::from([(Key::Mullvad, ("A".to_owned(), stay))]);
    let written = HashMap::from([(Key::Mullvad, settings("A", MULLVAD))]);
    repairs(saved, &names, &written)
}

#[test]
fn only_what_is_wrong_is_repaired() {
    let update = |path: &str| Repair::Update(Key::Mullvad, path.try_into().unwrap());
    assert_eq!(repairs_of(&[], Stay::Wanted), [Repair::Add(Key::Mullvad)]);
    assert_eq!(repairs_of(&[], Stay::Ending), []);
    let right = saved("/1", &Key::Mullvad, "A");
    assert_eq!(repairs_of(&[right], Stay::Wanted), []);

    let renamed = saved("/1", &Key::Mullvad, "B");
    assert_eq!(repairs_of(&[renamed], Stay::Wanted), [update("/1")]);
    let renamed = saved("/1", &Key::Mullvad, "B");
    assert_eq!(repairs_of(&[renamed], Stay::Ending), []);

    let mut edited = saved("/1", &Key::Mullvad, "A");
    let section = edited.settings.get_mut("ipv4").unwrap();
    section.insert("dns-search".to_owned(), true.into());
    assert_eq!(repairs_of(&[edited], Stay::Wanted), [update("/1")]);

    let path = OwnedObjectPath::try_from("/1").unwrap();
    let file = "/etc/NetworkManager/system-connections/A.nmconnection";
    let on_disk = Saved::new(path, settings("A", MULLVAD), file).unwrap();
    assert_eq!(repairs_of(&[on_disk], Stay::Wanted), [update("/1")]);

    let gone = Key::Tunnel("gone".to_owned());
    let connections = [saved("/1", &Key::Mullvad, "A"), saved("/2", &gone, "C")];
    let delete = Repair::Delete("/2".try_into().unwrap());
    assert_eq!(repairs_of(&connections, Stay::Wanted), [delete]);
}

/// Of an earlier run of this program nobody knows how NetworkManager has understood it.
#[test]
fn an_entry_that_is_taken_over_is_written_once() {
    let names = HashMap::from([(Key::Mullvad, ("A".to_owned(), Stay::Wanted))]);
    let right = saved("/1", &Key::Mullvad, "A");
    let repairs = repairs(&[right], &names, &HashMap::new());
    assert!(matches!(repairs[..], [Repair::Update(..)]));
}

#[test]
fn connections_of_others_are_never_touched() {
    let mut settings = settings("A", MULLVAD);
    let path = OwnedObjectPath::try_from("/1").unwrap();
    let vpn = settings.get_mut("vpn").unwrap();
    let other = Value::from("org.freedesktop.NetworkManager.openvpn");
    vpn.insert("service-type".to_owned(), other.try_to_owned().unwrap());
    assert_eq!(Saved::new(path.clone(), settings, FILE), None);
    assert_eq!(Saved::new(path, HashMap::new(), FILE), None);
}
