//! The Home tunnel against a real amneziawg-go server.
//!
//! `test/scripts/amneziawg_peer.sh` starts the server for one case, runs this test and checks
//! the captured datagrams. The client settings below are deliberately written a second time.
//! In cases 11 to 14 they come from a configuration or a link, imported and saved by the daemon.
use super::*;
use rand::RngCore;
use talpid_lan_forwarder::packet as ip_packet;
use talpid_types::net::{amnezia::Timers, wireguard::PublicKey};
use tokio::{net::UdpSocket, sync::watch};

const REPLY: Duration = Duration::from_secs(5);
const COOKIE_REPLY_SIZE: usize = 47 + 64;
const FLOOD_BURST: usize = 600;
/// The I1 packet Amnezia's client uses by default: a DNS answer.
const I1: &str = "<r 2><b 0x858000010001000000000669636c6f756403636f6d0000010001c00c000100010000105a00044d583737>";

struct Reference {
    case: String,
    endpoint: SocketAddr,
    client_key: PrivateKey,
    server: PublicKey,
    header_key: HeaderProtectionKey,
}

impl Reference {
    fn from_env() -> Self {
        let value = |name: &str| {
            std::env::var(format!("KRTEK_AWG_{name}"))
                .unwrap_or_else(|_| panic!("run this test through amneziawg_peer.sh: {name}"))
        };
        let header_key = PrivateKey::from_base64(&value("HEADER_KEY")).unwrap();
        Self {
            case: value("CASE"),
            endpoint: value("ENDPOINT").parse().unwrap(),
            client_key: PrivateKey::from_base64(&value("CLIENT_KEY")).unwrap(),
            server: PublicKey::from_base64(&value("SERVER_PUBLIC_KEY")).unwrap(),
            header_key: HeaderProtectionKey::new(header_key.to_bytes()).unwrap(),
        }
    }

    fn parameters(&self) -> (AmneziaConfig, Option<&HeaderProtectionKey>) {
        let protected = matches!(self.case.as_str(), "4" | "6" | "7a" | "8" | "10");
        (
            client_parameters(&self.case),
            protected.then_some(&self.header_key),
        )
    }

    fn settings(&self, config: &Config) -> HomeRoamingConfig {
        if matches!(self.case.as_str(), "11" | "12" | "13" | "14") {
            let path = std::env::var_os("KRTEK_AWG_IMPORTED").expect("the imported settings");
            return imported(config, &std::fs::read_to_string(path).unwrap());
        }
        let (parameters, header_key) = self.parameters();
        let mut settings = literal(config, self.endpoint);
        settings.private_key = self.client_key.clone();
        settings.public_key = self.server.clone();
        settings.amnezia = amnezia(&parameters, header_key);
        if self.case == "3" {
            settings.configured_mtu = Some(1420);
        }
        settings
    }
}

/// What `import_amneziawg_reference_config` in the daemon read back after saving the import.
fn imported(config: &Config, text: &str) -> HomeRoamingConfig {
    let (values, parameters) = text.split_once("\nparameters\n").unwrap();
    let value = |name: &str| {
        values
            .lines()
            .find_map(|line| line.strip_prefix(name)?.strip_prefix('='))
    };
    let key = |name: &str| -> Option<[u8; 32]> {
        Some(PrivateKey::from_base64(value(name)?).unwrap().to_bytes())
    };
    let mut settings = literal(config, value("endpoint").unwrap().parse().unwrap());
    settings.private_key = key("private_key").unwrap().into();
    settings.public_key = key("public_key").unwrap().into();
    settings.psk = Some(Box::new(key("preshared_key").unwrap()).into());
    settings.keepalive = value("keepalive").map(|seconds| seconds.parse().unwrap());
    settings.configured_mtu = None;
    settings.assigned = RelaySources {
        ipv4: Some(value("ipv4").unwrap().parse().unwrap()),
        ipv6: Some(value("ipv6").unwrap().parse().unwrap()),
    };
    settings.amnezia = amnezia(
        &AmneziaConfig::from_text(parameters).unwrap(),
        key("header_key")
            .and_then(HeaderProtectionKey::new)
            .as_ref(),
    );
    settings
}

