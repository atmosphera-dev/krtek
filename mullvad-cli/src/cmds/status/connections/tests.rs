use super::*;
use crate::cmds::wireguard::test_tunnel;
use futures::channel::mpsc::{self, UnboundedReceiver, UnboundedSender};
use mullvad_management_interface::{Status, types};
use mullvad_types::{
    device::{AccountAndDevice, Device, DeviceEvent, DeviceEventCause},
    settings::local_network_access::{
        LocalNetworkAccess, SsidIdentity,
        home_tunnel::{HomeAmnezia, HomeTunnel},
        status::UnprotectedReason,
    },
};
use serde_json::{Value, json};
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
};
use talpid_types::{
    net::{Endpoint, TransportProtocol, TunnelEndpoint, wireguard::PublicKey},
    tunnel::{ErrorState, FirewallPolicyError, ParameterGenerationError},
};

const ACCOUNT: &str = "1234123412341234";

fn location() -> GeoIpLocation {
    GeoIpLocation {
        latitude: 37.3,
        longitude: -121.9,
        ipv4: Some("198.51.100.7".parse().unwrap()),
        ipv6: None,
        mullvad_exit_ip: true,
        hostname: Some("us-sjc-wg-508".into()),
        city: Some("San Jose, CA".into()),
        country: "USA".into(),
        entry_hostname: None,
        entry_city: None,
        entry_country: None,
    }
}

fn endpoint() -> TunnelEndpoint {
    let address: std::net::IpAddr = "203.0.113.5".parse().unwrap();
    TunnelEndpoint {
        endpoint: Endpoint::new(address, 51820, TransportProtocol::Udp),
        quantum_resistant: true,
        obfuscation: None,
        entry_endpoint: None,
        tunnel_interface: Some("krtek-mullvad".into()),
        daita: false,
    }
}

fn connected() -> TunnelState {
    TunnelState::Connected {
        endpoint: endpoint(),
        location: Some(location()),
        feature_indicators: Default::default(),
    }
}

fn connecting() -> TunnelState {
    TunnelState::Connecting {
        endpoint: endpoint(),
        location: Some(location()),
        feature_indicators: Default::default(),
    }
}

fn disconnected(locked_down: bool) -> TunnelState {
    TunnelState::Disconnected {
        location: Some(location()),
        locked_down,
    }
}

fn error(cause: ErrorStateCause) -> TunnelState {
    TunnelState::Error(ErrorState::new(cause, None))
}

fn logged_in() -> DeviceState {
    let device = Device {
        id: "aaaaaaaa-0000-4000-8000-000000000001".into(),
        name: "happy mole".into(),
        pubkey: PublicKey::from([7; 32]),
        hijack_dns: false,
        created: Default::default(),
    };
    DeviceState::LoggedIn(AccountAndDevice::new(ACCOUNT.into(), device))
}

/// As they come from the service.
fn settings_with(saved: types::LocalNetworkAccess, lockdown_mode: bool) -> SettingsRead {
    let mut settings = types::Settings::from(&mullvad_types::settings::Settings::default());
    settings.local_network_access = Some(saved);
    settings.lockdown_mode = lockdown_mode;
    SettingsRead::try_from(settings).unwrap()
}

fn saved(tunnels: Vec<HomeTunnel>) -> SettingsRead {
    let policy = LocalNetworkAccess {
        home_tunnels: tunnels,
        ..Default::default()
    };
    settings_with((&policy).into(), false)
}

fn numbered_tunnel(number: u128, enabled: bool) -> HomeTunnel {
    HomeTunnel {
        id: uuid::Uuid::from_u128(number),
        enabled,
        ..test_tunnel()
    }
}

fn status(revision: u64, state: HomeTunnelState) -> HomeTunnelStatus {
    HomeTunnelStatus {
        revision,
        state,
        problem: None,
        network: None,
    }
}

fn handshake() -> HomeTunnelState {
    HomeTunnelState::Connected {
        last_handshake_unix_seconds: 1,
    }
}

fn local() -> LocalNetworkStatus {
    LocalNetworkStatus::from_observation(&Default::default(), None)
}

fn paused(network: GroupNetwork, range: Option<&str>) -> HomeTunnelState {
    HomeTunnelState::PausedByCondition {
        reason: HomePauseReason::MatchingGroup(HomeConditionGroup {
            network,
            cidr: range.map(|range| range.parse().unwrap()),
        }),
    }
}

/// Mullvad and one tunnel are connected.
fn answers() -> Answers {
    Answers {
        version: mullvad_version::VERSION.into(),
        tunnel: connected(),
        device: logged_in(),
        settings: Settings::from(&saved(vec![numbered_tunnel(1, true)])),
        home_tunnel: status(5, handshake()),
        local: local(),
    }
}

fn line_of(answers: Answers) -> Value {
    let mut reading = Reading::default();
    reading.take_answers(answers);
    json_of(connections_line(Contact::Connected, &reading))
}

fn json_of(line: Option<Line>) -> Value {
    serde_json::to_value(line.expect("a line")).unwrap()
}

/// What is said about the tunnels with these settings and this report.
fn tunnels_of(settings: SettingsRead, state: HomeTunnelState) -> Value {
    line_of(Answers {
        settings: Settings::from(&settings),
        home_tunnel: status(5, state),
        ..answers()
    })["tunnels"]
        .take()
}

