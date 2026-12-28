use chacha20poly1305::{KeyInit as _, XChaCha20Poly1305, aead::AeadInPlace as _};
use rand::{SeedableRng as _, rngs::SmallRng};
use talpid_types::net::amnezia::{Headers, Junk, Padding, SignaturePacket};

use super::*;
use crate::amnezia::tests::{
    FIXTURE_HEADER_KEY, Fixture, all_headers_config, ambiguous_configs, first_fit, fixture_config,
    random_datagrams, reference_vectors, unwrap_first_fit, wg_packet,
};

const OWN_PUBLIC: [u8; 32] = [0x39; 32];
const PEER_PUBLIC: [u8; 32] = [0x57; 32];

fn codec(config: AmneziaConfig, key: Option<HeaderProtectionKey>, server: bool) -> Codec {
    let (own, peer) = if server {
        (PEER_PUBLIC, OWN_PUBLIC)
    } else {
        (OWN_PUBLIC, PEER_PUBLIC)
    };
    Codec::new(config, key, &own.into(), &peer.into()).unwrap()
}

fn fixture_codec(server: bool) -> Codec {
    codec(
        fixture_config(),
        HeaderProtectionKey::new(FIXTURE_HEADER_KEY),
        server,
    )
}

fn fixture_framing() -> Framing {
    Framing::new(
        fixture_config(),
        HeaderProtectionKey::new(FIXTURE_HEADER_KEY),
    )
    .unwrap()
}

fn fixture_input(fixture: &Fixture) -> BytesMut {
    let mut packet = BytesMut::from(fixture.body.as_slice());
    fixture.kind.restore_header(&mut packet);
    let mac_start = packet.len() - 2 * MAC_LEN;
    packet[mac_start..].fill(0xa5);
    packet
}

fn wrapped_fixture(codec: &Codec, fixture: &Fixture, now: Instant) -> BytesMut {
    let mut packet = fixture_input(fixture);
    codec
        .encode_at(
            &mut packet,
            now,
            UNIX_EPOCH,
            &mut SmallRng::seed_from_u64(14),
        )
        .unwrap();
    packet
}

fn encoded_body(codec: &Codec, fixture: &Fixture, now: Instant) -> BytesMut {
    let mut packet = wrapped_fixture(codec, fixture, now);
    assert_eq!(
        unwrap_first_fit(&fixture_framing(), &mut packet),
        Some(fixture.kind)
    );
    packet
}

#[test]
fn outgoing_handshake_mac1_is_rewritten_to_match_reference_vectors() {
    let fixtures = reference_vectors();
    let now = Instant::now();
    for (fixture, server) in [(&fixtures[0], false), (&fixtures[1], true)] {
        let actual = encoded_body(&fixture_codec(server), fixture, now);
        assert_eq!(&actual[..], fixture.body.as_slice());
    }
}

#[test]
fn authenticates_reference_handshakes_then_restores_wireguard_macs() {
    let fixtures = reference_vectors();
    // The last initiation has a valid nonzero mac2 as well as a valid mac1.
    for (fixture, server, sender) in [
        (&fixtures[0], true, PEER_PUBLIC),
        (&fixtures[1], false, OWN_PUBLIC),
        (&fixtures[4], true, PEER_PUBLIC),
    ] {
        let codec = fixture_codec(server);
        let mut packet = BytesMut::from(fixture.wire.as_slice());
        assert!(codec.decode(&mut packet));
        assert_eq!(Kind::from_wireguard(&packet), Some(fixture.kind));
        assert!(wireguard::verify_mac1(
            &packet,
            &wireguard::mac1_key(&sender.into())
        ));
        assert_eq!(mac2(&packet), &[0; MAC_LEN]);

        let mut tampered = BytesMut::from(fixture.body.as_slice());
        tampered[12] ^= 1;
        fixture_framing().wrap(
            fixture.kind,
            &mut tampered,
            &mut SmallRng::seed_from_u64(15),
        );
        assert!(!codec.decode(&mut tampered));
    }
}