fn client_parameters(case: &str) -> AmneziaConfig {
    let one_second = || Some(1..=1);
    let mut config = parameters(Padding {
        init: 15,
        response: 33,
        ..Default::default()
    });
    config.junk.count = 4;
    match case {
        "1" | "5" => (),
        "2" => config.signatures[0] = SignaturePacket::parse(I1).unwrap(),
        "3" => {
            config.padding.cookie = 47;
            config.padding.transport = 60;
            config.headers = Headers {
                init: 100_000..=199_999,
                response: 200_000..=299_999,
                cookie: 300_000..=399_999,
                transport: 400_000..=499_999,
            };
        }
        "6" => {
            config.padding.cookie = 47;
            config.padding.transport = 60;
            config.junk = Junk::default();
            config.timers.rekey_timeout = one_second();
        }
        "7b" => {
            config.headers.init = 1_000_009..=1_000_009;
            config.timers.rekey_timeout = one_second();
        }
        "4" | "7a" | "8" | "10" => {
            config = AmneziaConfig {
                padding: Padding {
                    init: 12,
                    response: 12,
                    cookie: 12,
                    transport: 12,
                },
                random_trailers: true,
                ..Default::default()
            };
            if case == "8" {
                config.timers.keepalive_timeout = one_second();
                return config;
            }
            config.signatures[0] = SignaturePacket::parse(I1).unwrap();
            config.junk = Junk {
                count: 5,
                min: 10,
                max: 50,
            };
            config.timers = Timers {
                rekey_after: Some(100..=120),
                rekey_timeout: Some(3..=7),
                keepalive_timeout: Some(5..=15),
                reject_after: Some(150..=180),
                handshake_attempts: Some(15..=20),
            };
            if case == "7a" {
                config.timers.rekey_timeout = one_second();
            }
        }
        _ => panic!("unknown reference case"),
    }
    config
}

/// The next packet for the application, or `None` after `wait`.
async fn next_reply(capture: &CaptureLease, wait: Duration) -> Option<Vec<u8>> {
    let mut reply = tokio::time::timeout(wait, capture.reply())
        .await
        .ok()?
        .unwrap();
    let mut bytes = None;
    let written = reply.write(|packet| {
        bytes = Some(packet.to_vec());
        Ok(packet.len())
    });
    assert!(matches!(written, RelayWriteOutcome::Written));
    bytes
}

fn send(capture: &CaptureLease, request: &[u8]) {
    capture.try_send_to(RelayTargetId::HOME, request).unwrap();
}

/// The real peer builds its own IP header, so compare the flow and the payload.
fn assert_echo(request: &[u8], reply: &[u8]) {
    let sent = ip_packet::parse(request).unwrap();
    let got = ip_packet::parse(reply).unwrap();
    assert_eq!(got.flow.source, sent.flow.destination);
    assert_eq!(got.flow.destination, sent.flow.source);
    assert_eq!(got.flow.transport, sent.flow.transport);
    assert_eq!(got.payload, sent.payload);
}

async fn echo(config: &Config, capture: &CaptureLease, v6: bool, text: &[u8], wait: Duration) {
    let request = packet(config, v6, 17, text, false, false);
    send(capture, &request);
    let reply = next_reply(capture, wait).await.expect("no echo");
    assert_echo(&request, &reply);
}

async fn echoes(config: &Config, capture: &CaptureLease, count: usize) {
    for index in 0..count {
        let text = format!("echo {index} {}", "x".repeat(index % 700));
        echo(config, capture, index % 2 == 1, text.as_bytes(), REPLY).await;
    }
}

/// One echo per family whose IP packet fills the Home MTU.
async fn full_size_echoes(config: &Config, capture: &CaptureLease, mtu: u16) {
    for (v6, headers) in [(false, 40), (true, 60)] {
        let text = vec![0x5a; usize::from(mtu) - headers];
        echo(config, capture, v6, &text, REPLY).await;
    }
}

async fn pings(config: &Config, capture: &CaptureLease) {
    for (v6, protocol, offset, reply_type) in [(false, 1, 20, 0), (true, 58, 40, 129)] {
        let request = packet(config, v6, protocol, b"ping", false, false);
        send(capture, &request);
        let reply = next_reply(capture, REPLY).await.expect("no ping reply");
        let expected = application_reply(&request);
        let addresses = if v6 { 8..40 } else { 12..20 };
        assert_eq!(reply[addresses.clone()], expected[addresses]);
        assert_eq!(reply[offset], reply_type);
        assert_eq!(reply[offset + 4..], request[offset + 4..]);
        assert_eq!(wire_sum(&reply, offset, protocol), [0, 0]);
    }
}

