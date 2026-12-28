//! Packet shape, padding, and header protection (without the handshake MACs).

use std::ops::RangeInclusive;

use bytes::{Buf as _, BytesMut};
use chacha20::{
    ChaCha20,
    cipher::{KeyIvInit as _, StreamCipher as _},
};
use rand::Rng;
use talpid_types::net::amnezia::{
    AmneziaConfig, ConfigError, HeaderProtectionKey, Headers, Padding, SignaturePacket,
    SignatureTag,
};

use crate::wireguard::{
    COOKIE_REPLY, COOKIE_REPLY_SIZE, DATA, DATA_OVERHEAD_SIZE, HANDSHAKE_INITIATION,
    HANDSHAKE_INITIATION_SIZE, HANDSHAKE_RESPONSE, HANDSHAKE_RESPONSE_SIZE,
};

const NONCE_LEN: usize = 12;
const TYPE_LEN: usize = 4;
const DATA_HEADER_LEN: usize = 16;
const TRAILER_WINDOW: usize = 500;
const LETTERS: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";
const DIGITS: &[u8] = b"0123456789";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Initiation,
    Response,
    Cookie,
    Data,
}

impl Kind {
    pub(super) const IN_RECEIVE_ORDER: [Self; 4] =
        [Self::Initiation, Self::Response, Self::Cookie, Self::Data];

    pub(super) fn from_wireguard(packet: &[u8]) -> Option<Self> {
        let fields: [u8; TYPE_LEN] = packet.get(..TYPE_LEN)?.try_into().ok()?;
        let [kind, 0, 0, 0] = fields else {
            return None;
        };
        match (kind, packet.len()) {
            (HANDSHAKE_INITIATION, HANDSHAKE_INITIATION_SIZE) => Some(Self::Initiation),
            (HANDSHAKE_RESPONSE, HANDSHAKE_RESPONSE_SIZE) => Some(Self::Response),
            (COOKIE_REPLY, COOKIE_REPLY_SIZE) => Some(Self::Cookie),
            (DATA, DATA_OVERHEAD_SIZE..) => Some(Self::Data),
            _ => None,
        }
    }

    pub(super) fn restore_header(self, packet: &mut [u8]) {
        let kind = match self {
            Self::Initiation => HANDSHAKE_INITIATION,
            Self::Response => HANDSHAKE_RESPONSE,
            Self::Cookie => COOKIE_REPLY,
            Self::Data => DATA,
        };
        write_header(packet, u32::from(kind));
    }

    fn accepts_len(self, len: usize, padding: usize, trailers: bool) -> bool {
        let Some(size) = self.fixed_size() else {
            return len >= padding + DATA_OVERHEAD_SIZE;
        };
        let expected = padding + size;
        len == expected || trailers && len > expected
    }

    pub(super) fn fixed_size(self) -> Option<usize> {
        match self {
            Self::Initiation => Some(HANDSHAKE_INITIATION_SIZE),
            Self::Response => Some(HANDSHAKE_RESPONSE_SIZE),
            Self::Cookie => Some(COOKIE_REPLY_SIZE),
            Self::Data => None,
        }
    }

    fn protected_len(self) -> usize {
        self.fixed_size().unwrap_or(DATA_HEADER_LEN)
    }

    fn padding(self, padding: &Padding) -> usize {
        match self {
            Self::Initiation => padding.init,
            Self::Response => padding.response,
            Self::Cookie => padding.cookie,
            Self::Data => padding.transport,
        }
    }

    fn headers(self, headers: &Headers) -> &RangeInclusive<u32> {
        match self {
            Self::Initiation => &headers.init,
            Self::Response => &headers.response,
            Self::Cookie => &headers.cookie,
            Self::Data => &headers.transport,
        }
    }
}

/// The header protection of one received packet. Changes nothing if there is no header key.
pub(super) struct HeaderMask {
    type_mask: [u8; TYPE_LEN],
    /// Continues after the type field.
    cipher: Option<ChaCha20>,
}

impl HeaderMask {
    fn new(mut cipher: Option<ChaCha20>) -> Self {
        let mut type_mask = [0; TYPE_LEN];
        if let Some(cipher) = &mut cipher {
            cipher.apply_keystream(&mut type_mask);
        }
        Self { type_mask, cipher }
    }

    fn unmask_type(&self, header: [u8; TYPE_LEN]) -> u32 {
        u32::from_le_bytes(header) ^ u32::from_le_bytes(self.type_mask)
    }

    /// `protected` is the whole protected part of a message, starting with its type field.
    fn unmask(self, protected: &mut [u8]) {
        let (header, rest) = protected.split_at_mut(TYPE_LEN);
        for (byte, mask) in header.iter_mut().zip(self.type_mask) {
            *byte ^= mask;
        }
        if let Some(mut cipher) = self.cipher {
            cipher.apply_keystream(rest);
        }
    }
}

pub(super) struct Framing {
    config: AmneziaConfig,
    header_key: Option<HeaderProtectionKey>,
}

impl Framing {
    pub(super) fn new(
        config: AmneziaConfig,
        header_key: Option<HeaderProtectionKey>,
    ) -> Result<Self, ConfigError> {
        config.validate(header_key.is_some())?;
        Ok(Self { config, header_key })
    }

    /// The MACs, if any, have to be calculated after this step and before `wrap`.
    pub(super) fn choose_header(&self, kind: Kind, packet: &mut [u8], rng: &mut impl Rng) {
        let header = rng.random_range(kind.headers(&self.config.headers).clone());
        write_header(packet, header);
    }