#[test]
fn the_whole_line_is_as_it_is_described() {
    let mut paused_at_home = answers();
    paused_at_home.home_tunnel.state = paused(GroupNetwork::Ethernet, Some("10.4.0.0/16"));
    paused_at_home.local.ranges_direct = true;
    let expected = json!({
        "format": 1,
        "service": "connected",
        "service_version": mullvad_version::VERSION,
        "same_version": true,
        "login": "logged_in",
        "lockdown_mode": false,
        "nothing_blocked": null,
        "mullvad": {
            "state": "connected",
            "reason": null,
            "internet_blocked": false,
            "country": "USA",
            "city": "San Jose, CA",
            "hostname": "us-sjc-wg-508",
            "can_connect": false,
            "can_disconnect": true,
        },
        "tunnels": [{
            "id": "00000000-0000-0000-0000-000000000001",
            "name": null,
            "protocol": "wireguard",
            "enabled": true,
            "state": "paused",
            "problem": null,
            "ranges": "direct",
            "paused_on": {"network": "ethernet", "wifi_name": null, "range": "10.4.0.0/16"},
            "can_connect": false,
            "can_disconnect": true,
        }],
    });
    assert_eq!(line_of(paused_at_home), expected);
}

#[test]
fn nothing_secret_is_in_it() {
    let text = line_of(answers()).to_string();
    for secret in [
        ACCOUNT,
        "happy mole",
        "203.0.113.5",
        "198.51.100.7",
        "2001:db8::1",
        "51820",
        "192.168.50.0",
        "krtek-mullvad",
    ] {
        assert!(!text.contains(secret), "{secret} in {text}");
    }
}

#[test]
fn there_is_no_line_before_everything_has_been_read() {
    let forget: [fn(&mut Reading); 6] = [
        |reading| reading.version = None,
        |reading| reading.tunnel = None,
        |reading| reading.login = None,
        |reading| reading.settings = None,
        |reading| reading.home_tunnel = None,
        |reading| reading.local = None,
    ];
    for forget in forget {
        let mut reading = Reading::default();
        reading.take_answers(answers());
        assert!(connections_line(Contact::Connected, &reading).is_some());
        forget(&mut reading);
        assert_eq!(connections_line(Contact::Connected, &reading), None);
    }
}

#[test]
fn an_old_state_is_never_said_without_the_service() {
    let mut reading = Reading::default();
    reading.take_answers(answers());
    for (contact, word) in [(Contact::Away, "away"), (Contact::Silent, "silent")] {
        let expected = json!({
            "format": 1, "service": word, "service_version": null, "same_version": null,
            "login": null, "lockdown_mode": null, "nothing_blocked": null, "mullvad": null,
            "tunnels": null,
        });
        assert_eq!(json_of(connections_line(contact, &reading)), expected);
    }
}

#[test]
fn every_state_of_mullvad_has_its_word_and_its_actions() {
    use ErrorStateCause::*;
    let failed = TunnelState::Error(ErrorState::new(
        SetDnsError,
        Some(FirewallPolicyError::Generic),
    ));
    let no_relay = ParameterGenerationError::NoMatchingRelay;
    let after = TunnelState::Disconnecting;
    // State, reason, internet_blocked, can_connect with a login, can_disconnect
    for (tunnel, word, reason, is_blocked, connect, disconnect) in [
        (
            disconnected(false),
            "disconnected",
            None,
            false,
            true,
            false,
        ),
        (disconnected(true), "disconnected", None, true, true, false),
        (connecting(), "connecting", None, false, false, true),
        (connected(), "connected", None, false, false, true),
        (
            after(ActionAfterDisconnect::Nothing),
            "disconnecting",
            None,
            false,
            true,
            false,
        ),
        (
            after(ActionAfterDisconnect::Block),
            "blocking",
            None,
            false,
            true,
            false,
        ),
        (
            after(ActionAfterDisconnect::Reconnect),
            "reconnecting",
            None,
            false,
            false,
            true,
        ),
        (failed, "failed", Some("set_dns_error"), false, true, true),
        (
            error(IsOffline),
            "blocked",
            Some("is_offline"),
            true,
            true,
            true,
        ),
        (
            error(AuthFailed(Some("[EXPIRED_ACCOUNT]".into()))),
            "blocked",
            Some("auth_failed"),
            true,
            true,
            true,
        ),
        (
            error(Ipv6Unavailable),
            "blocked",
            Some("ipv6_unavailable"),
            true,
            true,
            true,
        ),
        (
            error(StartTunnelError),
            "blocked",
            Some("start_tunnel_error"),
            true,
            true,
            true,
        ),
        (
            error(TunnelParameterError(no_relay)),
            "blocked",
            Some("tunnel_parameter_error"),
            true,
            true,
            true,
        ),
        (
            error(SetFirewallPolicyError(FirewallPolicyError::Generic)),
            "blocked",
            Some("set_firewall_policy_error"),
            true,
            true,
            true,
        ),
    ] {
        for (device, login) in [
            (logged_in(), "logged_in"),
            (DeviceState::LoggedOut, "logged_out"),
            (DeviceState::Revoked, "revoked"),
        ] {
            let line = line_of(Answers {
                tunnel: tunnel.clone(),
                device,
                ..answers()
            });
            let mullvad = &line["mullvad"];
            assert_eq!(line["login"], login);
            assert_eq!(mullvad["state"], word);
            assert_eq!(mullvad["reason"], json!(reason), "{word}");
            assert_eq!(mullvad["internet_blocked"], is_blocked, "{word}");
            // `krtek connect` would only block the internet without a login.
            assert_eq!(
                mullvad["can_connect"],
                connect && login == "logged_in",
                "{word} {login}"
            );
            assert_eq!(mullvad["can_disconnect"], disconnect, "{word}");
        }
    }
}

#[test]
fn the_place_is_the_one_of_the_server_and_never_the_users_own() {
    for (tunnel, has_place) in [
        (connected(), true),
        (connecting(), true),
        (disconnected(false), false),
        (disconnected(true), false),
        (error(ErrorStateCause::IsOffline), false),
    ] {
        let line = line_of(Answers {
            tunnel,
            ..answers()
        });
        for field in ["country", "city", "hostname"] {
            assert_eq!(line["mullvad"][field].is_string(), has_place, "{line}");
        }
    }
}

