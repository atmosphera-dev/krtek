//! Runs every device given on the command line in this one process.
//!
//! `private-paths-engine NAME,PRIVATE_KEY,PEER_KEY,ENDPOINT,MARK,MTU ...`
//!
//! MARK 0 leaves the outer socket unmarked. The MTU is set before GotaTun starts,
//! because it pads packets to the MTU it knows and looks for a new one only every
//! three seconds. Addresses and routes are the caller's job, as they would be the
//! platform adapter's. The interfaces belong
//! to this process, so killing it removes them.

use std::{error::Error, net::SocketAddr, time::Duration};

use base64::{Engine, engine::general_purpose::STANDARD};
use gotatun::{
    device::{DefaultDeviceTransports, Device, DeviceBuilder, Peer},
    tun::tun_async_device::TunDevice,
    x25519::{PublicKey, StaticSecret},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn key(encoded: &str) -> Result<[u8; 32]> {
    STANDARD
        .decode(encoded)?
        .try_into()
        .map_err(|_| "a WireGuard key has 32 bytes".into())
}

async fn open(spec: &str) -> Result<(String, Device<DefaultDeviceTransports>)> {
    let [name, private_key, peer_key, endpoint, mark, mtu] = spec
        .split(',')
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| "expected NAME,PRIVATE_KEY,PEER_KEY,ENDPOINT,MARK,MTU")?;
    let mut peer = Peer::new(PublicKey::from(key(peer_key)?))
        .with_endpoint(endpoint.parse::<SocketAddr>()?)
        .with_allowed_ips(["0.0.0.0/0".parse()?, "::/0".parse()?]);
    peer.keepalive = Some(1);
    let mut config = tun::Configuration::default();
    config.tun_name(name).mtu(mtu.parse()?);
    let mut builder = DeviceBuilder::new()
        .with_default_udp()
        .with_ip(TunDevice::from_tun_device(tun::create_as_async(&config)?)?)
        .with_private_key(StaticSecret::from(key(private_key)?))
        .with_peer(peer);
    match mark.parse()? {
        0 => {}
        mark => builder = builder.with_fwmark(mark),
    }
    Ok((name.to_owned(), builder.build().await?))
}

#[tokio::main]
async fn main() -> Result<()> {
    let mut devices = Vec::new();
    for spec in std::env::args().skip(1) {
        devices.push(open(&spec).await?);
    }
    loop {
        for (name, device) in &devices {
            for peer in device.peers().await {
                println!("{name} handshake_age={:?}", peer.stats.last_handshake);
            }
        }
        tokio::select! {
            _ = tokio::signal::ctrl_c() => break,
            () = tokio::time::sleep(Duration::from_secs(5)) => {}
        }
    }
    for (_, device) in devices {
        device.stop().await;
    }
    Ok(())
}