fn connected(owner: &HomeRoaming) -> bool {
    matches!(owner.status(), HomeCarrierStatus::Connected(_))
}

/// Nothing may come back from a server which does not share our settings.
async fn refused(config: &Config, capture: &CaptureLease, owner: &HomeRoaming) {
    let attempt = owner.attempt().unwrap();
    send(
        capture,
        &packet(config, false, 17, b"refused", false, false),
    );
    for _ in 0..50 {
        let reply = next_reply(capture, Duration::from_millis(100)).await;
        assert!(reply.is_none());
        assert_eq!(owner.status(), HomeCarrierStatus::Connecting);
    }
    assert!(attempt.current());
    assert!(owner.attempt().unwrap().same_attempt(&attempt));
}

/// Keep the server's handshake queue full with initiations from an unknown key. Their `mac1`
/// is valid, so the server has to work on each. The receiver counts its cookie replies.
async fn flood(reference: &Reference) -> (tokio::task::JoinHandle<()>, watch::Receiver<usize>) {
    let (parameters, header_key) = reference.parameters();
    let stranger = PrivateKey::new_from_random().public_key();
    let codec = Codec::new(
        parameters,
        header_key.cloned(),
        &stranger,
        &reference.server,
    )
    .unwrap();
    let socket = UdpSocket::bind("0.0.0.0:0").await.unwrap();
    socket.connect(reference.endpoint).await.unwrap();
    let (cookies, count) = watch::channel(0);
    let task = tokio::spawn(async move {
        let mut burst = tokio::time::interval(Duration::from_millis(250));
        let mut frame = [0; 2048];
        loop {
            tokio::select! {
                _ = burst.tick() => for _ in 0..FLOOD_BURST {
                    let mut initiation = [0; 148];
                    rand::rng().fill_bytes(&mut initiation[4..]);
                    initiation[0] = 1;
                    let mut packet = Packet::<[u8]>::copy_from(&initiation);
                    assert!(codec.encode(packet.buf_mut()).unwrap().is_empty());
                    socket.send(packet.as_ref()).await.unwrap();
                },
                size = socket.recv(&mut frame) => {
                    assert_eq!(size.unwrap(), COOKIE_REPLY_SIZE);
                    cookies.send_modify(|count| *count += 1);
                }
            }
        }
    });
    (task, count)
}

async fn more_cookies(count: &mut watch::Receiver<usize>, more: usize) {
    let target = *count.borrow() + more;
    tokio::time::timeout(
        Duration::from_secs(10),
        count.wait_for(|count| *count >= target),
    )
    .await
    .expect("the server is not under load")
    .unwrap();
}

async fn direct(reference: &Reference) {
    let fixture = attachment().await;
    let capture = &fixture.capture;
    let config = config();
    let feed = HomeNetworkFeed::default();
    let owner = HomeRoaming::spawn(
        fixture.broker.clone(),
        reference.settings(&config),
        feed.subscribe(),
        LiteralEndpoint,
    );
    feed.publish(1, selected_network());
    started(&owner).await;
    match reference.case.as_str() {
        "1" | "2" | "3" | "4" | "11" | "12" | "13" | "14" => {
            echoes(&config, capture, 1000).await;
            pings(&config, capture).await;
            if reference.case == "3" {
                let mtu = owner.attempt().unwrap().mtu();
                assert_eq!(mtu, 1380);
                full_size_echoes(&config, capture, mtu).await;
            }
        }
        "5" => {
            // The answer is due after the server's keys expired, so it has to start a handshake.
            echo(&config, capture, false, b"LATER7", Duration::from_secs(15)).await;
            echoes(&config, capture, 100).await;
        }
        "6" => {
            let (flood, mut cookies) = flood(reference).await;
            more_cookies(&mut cookies, 1).await;
            echo(
                &config,
                capture,
                false,
                b"under load",
                Duration::from_secs(10),
            )
            .await;
            // More than one burst can cause, so the server was still under load afterwards.
            more_cookies(&mut cookies, FLOOD_BURST + 1).await;
            flood.abort();
            assert!(flood.await.unwrap_err().is_cancelled());
        }
        "7a" | "7b" => {
            refused(&config, capture, &owner).await;
            return owner.stop().await.unwrap();
        }
        "8" => {
            let text = [b"SILENT".as_slice(), &[0x5a; 1000]].concat();
            send(capture, &packet(&config, false, 17, &text, false, false));
            // The capture shows whether keepalives stop within this time.
            assert_eq!(next_reply(capture, Duration::from_secs(10)).await, None);
        }
        _ => panic!("not a direct case"),
    }
    wait_for_status(&owner, |_| connected(&owner)).await;
    owner.stop().await.unwrap();
}