#[test]
fn lockdown_mode_and_a_missing_firewall_are_said() {
    let locked = settings_with(Default::default(), true);
    let line = line_of(Answers {
        settings: Settings::from(&locked),
        ..answers()
    });
    assert_eq!(line["lockdown_mode"], true);
    for (problem, word) in [
        (MullvadTableProblem::Refused, "refused"),
        (MullvadTableProblem::OwnedByAnother, "owned_by_another"),
    ] {
        let mut answers = answers();
        answers.local.mullvad_table = Some(problem);
        assert_eq!(line_of(answers)["nothing_blocked"], word);
    }
}

#[test]
fn another_version_of_the_service_is_noticed() {
    let line = line_of(Answers {
        version: "2020.1".into(),
        ..answers()
    });
    assert_eq!(line["service_version"], "2020.1");
    assert_eq!(line["same_version"], false);
}

#[test]
fn without_a_tunnel_the_list_is_empty() {
    assert_eq!(
        tunnels_of(saved(vec![]), HomeTunnelState::Inactive),
        json!([])
    );
}

#[test]
fn every_state_of_a_tunnel_has_its_word_and_its_actions() {
    use HomeTunnelState::*;
    let no_match = PausedByCondition {
        reason: HomePauseReason::NoMatch,
    };
    // State while it is on, while it is off, and whether it can be turned on
    for (state, on, off, can_run) in [
        (Inactive, "off", "off", true),
        (Connecting, "connecting", "off", true),
        (handshake(), "connected", "off", true),
        (CarrierFailed, "failed", "off", true),
        (WaitingForMullvad, "waiting_for_mullvad", "off", true),
        (WaitingForNetwork, "waiting_for_network", "off", true),
        (no_match, "paused", "off", true),
        (CredentialsUnavailable, "no_keys", "no_keys", false),
    ] {
        for (enabled, word) in [(true, on), (false, off)] {
            let tunnels = tunnels_of(saved(vec![numbered_tunnel(1, enabled)]), state.clone());
            assert_eq!(tunnels.as_array().unwrap().len(), 1);
            let tunnel = &tunnels[0];
            assert_eq!(tunnel["enabled"], enabled);
            assert_eq!(tunnel["state"], word);
            assert_eq!(tunnel["can_connect"], !enabled && can_run, "{state:?}");
            assert_eq!(tunnel["can_disconnect"], enabled, "{state:?}");
            assert_eq!(tunnel["paused_on"], Value::Null);
        }
    }
}

#[test]
fn a_tunnel_with_amneziawg_says_so() {
    let amnezia = HomeAmnezia {
        parameters: "Jc = 4\nJmin = 40\nJmax = 70".into(),
        header_protection: false,
    };
    let tunnel = HomeTunnel {
        amnezia: Some(amnezia),
        ..numbered_tunnel(1, true)
    };
    let tunnels = tunnels_of(saved(vec![tunnel]), handshake());
    assert_eq!(tunnels[0]["protocol"], "amneziawg");
    assert_eq!(tunnels[0]["state"], "connected");
    assert!(!tunnels.to_string().contains("Jc"));
}

/// The service reports one state without saying whose, and the commands take no id.
#[test]
fn of_several_tunnels_nothing_is_claimed_that_the_service_has_not_said() {
    let amnezia = Some(HomeAmnezia::default());
    let settings = || {
        let second = HomeTunnel {
            amnezia: amnezia.clone(),
            ..numbered_tunnel(2, false)
        };
        saved(vec![numbered_tunnel(1, true), second])
    };
    for state in [
        HomeTunnelState::Inactive,
        handshake(),
        HomeTunnelState::CredentialsUnavailable,
    ] {
        let tunnels = tunnels_of(settings(), state);
        for (index, (enabled, protocol)) in [(true, "wireguard"), (false, "amneziawg")]
            .into_iter()
            .enumerate()
        {
            let expected = json!({
                "id": format!("00000000-0000-0000-0000-00000000000{}", index + 1),
                "name": null, "protocol": protocol, "enabled": enabled, "state": "unknown",
                "problem": null, "ranges": "unknown", "paused_on": null,
                "can_connect": false, "can_disconnect": false,
            });
            assert_eq!(tunnels[index], expected);
        }
        assert_eq!(tunnels.as_array().unwrap().len(), 2);
    }
    let mut answers = Answers {
        settings: Settings::from(&settings()),
        ..answers()
    };
    answers.local.unprotected = Some(UnprotectedReason::Interrupted);
    assert_eq!(line_of(answers)["tunnels"][1]["ranges"], "unprotected");
}

#[test]
fn a_damaged_tunnel_can_only_be_turned_off() {
    for enabled in [true, false] {
        let mut tunnel = numbered_tunnel(1, enabled);
        tunnel.routed_prefixes = vec!["0.0.0.0/0".parse().unwrap()];
        let tunnels = tunnels_of(saved(vec![tunnel]), HomeTunnelState::Inactive);
        assert_eq!(tunnels[0]["state"], "damaged");
        assert_eq!(tunnels[0]["can_connect"], false);
        assert_eq!(tunnels[0]["can_disconnect"], enabled);
    }
}

#[test]
fn a_tunnel_in_settings_that_cant_be_read_is_still_listed() {
    let mut wire = types::LocalNetworkAccess::from(&LocalNetworkAccess {
        home_tunnels: vec![numbered_tunnel(1, false)],
        ..Default::default()
    });
    wire.rules = vec![Default::default()];
    let settings = settings_with(wire, false);
    assert!(settings.local_network_access.policy.is_none());
    let tunnels = tunnels_of(settings, HomeTunnelState::Inactive);
    assert_eq!(tunnels[0]["id"], "00000000-0000-0000-0000-000000000001");
    assert_eq!(tunnels[0]["state"], "off");
    // The command could not change it.
    assert_eq!(tunnels[0]["can_connect"], false);
}

