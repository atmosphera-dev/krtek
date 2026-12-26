//! The Home tunnel against a real amneziawg-go server.
//!
//! `test/scripts/amneziawg_peer.sh` starts the server for one case, runs this test and checks
//! the captured datagrams. The client settings below are deliberately written a second time.
//! In cases 11 to 14 and 17 they come from a configuration or a link, imported and saved by the daemon.
use super::*;
use rand::{Rng, RngCore};
use std::ops::Range;
use talpid_lan_forwarder::{Flow, Transport, packet as ip_packet};
use talpid_types::{
    net::{amnezia::Timers, wireguard::PublicKey},
    relay_flow::RelayBuffer,
};
use tokio::{
    net::UdpSocket,
    sync::{oneshot, watch},
    task::JoinHandle,
};

const REPLY: Duration = Duration::from_secs(5);
const COOKIE_REPLY_SIZE: usize = 47 + 64;
const FLOOD_BURST: usize = 600;
const LOOKALIKES: usize = 10_000;
const BURST: usize = 64;
/// The server's own receiver loses packets that look like handshakes, so a request is repeated.
const COPIES: usize = 8;
const SILENCE: Duration = Duration::from_secs(1);
const DAMAGED_HANDSHAKES: usize = 20;
/// Written over this part of a handshake. The capture check looks for it.
const DAMAGE: &[u8] = b"DAMAGED!";
const DAMAGE_OFFSET: usize = 20;
/// How often cases 18a and 18b stop the tunnel. The capture check expects the same number.
const STOPS: usize = 200;
/// A closed socket inside Mullvad keeps its memory for 30 seconds, and the server ignores
/// handshakes that follow each other too closely.
const STOP_PAUSE: Duration = Duration::from_millis(250);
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
        let protected = matches!(
            self.case.as_str(),
            "4" | "6" | "7a" | "8" | "10" | "15b" | "16b" | "18a" | "18b"
        );
        (
            client_parameters(&self.case),
            protected.then_some(&self.header_key),
        )
    }

    fn settings(&self, config: &Config) -> HomeRoamingConfig {
        if matches!(self.case.as_str(), "11" | "12" | "13" | "14" | "17") {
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
        "4" | "7a" | "8" | "10" | "18a" | "18b" => {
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
            if matches!(case, "7a" | "18a" | "18b") {
                config.timers.rekey_timeout = one_second();
            }
        }
        "15a" | "15b" => {
            return look_alike_parameters(
                Padding {
                    init: 15,
                    response: 33,
                    cookie: 47,
                    transport: 60,
                },
                true,
            );
        }
        "16a" | "16b" => return look_alike_parameters(EXACT_PADDING, false),
        _ => panic!("unknown reference case"),
    }
    config
}

/// With these prefixes a data packet, which is a multiple of 16 bytes long inside, can have
/// exactly the size of each handshake packet.
const EXACT_PADDING: Padding = Padding {
    init: 48,
    response: 40,
    cookie: 84,
    transport: 36,
};

