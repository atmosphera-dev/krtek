use rand::{SeedableRng as _, rngs::SmallRng};
use talpid_types::net::amnezia::{Headers, Junk, Padding, SignaturePacket};

use super::*;
use crate::amnezia::tests::{
    FIXTURE_HEADER_KEY, Fixture, all_headers_config, fixture_config, random_datagrams,
    reference_vectors, wg_packet,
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
    assert_eq!(fixture_framing().unwrap(&mut packet), Some(fixture.kind));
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
                let kind = framing.unwrap(&mut packet.clone());
                let is_data = framing.unwrap_data(&mut packet.clone());
                assert_eq!(codec.decode(&mut packet), is_data);
                if is_data {
                    assert_eq!(Kind::from_wireguard(&packet), Some(Kind::Data));
                }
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
            assert_eq!(framing.unwrap(&mut next), Some(Kind::Initiation));
            assert_eq!(mac2(&next), &[0; MAC_LEN]);
        }
    }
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

#[test]
fn wide_header_ranges_with_unequal_padding_never_drop_valid_packets() {
    let mut rng = SmallRng::seed_from_u64(42);
    for key in [None, HeaderProtectionKey::new(FIXTURE_HEADER_KEY)] {
        for trailers in [false, true] {
            let config = all_headers_config(trailers);
            let client = codec(config.clone(), key.clone(), false);
            let server = codec(config, key.clone(), true);
            for len in (32..=544).step_by(8) {
                let mut packet = wg_packet(Kind::Data, len);
                rng.fill(&mut packet[4..]);
                let original = packet.clone();
                client
                    .encode_at(&mut packet, Instant::now(), UNIX_EPOCH, &mut rng)
                    .unwrap();
                assert!(
                    server.decode(&mut packet),
                    "data len={len} trailers={trailers} key={}",
                    key.is_some()
                );
                assert_eq!(packet, original);
            }
            for (kind, len, sender, receiver) in [
                (Kind::Initiation, 148, &client, &server),
                (Kind::Response, 92, &server, &client),
            ] {
                for _ in 0..32 {
                    let mut packet = wg_packet(kind, len);
                    rng.fill(&mut packet[4..]);
                    wireguard::write_mac1(&mut packet, &sender.peer_mac1_key);
                    wireguard::write_mac2(&mut packet, None);
                    let original = packet.clone();
                    sender
                        .encode_at(&mut packet, Instant::now(), UNIX_EPOCH, &mut rng)
                        .unwrap();
                    assert!(
                        receiver.decode(&mut packet),
                        "{kind:?} trailers={trailers} key={}",
                        key.is_some()
                    );
                    assert_eq!(packet, original);
                }
            }
        }
    }
}

#[test]
fn replayed_cookie_reply_does_not_extend_cookie_lifetime() {
    let fixtures = reference_vectors();
    let codec = fixture_codec(false);
    let sent = Instant::now();
    let seen = sent + Duration::from_secs(1);
    let _ = wrapped_fixture(&codec, &fixtures[0], sent);

    let mut reply = BytesMut::from(fixtures[2].wire.as_slice());
    assert!(!codec.decode_at(&mut reply, seen));

    // Replaying the exact same CookieReply later must not refresh `received_at`.
    let mut replay = BytesMut::from(fixtures[2].wire.as_slice());
    assert!(!codec.decode_at(&mut replay, seen + Duration::from_secs(60)));

    let expired = encoded_body(&codec, &fixtures[4], seen + COOKIE_LIFETIME);
    assert_eq!(mac2(&expired), &[0; MAC_LEN]);
}