#[test]
fn the_ranges_are_never_said_to_be_safer_than_they_are() {
    let of = |state, direct, unprotected: bool| {
        let mut answers = answers();
        answers.home_tunnel.state = state;
        answers.local.ranges_direct = direct;
        answers.local.unprotected = unprotected.then_some(UnprotectedReason::Interrupted);
        line_of(answers)["tunnels"][0]["ranges"].take()
    };
    let paused = || paused(GroupNetwork::AnyWifi, None);
    assert_eq!(of(handshake(), false, false), "tunnel");
    assert_eq!(of(paused(), false, false), "blocked");
    assert_eq!(of(HomeTunnelState::Connecting, false, false), "blocked");
    assert_eq!(of(paused(), true, false), "direct");
    assert_eq!(of(handshake(), true, false), "direct");
    for state in [handshake(), paused()] {
        assert_eq!(of(state, true, true), "unprotected");
    }
}

#[test]
fn the_group_that_pauses_is_named() {
    let named = |bytes: &[u8]| GroupNetwork::Wifi(SsidIdentity::from_bytes(bytes.into()).unwrap());
    let one = || saved(vec![numbered_tunnel(1, true)]);
    for (network, range, expected) in [
        (
            GroupNetwork::Any,
            Some("10.4.0.0/16"),
            json!(["any", null, "10.4.0.0/16"]),
        ),
        (GroupNetwork::AnyWifi, None, json!(["wifi", null, null])),
        (
            named(b"Home"),
            Some("10.4.0.0/16"),
            json!(["wifi", "Home", "10.4.0.0/16"]),
        ),
        (
            named(b"\xffcafe"),
            None,
            json!(["wifi", "(bytes ff63616665)", null]),
        ),
        (
            GroupNetwork::Ethernet,
            None,
            json!(["ethernet", null, null]),
        ),
    ] {
        let tunnels = tunnels_of(one(), paused(network, range));
        let paused_on = &tunnels[0]["paused_on"];
        let found = json!([
            paused_on["network"],
            paused_on["wifi_name"],
            paused_on["range"]
        ]);
        assert_eq!(found, expected);
    }
    // One that is off has no reason to be paused.
    let off = saved(vec![numbered_tunnel(1, false)]);
    let tunnels = tunnels_of(off, paused(GroupNetwork::Ethernet, None));
    assert_eq!(tunnels[0]["paused_on"], Value::Null);
}

#[test]
fn a_problem_is_said_only_while_the_tunnel_tries() {
    use HomeTunnelProblem::*;
    let of = |problem, state, enabled| {
        let mut answers = answers();
        answers.settings = Settings::from(&saved(vec![numbered_tunnel(1, enabled)]));
        answers.home_tunnel = HomeTunnelStatus {
            problem: Some(problem),
            ..status(5, state)
        };
        line_of(answers)["tunnels"][0]["problem"].take()
    };
    for (problem, word) in [
        (KeysUnreadable, "keys_unreadable"),
        (ServerNotFound, "server_not_found"),
        (NoNetwork, "no_network"),
        (NoAnswer, "no_answer"),
        (SystemRefused, "system_refused"),
        (ConfigurationUnusable, "configuration_unusable"),
        (MullvadNotConnected, "mullvad_not_connected"),
    ] {
        for state in [HomeTunnelState::Connecting, HomeTunnelState::CarrierFailed] {
            assert_eq!(of(problem, state.clone(), true), word);
            assert_eq!(of(problem, state, false), Value::Null);
        }
        assert_eq!(of(problem, handshake(), true), Value::Null);
    }
}

#[test]
fn an_event_beats_an_answer_that_was_asked_for_before_it() {
    let mut reading = Reading::default();
    for event in [
        DaemonEvent::TunnelState(disconnected(true)),
        DaemonEvent::Settings(Box::new(settings_with(Default::default(), true))),
        device_event(DeviceState::LoggedOut),
        DaemonEvent::LocalNetworkStatus(LocalNetworkStatus {
            ranges_direct: true,
            ..local()
        }),
        DaemonEvent::HomeTunnelStatus(status(6, HomeTunnelState::Connecting)),
    ] {
        reading.take_event(event).unwrap();
    }
    reading.take_answers(answers());
    assert_eq!(
        mullvad_state(reading.tunnel.as_ref().unwrap()),
        MullvadState::Disconnected
    );
    assert!(reading.settings.unwrap().lockdown_mode);
    assert_eq!(reading.login, Some(Login::LoggedOut));
    assert!(reading.local.unwrap().ranges_direct);
    assert_eq!(
        reading.home_tunnel.unwrap().state,
        HomeTunnelState::Connecting
    );
}

/// The event about it can still be on its way, and without listening nobody waits for that.
#[test]
fn of_an_event_and_an_answer_about_the_network_the_newer_one_counts() {
    let status = |revision, ranges_direct| LocalNetworkStatus {
        revision,
        ranges_direct,
        ..local()
    };
    for (event, answer, is_of_the_answer) in [(5, 6, true), (5, 5, false), (6, 5, false)] {
        let mut reading = Reading::default();
        let event = DaemonEvent::LocalNetworkStatus(status(event, false));
        reading.take_event(event).unwrap();
        reading.take_answers(Answers {
            local: status(answer, true),
            ..answers()
        });
        assert_eq!(reading.local.unwrap().ranges_direct, is_of_the_answer);
    }
}

#[test]
fn an_older_status_changes_nothing() {
    let mut reading = Reading::default();
    reading.take_answers(answers());
    for revision in [4, 5] {
        let event = DaemonEvent::HomeTunnelStatus(status(revision, HomeTunnelState::Inactive));
        reading.take_event(event).unwrap();
        assert_eq!(reading.home_tunnel.as_ref().unwrap().state, handshake());
    }
    let local_event = |revision, ranges_direct| {
        DaemonEvent::LocalNetworkStatus(LocalNetworkStatus {
            revision,
            ranges_direct,
            ..local()
        })
    };
    // This one repeats a revision when only details have changed.
    for (revision, is_direct, expected) in [(7, true, true), (6, false, true), (7, false, false)] {
        reading
            .take_event(local_event(revision, is_direct))
            .unwrap();
        assert_eq!(reading.local.as_ref().unwrap().ranges_direct, expected);
    }
}

