//! What every Home WireGuard engine shares: settings, endpoint lookup inside Mullvad, sizes,
//! address families, timers, AmneziaWG and the outer datagrams.
//!
//! The engines differ in where packets come from and go to. On Android they belong to the
//! packet broker (`home_tunnel`), on Linux to a TUN device (`home_native`).

use std::{
    io,
    net::SocketAddr,
    sync::Arc,
    time::{Duration, Instant, SystemTime},
};

use gotatun::{
    device::{Device, DeviceTransports, Peer},
    noise::TimerParams,
    x25519,
};
use ipnetwork::IpNetwork;
use talpid_types::{
    net::{
        amnezia::ConfigError,
        wireguard::{PeerConfig, PresharedKey, PrivateKey, PublicKey},
    },
    relay_flow::RelaySources,
};
use tunnel_obfuscation::amnezia::Codec;

pub use self::amnezia::Amnezia;
use self::nested::{assigned_sources_for_mtu, effective_direct_mtu, effective_nested_mtu};
pub(super) use self::{
    nested::{MullvadResolver, resolve_endpoint},
    wire::{DirectUdp, Platform, SendPermission, WireUdp, prepare},
};
use super::to_gotatun_peer;

mod amnezia;
mod nested;
pub(super) mod patience;
pub(super) mod requests;
mod wire;

/// Runtime Home settings and secret material, before selecting a network.
pub struct HomeRoamingConfig {
    /// A DNS name or an IP literal, without brackets or the port.
    pub endpoint_host: String,
    /// WireGuard peer UDP port.
    pub endpoint_port: u16,
    /// Home interface private key.
    pub private_key: PrivateKey,
    /// Remote Home peer's public key.
    pub public_key: PublicKey,
    /// Optional WireGuard preshared key.
    pub psk: Option<PresharedKey>,
    /// WireGuard AllowedIPs, independent of capture routes.
    pub allowed_ips: Vec<IpNetwork>,
    /// Persistent keepalive in seconds; absent or zero keeps it off.
    pub keepalive: Option<u16>,
    /// Home-assigned addresses used inside the tunnel.
    pub assigned: RelaySources,
    /// User-supplied Home MTU, before applying a nested carrier's limit.
    pub configured_mtu: Option<u16>,
    /// Use only the verified Mullvad carrier, including for endpoint DNS.
    pub route_through_mullvad: bool,
    /// AmneziaWG settings; `None` speaks standard WireGuard.
    pub amnezia: Option<Amnezia>,
}

impl HomeRoamingConfig {
    pub(super) fn codec(&self) -> Result<Option<Arc<Codec>>, ConfigError> {
        self.amnezia
            .as_ref()
            .map(|amnezia| amnezia.codec(&self.private_key.public_key(), &self.public_key))
            .transpose()
    }

    /// MTU and usable addresses of a direct connection, or `None` if AmneziaWG padding leaves
    /// no room for any assigned address. Plain WireGuard keeps its configured values.
    #[cfg(any(target_os = "android", test))]
    pub(super) fn direct_limits(&self, endpoint_is_ipv6: bool) -> Option<(u16, RelaySources)> {
        let mtu = self.direct_mtu(endpoint_is_ipv6, self.configured_mtu);
        if self.amnezia.is_none() {
            return Some((mtu, self.assigned));
        }
        self.usable_at(mtu)
    }

    /// `wanted` for a direct connection, less what AmneziaWG padding takes.
    pub(super) fn direct_mtu(&self, endpoint_is_ipv6: bool, wanted: Option<u16>) -> u16 {
        let s4 = self.amnezia.as_ref().map(Amnezia::transport_padding);
        effective_direct_mtu(endpoint_is_ipv6, wanted, s4)
    }

    /// MTU and usable addresses inside a Mullvad tunnel of `mullvad_mtu`, or `None` if no
    /// assigned address fits.
    pub(super) fn nested_limits(
        &self,
        mullvad_mtu: u16,
        endpoint_is_ipv6: bool,
    ) -> Option<(u16, RelaySources)> {
        self.usable_at(effective_nested_mtu(
            mullvad_mtu,
            endpoint_is_ipv6,
            self.configured_mtu,
            self.data_padding(),
        ))
    }

    /// Bytes that AmneziaWG adds to every data packet.
    pub(super) fn data_padding(&self) -> u16 {
        self.amnezia.as_ref().map_or(0, Amnezia::transport_padding)
    }

