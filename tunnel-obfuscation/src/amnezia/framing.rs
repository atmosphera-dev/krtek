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
    #[cfg(test)]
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

    /// Inspect a fixed-size candidate (`Initiation`, `Response`, or `Cookie`) into `out` without
    /// mutating `packet`. Callers authenticate the returned body before committing so collisions
    /// with wide header ranges or unequal padding fall through to other kinds (including `Data`).
    pub(super) fn inspect_fixed<'a>(
        &self,
        packet: &[u8],
        kind: Kind,
        out: &'a mut [u8; HANDSHAKE_INITIATION_SIZE],
    ) -> Option<&'a mut [u8]> {
        let size = kind.fixed_size()?;
        let padding = kind.padding(&self.config.padding);
        if !kind.accepts_len(packet.len(), padding, self.config.random_trailers) {
            return None;
        }
        let mut cipher = self.header_cipher(packet);
        if self.header_key.is_some() && cipher.is_none() {
            return None;
        }
        let mut mask = [0; TYPE_LEN];
        if let Some(cipher) = &mut cipher {
            cipher.apply_keystream(&mut mask);
        }
        let bytes: [u8; TYPE_LEN] = packet[padding..padding + TYPE_LEN]
            .try_into()
            .expect("type field fits");
        let header = u32::from_le_bytes(bytes) ^ u32::from_le_bytes(mask);
        if !kind.headers(&self.config.headers).contains(&header) {
            return None;
        }
        let body = &mut out[..size];
        body.copy_from_slice(&packet[padding..padding + size]);
        if let Some(mut cipher) = cipher {
            for (byte, mask) in body[..TYPE_LEN].iter_mut().zip(mask) {
                *byte ^= mask;
            }
            cipher.apply_keystream(&mut body[TYPE_LEN..size]);
        }
        Some(body)
    }

    /// Unwrap a transport data packet in place without copying its payload.
    /// The custom type is still present in the returned body.
    pub(super) fn unwrap_data(&self, packet: &mut BytesMut) -> bool {
        let padding = Kind::Data.padding(&self.config.padding);
        if !Kind::Data.accepts_len(packet.len(), padding, self.config.random_trailers) {
            return false;
        }
        let mut cipher = self.header_cipher(packet);
        if self.header_key.is_some() && cipher.is_none() {
            return false;
        }
        let mut mask = [0; TYPE_LEN];
        if let Some(cipher) = &mut cipher {
            cipher.apply_keystream(&mut mask);
        }
        let bytes: [u8; TYPE_LEN] = packet[padding..padding + TYPE_LEN]
            .try_into()
            .expect("type field fits");
        let header = u32::from_le_bytes(bytes) ^ u32::from_le_bytes(mask);
        if !Kind::Data.headers(&self.config.headers).contains(&header) {
            return false;
        }
        packet.advance(padding);
        if let Some(mut cipher) = cipher {
            for (byte, mask) in packet[..TYPE_LEN].iter_mut().zip(mask) {
                *byte ^= mask;
            }
            cipher.apply_keystream(&mut packet[TYPE_LEN..DATA_HEADER_LEN]);
        }
        true
    }

    /// Strip the prefix and any trailer in place without copying the payload.
    /// The custom type and MACs are still present in the returned body.
    #[cfg(test)]
    pub(super) fn unwrap(&self, packet: &mut BytesMut) -> Option<Kind> {
        let mut cipher = self.header_cipher(packet);
        if self.header_key.is_some() && cipher.is_none() {
            return None;
        }
        let mut mask = [0; TYPE_LEN];
        if let Some(cipher) = &mut cipher {
            cipher.apply_keystream(&mut mask);
        }
        let kind = self.detect(packet, u32::from_le_bytes(mask))?;
        packet.advance(kind.padding(&self.config.padding));
        if let Some(len) = kind.fixed_size() {
            packet.truncate(len);
        }
        if let Some(mut cipher) = cipher {
            for (byte, mask) in packet[..TYPE_LEN].iter_mut().zip(mask) {
                *byte ^= mask;
            }
            cipher.apply_keystream(&mut packet[TYPE_LEN..kind.protected_len()]);
        }
        Some(kind)
    }

    fn header_cipher(&self, packet: &[u8]) -> Option<ChaCha20> {
        let key = self.header_key.as_ref()?;
        let nonce: &[u8; NONCE_LEN] = packet.get(..NONCE_LEN)?.try_into().ok()?;
        Some(ChaCha20::new(key.as_bytes().into(), nonce.into()))
    }

    #[cfg(test)]
    fn detect(&self, packet: &[u8], mask: u32) -> Option<Kind> {
        Kind::IN_RECEIVE_ORDER.into_iter().find(|kind| {
            let padding = kind.padding(&self.config.padding);
            if !kind.accepts_len(packet.len(), padding, self.config.random_trailers) {
                return false;
            }
            let bytes = packet[padding..padding + TYPE_LEN]
                .try_into()
                .expect("type field fits");
            let header = u32::from_le_bytes(bytes) ^ mask;
            kind.headers(&self.config.headers).contains(&header)
        })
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
    let mut rendered = BytesMut::with_capacity(signature.rendered_len().unwrap_or(0));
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
    match alphabet {
        Some(alphabet) => {
            for byte in bytes {
                *byte = alphabet[rng.random_range(0..alphabet.len())];
            }
        }
        None => rng.fill(bytes),
    }
}