fn device_event(new_state: DeviceState) -> DaemonEvent {
    DaemonEvent::Device(DeviceEvent {
        cause: DeviceEventCause::Updated,
        new_state,
    })
}

/// The state of the tunnel is asked for between two looks at the settings.
const BOTH: [&str; 3] = ["settings", "question", "settings"];
const FIRST_CALLS: [&str; 6] = [
    "connect", "events", "version", "settings", "question", "settings",
];

type Events = UnboundedSender<RpcResult<DaemonEvent>>;

/// A service that does what the test tells it to.
#[derive(Default)]
struct Stage {
    /// What the next connections run into. After these there is no service.
    tries: RefCell<VecDeque<Try>>,
    calls: RefCell<Vec<&'static str>>,
    is_frozen: Cell<bool>,
    /// The settings and the state of the tunnel after a change.
    settings: RefCell<Option<SettingsRead>>,
    home_tunnel: RefCell<Option<HomeTunnelStatus>>,
    lines: RefCell<Vec<(u64, Value)>>,
}

enum Try {
    Refused,
    Hangs,
    Works(UnboundedReceiver<RpcResult<DaemonEvent>>),
}

struct Fake<'a> {
    stage: &'a Stage,
    events: Option<UnboundedReceiver<RpcResult<DaemonEvent>>>,
}

impl Stage {
    /// The next connection works. The sender ends it.
    fn add_service(&self) -> Events {
        let (sender, receiver) = mpsc::unbounded();
        self.tries.borrow_mut().push_back(Try::Works(receiver));
        sender
    }

    fn add(&self, tries: impl IntoIterator<Item = Try>) {
        self.tries.borrow_mut().extend(tries);
    }

    async fn connect(&self) -> RpcResult<Fake<'_>> {
        self.calls.borrow_mut().push("connect");
        let next = self.tries.borrow_mut().pop_front();
        match next.unwrap_or(Try::Refused) {
            Try::Refused => Err(no_service()),
            Try::Hangs => std::future::pending().await,
            Try::Works(events) => Ok(Fake {
                stage: self,
                events: Some(events),
            }),
        }
    }

    /// The service has this tunnel now, and its state is a new one.
    fn change_tunnel(&self, tunnel: HomeTunnel) -> RpcResult<DaemonEvent> {
        *self.home_tunnel.borrow_mut() = Some(status(6, HomeTunnelState::Connecting));
        self.change_settings(tunnel)
    }

    /// The event can come later than the answers to questions after the change.
    fn change_settings(&self, tunnel: HomeTunnel) -> RpcResult<DaemonEvent> {
        let settings = saved(vec![tunnel]);
        *self.settings.borrow_mut() = Some(settings.clone());
        Ok(DaemonEvent::Settings(Box::new(settings)))
    }

    /// Number and state of the tunnel in each line.
    fn tunnels(&self) -> Vec<(u128, String)> {
        let lines = self.lines.borrow();
        let tunnels = lines.iter().filter_map(|(_, line)| line["tunnels"].get(0));
        let tunnels = tunnels.map(|tunnel| {
            let id: uuid::Uuid = tunnel["id"].as_str().unwrap().parse().unwrap();
            (id.as_u128(), tunnel["state"].as_str().unwrap().to_owned())
        });
        tunnels.collect()
    }

    async fn show(&self, listen: bool) -> Result<()> {
        let output = Recorder {
            stage: self,
            started: Instant::now(),
            text: vec![],
        };
        self.show_to(output, listen).await
    }

    async fn show_to(&self, output: impl Write, listen: bool) -> Result<()> {
        let hour = Duration::from_secs(3600);
        let run = show(async || self.connect().await, listen, output);
        timeout(hour, run).await.expect("it goes on for ever")
    }

    /// Second and state of each line: the one of Mullvad, or of the service if that is not there.
    fn lines(&self) -> Vec<(u64, String)> {
        let word = |line: &Value| {
            let state = &line["mullvad"]["state"];
            let word = state.as_str().or(line["service"].as_str());
            word.unwrap().to_owned()
        };
        let lines = self.lines.borrow();
        lines.iter().map(|(at, line)| (*at, word(line))).collect()
    }
}

impl Fake<'_> {
    async fn thawed(&self) {
        while self.stage.is_frozen.get() {
            sleep(Duration::from_secs(1)).await;
        }
    }
}

impl Service for Fake<'_> {
    type Events = UnboundedReceiver<RpcResult<DaemonEvent>>;

    async fn events(&mut self) -> RpcResult<Self::Events> {
        self.stage.calls.borrow_mut().push("events");
        Ok(self.events.take().expect("subscribed once"))
    }

    async fn version(&mut self) -> RpcResult<String> {
        self.stage.calls.borrow_mut().push("version");
        self.thawed().await;
        Ok(answers().version)
    }

    async fn tunnel_state(&mut self) -> RpcResult<TunnelState> {
        Ok(answers().tunnel)
    }

    async fn device(&mut self) -> RpcResult<DeviceState> {
        Ok(answers().device)
    }

    async fn settings(&mut self) -> RpcResult<SettingsRead> {
        self.stage.calls.borrow_mut().push("settings");
        self.thawed().await;
        let changed = self.stage.settings.borrow().clone();
        Ok(changed.unwrap_or_else(|| saved(vec![numbered_tunnel(1, true)])))
    }

    async fn local_network_status(&mut self) -> RpcResult<LocalNetworkStatus> {
        Ok(answers().local)
    }

    async fn home_tunnel_status(&mut self) -> RpcResult<HomeTunnelStatus> {
        self.stage.calls.borrow_mut().push("question");
        self.thawed().await;
        // The answer takes its time.
        sleep(Duration::from_millis(100)).await;
        let changed = self.stage.home_tunnel.borrow().clone();
        Ok(changed.unwrap_or_else(|| answers().home_tunnel))
    }
}