/// Every header value belongs to one of the four kinds of packets, a quarter to each.
fn look_alike_parameters(padding: Padding, random_trailers: bool) -> AmneziaConfig {
    let quarter = |index: u32| index << 30..=(index << 30) + (u32::MAX >> 2);
    AmneziaConfig {
        padding,
        headers: Headers {
            init: quarter(0),
            response: quarter(1),
            cookie: quarter(2),
            transport: quarter(3),
        },
        random_trailers,
        ..Default::default()
    }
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

/// A UDP payload size for which the server's data packet can look like a handshake.
fn look_alike_size(parameters: &AmneziaConfig, v6: bool) -> usize {
    let mut rng = rand::rng();
    if parameters.random_trailers {
        return rng.random_range(4..=1200);
    }
    let padding = &parameters.padding;
    let wire = [
        padding.init + 148,
        padding.response + 92,
        padding.cookie + 64,
    ][rng.random_range(0..3)];
    let largest = wire - padding.transport - 32 - if v6 { 48 } else { 28 };
    rng.random_range(4.max(largest - 15)..=largest)
}

/// Ask for one numbered packet per size.
fn burst_request(first: usize, sizes: impl Iterator<Item = usize>) -> Vec<u8> {
    let mut text = b"BURST".to_vec();
    text.extend_from_slice(&u32::try_from(first).unwrap().to_be_bytes());
    for size in sizes {
        text.extend_from_slice(&u16::try_from(size).unwrap().to_be_bytes());
    }
    text
}

fn send_copies(config: &Config, capture: &CaptureLease, v6: bool, text: &[u8]) {
    let request = packet(config, v6, 17, text, false, false);
    for _ in 0..COPIES {
        send(capture, &request);
    }
}

/// The number of a packet from a burst.
///
/// amneziawg-go does not turn a computed UDP checksum of zero into `0xffff`, as IPv6 requires.
/// The strict parser refuses such a packet, although it arrived as the server sent it.
fn burst_number(reply: &[u8]) -> usize {
    let udp = match reply[0] >> 4 {
        4 => 20,
        _ => 40,
    };
    if let Err(refusal) = ip_packet::parse(reply) {
        assert_eq!(refusal, ip_packet::PacketRefusal::Checksum);
        assert_eq!((udp, &reply[udp + 6..udp + 8]), (40, &[0, 0][..]));
    }
    let number = reply[udp + 8..udp + 12].try_into().unwrap();
    u32::from_be_bytes(number).try_into().unwrap()
}

/// Note the numbered packets until those of `burst` are complete or nothing more comes.
/// `false` means that the server did not get the request.
async fn receive_burst(
    capture: &CaptureLease,
    arrived: &mut [bool],
    numbers: &Range<usize>,
    burst: Range<usize>,
) -> bool {
    while arrived[burst.clone()].contains(&false) {
        let Some(reply) = next_reply(capture, SILENCE).await else {
            break;
        };
        arrived[burst_number(&reply) - numbers.start] = true;
    }
    arrived[burst].contains(&true)
}

/// Let the server send a data packet for each number, and count those which do not arrive.
async fn lost_lookalikes(
    config: &Config,
    capture: &CaptureLease,
    parameters: &AmneziaConfig,
    numbers: Range<usize>,
) -> usize {
    let mut arrived = vec![false; numbers.len()];
    for start in (0..numbers.len()).step_by(BURST) {
        let burst = start..numbers.len().min(start + BURST);
        let v6 = start / BURST % 2 == 1;
        let sizes = burst.clone().map(|_| look_alike_size(parameters, v6));
        let request = burst_request(numbers.start + start, sizes);
        let mut answered = false;
        for _ in 0..30 {
            send_copies(config, capture, v6, &request);
            answered = receive_burst(capture, &mut arrived, &numbers, burst.clone()).await;
            if answered {
                break;
            }
        }
        assert!(answered, "the server does not answer");
    }
    arrived.iter().filter(|arrived| !**arrived).count()
}

/// Handshake packets from the server with a wrong `mac1`, whose header fits a data packet too.
fn damaged_lookalikes(reference: &Reference) -> Vec<Vec<u8>> {
    let (parameters, header_key) = reference.parameters();
    let client = reference.client_key.public_key();
    let codec = |own: &PublicKey, peer: &PublicKey| {
        Codec::new(parameters.clone(), header_key.cloned(), own, peer).unwrap()
    };
    let sender = codec(&reference.server, &client);
    let receiver = codec(&client, &reference.server);
    let mut damaged = Vec::new();
    for (kind, size, padding) in [
        (1, 148, parameters.padding.init),
        (2, 92, parameters.padding.response),
    ] {
        let passed = std::iter::repeat_with(|| {
            let mut handshake = vec![0; size];
            rand::rng().fill_bytes(&mut handshake[4..]);
            handshake[0] = kind;
            let mut packet = Packet::<[u8]>::copy_from(&handshake);
            assert!(sender.encode(packet.buf_mut()).unwrap().is_empty());
            packet.buf_mut()[padding + DAMAGE_OFFSET..][..DAMAGE.len()].copy_from_slice(DAMAGE);
            packet
        })
        .take(DAMAGED_HANDSHAKES * 100)
        .filter(|packet| {
            let mut decoded = Packet::<[u8]>::copy_from(packet.as_ref());
            let passed = receiver.decode(decoded.buf_mut());
            assert!(!passed || decoded.as_ref()[..4] == [4, 0, 0, 0]);
            passed
        })
        .take(DAMAGED_HANDSHAKES)
        .map(|packet| packet.as_ref().to_vec());
        damaged.extend(passed);
    }
    assert_eq!(damaged.len(), 2 * DAMAGED_HANDSHAKES);
    damaged
}

/// Let the echo service send `datagram` to the client in the server's name.
async fn inject(config: &Config, capture: &CaptureLease, datagram: &[u8]) {
    let request = [b"INJECT", datagram].concat();
    let mut confirmed = false;
    for _ in 0..30 {
        send_copies(config, capture, false, &request);
        while let Some(reply) = next_reply(capture, SILENCE / 10).await {
            // Nothing of a damaged handshake may reach the application.
            assert_eq!(ip_packet::parse(&reply).unwrap().payload, b"INJECTED");
            confirmed = true;
        }
        if confirmed {
            return;
        }
    }
    panic!("the server does not answer");
}

/// Data packets that look like handshakes arrive, and damaged handshakes that look like data
/// packets change nothing.
async fn lookalikes(
    reference: &Reference,
    config: &Config,
    capture: &CaptureLease,
    owner: &HomeRoaming,
) {
    let (parameters, _) = reference.parameters();
    let attempt = owner.attempt().unwrap();
    let lost = lost_lookalikes(config, capture, &parameters, 0..LOOKALIKES).await;
    assert_eq!(lost, 0, "lost data packets of {LOOKALIKES}");
    for datagram in damaged_lookalikes(reference) {
        inject(config, capture, &datagram).await;
    }
    assert_eq!(next_reply(capture, SILENCE).await, None);
    let more = LOOKALIKES..LOOKALIKES + 10 * BURST;
    let lost = lost_lookalikes(config, capture, &parameters, more).await;
    assert_eq!(lost, 0, "lost data packets after the damaged handshakes");
    assert!(owner.attempt().unwrap().same_attempt(&attempt));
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
        "15a" | "15b" | "16a" | "16b" => lookalikes(reference, &config, capture, &owner).await,
        _ => panic!("not a direct case"),
    }
    wait_for_status(&owner, |_| connected(&owner)).await;
    owner.stop().await.unwrap();
}