/// Carry the datagrams that leave the simulated Mullvad connection to the real server.
fn underlay(
    socket: UdpSocket,
    mut from_home: mpsc::Receiver<Datagram>,
    to_home: mpsc::Sender<Datagram>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut home = None;
        let mut frame = [0; 2048];
        loop {
            tokio::select! {
                outgoing = from_home.recv() => {
                    let Some((packet, source)) = outgoing else { break; };
                    home = Some(source);
                    socket.send(packet.as_ref()).await.unwrap();
                }
                size = socket.recv(&mut frame), if home.is_some() => {
                    let packet = Packet::<[u8]>::copy_from(&frame[..size.unwrap()]);
                    if to_home.send((packet, home.unwrap())).await.is_err() { break; }
                }
            }
        }
    })
}

/// A datagram for the capture only: it dates what happened to the carrier.
async fn mark(reference: &Reference, text: &[u8]) {
    let socket = UdpSocket::bind("0.0.0.0:0").await.unwrap();
    socket
        .send_to(text, (reference.endpoint.ip(), 9))
        .await
        .unwrap();
}

async fn nested(reference: &Reference) {
    let resolver = "192.0.2.53".parse().unwrap();
    let endpoint = "[2001:db8::20]:51820".parse().unwrap();
    let Fixture {
        broker,
        capture,
        ordinary,
        _request,
    } = attachment_with_mtu(1380).await;
    let config = config();
    let mut settings = reference.settings(&config);
    settings.endpoint_host = "2001:db8::20".into();
    settings.route_through_mullvad = true;
    settings.configured_mtu = None;
    let socket = UdpSocket::bind("0.0.0.0:0").await.unwrap();
    socket.connect(reference.endpoint).await.unwrap();
    let (to_server, from_home) = mpsc::channel(32);
    let (to_home, from_server) = mpsc::channel(32);
    let underlay = underlay(socket, from_home, to_home);
    let candidate = ordinary.control.mullvad_candidate();
    let wire = nested_carrier(
        &broker,
        ordinary,
        endpoint,
        resolver,
        to_server,
        from_server,
    );
    let feed = HomeNetworkFeed::default();
    let owner = HomeRoaming::spawn(broker, settings, feed.subscribe(), NoPhysicalNetwork);
    feed.publish(1, selected_network());

    let demand = packet(&config, false, 17, b"demand", false, false);
    let refused = async || {
        for _ in 0..20 {
            assert_eq!(owner.status(), HomeCarrierStatus::WaitingForMullvad);
            assert!(capture.try_send_to(RelayTargetId::HOME, &demand).is_err());
            assert_eq!(next_reply(&capture, Duration::from_millis(100)).await, None);
        }
    };
    refused().await;
    mark(reference, b"carrier connected").await;
    let connection = candidate.connected(vec![resolver]).unwrap();
    started(&owner).await;
    let mtu = owner.attempt().unwrap().mtu();
    assert_eq!(mtu, 1288);
    echoes(&config, &capture, 100).await;
    pings(&config, &capture).await;
    full_size_echoes(&config, &capture, mtu).await;
    wait_for_status(&owner, |_| connected(&owner)).await;

    drop(connection);
    // Nothing more leaves through Mullvad, but this test's own channels can still hold datagrams
    // that did. Let them pass first.
    tokio::time::sleep(Duration::from_millis(200)).await;
    mark(reference, b"carrier dropped").await;
    refused().await;
    owner.stop().await.unwrap();
    // Each task ends by itself when the other one is gone, so only a panic is a failure.
    wire.abort();
    underlay.abort();
    for task in [wire, underlay] {
        assert!(!task.await.is_err_and(|error| error.is_panic()));
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "requires a server from test/scripts/amneziawg_peer.sh"]
async fn amneziawg_reference_peer() {
    let reference = Reference::from_env();
    if reference.case == "10" {
        nested(&reference).await;
    } else {
        direct(&reference).await;
    }
}