/// Notes when each line was written.
struct Recorder<'a> {
    stage: &'a Stage,
    started: Instant,
    text: Vec<u8>,
}

impl Write for Recorder<'_> {
    fn write(&mut self, text: &[u8]) -> io::Result<usize> {
        self.text.write(text)
    }

    fn flush(&mut self) -> io::Result<()> {
        let text = String::from_utf8(std::mem::take(&mut self.text)).unwrap();
        let line = text.strip_suffix('\n').expect("a whole line");
        assert!(!line.contains('\n'));
        let line = (
            self.started.elapsed().as_secs(),
            serde_json::from_str(line).unwrap(),
        );
        self.stage.lines.borrow_mut().push(line);
        Ok(())
    }
}

fn no_service() -> RpcError {
    Status::unavailable("gone").into()
}

async fn seconds(number: u64) {
    sleep(Duration::from_secs(number)).await;
}

fn tunnel_event(state: TunnelState) -> RpcResult<DaemonEvent> {
    Ok(DaemonEvent::TunnelState(state))
}

/// The clock of these tests goes forward by itself whenever nothing else is left to do. So the seconds
/// tell what comes after what, and say nothing about speed.
fn at<const N: usize>(lines: [(u64, &str); N]) -> Vec<(u64, String)> {
    lines.map(|(at, word)| (at, word.to_owned())).to_vec()
}

#[tokio::test(start_paused = true)]
async fn without_listening_there_is_one_line() {
    let stage = Stage::default();
    let _connection = stage.add_service();
    stage.show(false).await.unwrap();
    assert_eq!(stage.lines(), at([(0, "connected")]));
    assert_eq!(*stage.calls.borrow(), FIRST_CALLS);
}

#[tokio::test(start_paused = true)]
async fn without_listening_a_service_that_is_missing_or_hangs_is_one_line_too() {
    for (next, expected) in [(Try::Refused, (0, "away")), (Try::Hangs, (10, "silent"))] {
        let stage = Stage::default();
        stage.add([next]);
        stage.show(false).await.unwrap();
        assert_eq!(stage.lines(), at([expected]));
    }
}

#[tokio::test(start_paused = true)]
async fn each_change_is_one_line_and_a_lost_connection_the_last_one() {
    let stage = Stage::default();
    let connection = stage.add_service();
    // It must not be used: whoever listens starts the command again.
    let _next_connection = stage.add_service();
    let service = async {
        seconds(1).await;
        for event in [
            tunnel_event(connecting()),
            // Nothing of these is in a line.
            tunnel_event(connecting()),
            Ok(device_event(logged_in())),
            tunnel_event(disconnected(false)),
        ] {
            connection.unbounded_send(event).unwrap();
        }
        seconds(1).await;
        connection.close_channel();
    };
    let (result, ()) = futures::join!(stage.show(true), service);
    result.unwrap();
    let expected = [
        (0, "connected"),
        (1, "connecting"),
        (1, "disconnected"),
        (2, "away"),
    ];
    assert_eq!(stage.lines(), at(expected));
}

#[tokio::test(start_paused = true)]
async fn a_change_during_the_questions_is_in_the_first_line() {
    let stage = Stage::default();
    let connection = stage.add_service();
    let event = tunnel_event(disconnected(false));
    connection.unbounded_send(event).unwrap();
    stage.show(false).await.unwrap();
    assert_eq!(stage.lines(), at([(0, "disconnected")]));
}

#[tokio::test(start_paused = true)]
async fn a_quiet_service_is_asked_and_the_line_repeated() {
    let stage = Stage::default();
    let connection = stage.add_service();
    let service = async {
        seconds(15).await;
        // What an answer says is in the line, too.
        *stage.home_tunnel.borrow_mut() = Some(status(6, HomeTunnelState::Connecting));
        seconds(10).await;
        connection.close_channel();
    };
    let (result, ()) = futures::join!(stage.show(true), service);
    result.unwrap();
    let expected = [
        (0, "connected"),
        (10, "connected"),
        (20, "connected"),
        (25, "away"),
    ];
    assert_eq!(stage.lines(), at(expected));
    let lines = stage.lines.borrow();
    let own = |index: usize| lines[index].1["tunnels"][0]["state"].as_str().unwrap();
    assert_eq!([own(1), own(2)], ["connected", "connecting"]);
    // With a new state the settings are asked for, too.
    let calls = [&FIRST_CALLS[..], &["question"], &["question"], &BOTH].concat();
    assert_eq!(*stage.calls.borrow(), calls);
}

/// The service tells the settings first, and what the tunnel does with them a moment later.
#[tokio::test(start_paused = true)]
async fn a_tunnel_never_has_the_state_of_the_one_before() {
    // Another one, and the same one after a change that is not in the line.
    let edited = HomeTunnel {
        endpoint_port: 1,
        ..numbered_tunnel(1, true)
    };
    for next in [numbered_tunnel(2, true), edited] {
        let stage = Stage::default();
        let connection = stage.add_service();
        let id = next.id.to_string();
        let service = async {
            seconds(5).await;
            let event = stage.change_tunnel(next);
            connection.unbounded_send(event).unwrap();
            // Something else happens at the same moment.
            let event = tunnel_event(connecting());
            connection.unbounded_send(event).unwrap();
            seconds(2).await;
            connection.close_channel();
        };
        let (result, ()) = futures::join!(stage.show(true), service);
        result.unwrap();
        let expected = [(0, "connected"), (5, "connecting"), (7, "away")];
        assert_eq!(stage.lines(), at(expected));
        let tunnel = &stage.lines.borrow()[1].1["tunnels"][0];
        assert_eq!(tunnel["id"], id);
        assert_eq!(tunnel["state"], "connecting");
        assert_eq!(tunnel["ranges"], "blocked");
    }
}

