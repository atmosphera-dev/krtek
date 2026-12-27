use std::{
    sync::{Mutex, PoisonError},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use bytes::BytesMut;
use rand::Rng;
use talpid_types::net::{
    amnezia::{AmneziaConfig, ConfigError, HeaderProtectionKey},
    wireguard::PublicKey,
};

use crate::wireguard::{
    self, COOKIE_REPLY_SIZE, HANDSHAKE_INITIATION_SIZE, HANDSHAKE_RESPONSE_SIZE, MAC_LEN,
};

use super::framing::{Framing, HeaderMask, Kind};

const COOKIE_LIFETIME: Duration = Duration::from_secs(120);

/// Translates between standard WireGuard datagrams and one peer's AmneziaWG encoding.
///
/// The same codec must be used for both directions so the cookie reply can be matched
/// with the handshake sent to that peer.
pub struct Codec {
    framing: Framing,
    own_mac1_key: [u8; 32],
    peer_mac1_key: [u8; 32],
    peer_cookie_key: [u8; 32],
    handshake: Mutex<HandshakeState>,
}

impl Codec {
    pub fn new(
        config: AmneziaConfig,
        header_key: Option<HeaderProtectionKey>,
        own_public: &PublicKey,
        peer_public: &PublicKey,
    ) -> Result<Self, ConfigError> {
        Ok(Self {
            framing: Framing::new(config, header_key)?,
            own_mac1_key: wireguard::mac1_key(own_public),
            peer_mac1_key: wireguard::mac1_key(peer_public),
            peer_cookie_key: wireguard::cookie_key(peer_public),
            handshake: Mutex::default(),
        })
    }

    /// Encode `packet` in place, returning the datagrams to send before it.
    /// `None` means drop the packet.
    pub fn encode(&self, packet: &mut BytesMut) -> Option<Vec<BytesMut>> {
        self.encode_at(packet, Instant::now(), SystemTime::now(), &mut rand::rng())
    }

    fn encode_at(
        &self,
        packet: &mut BytesMut,
        now: Instant,
        wall_time: SystemTime,
        rng: &mut impl Rng,
    ) -> Option<Vec<BytesMut>> {
        let kind = Kind::from_wireguard(packet)?;
        if kind == Kind::Cookie {
            return None;
        }
        let prelude = if kind == Kind::Initiation {
            self.framing
                .initiation_prelude(unix_seconds(wall_time), rng)
        } else {
            Vec::new()
        };
        self.framing.choose_header(kind, packet, rng);
        if matches!(kind, Kind::Initiation | Kind::Response) {
            self.sign_handshake(packet, now);
        }
        self.framing.wrap(kind, packet, rng);
        Some(prelude)
    }

    fn sign_handshake(&self, packet: &mut [u8], now: Instant) {
        let mac1 = wireguard::write_mac1(packet, &self.peer_mac1_key);
        let mut handshake = self
            .handshake
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        wireguard::write_mac2(packet, handshake.cookie_at(now));
        handshake.last_sent = Some(SentHandshake {
            index: wireguard::sender_index(packet),
            mac1,
        });
    }

    /// Decode in place. `true` means the packet is ready for WireGuard.
    /// Cookie replies are consumed here.
    pub fn decode(&self, packet: &mut BytesMut) -> bool {
        self.decode_at(packet, Instant::now())
    }

    /// Header ranges can be wide, so a data packet may look like a handshake or a cookie
    /// reply. Those are only taken if they authenticate; until then the packet is unchanged.
    fn decode_at(&self, packet: &mut BytesMut, now: Instant) -> bool {
        let mask = self.framing.header_mask(packet);
        for kind in Kind::IN_RECEIVE_ORDER {
            if !self.framing.fits(kind, packet, &mask) {
                continue;
            }
            match kind {
                Kind::Initiation => {
                    if self.is_handshake::<HANDSHAKE_INITIATION_SIZE>(kind, packet) {
                        self.take_handshake(kind, packet, mask);
                        return true;
                    }
                }
                Kind::Response => {
                    if self.is_handshake::<HANDSHAKE_RESPONSE_SIZE>(kind, packet) {
                        self.take_handshake(kind, packet, mask);
                        return true;
                    }
                }
                Kind::Cookie => {
                    if self.take_cookie(packet, now) {
                        return false;
                    }
                }
                Kind::Data => {
                    self.take_data(packet, mask);
                    return true;
                }
            }
        }
        false
    }

    /// Whether a packet that fits `kind` has a `mac1` made with our key.
    fn is_handshake<const SIZE: usize>(&self, kind: Kind, packet: &[u8]) -> bool {
        let message: [u8; SIZE] = self.framing.copy_message(kind, packet);
        wireguard::verify_mac1(&message, &self.own_mac1_key)
    }

    fn take_handshake(&self, kind: Kind, packet: &mut BytesMut, mask: HeaderMask) {
        self.framing.unwrap(kind, packet, mask);
        kind.restore_header(packet);
        wireguard::write_mac1(packet, &self.own_mac1_key);
        wireguard::write_mac2(packet, None);
    }

    /// Keep the cookie if the packet is an authentic reply to the last handshake we sent.
    fn take_cookie(&self, packet: &[u8], now: Instant) -> bool {
        let message: [u8; COOKIE_REPLY_SIZE] = self.framing.copy_message(Kind::Cookie, packet);
        self.handshake
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .consume_cookie(&message, &self.peer_cookie_key, now)
    }

    fn take_data(&self, packet: &mut BytesMut, mask: HeaderMask) {
        self.framing.unwrap(Kind::Data, packet, mask);
        Kind::Data.restore_header(packet);
    }
}

struct SentHandshake {
    index: u32,
    mac1: [u8; MAC_LEN],
}

struct Cookie {
    received_at: Instant,
    value: [u8; MAC_LEN],
}

#[derive(Default)]
struct HandshakeState {
    last_sent: Option<SentHandshake>,
    cookie: Option<Cookie>,
}

impl HandshakeState {
    fn cookie_at(&self, now: Instant) -> Option<&[u8; MAC_LEN]> {
        self.cookie
            .as_ref()
            .filter(|cookie| now.saturating_duration_since(cookie.received_at) < COOKIE_LIFETIME)
            .map(|cookie| &cookie.value)
    }

    /// A handshake is answered by at most one cookie reply. Forgetting the handshake keeps a
    /// repeated reply from extending the life of its cookie.
    fn consume_cookie(&mut self, packet: &[u8], key: &[u8; 32], now: Instant) -> bool {
        if let Some(sent) = &self.last_sent
            && sent.index == wireguard::cookie_receiver_index(packet)
            && let Some(value) = wireguard::decrypt_cookie(packet, key, &sent.mac1)
        {
            self.cookie = Some(Cookie {
                received_at: now,
                value,
            });
            self.last_sent = None;
            return true;
        }
        false
    }
}

fn unix_seconds(time: SystemTime) -> u32 {
    match time.duration_since(UNIX_EPOCH) {
        Ok(since_epoch) => since_epoch.as_secs() as u32,
        Err(before_epoch) => {
            let duration = before_epoch.duration();
            let seconds_ceil =
                (duration.as_secs() as u32).wrapping_add(u32::from(duration.subsec_nanos() != 0));
            seconds_ceil.wrapping_neg()
        }
    }
}

#[cfg(test)]
#[path = "codec_tests.rs"]
mod tests;
