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
use std::cell::RefCell;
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
        settings: saved(vec![numbered_tunnel(1, true)]),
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
        settings,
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
    let expected = json!({
        "format": 1, "service": "away", "service_version": null, "same_version": null, "login": null,
        "lockdown_mode": null, "nothing_blocked": null, "mullvad": null, "tunnels": null,
    });
    assert_eq!(json_of(connections_line(Contact::Away, &reading)), expected);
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
        settings: locked,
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
        settings: settings(),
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
        answers.settings = saved(vec![numbered_tunnel(1, enabled)]);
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

/// A connection to a service that says what the test tells it to.
struct Fake<'a> {
    calls: &'a Calls,
    events: Option<UnboundedReceiver<RpcResult<DaemonEvent>>>,
}

type Calls = RefCell<Vec<&'static str>>;
type Events = UnboundedSender<RpcResult<DaemonEvent>>;

fn fake(calls: &Calls) -> (Events, Fake<'_>) {
    let (sender, receiver) = mpsc::unbounded();
    (
        sender,
        Fake {
            calls,
            events: Some(receiver),
        },
    )
}

impl Service for Fake<'_> {
    type Events = UnboundedReceiver<RpcResult<DaemonEvent>>;

    async fn events(&mut self) -> RpcResult<Self::Events> {
        self.calls.borrow_mut().push("events");
        Ok(self.events.take().expect("subscribed once"))
    }

    async fn answers(&mut self) -> RpcResult<Answers> {
        self.calls.borrow_mut().push("answers");
        Ok(answers())
    }
}

fn no_service() -> RpcError {
    Status::unavailable("gone").into()
}

/// What one run prints. These events are there before the first answer, and those come after the first
/// line. Then the connection is lost.
async fn run(listen: bool, before: Vec<DaemonEvent>, after: Vec<DaemonEvent>) -> Vec<Value> {
    let calls = RefCell::default();
    let (sender, service) = fake(&calls);
    let send = |events: Vec<DaemonEvent>| {
        for event in events {
            // Nobody listens any more when one line was enough.
            let _ = sender.unbounded_send(Ok(event));
        }
    };
    send(before);
    let service = RefCell::new(Some(service));
    let mut output = vec![];
    let connect = async || service.take().ok_or_else(no_service);
    let rest = async {
        send(after);
        sender.close_channel();
    };
    let (result, ()) = futures::join!(show(connect, listen, &mut output), rest);
    result.unwrap();
    assert_eq!(*calls.borrow(), ["events", "answers"]);
    lines(&output)
}

fn lines(output: &[u8]) -> Vec<Value> {
    let text = std::str::from_utf8(output).unwrap();
    assert!(text.is_empty() || text.ends_with('\n'));
    text.lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

/// The state of Mullvad, or of the service if that is not there.
fn short(lines: &[Value]) -> Vec<&str> {
    lines
        .iter()
        .map(|line| match line["mullvad"]["state"].as_str() {
            Some(state) => state,
            None => line["service"].as_str().unwrap(),
        })
        .collect()
}

#[tokio::test]
async fn without_listening_there_is_one_line() {
    let after = vec![DaemonEvent::TunnelState(connecting())];
    assert_eq!(short(&run(false, vec![], after).await), ["connected"]);
}

#[tokio::test]
async fn each_change_is_one_line_and_a_lost_connection_the_last_one() {
    let after = vec![
        DaemonEvent::TunnelState(connecting()),
        // Nothing of this is in a line.
        DaemonEvent::TunnelState(connecting()),
        device_event(logged_in()),
        DaemonEvent::TunnelState(disconnected(false)),
    ];
    let lines = run(true, vec![], after).await;
    assert_eq!(
        short(&lines),
        ["connected", "connecting", "disconnected", "away"]
    );
}

#[tokio::test]
async fn a_change_during_the_questions_is_in_the_first_line() {
    let before = vec![DaemonEvent::TunnelState(disconnected(false))];
    let lines = run(true, before, vec![]).await;
    assert_eq!(short(&lines), ["disconnected", "away"]);
}

#[tokio::test]
async fn without_a_service_it_says_so() {
    for listen in [false, true] {
        let mut output = vec![];
        let connect = async || Err::<Fake<'_>, _>(no_service());
        show(connect, listen, &mut output).await.unwrap();
        assert_eq!(short(&lines(&output)), ["away"]);
    }
}

/// The state from before is an old one, and the service is not away either.
#[tokio::test]
async fn what_it_cant_read_ends_it_with_an_error() {
    for event in [
        DaemonEvent::HomeTunnelStatusUnavailable,
        DaemonEvent::LocalNetworkStatusUnavailable,
    ] {
        let calls = RefCell::default();
        let (sender, service) = fake(&calls);
        sender.unbounded_send(Ok(event)).unwrap();
        sender.close_channel();
        let service = RefCell::new(Some(service));
        let mut output = vec![];
        let connect = async || service.take().ok_or_else(no_service);
        assert!(show(connect, true, &mut output).await.is_err());
        assert_eq!(output, b"");
    }
    let is_unreadable = |error: RpcError| matches!(End::from(error), End::Unreadable(_));
    assert!(is_unreadable(Status::unimplemented("older").into()));
    assert!(!is_unreadable(Status::unavailable("gone").into()));
}

struct Closed(io::ErrorKind);

impl Write for Closed {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(self.0.into())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn it_ends_when_nobody_reads_any_more() {
    for (kind, is_fine) in [
        (io::ErrorKind::BrokenPipe, true),
        (io::ErrorKind::StorageFull, false),
    ] {
        let calls = RefCell::default();
        // The connection stays.
        let (_sender, service) = fake(&calls);
        let service = RefCell::new(Some(service));
        let connect = async || service.take().ok_or_else(no_service);
        let result = show(connect, true, Closed(kind)).await;
        assert_eq!(result.is_ok(), is_fine);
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