/// The answer to a question from before the change says nothing about the tunnel after it.
#[tokio::test(start_paused = true)]
async fn a_change_during_a_question_is_a_reason_to_ask_again() {
    let stage = Stage::default();
    let connection = stage.add_service();
    let service = async {
        // The first answers have taken a tenth of a second.
        sleep(Duration::from_millis(10_150)).await;
        let event = stage.change_tunnel(numbered_tunnel(2, true));
        connection.unbounded_send(event).unwrap();
        seconds(1).await;
        connection.close_channel();
    };
    let (result, ()) = futures::join!(stage.show(true), service);
    result.unwrap();
    let states: Vec<_> = stage
        .lines
        .borrow()
        .iter()
        .map(|(_, line)| line["tunnels"][0]["state"].clone())
        .collect();
    assert_eq!(
        states,
        [json!("connected"), json!("connecting"), Value::Null]
    );
    let calls = [&FIRST_CALLS[..], &["question"], &BOTH].concat();
    assert_eq!(*stage.calls.borrow(), calls);
}

#[tokio::test(start_paused = true)]
async fn settings_that_change_during_the_first_questions_are_a_reason_to_ask_again() {
    for listen in [false, true] {
        let stage = Stage::default();
        let connection = stage.add_service();
        let event = stage.change_settings(numbered_tunnel(2, true));
        connection.unbounded_send(event).unwrap();
        let service = async {
            // After the first answer about the tunnel.
            sleep(Duration::from_millis(150)).await;
            *stage.home_tunnel.borrow_mut() = Some(status(6, HomeTunnelState::Connecting));
            seconds(1).await;
            connection.close_channel();
        };
        let (result, ()) = futures::join!(stage.show(listen), service);
        result.unwrap();
        let calls = [&FIRST_CALLS[..], &BOTH].concat();
        assert_eq!(stage.calls.borrow()[..calls.len()], calls);
        assert_eq!(stage.tunnels()[0], (2, "connecting".to_owned()));
    }
}

/// Of three tunnels one after the other, the third one comes during the question about the second.
#[tokio::test(start_paused = true)]
async fn settings_that_change_during_the_extra_question_are_a_reason_to_ask_again() {
    for listen in [false, true] {
        let stage = Stage::default();
        let connection = stage.add_service();
        let event = stage.change_settings(numbered_tunnel(2, true));
        connection.unbounded_send(event).unwrap();
        let service = async {
            sleep(Duration::from_millis(150)).await;
            let event = stage.change_tunnel(numbered_tunnel(3, true));
            connection.unbounded_send(event).unwrap();
            seconds(1).await;
            connection.close_channel();
        };
        let (result, ()) = futures::join!(stage.show(listen), service);
        result.unwrap();
        assert_eq!(stage.tunnels()[0], (3, "connecting".to_owned()));
    }
}

/// The event about the newest settings comes after all answers, so without listening it is never seen.
/// The one about the settings before them has come or not.
#[tokio::test(start_paused = true)]
async fn no_line_has_a_tunnel_with_the_state_of_another_one() {
    for (has_earlier, listen) in [(false, false), (false, true), (true, false), (true, true)] {
        let stage = Stage::default();
        let connection = stage.add_service();
        if has_earlier {
            let event = stage.change_settings(numbered_tunnel(2, true));
            connection.unbounded_send(event).unwrap();
        }
        let service = async {
            // During the question about the tunnel, or during the one after an event.
            let asked = if has_earlier { 150 } else { 50 };
            sleep(Duration::from_millis(asked)).await;
            let event = stage.change_tunnel(numbered_tunnel(3, true));
            seconds(1).await;
            // Without listening nobody is there any more.
            let _ = connection.unbounded_send(event);
            seconds(1).await;
            connection.close_channel();
        };
        let (result, ()) = futures::join!(stage.show(listen), service);
        result.unwrap();
        let tunnels = stage.tunnels();
        assert!(!tunnels.is_empty());
        for tunnel in tunnels {
            let expected = (3, "connecting".to_owned());
            assert_eq!(tunnel, expected, "{has_earlier} {listen}");
        }
    }
}

/// The answer to the question that is asked again and again can overtake the event about the settings.
#[tokio::test(start_paused = true)]
async fn a_state_from_after_a_change_is_not_said_about_the_tunnel_before_it() {
    let stage = Stage::default();
    let connection = stage.add_service();
    let service = async {
        seconds(5).await;
        let event = stage.change_tunnel(numbered_tunnel(2, true));
        seconds(6).await;
        connection.unbounded_send(event).unwrap();
        seconds(1).await;
        connection.close_channel();
    };
    let (result, ()) = futures::join!(stage.show(true), service);
    result.unwrap();
    let tunnels = stage.tunnels();
    assert_eq!(tunnels[0], (1, "connected".to_owned()));
    assert!(tunnels.len() > 1);
    for tunnel in &tunnels[1..] {
        assert_eq!(tunnel, &(2, "connecting".to_owned()));
    }
}

#[tokio::test(start_paused = true)]
async fn a_service_that_hangs_is_silent_until_it_answers() {
    let stage = Stage::default();
    let connection = stage.add_service();
    let service = async {
        seconds(5).await;
        stage.is_frozen.set(true);
        seconds(10).await;
        // It can still say something in parts. Before it counts as silent, that is news.
        let event = tunnel_event(connecting());
        connection.unbounded_send(event).unwrap();
        seconds(20).await;
        let event = tunnel_event(disconnected(true));
        connection.unbounded_send(event).unwrap();
        // It looks each second whether it can go on.
        sleep(Duration::from_millis(11_500)).await;
        stage.is_frozen.set(false);
        seconds(4).await;
        connection.close_channel();
    };
    let (result, ()) = futures::join!(stage.show(true), service);
    result.unwrap();
    let expected = [
        (0, "connected"),
        (15, "connecting"),
        (30, "silent"),
        (40, "silent"),
        // With what it has said meanwhile.
        (47, "disconnected"),
        (50, "away"),
    ];
    assert_eq!(stage.lines(), at(expected));
}