type Mark = (String, oneshot::Sender<()>);

/// The simulated Mullvad connection: one task that takes over what the tunnel sends through it,
/// brings it to the real server, and puts marks into the capture.
struct Carrier {
    port: u16,
    marks: mpsc::UnboundedSender<Mark>,
    carried: watch::Receiver<usize>,
    /// Packets of other apps, which are not for the server.
    apps: mpsc::UnboundedReceiver<Vec<u8>>,
    task: JoinHandle<()>,
}

impl Carrier {
    /// `endpoint` is the server as the tunnel knows it, `server` its real address, and `marker`
    /// where the marks are sent.
    async fn start(
        broker: &AttachmentBroker,
        ordinary: TransportPair,
        endpoint: SocketAddr,
        server: SocketAddr,
        marker: SocketAddr,
    ) -> Self {
        let socket = UdpSocket::bind("0.0.0.0:0").await.unwrap();
        socket.connect(server).await.unwrap();
        let port = socket.local_addr().unwrap().port();
        let (marks, asked) = mpsc::unbounded_channel();
        let (count, carried) = watch::channel(0);
        let (app, apps) = mpsc::unbounded_channel();
        let task = tokio::spawn(carry(
            broker.clone(),
            ordinary,
            endpoint,
            socket,
            Marker {
                socket: UdpSocket::bind("0.0.0.0:0").await.unwrap(),
                target: marker,
                asked,
            },
            count,
            app,
        ));
        Self {
            port,
            marks,
            carried,
            apps,
            task,
        }
    }

    /// Put `text` into the capture. A datagram behind it was taken over after this call began.
    async fn mark(&self, text: impl Into<String>) {
        let (done, wait) = oneshot::channel();
        self.marks.send((text.into(), done)).unwrap();
        wait.await.unwrap();
    }

    /// Wait until `more` datagrams of the tunnel have left through Mullvad.
    async fn carry_more(&mut self, more: usize) {
        let total = *self.carried.borrow() + more;
        self.carry_total(total).await;
    }