    /// `mtu` with the assigned addresses that work at that size, or `None` if none does.
    pub(super) fn usable_at(&self, mtu: u16) -> Option<(u16, RelaySources)> {
        let assigned = assigned_sources_for_mtu(self.assigned, mtu);
        (assigned.ipv4.is_some() || assigned.ipv6.is_some()).then_some((mtu, assigned))
    }

    pub(super) fn resolved(
        &self,
        endpoint: SocketAddr,
        assigned: RelaySources,
        mtu: u16,
    ) -> HomeDeviceConfig {
        HomeDeviceConfig {
            private_key: self.private_key.clone(),
            peer: PeerConfig {
                public_key: self.public_key.clone(),
                psk: self.psk.clone(),
                allowed_ips: self.allowed_ips.clone(),
                endpoint,
                constant_packet_size: false,
            },
            keepalive: self.keepalive,
            assigned,
            mtu,
            timer_params: self.amnezia.as_ref().map(Amnezia::timer_params),
        }
    }
}

/// Runtime configuration after resolving the endpoint on the selected physical network.
pub struct HomeDeviceConfig {
    /// Private key of the local Home WireGuard interface.
    pub private_key: PrivateKey,
    /// Home peer and its resolved UDP endpoint and AllowedIPs.
    pub peer: PeerConfig,
    /// Persistent keepalive interval in seconds; `None` and zero disable it.
    pub keepalive: Option<u16>,
    /// Home-assigned source addresses used inside WireGuard.
    pub assigned: RelaySources,
    /// Home interface MTU, independent of the shared capture MTU.
    pub mtu: u16,
    /// WireGuard timers that differ from the standard ones.
    pub timer_params: Option<TimerParams>,
}

/// The Home peer as GotaTun takes it.
pub(super) fn home_peer(
    peer: &PeerConfig,
    keepalive: Option<u16>,
    timer_params: Option<TimerParams>,
) -> Peer {
    let mut peer = to_gotatun_peer(peer, None);
    peer.keepalive = keepalive.filter(|seconds| *seconds != 0);
    peer.danger_timer_params = timer_params;
    peer
}

/// Begin anew with a server, at the address where it was last heard. With a keepalive the engine
/// asks it for a handshake now, without one only when an app sends something.
pub(super) async fn restart_peer(device: &Device<impl DeviceTransports>, mut peer: Peer) -> bool {
    let restarted = device
        .write(async |device| {
            let known = device.peers().await;
            if let Some(known) = known
                .into_iter()
                .find(|known| known.peer.public_key == peer.public_key)
            {
                peer.endpoint = known.peer.endpoint.or(peer.endpoint);
            }
            device.remove_peer(&peer.public_key).await;
            device.add_peer(peer)
        })
        .await;
    restarted.unwrap_or(false)
}

/// What an engine needs to begin anew with the same server.
pub(super) struct Server {
    pub peer: PeerConfig,
    pub timer_params: Option<TimerParams>,
}

impl Server {
    pub(super) fn with_keepalive(&self, keepalive: Option<u16>) -> Peer {
        home_peer(&self.peer, keepalive, self.timer_params.clone())
    }

    /// As [`restart_peer`].
    pub(super) async fn restart(
        &self,
        device: &Device<impl DeviceTransports>,
        keepalive: Option<u16>,
    ) {
        if !restart_peer(device, self.with_keepalive(keepalive)).await {
            log::warn!("The WireGuard server could not be asked again");
        }
    }

    pub(super) async fn set_keepalive(
        &self,
        device: &Device<impl DeviceTransports>,
        keepalive: Option<u16>,
    ) {
        let key = x25519::PublicKey::from(*self.peer.public_key.as_bytes());
        let changed = device
            .write(async |device| {
                device
                    .modify_peer(&key, |server| server.set_keepalive(keepalive))
                    .await
            })
            .await;
        if !changed.unwrap_or(false) {
            log::warn!("The WireGuard tunnel's keepalive could not be set");
        }
    }
}

/// Time since the last authenticated handshake with the only peer, the Home peer.
pub(super) async fn handshake_age(device: &Device<impl DeviceTransports>) -> Option<Duration> {
    device
        .read(async |device| device.peers().await)
        .await
        .iter()
        .find_map(|peer| peer.stats.last_handshake)
}

/// Observational only; attachment and packet admission are independent.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HomeCarrierStatus {
    /// No authenticated handshake for the current inputs.
    Connecting,
    /// This profile requires a Mullvad connection which is not yet available.
    WaitingForMullvad,
    /// Last authenticated handshake for the current attempt, in Unix seconds.
    Connected(i64),
    /// Setup failed or the device stopped unexpectedly on the current inputs.
    Failed,
}