#[tokio::test(start_paused = true)]
async fn a_service_that_goes_while_it_hangs_is_away() {
    let stage = Stage::default();
    let connection = stage.add_service();
    let service = async {
        seconds(5).await;
        stage.is_frozen.set(true);
        seconds(30).await;
        connection.close_channel();
    };
    let (result, ()) = futures::join!(stage.show(true), service);
    result.unwrap();
    let expected = [(0, "connected"), (30, "silent"), (35, "away")];
    assert_eq!(stage.lines(), at(expected));
}

#[tokio::test(start_paused = true)]
async fn a_service_that_is_missing_is_waited_for() {
    let stage = Stage::default();
    stage.add((0..5).map(|_| Try::Refused));
    let connection = stage.add_service();
    let service = async {
        seconds(16).await;
        connection.close_channel();
    };
    let (result, ()) = futures::join!(stage.show(true), service);
    result.unwrap();
    // Tried every 3 seconds, said every 10.
    let expected = [(0, "away"), (10, "away"), (15, "connected"), (16, "away")];
    assert_eq!(stage.lines(), at(expected));
}

#[tokio::test(start_paused = true)]
async fn an_old_program_does_not_wait_for_ever_for_a_new_service() {
    let stage = Stage::default();
    stage.show(true).await.unwrap();
    let expected: Vec<_> = (0..30).map(|line| (line * 10, "away".to_owned())).collect();
    assert_eq!(stage.lines(), expected);
}

#[tokio::test(start_paused = true)]
async fn without_a_first_answer_another_connection_is_tried() {
    let stage = Stage::default();
    // One takes no connection, and one takes it and hangs then.
    stage.add([Try::Hangs]);
    let _first = stage.add_service();
    stage.add([Try::Hangs, Try::Hangs]);
    let connection = stage.add_service();
    stage.is_frozen.set(true);
    let service = async {
        sleep(Duration::from_millis(41_500)).await;
        stage.is_frozen.set(false);
        seconds(4).await;
        connection.close_channel();
    };
    let (result, ()) = futures::join!(stage.show(true), service);
    result.unwrap();
    let expected = [
        (30, "silent"),
        (40, "silent"),
        (42, "connected"),
        (45, "away"),
    ];
    assert_eq!(stage.lines(), at(expected));
}

/// The patience with a silent one starts when it begins to be silent, and not before.
#[tokio::test(start_paused = true)]
async fn an_absence_can_change_its_kind() {
    let stage = Stage::default();
    stage.add([Try::Refused, Try::Hangs, Try::Hangs, Try::Hangs, Try::Hangs]);
    stage.add([Try::Refused]);
    let connection = stage.add_service();
    let service = async {
        seconds(47).await;
        connection.close_channel();
    };
    let (result, ()) = futures::join!(stage.show(true), service);
    result.unwrap();
    // Nobody at 0, somebody who hangs from 3 to 43, and nobody again.
    let expected = [
        (0, "away"),
        (10, "away"),
        (33, "silent"),
        (43, "away"),
        (46, "connected"),
        (47, "away"),
    ];
    assert_eq!(stage.lines(), at(expected));
}

/// The state from before is an old one, and the service is not away either.
#[tokio::test(start_paused = true)]
async fn what_it_cant_read_ends_it_with_an_error() {
    for event in [
        DaemonEvent::HomeTunnelStatusUnavailable,
        DaemonEvent::LocalNetworkStatusUnavailable,
    ] {
        let stage = Stage::default();
        let connection = stage.add_service();
        connection.unbounded_send(Ok(event)).unwrap();
        assert!(stage.show(true).await.is_err());
        assert_eq!(stage.lines(), []);
    }
    let is_unreadable = |error: RpcError| matches!(End::from(error), End::Unreadable(_));
    assert!(is_unreadable(Status::unimplemented("older").into()));
    assert!(!is_unreadable(Status::unavailable("gone").into()));
}

/// Takes the first lines.
struct Closing(io::ErrorKind, usize);

impl Write for Closing {
    fn write(&mut self, text: &[u8]) -> io::Result<usize> {
        match self.1 {
            0 => Err(self.0.into()),
            _ => Ok(text.len()),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        self.1 -= 1;
        Ok(())
    }
}

#[tokio::test(start_paused = true)]
async fn it_ends_when_nobody_reads_any_more() {
    for (kind, is_fine) in [
        (io::ErrorKind::BrokenPipe, true),
        (io::ErrorKind::StorageFull, false),
    ] {
        // With a quiet service, without one, and at the first line.
        for (has_service, taken) in [(true, 1), (false, 1), (true, 0)] {
            let stage = Stage::default();
            // The connection stays.
            let _connection = has_service.then(|| stage.add_service());
            let output = Closing(kind, taken);
            let result = stage.show_to(output, true).await;
            assert_eq!(result.is_ok(), is_fine);
        }
    }
}

#[tokio::test]
async fn it_is_only_there_as_json() {
    use crate::{Cli, cmds::status};
    use clap::Parser;
    let parse = |arguments: &str| {
        let command = ["krtek", "status"].into_iter().chain(arguments.split(' '));
        match Cli::try_parse_from(command).unwrap() {
            Cli::Status { cmd, args } => (cmd, args),
            other => panic!("another command: {other:?}"),
        }
    };
    for (arguments, listen) in [("connections", false), ("connections --listen", true)] {
        let (cmd, args) = parse(arguments);
        assert_eq!(cmd, Some(status::Status::Connections { listen }));
        let error = status::handle(cmd, args).await.unwrap_err().to_string();
        assert!(error.contains("\"krtek status\"") && error.contains("\"krtek wireguard status\""));
        assert!(parse(&format!("--json {arguments}")).1.json);
    }
}
