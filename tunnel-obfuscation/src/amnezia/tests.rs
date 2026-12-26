use bytes::BytesMut;
use rand::{Rng as _, SeedableRng as _, rngs::SmallRng};
use talpid_types::net::amnezia::{
    AmneziaConfig, HeaderProtectionKey, Headers, Junk, Padding, SignaturePacket,
};

use super::framing::{Framing, Kind};
use crate::wireguard::DATA_OVERHEAD_SIZE;

pub(super) const FIXTURE_H1: u32 = 0xfedc0001;
pub(super) const FIXTURE_H2: u32 = 0xfedc0002;
pub(super) const FIXTURE_H3: u32 = 0xfedc0003;
pub(super) const FIXTURE_H4: u32 = 0xfedc0004;
pub(super) const FIXTURE_HEADER_KEY: [u8; 32] = [0x4d; 32];

pub(super) fn fixture_config() -> AmneziaConfig {
    AmneziaConfig {
        padding: Padding {
            init: 12,
            response: 13,
            cookie: 14,
            transport: 15,
        },
        headers: Headers {
            init: FIXTURE_H1..=FIXTURE_H1,
            response: FIXTURE_H2..=FIXTURE_H2,
            cookie: FIXTURE_H3..=FIXTURE_H3,
            transport: FIXTURE_H4..=FIXTURE_H4,
        },
        random_trailers: true,
        ..Default::default()
    }
}

/// Four header ranges that together cover every `u32`, so any datagram of a
/// fitting length gets past type detection.
pub(super) fn all_headers_config(random_trailers: bool) -> AmneziaConfig {
    const QUARTER: u32 = 1 << 30;
    AmneziaConfig {
        headers: Headers {
            init: 0..=QUARTER - 1,
            response: QUARTER..=2 * QUARTER - 1,
            cookie: 2 * QUARTER..=3 * QUARTER - 1,
            transport: 3 * QUARTER..=u32::MAX,
        },
        random_trailers,
        ..fixture_config()
    }
}

/// Configurations in which most data packets also have the header of an earlier kind: the
/// prefixes differ and the header ranges cover every `u32`. In the second one hardly any
/// other packet has the header of a data packet.
pub(super) fn ambiguous_configs(random_trailers: bool) -> [AmneziaConfig; 2] {
    const THIRD: u32 = u32::MAX / 3;
    const FIRST_DATA_HEADER: u32 = u32::MAX - 999;
    let narrow_data_header = AmneziaConfig {
        headers: Headers {
            init: 0..=THIRD - 1,
            response: THIRD..=2 * THIRD - 1,
            cookie: 2 * THIRD..=FIRST_DATA_HEADER - 1,
            transport: FIRST_DATA_HEADER..=u32::MAX,
        },
        padding: Padding {
            init: 60,
            response: 40,
            cookie: 80,
            transport: 20,
        },
        random_trailers,
        ..Default::default()
    };
    [all_headers_config(random_trailers), narrow_data_header]
}

/// Random datagrams of every length up to 4096. The lengths around the fixed-size
/// packets repeat, so that each kind also turns up when its length must be exact.
pub(super) fn random_datagrams(rng: &mut SmallRng) -> impl Iterator<Item = BytesMut> {
    (0..=4096usize)
        .flat_map(|len| std::iter::repeat_n(len, if len <= 200 { 32 } else { 1 }))
        .map(|len| {
            let mut packet = BytesMut::zeroed(len);
            rng.fill(&mut packet[..]);
            packet
        })
}

/// The first kind that the length and header of a datagram allow.
pub(super) fn first_fit(framing: &Framing, packet: &[u8]) -> Option<Kind> {
    let mask = framing.header_mask(packet);
    Kind::IN_RECEIVE_ORDER
        .into_iter()
        .find(|kind| framing.fits(*kind, packet, &mask))
}

/// Unwrap a datagram as the first kind it fits. This is the right one if the header ranges
/// are narrow.
pub(super) fn unwrap_first_fit(framing: &Framing, packet: &mut BytesMut) -> Option<Kind> {
    let kind = first_fit(framing, packet)?;
    let mask = framing.header_mask(packet);
    framing.unwrap(kind, packet, mask);
    Some(kind)
}

pub(super) struct Fixture {
    pub kind: Kind,
    pub body: Vec<u8>,
    pub wire: Vec<u8>,
}