    /// Wait until `total` datagrams of the tunnel have left through Mullvad since the start.
    async fn carry_total(&mut self, total: usize) {
        tokio::time::timeout(REPLY, self.carried.wait_for(|count| *count >= total))
            .await
            .expect("the tunnel sends nothing")
            .unwrap();
    }

    /// Send a packet of another app through Mullvad. Everything the tunnel queued before it has
    /// been taken over or refused when this returns.
    async fn pass_app_packet(&mut self, config: &Config, capture: &CaptureLease) {
        let request = packet(config, false, 17, b"another app", false, false);
        while capture.try_send(&request).is_err() {
            tokio::task::yield_now().await;
        }
        let seen = tokio::time::timeout(REPLY, self.apps.recv()).await;
        assert!(seen.unwrap().unwrap().ends_with(b"another app"));
    }

    async fn stop(self) {
        self.task.abort();
        assert!(!self.task.await.is_err_and(|error| error.is_panic()));
    }
}

struct Marker {
    socket: UdpSocket,
    target: SocketAddr,
    asked: mpsc::UnboundedReceiver<Mark>,
}

impl Marker {
    async fn put(&self, (text, done): Mark) {
        let sent = self.socket.send_to(text.as_bytes(), self.target).await;
        assert_eq!(sent.unwrap(), text.len());
        let _ = done.send(());
    }
}

async fn carry(
    broker: AttachmentBroker,
    mut ordinary: TransportPair,
    endpoint: SocketAddr,
    socket: UdpSocket,
    mut marker: Marker,
    count: watch::Sender<usize>,
    app: mpsc::UnboundedSender<Vec<u8>>,
) {
    let buffers = broker.application_buffers();
    let mut home = None;
    let mut frame = [0; 2048];
    loop {
        tokio::select! {
            mark = marker.asked.recv() => {
                let Some(mark) = mark else { break; };
                marker.put(mark).await;
            }
            outbound = ordinary.receive.recv() => {
                let Ok(outbound) = outbound else { break; };
                // A mark that was asked for before this takeover belongs in front of it.
                while let Ok(mark) = marker.asked.try_recv() {
                    marker.put(mark).await;
                }
                let Ok(bytes) = outbound.handoff(<[u8]>::to_vec) else { continue; };
                let datagram = ip_packet::parse(&bytes).unwrap();
                if datagram.flow.destination == endpoint {
                    home = Some(datagram.flow.source);
                    socket.send(datagram.payload).await.unwrap();
                    count.send_modify(|count| *count += 1);
                } else {
                    let _ = app.send(datagram.payload.to_vec());
                }
            }
            size = socket.recv(&mut frame), if home.is_some() => {
                let flow = Flow {
                    source: home.unwrap(),
                    destination: endpoint,
                    transport: Transport::Udp,
                };
                let bytes = ip_packet::udp_reply(flow, &frame[..size.unwrap()]).unwrap();
                let reply = RelayBuffer::copy_from(&bytes, &*buffers).unwrap();
                let reply = ordinary.control.capability().packet(reply).unwrap();
                ordinary.send.send_packet(reply).await.unwrap();
            }
        }
    }
}

/// Settings for a tunnel through Mullvad. For an imported one this only turns the option on.
fn nested_settings(reference: &Reference, config: &Config) -> HomeRoamingConfig {
    let mut settings = reference.settings(config);
    settings.route_through_mullvad = true;
    if reference.case == "10" {
        settings.endpoint_host = "2001:db8::20".into();
    }
    if reference.case != "17" {
        settings.configured_mtu = None;
    }
    settings
}

fn endpoint(settings: &HomeRoamingConfig) -> SocketAddr {
    let host = settings.endpoint_host.parse().unwrap();
    SocketAddr::new(host, settings.endpoint_port)
}