#[test]
fn reference_cookie_sets_mac2_until_the_lifetime_boundary() {
    let fixtures = reference_vectors();
    let codec = fixture_codec(false);
    let sent = Instant::now();
    let seen = sent + Duration::from_secs(1);
    let _ = wrapped_fixture(&codec, &fixtures[0], sent);

    let mut reply = BytesMut::from(fixtures[2].wire.as_slice());
    assert!(!codec.decode_at(&mut reply, seen));
    let fresh = encoded_body(
        &codec,
        &fixtures[4],
        seen + COOKIE_LIFETIME - Duration::from_nanos(1),
    );
    assert_eq!(&fresh[..], fixtures[4].body.as_slice());
    let expired = encoded_body(&codec, &fixtures[4], seen + COOKIE_LIFETIME);
    assert_eq!(mac2(&expired), &[0; MAC_LEN]);
}

#[test]
fn rejects_cookie_without_matching_index_and_authenticated_mac1() {
    let fixtures = reference_vectors();
    let now = Instant::now();
    let cookie = &fixtures[2];
    let mut wrong_receiver = BytesMut::from(cookie.body.as_slice());
    wrong_receiver[4] ^= 1;
    fixture_framing().wrap(
        Kind::Cookie,
        &mut wrong_receiver,
        &mut SmallRng::seed_from_u64(17),
    );
    let mut bad_tag = BytesMut::from(cookie.body.as_slice());
    bad_tag[63] ^= 1;
    fixture_framing().wrap(Kind::Cookie, &mut bad_tag, &mut SmallRng::seed_from_u64(18));
    let good_wire = BytesMut::from(cookie.wire.as_slice());

    let codec = fixture_codec(false);
    assert!(!codec.decode_at(&mut good_wire.clone(), now));
    assert_eq!(
        mac2(&encoded_body(&codec, &fixtures[0], now)),
        &[0; MAC_LEN]
    );
    assert!(!codec.decode_at(&mut wrong_receiver, now));
    assert_eq!(
        mac2(&encoded_body(&codec, &fixtures[0], now)),
        &[0; MAC_LEN]
    );
    assert!(!codec.decode_at(&mut bad_tag, now));
    assert_eq!(
        mac2(&encoded_body(&codec, &fixtures[0], now)),
        &[0; MAC_LEN]
    );

    // Reusing the same sender index is not enough: the latest initiation differs in content.
    let mut different_init = fixture_input(&fixtures[0]);
    different_init[12] ^= 1;
    codec.encode(&mut different_init).unwrap();
    assert!(!codec.decode_at(&mut good_wire.clone(), now));
    assert_eq!(
        mac2(&encoded_body(&codec, &fixtures[4], now)),
        &[0; MAC_LEN]
    );
}

fn mac2(packet: &[u8]) -> &[u8] {
    &packet[packet.len() - MAC_LEN..]
}

#[test]
fn data_restores_the_reference_packet_without_copying_its_payload() {
    let fixtures = reference_vectors();
    let mut expected = BytesMut::from(fixtures[3].body.as_slice());
    Kind::Data.restore_header(&mut expected);
    let mut packet = BytesMut::from(fixtures[3].wire.as_slice());
    let pointer = packet
        .as_ptr()
        .wrapping_add(fixture_config().padding.transport);
    assert!(fixture_codec(false).decode(&mut packet));
    assert_eq!(packet.as_ptr(), pointer);
    assert_eq!(packet, expected);
}

fn version_config(version: &str) -> (AmneziaConfig, Option<HeaderProtectionKey>) {
    let mut config = AmneziaConfig {
        junk: Junk {
            count: 1,
            min: 10,
            max: 10,
        },
        headers: Headers {
            init: 101..=101,
            response: 201..=201,
            cookie: 301..=301,
            transport: 401..=401,
        },
        padding: Padding {
            init: 3,
            response: 5,
            cookie: 0,
            transport: 0,
        },
        ..Default::default()
    };
    if version != "1.0" {
        config.signatures[0] = SignaturePacket::parse("<b 0x0102><r 4>").unwrap();
    }
    if matches!(version, "2.0" | "3.0" | "3.1") {
        config.headers = Headers {
            init: 100..=199,
            response: 200..=299,
            cookie: 300..=399,
            transport: 400..=499,
        };
        config.padding.cookie = 3;
        config.padding.transport = 4;
    }
    if matches!(version, "3.0" | "3.1") {
        config.padding = Padding {
            init: 13,
            response: 17,
            cookie: 19,
            transport: 23,
        };
        config.random_trailers = version == "3.1";
        return (config, HeaderProtectionKey::new(FIXTURE_HEADER_KEY));
    }
    (config, None)
}

