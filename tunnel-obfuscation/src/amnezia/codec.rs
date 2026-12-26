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
use zeroize::Zeroizing;

use crate::wireguard::{self, HANDSHAKE_INITIATION_SIZE, MAC_LEN};

use super::framing::{Framing, Kind};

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

    fn decode_at(&self, packet: &mut BytesMut, now: Instant) -> bool {
        let mut candidate = [0u8; HANDSHAKE_INITIATION_SIZE];
        for kind in [Kind::Initiation, Kind::Response] {
            if let Some(body) = self.framing.inspect_fixed(packet, kind, &mut candidate)
                && wireguard::verify_mac1(body, &self.own_mac1_key)
            {
                kind.restore_header(body);
                wireguard::write_mac1(body, &self.own_mac1_key);
                wireguard::write_mac2(body, None);
                packet.clear();
                packet.extend_from_slice(body);
                return true;
            }
        }
        if let Some(body) = self
            .framing
            .inspect_fixed(packet, Kind::Cookie, &mut candidate)
            && self
                .handshake
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .consume_cookie(body, &self.peer_cookie_key, now)
        {
            return false;
        }
        if self.framing.unwrap_data(packet) {
            Kind::Data.restore_header(packet);
            return true;
        }
        false
    }
}

struct SentHandshake {
    index: u32,
    mac1: [u8; MAC_LEN],
}

struct Cookie {
    received_at: Instant,
    value: Zeroizing<[u8; MAC_LEN]>,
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
            .map(|cookie| &*cookie.value)
    }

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