/// The tunnel only works while Mullvad is connected, and sends everything through it.
async fn nested(reference: &Reference) {
    let Fixture {
        broker,
        capture,
        ordinary,
        _request,
    } = attachment_with_mtu(1380).await;
    let config = config();
    let settings = nested_settings(reference, &config);
    let endpoint = endpoint(&settings);
    let candidate = ordinary.control.mullvad_candidate();
    let marker = SocketAddr::new(reference.endpoint.ip(), 9);
    let carrier = Carrier::start(&broker, ordinary, endpoint, reference.endpoint, marker).await;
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
    carrier.mark(format!("carrier port {}", carrier.port)).await;
    carrier.mark("carrier connected").await;
    let connection = candidate.connected(vec![]).unwrap();
    started(&owner).await;
    let mtu = owner.attempt().unwrap().mtu();
    assert_eq!(mtu, if endpoint.is_ipv6() { 1288 } else { 1308 });
    let count = if reference.case == "17" { 1000 } else { 100 };
    echoes(&config, &capture, count).await;
    pings(&config, &capture).await;
    full_size_echoes(&config, &capture, mtu).await;
    wait_for_status(&owner, |_| connected(&owner)).await;

    drop(connection);
    carrier.mark("carrier dropped").await;
    refused().await;
    owner.stop().await.unwrap();
    carrier.stop().await;
}

/// Sends application packets into the tunnel as fast as it takes them, while switched on.
struct Flood {
    on: watch::Sender<bool>,
    task: JoinHandle<()>,
}

impl Flood {
    fn start(capture: Arc<CaptureLease>, request: Vec<u8>) -> Self {
        let (on, mut switched) = watch::channel(false);
        let task = tokio::spawn(async move {
            while switched.wait_for(|on| *on).await.is_ok() {
                // Refused when the queue is full or the tunnel is off.
                let _ = capture.try_send_to(RelayTargetId::HOME, &request);
                tokio::task::yield_now().await;
            }
        });
        Self { on, task }
    }

    fn switch(&self, on: bool) {
        self.on.send_replace(on);
    }
}

/// Stop the tunnel again and again while it sends: in case 18a it is turned off and Mullvad
/// stays connected, in case 18b Mullvad drops. The capture shows what leaves after that.
async fn stopped_while_sending(reference: &Reference) {
    let mullvad_drops = reference.case == "18b";
    let Fixture {
        broker,
        capture,
        ordinary,
        _request,
    } = attachment_with_mtu(1380).await;
    let capture = Arc::new(capture);
    let config = config();
    let endpoint = endpoint(&nested_settings(reference, &config));
    let candidate = ordinary.control.mullvad_candidate();
    let marker = SocketAddr::new(reference.endpoint.ip(), 9);
    let mut carrier = Carrier::start(&broker, ordinary, endpoint, reference.endpoint, marker).await;
    let feed = HomeNetworkFeed::default();
    let start = || {
        let settings = nested_settings(reference, &config);
        HomeRoaming::spawn(
            broker.clone(),
            settings,
            feed.subscribe(),
            NoPhysicalNetwork,
        )
    };
    // The server does not echo this text.
    let request = packet(&config, false, 17, b"SILENT", false, false);
    let flood = Flood::start(capture.clone(), request);

    carrier.mark(format!("carrier port {}", carrier.port)).await;
    let mut connection = None;
    let mut running = None;
    for _ in 0..STOPS {
        carrier.mark("tunnel on").await;
        connection = connection.or_else(|| candidate.connected(vec![]));
        assert!(connection.is_some());
        let owner = running.take().unwrap_or_else(&start);
        started(&owner).await;
        echo(&config, &capture, false, b"works", REPLY).await;
        flood.switch(true);
        let more = rand::rng().random_range(64..1024);
        carrier.carry_more(more).await;

        if mullvad_drops {
            connection = None;
            assert_eq!(owner.status(), HomeCarrierStatus::WaitingForMullvad);
        } else {
            owner.revoke();
            assert_eq!(owner.status(), HomeCarrierStatus::Connecting);
        }
        assert!(owner.attempt().is_none());
        carrier.mark("tunnel off").await;
        flood.switch(false);
        if mullvad_drops {
            let mut changes = owner.changes();
            let gone = changes.wait_for(Option::is_none);
            assert!(tokio::time::timeout(REPLY, gone).await.unwrap().is_ok());
            running = Some(owner);
        } else {
            owner.stop().await.unwrap();
        }
        carrier.mark("tunnel stopped").await;
        carrier.pass_app_packet(&config, &capture).await;
        tokio::time::sleep(STOP_PAUSE).await;
    }
    carrier.mark("end of the stops").await;
    if let Some(owner) = running {
        owner.stop().await.unwrap();
    }
    drop(flood.on);
    flood.task.await.unwrap();
    carrier.stop().await;
}