#[test]
fn round_trips_all_supported_amneziawg_versions() {
    for version in ["1.0", "1.5", "2.0", "3.0", "3.1"] {
        let (config, key) = version_config(version);
        let client = codec(config.clone(), key.clone(), false);
        let server = codec(config, key, true);
        for (kind, len, sender, receiver) in [
            (Kind::Initiation, 148, &client, &server),
            (Kind::Response, 92, &server, &client),
            (Kind::Data, 576, &client, &server),
            (Kind::Data, 32, &server, &client),
        ] {
            let mut packet = wg_packet(kind, len);
            let mut rng = SmallRng::seed_from_u64(24);
            rng.fill(&mut packet[4..]);
            if kind != Kind::Data {
                wireguard::write_mac1(&mut packet, &sender.peer_mac1_key);
                wireguard::write_mac2(&mut packet, None);
            }
            let original = packet.clone();
            let prelude = sender
                .encode_at(&mut packet, Instant::now(), UNIX_EPOCH, &mut rng)
                .unwrap();
            let expected_prelude = if kind == Kind::Initiation {
                if version == "1.0" { 1 } else { 2 }
            } else {
                0
            };
            assert_eq!(prelude.len(), expected_prelude, "{version} {kind:?}");
            assert!(receiver.decode(&mut packet), "{version} {kind:?}");
            assert_eq!(packet, original, "{version} {kind:?}");
        }
    }
}

#[test]
fn arbitrary_data_is_safe_and_outgoing_cookie_and_unknown_types_are_dropped() {
    let mut rng = SmallRng::seed_from_u64(30);
    for key in [None, HeaderProtectionKey::new(FIXTURE_HEADER_KEY)] {
        let codec = codec(fixture_config(), key, false);
        for mut packet in random_datagrams(&mut rng) {
            let accepted = codec.decode(&mut packet);
            assert!(!accepted || Kind::from_wireguard(&packet).is_some());
        }
        assert!(codec.encode(&mut wg_packet(Kind::Cookie, 64)).is_none());
        assert!(codec.encode(&mut BytesMut::from(&b"unknown"[..])).is_none());
    }
}

#[test]
fn arbitrary_datagrams_with_any_header_only_pass_as_data() {
    let mut rng = SmallRng::seed_from_u64(31);
    for key in [None, HeaderProtectionKey::new(FIXTURE_HEADER_KEY)] {
        for trailers in [false, true] {
            let config = all_headers_config(trailers);
            let framing = Framing::new(config.clone(), key.clone()).unwrap();
            let codec = codec(config, key.clone(), false);
            // Cookie replies are only looked at after a handshake was sent.
            codec.encode(&mut wg_packet(Kind::Initiation, 148)).unwrap();
            let mut reached = Vec::new();
            for mut packet in random_datagrams(&mut rng) {
                let kind = first_fit(&framing, &packet);
                let fits_data = framing.fits(Kind::Data, &packet, &framing.header_mask(&packet));
                assert_eq!(codec.decode(&mut packet), fits_data);
                if let Some(kind) = kind
                    && !reached.contains(&kind)
                {
                    reached.push(kind);
                }
            }
            for kind in Kind::IN_RECEIVE_ORDER {
                assert!(reached.contains(&kind), "{kind:?}, trailers: {trailers}");
            }
            // No random reply was authenticated, so the next handshake has no mac2.
            let mut next = wg_packet(Kind::Initiation, 148);
            codec.encode(&mut next).unwrap();
            assert_eq!(
                unwrap_first_fit(&framing, &mut next),
                Some(Kind::Initiation)
            );
            assert_eq!(mac2(&next), &[0; MAC_LEN]);
        }
    }
}

/// A client and a server for each ambiguous configuration, with and without a header key.
fn ambiguous_peers(random_trailers: bool) -> impl Iterator<Item = (AmneziaConfig, Codec, Codec)> {
    ambiguous_configs(random_trailers)
        .into_iter()
        .flat_map(|config| {
            [None, HeaderProtectionKey::new(FIXTURE_HEADER_KEY)].map(|key| {
                let client = codec(config.clone(), key.clone(), false);
                let server = codec(config.clone(), key, true);
                (config.clone(), client, server)
            })
        })
}

/// A packet with random content and valid MACs, before and after encoding.
fn sent_packet(
    sender: &Codec,
    kind: Kind,
    len: usize,
    now: Instant,
    rng: &mut SmallRng,
) -> (BytesMut, BytesMut) {
    let mut plain = wg_packet(kind, len);
    rng.fill(&mut plain[4..]);
    if kind != Kind::Data {
        wireguard::write_mac1(&mut plain, &sender.peer_mac1_key);
        wireguard::write_mac2(&mut plain, None);
    }
    let mut wire = plain.clone();
    sender.encode_at(&mut wire, now, UNIX_EPOCH, rng).unwrap();
    (plain, wire)
}