pub(super) fn reference_vectors() -> Vec<Fixture> {
    // Written by amneziawg-go v3.1.20261221 (1015ffbe5c7c17b1911521bdd9c8f63b8bfc5c11) from
    // fixed keys and packet contents. Each line is the packet before and after framing.
    let kinds = [
        Kind::Initiation,
        Kind::Response,
        Kind::Cookie,
        Kind::Data,
        Kind::Initiation,
    ];
    let lines: Vec<_> = include_str!("reference-vectors.txt").lines().collect();
    assert_eq!(lines.len(), kinds.len());
    kinds
        .into_iter()
        .zip(lines)
        .map(|(kind, line)| {
            let (body, wire) = line.split_once(' ').unwrap();
            Fixture {
                kind,
                body: hex::decode(body).unwrap(),
                wire: hex::decode(wire).unwrap(),
            }
        })
        .collect()
}

#[test]
fn opens_all_reference_vectors_with_nonce_at_datagram_start() {
    let framing = Framing::new(
        fixture_config(),
        HeaderProtectionKey::new(FIXTURE_HEADER_KEY),
    )
    .unwrap();
    for fixture in reference_vectors() {
        let mut packet = BytesMut::from(fixture.wire.as_slice());
        assert_eq!(unwrap_first_fit(&framing, &mut packet), Some(fixture.kind));
        assert_eq!(&packet[..], fixture.body.as_slice(), "{:?}", fixture.kind);
    }
}

#[test]
fn copied_messages_equal_the_reference_and_leave_the_packet_unchanged() {
    fn check<const SIZE: usize>(framing: &Framing, fixture: &Fixture) {
        let packet = BytesMut::from(fixture.wire.as_slice());
        let mask = framing.header_mask(&packet);
        assert!(framing.fits(fixture.kind, &packet, &mask));
        let message: [u8; SIZE] = framing.copy_message(fixture.kind, &packet);
        assert_eq!(&message[..], fixture.body.as_slice());
        assert_eq!(&packet[..], fixture.wire.as_slice());
    }
    let framing = Framing::new(
        fixture_config(),
        HeaderProtectionKey::new(FIXTURE_HEADER_KEY),
    )
    .unwrap();
    let fixtures = reference_vectors();
    check::<148>(&framing, &fixtures[0]);
    check::<92>(&framing, &fixtures[1]);
    check::<64>(&framing, &fixtures[2]);
}

pub(super) fn wg_packet(kind: Kind, len: usize) -> BytesMut {
    let mut packet = BytesMut::zeroed(len);
    kind.restore_header(&mut packet);
    packet
}

#[test]
fn wireguard_type_requires_the_full_field_and_correct_length() {
    for (kind, len) in [
        (Kind::Initiation, 148),
        (Kind::Response, 92),
        (Kind::Cookie, 64),
        (Kind::Data, 32),
    ] {
        let mut packet = wg_packet(kind, len);
        assert_eq!(Kind::from_wireguard(&packet), Some(kind));
        packet[1] = 1;
        assert_eq!(Kind::from_wireguard(&packet), None);
        packet[1] = 0;
        assert_eq!(Kind::from_wireguard(&packet[..len - 1]), None);
    }
    assert_eq!(Kind::from_wireguard(&[]), None);
}

#[test]
fn zero_key_leaves_the_custom_header_unmasked() {
    let mut config = fixture_config();
    config.padding = Padding {
        init: 1,
        response: 2,
        cookie: 3,
        transport: 4,
    };
    assert!(Framing::new(config.clone(), HeaderProtectionKey::new(FIXTURE_HEADER_KEY)).is_err());
    let framing = Framing::new(config, HeaderProtectionKey::new([0; 32])).unwrap();
    let mut rng = SmallRng::seed_from_u64(2);
    let mut data = wg_packet(Kind::Data, 32);
    framing.choose_header(Kind::Data, &mut data, &mut rng);
    framing.wrap(Kind::Data, &mut data, &mut rng);
    assert_eq!(data[4..8], FIXTURE_H4.to_le_bytes());
    assert_eq!(unwrap_first_fit(&framing, &mut data), Some(Kind::Data));
}

#[test]
fn equal_padded_handshake_lengths_are_allowed_and_trailers_are_optional() {
    let mut config = fixture_config();
    config.padding.response = 68;
    config.random_trailers = false;
    let framing = Framing::new(config, HeaderProtectionKey::new(FIXTURE_HEADER_KEY)).unwrap();
    let mut rng = SmallRng::seed_from_u64(5);
    for (kind, len) in [(Kind::Initiation, 148), (Kind::Response, 92)] {
        let mut packet = wg_packet(kind, len);
        framing.choose_header(kind, &mut packet, &mut rng);
        framing.wrap(kind, &mut packet, &mut rng);
        assert_eq!(packet.len(), 160);
        let mut with_trailer = packet.clone();
        with_trailer.extend_from_slice(&[0]);
        assert_eq!(unwrap_first_fit(&framing, &mut with_trailer), None);
        assert_eq!(unwrap_first_fit(&framing, &mut packet), Some(kind));
        kind.restore_header(&mut packet);
        assert_eq!(packet, wg_packet(kind, len));
    }
}