/// The tunnel's datagrams, the marks and the packets of other apps take their own ways.
#[tokio::test(flavor = "multi_thread")]
async fn home_amneziawg_carrier_marks_when_the_tunnel_is_off() {
    let server = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let marks = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let reference = Reference {
        case: "18a".into(),
        // A tunnel through Mullvad refuses a loopback address, so only the carrier uses it.
        endpoint: "192.0.2.20:51820".parse().unwrap(),
        client_key: PrivateKey::new_from_random(),
        server: PrivateKey::new_from_random().public_key(),
        header_key: HeaderProtectionKey::new([0x3c; 32]).unwrap(),
    };
    let fixture = attachment_with_mtu(1380).await;
    let config = config();
    let settings = nested_settings(&reference, &config);
    let endpoint = endpoint(&settings);
    assert_eq!(endpoint, reference.endpoint);
    let candidate = fixture.ordinary.control.mullvad_candidate();
    let mut carrier = Carrier::start(
        &fixture.broker,
        fixture.ordinary,
        endpoint,
        server.local_addr().unwrap(),
        marks.local_addr().unwrap(),
    )
    .await;
    let _connection = candidate.connected(vec![]).unwrap();
    let feed = HomeNetworkFeed::default();
    let owner = HomeRoaming::spawn(
        fixture.broker.clone(),
        settings,
        feed.subscribe(),
        NoPhysicalNetwork,
    );
    started(&owner).await;
    let request = packet(&config, false, 17, b"demand", false, false);
    send(&fixture.capture, &request);
    // I1, five junk packets and the initiation. Some can have left before this call.
    carrier.carry_total(7).await;
    let mut frame = [0; 2048];
    for _ in 0..7 {
        let (_, source) = server.recv_from(&mut frame).await.unwrap();
        assert_eq!(source.port(), carrier.port);
    }
    owner.revoke();
    carrier.mark("tunnel off").await;
    let size = marks.recv(&mut frame).await.unwrap();
    assert_eq!(&frame[..size], b"tunnel off");
    carrier.pass_app_packet(&config, &fixture.capture).await;
    assert!(server.recv_from(&mut frame).now_or_never().is_none());
    owner.stop().await.unwrap();
    carrier.stop().await;
}

#[test]
fn home_amneziawg_lookalikes_have_the_size_of_a_handshake() {
    let parameters = client_parameters("16a");
    let padding = &parameters.padding;
    let handshakes = [
        padding.init + 148,
        padding.response + 92,
        padding.cookie + 64,
    ];
    for (v6, headers) in [(false, 28), (true, 48)] {
        let mut reached = std::collections::HashSet::new();
        for _ in 0..1000 {
            let content = (headers + look_alike_size(&parameters, v6)).next_multiple_of(16);
            reached.insert(padding.transport + 32 + content);
        }
        assert_eq!(reached, handshakes.into());
    }
}

#[test]
fn home_amneziawg_damaged_lookalikes_reach_wireguard_as_data() {
    for case in ["15a", "15b", "16a", "16b"] {
        let reference = Reference {
            case: case.into(),
            endpoint: "127.0.0.1:9".parse().unwrap(),
            client_key: PrivateKey::new_from_random(),
            server: PrivateKey::new_from_random().public_key(),
            header_key: HeaderProtectionKey::new([0x3c; 32]).unwrap(),
        };
        for wire in damaged_lookalikes(&reference) {
            assert_eq!(
                wire.windows(DAMAGE.len())
                    .filter(|part| *part == DAMAGE)
                    .count(),
                1
            );
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "requires a server from test/scripts/amneziawg_peer.sh"]
async fn amneziawg_reference_peer() {
    let reference = Reference::from_env();
    match reference.case.as_str() {
        "10" | "17" => nested(&reference).await,
        "18a" | "18b" => stopped_while_sending(&reference).await,
        _ => direct(&reference).await,
    }
}