/// The encoded reply of `server` to the last handshake that `client` sent.
fn cookie_reply(
    server: &Codec,
    client: &Codec,
    cookie: [u8; MAC_LEN],
    rng: &mut SmallRng,
) -> BytesMut {
    let handshake = client.handshake.lock().unwrap();
    let sent = handshake.last_sent.as_ref().unwrap();
    let mut nonce = [0; 24];
    rng.fill(&mut nonce);
    let mut sealed = cookie;
    let tag = XChaCha20Poly1305::new((&client.peer_cookie_key).into())
        .encrypt_in_place_detached((&nonce).into(), &sent.mac1, &mut sealed)
        .unwrap();
    let mut packet = wg_packet(Kind::Cookie, 64);
    packet[4..8].copy_from_slice(&sent.index.to_le_bytes());
    packet[8..32].copy_from_slice(&nonce);
    packet[32..48].copy_from_slice(&sealed);
    packet[48..].copy_from_slice(&tag);
    server.framing.choose_header(Kind::Cookie, &mut packet, rng);
    server.framing.wrap(Kind::Cookie, &mut packet, rng);
    packet
}

fn current_cookie(codec: &Codec, now: Instant) -> Option<[u8; MAC_LEN]> {
    codec.handshake.lock().unwrap().cookie_at(now).copied()
}

#[test]
fn data_that_looks_like_a_handshake_arrives_with_trailers() {
    const PACKETS: usize = 10_000;
    let mut rng = SmallRng::seed_from_u64(40);
    let now = Instant::now();
    let mut lost = Vec::new();
    for (_, client, server) in ambiguous_peers(true) {
        // Cookie replies are only looked at after a handshake was sent.
        sent_packet(&client, Kind::Initiation, 148, now, &mut rng);
        let arrived = (0..PACKETS)
            .filter(|_| {
                let len = rng.random_range(32..=1500);
                let (plain, mut wire) = sent_packet(&server, Kind::Data, len, now, &mut rng);
                client.decode_at(&mut wire, now) && wire == plain
            })
            .count();
        lost.push(PACKETS - arrived);
    }
    assert_eq!(lost, [0; 4], "lost data packets of {PACKETS} each");
}

#[test]
fn data_with_the_exact_size_and_header_of_a_handshake_arrives_without_trailers() {
    const PACKETS: usize = 500;
    let mut rng = SmallRng::seed_from_u64(41);
    let now = Instant::now();
    let mut lost = Vec::new();
    for (config, client, server) in ambiguous_peers(false) {
        sent_packet(&client, Kind::Initiation, 148, now, &mut rng);
        for (kind, wire_len) in [
            (Kind::Initiation, config.padding.init + 148),
            (Kind::Response, config.padding.response + 92),
            (Kind::Cookie, config.padding.cookie + 64),
        ] {
            let mut similar = 0;
            let mut arrived = 0;
            for _ in 0..PACKETS {
                let len = wire_len - config.padding.transport;
                let (plain, mut wire) = sent_packet(&server, Kind::Data, len, now, &mut rng);
                assert_eq!(wire.len(), wire_len);
                similar += usize::from(first_fit(&client.framing, &wire) == Some(kind));
                arrived += usize::from(client.decode_at(&mut wire, now) && wire == plain);
            }
            assert!(
                similar > PACKETS / 5,
                "{kind:?}: only {similar} are similar"
            );
            lost.push(PACKETS - arrived);
        }
    }
    assert_eq!(lost, [0; 12], "lost data packets of {PACKETS} each");
}