#[test]
fn handshake_trailer_budget_counts_padding_and_never_applies_to_data() {
    let mut config = fixture_config();
    config.padding.init = 352;
    let framing = Framing::new(config, HeaderProtectionKey::new(FIXTURE_HEADER_KEY)).unwrap();
    let mut rng = SmallRng::seed_from_u64(8);
    for (kind, len, wire_len) in [(Kind::Initiation, 148, 500), (Kind::Data, 36, 51)] {
        let mut packet = wg_packet(kind, len);
        framing.choose_header(kind, &mut packet, &mut rng);
        framing.wrap(kind, &mut packet, &mut rng);
        assert_eq!(packet.len(), wire_len);
        assert_eq!(unwrap_first_fit(&framing, &mut packet), Some(kind));
    }
    let mut response = wg_packet(Kind::Response, 92);
    framing.choose_header(Kind::Response, &mut response, &mut rng);
    framing.wrap(Kind::Response, &mut response, &mut rng);
    assert!((105..500).contains(&response.len()));
    assert_eq!(
        unwrap_first_fit(&framing, &mut response),
        Some(Kind::Response)
    );
    assert_eq!(response.len(), 92);
}

#[test]
fn signature_order_content_and_junk_sizes_match_the_reference() {
    let mut config = AmneziaConfig {
        junk: Junk {
            count: 12,
            min: 9,
            max: 11,
        },
        ..Default::default()
    };
    config.signatures[0] = SignaturePacket::parse("<b 0xabcdef><t><r 4><rc 8><rd 8>").unwrap();
    config.signatures[4] = SignaturePacket::parse("<b 0x3456>").unwrap();
    let framing = Framing::new(config.clone(), None).unwrap();
    let mut rng = SmallRng::seed_from_u64(9);
    let first = framing.initiation_prelude(0x11223344, &mut rng);
    assert_eq!(first.len(), 14);
    assert_eq!(first[0].len(), 27);
    assert_eq!(&first[0][..7], &[0xab, 0xcd, 0xef, 0x11, 0x22, 0x33, 0x44]);
    assert!(first[0][11..19].iter().all(u8::is_ascii_alphabetic));
    assert!(first[0][19..27].iter().all(u8::is_ascii_digit));
    assert_eq!(&first[1][..], &[0x34, 0x56]);
    assert!(first[2..].iter().all(|junk| (9..11).contains(&junk.len())));
    let second = framing.initiation_prelude(0x11223345, &mut rng);
    assert_eq!(second[0][6], 0x45);
    assert_ne!(first[0][7..], second[0][7..]);
    config.junk.max = 9;
    let fixed = Framing::new(config, None)
        .unwrap()
        .initiation_prelude(0, &mut rng);
    assert!(fixed[2..].iter().all(|junk| junk.len() == 9));
}

#[test]
fn arbitrary_datagrams_do_not_panic_in_framing() {
    let mut rng = SmallRng::seed_from_u64(11);
    for key in [None, HeaderProtectionKey::new(FIXTURE_HEADER_KEY)] {
        let framing = Framing::new(fixture_config(), key).unwrap();
        for mut packet in random_datagrams(&mut rng) {
            let _ = unwrap_first_fit(&framing, &mut packet);
        }
    }
}

#[test]
fn arbitrary_datagrams_with_any_header_unwrap_to_every_kind() {
    let mut rng = SmallRng::seed_from_u64(12);
    for key in [None, HeaderProtectionKey::new(FIXTURE_HEADER_KEY)] {
        for trailers in [false, true] {
            let framing = Framing::new(all_headers_config(trailers), key.clone()).unwrap();
            let mut reached = Vec::new();
            for mut packet in random_datagrams(&mut rng) {
                let Some(kind) = unwrap_first_fit(&framing, &mut packet) else {
                    continue;
                };
                match kind.fixed_size() {
                    Some(size) => assert_eq!(packet.len(), size),
                    None => assert!(packet.len() >= DATA_OVERHEAD_SIZE),
                }
                if !reached.contains(&kind) {
                    reached.push(kind);
                }
            }
            for kind in Kind::IN_RECEIVE_ORDER {
                assert!(reached.contains(&kind), "{kind:?}, trailers: {trailers}");
            }
        }
    }
}