    /// Wrap a packet whose kind and length have already been checked by `Kind::from_wireguard`.
    pub(super) fn wrap(&self, kind: Kind, packet: &mut BytesMut, rng: &mut impl Rng) {
        let padding = kind.padding(&self.config.padding);
        let body_end = padding + packet.len();
        let trailer = self.trailer_len(kind, body_end, rng);
        packet.resize(body_end + trailer, 0);
        if padding != 0 {
            packet.copy_within(..body_end - padding, padding);
            rng.fill(&mut packet[..padding]);
        }
        if let Some(mut cipher) = self.header_cipher(packet) {
            cipher.apply_keystream(&mut packet[padding..padding + kind.protected_len()]);
        }
        rng.fill(&mut packet[body_end..]);
    }

    fn trailer_len(&self, kind: Kind, len: usize, rng: &mut impl Rng) -> usize {
        if self.config.random_trailers
            && matches!(kind, Kind::Initiation | Kind::Response)
            && len < TRAILER_WINDOW
        {
            return rng.random_range(0..TRAILER_WINDOW - len);
        }
        0
    }

    /// Has to be called before the packet is changed: the nonce is at its start.
    pub(super) fn header_mask(&self, packet: &[u8]) -> HeaderMask {
        HeaderMask::new(self.header_cipher(packet))
    }

    /// Whether the length and the header allow `packet` to be of this kind. Header ranges can
    /// be wide, so a packet of another kind may fit as well.
    pub(super) fn fits(&self, kind: Kind, packet: &[u8], mask: &HeaderMask) -> bool {
        let padding = kind.padding(&self.config.padding);
        if !kind.accepts_len(packet.len(), padding, self.config.random_trailers) {
            return false;
        }
        let header = packet[padding..padding + TYPE_LEN]
            .try_into()
            .expect("type field fits");
        kind.headers(&self.config.headers)
            .contains(&mask.unmask_type(header))
    }

    /// The unmasked message of a packet that fits the fixed-size `kind`, without its prefix
    /// and trailer. `SIZE` is the size of that kind.
    pub(super) fn copy_message<const SIZE: usize>(&self, kind: Kind, packet: &[u8]) -> [u8; SIZE] {
        debug_assert_eq!(kind.fixed_size(), Some(SIZE));
        let padding = kind.padding(&self.config.padding);
        let mut message: [u8; SIZE] = packet[padding..padding + SIZE]
            .try_into()
            .expect("the message fits");
        self.header_mask(packet).unmask(&mut message);
        message
    }

    /// Strip the prefix and any trailer of a packet that fits `kind`, without copying the
    /// payload. The custom type and MACs are still present in the remaining message.
    pub(super) fn unwrap(&self, kind: Kind, packet: &mut BytesMut, mask: HeaderMask) {
        packet.advance(kind.padding(&self.config.padding));
        if let Some(len) = kind.fixed_size() {
            packet.truncate(len);
        }
        mask.unmask(&mut packet[..kind.protected_len()]);
    }

    fn header_cipher(&self, packet: &[u8]) -> Option<ChaCha20> {
        let key = self.header_key.as_ref()?;
        let nonce: &[u8; NONCE_LEN] = packet.get(..NONCE_LEN)?.try_into().ok()?;
        Some(ChaCha20::new(key.as_bytes().into(), nonce.into()))
    }

    /// Signature packets precede junk. Both are generated independently for each initiation.
    pub(super) fn initiation_prelude(
        &self,
        unix_seconds: u32,
        rng: &mut impl Rng,
    ) -> Vec<BytesMut> {
        let mut datagrams: Vec<_> = self
            .config
            .signatures
            .iter()
            .flatten()
            .map(|signature| render_signature(signature, unix_seconds, rng))
            .collect();
        for _ in 0..self.config.junk.count {
            let junk = &self.config.junk;
            // amneziawg-go uses min + fastrandn(max - min).
            let len = if junk.min == junk.max {
                junk.min
            } else {
                rng.random_range(junk.min..junk.max)
            };
            let mut datagram = BytesMut::zeroed(len);
            rng.fill(&mut datagram[..]);
            datagrams.push(datagram);
        }
        datagrams
    }
}

fn write_header(packet: &mut [u8], header: u32) {
    packet[..TYPE_LEN].copy_from_slice(&header.to_le_bytes());
}

fn render_signature(
    signature: &SignaturePacket,
    unix_seconds: u32,
    rng: &mut impl Rng,
) -> BytesMut {
    let mut rendered = BytesMut::new();
    for tag in signature.tags() {
        match tag {
            SignatureTag::Bytes(data) => rendered.extend_from_slice(data),
            SignatureTag::Timestamp => rendered.extend_from_slice(&unix_seconds.to_be_bytes()),
            SignatureTag::Random(len) => append_random(&mut rendered, *len, None, rng),
            SignatureTag::Letters(len) => append_random(&mut rendered, *len, Some(LETTERS), rng),
            SignatureTag::Digits(len) => append_random(&mut rendered, *len, Some(DIGITS), rng),
        }
    }
    rendered
}

fn append_random(output: &mut BytesMut, len: usize, alphabet: Option<&[u8]>, rng: &mut impl Rng) {
    let start = output.len();
    output.resize(start + len, 0);
    let bytes = &mut output[start..];
    rng.fill(bytes);
    if let Some(alphabet) = alphabet {
        for byte in bytes {
            *byte = alphabet[usize::from(*byte) % alphabet.len()];
        }
    }
}