#[test]
fn data_with_the_header_and_index_of_a_cookie_reply_arrives() {
    let mut rng = SmallRng::seed_from_u64(42);
    let now = Instant::now();
    let [_, config] = ambiguous_configs(false);
    // Without a header key the content of the packet decides what it looks like.
    let client = codec(config.clone(), None, false);
    sent_packet(&client, Kind::Initiation, 148, now, &mut rng);
    let index = client
        .handshake
        .lock()
        .unwrap()
        .last_sent
        .as_ref()
        .unwrap()
        .index;
    let data = config.padding.transport;
    let cookie = config.padding.cookie;
    let mut wire = BytesMut::zeroed(cookie + 64);
    rng.fill(&mut wire[..]);
    wire[data..data + 4].copy_from_slice(&config.headers.transport.end().to_le_bytes());
    wire[cookie..cookie + 4].copy_from_slice(&config.headers.cookie.end().to_le_bytes());
    wire[cookie + 4..cookie + 8].copy_from_slice(&index.to_le_bytes());
    let mut plain = BytesMut::from(&wire[data..]);
    Kind::Data.restore_header(&mut plain);

    assert!(client.decode_at(&mut wire, now));
    assert_eq!(wire, plain);
    assert_eq!(current_cookie(&client, now), None);
}

#[test]
fn handshakes_that_look_like_another_kind_are_taken() {
    let mut rng = SmallRng::seed_from_u64(43);
    let now = Instant::now();
    for trailers in [false, true] {
        for (_, client, server) in ambiguous_peers(trailers) {
            for round in 0..200u8 {
                for (kind, len, sender, receiver) in [
                    (Kind::Response, 92, &server, &client),
                    (Kind::Initiation, 148, &server, &client),
                    (Kind::Initiation, 148, &client, &server),
                ] {
                    let (plain, mut wire) = sent_packet(sender, kind, len, now, &mut rng);
                    assert!(receiver.decode_at(&mut wire, now), "{kind:?}");
                    assert_eq!(wire, plain, "{kind:?}");
                }
                let cookie = [round; MAC_LEN];
                let mut reply = cookie_reply(&server, &client, cookie, &mut rng);
                assert!(!client.decode_at(&mut reply, now));
                assert_eq!(current_cookie(&client, now), Some(cookie));
                client.handshake.lock().unwrap().cookie = None;
            }
        }
    }
}

#[test]
fn damaged_handshakes_are_dropped_unchanged() {
    let mut rng = SmallRng::seed_from_u64(44);
    let now = Instant::now();
    for trailers in [false, true] {
        for (config, client, server) in ambiguous_peers(trailers) {
            for _ in 0..200 {
                let (_, response) = sent_packet(&server, Kind::Response, 92, now, &mut rng);
                let (_, initiation) = sent_packet(&client, Kind::Initiation, 148, now, &mut rng);
                let reply = cookie_reply(&server, &client, [1; MAC_LEN], &mut rng);
                for (receiver, padding, wire) in [
                    (&client, config.padding.response, response),
                    (&server, config.padding.init, initiation),
                    (&client, config.padding.cookie, reply),
                ] {
                    let mut damaged = wire;
                    damaged[padding + 12] ^= 1;
                    let mut packet = damaged.clone();
                    if receiver.decode_at(&mut packet, now) {
                        // Only WireGuard can tell that this is not a data packet.
                        assert!(config.headers == all_headers_config(trailers).headers);
                        assert_eq!(Kind::from_wireguard(&packet), Some(Kind::Data));
                    } else {
                        assert_eq!(packet, damaged);
                    }
                }
                assert_eq!(current_cookie(&client, now), None);
            }
        }
    }
}

#[test]
fn repeated_cookie_reply_does_not_extend_its_lifetime() {
    let fixtures = reference_vectors();
    let codec = fixture_codec(false);
    let seen = Instant::now();
    let _ = wrapped_fixture(&codec, &fixtures[0], seen);
    let reply = BytesMut::from(fixtures[2].wire.as_slice());
    assert!(!codec.decode_at(&mut reply.clone(), seen));
    assert!(current_cookie(&codec, seen).is_some());

    let later = seen + COOKIE_LIFETIME / 2;
    assert!(!codec.decode_at(&mut reply.clone(), later));
    assert!(current_cookie(&codec, later).is_some());
    assert_eq!(current_cookie(&codec, seen + COOKIE_LIFETIME), None);
}

#[test]
fn signature_timestamp_is_a_wrapping_unix_second() {
    assert_eq!(
        unix_seconds(UNIX_EPOCH + Duration::from_secs(u64::from(u32::MAX) + 2)),
        1
    );
    // Not a nanosecond: the Windows system clock counts in steps of 100 ns.
    assert_eq!(
        unix_seconds(UNIX_EPOCH - Duration::from_millis(1)),
        u32::MAX
    );
    assert_eq!(
        unix_seconds(UNIX_EPOCH - Duration::from_secs(2)),
        u32::MAX - 1
    );
}