/// Dates the handshakes of one attempt.
pub(super) struct HandshakeClock {
    // A fixed clock anchor per attempt avoids wall-clock jumps changing a
    // timestamp when GotaTun reports the same handshake with an older age.
    anchor: (Instant, SystemTime),
    previous: Option<(Instant, Instant)>,
}

impl HandshakeClock {
    pub(super) fn start() -> Self {
        Self {
            anchor: (Instant::now(), SystemTime::now()),
            previous: None,
        }
    }

    /// Unix seconds of a handshake that was not reported before.
    pub(super) async fn sample(&mut self, device: &Device<impl DeviceTransports>) -> Option<i64> {
        let before = Instant::now();
        let age = tokio::time::timeout(Duration::from_millis(50), handshake_age(device))
            .await
            .ok()
            .flatten()?;
        handshake_time(self.anchor, before, Instant::now(), age, &mut self.previous)
    }
}

fn handshake_time(
    (monotonic, wall): (Instant, SystemTime),
    before: Instant,
    after: Instant,
    age: Duration,
    previous: &mut Option<(Instant, Instant)>,
) -> Option<i64> {
    let lower = before.checked_sub(age)?;
    let upper = after.checked_sub(age)?;
    if let Some((last_lower, last_upper)) = previous.as_mut()
        && lower <= *last_upper
        && *last_lower <= upper
    {
        *last_lower = (*last_lower).max(lower);
        *last_upper = (*last_upper).min(upper);
        return None;
    }
    let wall = if upper >= monotonic {
        wall.checked_add(upper - monotonic)?
    } else {
        wall.checked_sub(monotonic - upper)?
    };
    let seconds =
        i64::try_from(wall.duration_since(SystemTime::UNIX_EPOCH).ok()?.as_secs()).ok()?;
    *previous = Some((lower, upper));
    (seconds > 0).then_some(seconds)
}

pub(super) fn retired() -> io::Error {
    io::ErrorKind::BrokenPipe.into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use talpid_types::net::amnezia::{AmneziaConfig, Padding};

    #[test]
    fn home_direct_limits_drop_families_only_for_amnezia() {
        let dual = RelaySources {
            ipv4: Some([10, 0, 0, 2].into()),
            ipv6: Some("fd00::2".parse().unwrap()),
        };
        let v4 = RelaySources { ipv6: None, ..dual };
        let v6 = RelaySources { ipv4: None, ..dual };
        let limits = |s4: Option<usize>, assigned, mtu| {
            let key = PrivateKey::new_from_random();
            HomeRoamingConfig {
                endpoint_host: "192.0.2.1".into(),
                endpoint_port: 51820,
                public_key: key.public_key(),
                private_key: key,
                psk: None,
                allowed_ips: vec![],
                keepalive: None,
                assigned,
                configured_mtu: Some(mtu),
                route_through_mullvad: false,
                amnezia: s4.map(|transport| {
                    let padding = Padding {
                        transport,
                        ..Default::default()
                    };
                    let config = AmneziaConfig {
                        padding,
                        ..Default::default()
                    };
                    Amnezia::new(config, None).ok().unwrap()
                }),
            }
            .direct_limits(false)
        };
        assert_eq!(limits(None, dual, 1000), Some((1000, dual)));
        assert_eq!(limits(None, v6, 500), Some((500, v6)));
        assert_eq!(limits(Some(60), dual, 1420), Some((1380, dual)));
        assert_eq!(limits(Some(200), dual, 1420), Some((1240, v4)));
        assert_eq!(limits(Some(200), v6, 1420), None);
        assert_eq!(limits(Some(0), dual, 500), None);
    }

    #[test]
    fn home_tunnel_status_dates_and_deduplicates_the_same_handshake_age() {
        let now = Instant::now();
        let anchor = (now, SystemTime::UNIX_EPOCH + Duration::from_secs(100));
        let mut previous = None;
        let mut observe = |before, after, age| {
            handshake_time(
                anchor,
                now + Duration::from_millis(before),
                now + Duration::from_millis(after),
                Duration::from_millis(age),
                &mut previous,
            )
        };
        assert_eq!(observe(1_990, 2_010, 1_000), Some(101));
        assert_eq!(
            observe(2_975, 2_995, 2_000),
            None,
            "the same age sample straddles a wall-second boundary"
        );
        assert_eq!(observe(3_500, 3_510, 100), Some(103));
    }
}
