//! The TUN device of the Home tunnel.

use std::{
    io,
    net::{IpAddr, Ipv4Addr},
};

use gotatun::{
    packet::{Ip, Packet, PacketBufPool},
    tun::{
        IpRecv, IpSend, MtuWatcher,
        tun_async_device::{self, TunDevice},
    },
};
use talpid_tunnel::tun_provider::{self, TunConfig, TunProvider};
use talpid_types::relay_flow::RelaySources;
use tokio::sync::mpsc;

#[derive(Debug, thiserror::Error)]
pub(super) enum InterfaceError {
    #[error("failed to set up the TUN device")]
    Open(#[source] tun_provider::Error),
    #[error("failed to use the TUN device")]
    Use(#[source] tun_async_device::Error),
}

pub(super) struct Interface {
    device: TunDevice,
    /// What was asked for, and what the system accepted.
    wanted: RelaySources,
    assigned: RelaySources,
    mtu: u16,
    in_use: mpsc::Sender<()>,
    released: mpsc::Receiver<()>,
}

impl Interface {
    pub(super) fn open(name: &str, wanted: RelaySources, mtu: u16) -> Result<Self, InterfaceError> {
        let open = |assigned| TunProvider::new(tun_config(name, assigned, mtu)).open_tun();
        let ipv4_only = RelaySources {
            ipv6: None,
            ..wanted
        };
        let (tun, assigned) = match open(wanted) {
            Err(tun_provider::Error::SetIpv6(error)) if wanted.ipv4.is_some() => {
                log::warn!("No IPv6 in the WireGuard tunnel, the system refuses it: {error}");
                (open(ipv4_only), ipv4_only)
            }
            result => (result, wanted),
        };
        let tun = tun.map_err(InterfaceError::Open)?.into_inner().into_inner();
        let device = TunDevice::from_tun_device(tun).map_err(InterfaceError::Use)?;
        let (in_use, released) = mpsc::channel(1);
        Ok(Self {
            device,
            wanted,
            assigned,
            mtu,
            in_use,
            released,
        })
    }

    pub(super) fn fits(&self, wanted: RelaySources, mtu: u16) -> bool {
        self.wanted == wanted && self.mtu == mtu
    }

    pub(super) fn assigned(&self) -> RelaySources {
        self.assigned
    }

    pub(super) fn sender(&self) -> InterfaceSend {
        InterfaceSend {
            device: self.device.clone(),
            assigned: self.assigned,
            _in_use: self.in_use.clone(),
        }
    }

    pub(super) fn receiver(&self) -> InterfaceReceive {
        InterfaceReceive {
            device: self.device.clone(),
            mtu: self.mtu,
            _in_use: self.in_use.clone(),
        }
    }

    /// Remove the interface. A stopped WireGuard device lets go of its ends a moment later,
    /// so wait for them: the name is free again only then.
    pub(super) async fn close(self) {
        let Self {
            device,
            in_use,
            mut released,
            ..
        } = self;
        drop((device, in_use));
        let _ = released.recv().await;
    }
}

fn tun_config(name: &str, assigned: RelaySources, mtu: u16) -> TunConfig {
    TunConfig {
        name: Some(name.to_owned()),
        packet_information: false,
        addresses: super::addresses_of(assigned),
        mtu,
        // The rest is for the VPN interfaces of other systems.
        ipv4_gateway: Ipv4Addr::UNSPECIFIED,
        ipv6_gateway: None,
        routes: vec![],
        allow_lan: false,
        dns_servers: None,
        excluded_packages: vec![],
    }
}

/// Packets from the server. Only those for this device's own addresses are let in, or a
/// machine that forwards would pass them on to its other networks.
pub(super) struct InterfaceSend {
    device: TunDevice,
    assigned: RelaySources,
    // Last, so that the device is closed first.
    _in_use: mpsc::Sender<()>,
}

impl IpSend for InterfaceSend {
    async fn send(&mut self, packet: Packet<Ip>) -> io::Result<()> {
        if !is_for(self.assigned, packet.destination()) {
            return Ok(());
        }
        self.device.send(packet).await
    }
}

fn is_for(assigned: RelaySources, destination: Option<IpAddr>) -> bool {
    destination.is_some_and(|destination| assigned.contains(destination))
}

/// Packets for the server.
pub(super) struct InterfaceReceive {
    device: TunDevice,
    mtu: u16,
    // Last, so that the device is closed first.
    _in_use: mpsc::Sender<()>,
}

impl IpRecv for InterfaceReceive {
    async fn recv<'a>(
        &'a mut self,
        pool: &mut PacketBufPool,
    ) -> io::Result<impl Iterator<Item = Packet<Ip>> + Send + 'a> {
        self.device.recv(pool).await
    }

    /// Known from the first packet on. GotaTun would otherwise look for it every few seconds.
    fn mtu(&self) -> MtuWatcher {
        MtuWatcher::new(self.mtu)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_packets_for_this_device_come_out_of_the_tunnel() {
        let assigned = RelaySources {
            ipv4: Some([10, 50, 0, 2].into()),
            ipv6: None,
        };
        assert!(is_for(assigned, Some("10.50.0.2".parse().unwrap())));
        for other in ["10.50.0.3", "192.168.1.20", "127.0.0.1", "fd50::2"] {
            assert!(!is_for(assigned, Some(other.parse().unwrap())), "{other}");
        }
        assert!(!is_for(assigned, None));
    }

    #[test]
    fn the_interface_gets_only_what_belongs_to_the_tunnel() {
        let assigned = RelaySources {
            ipv4: Some([10, 50, 0, 2].into()),
            ipv6: Some("fd50::2".parse().unwrap()),
        };
        let config = tun_config("krtek-wg", assigned, 1320);
        assert_eq!(config.name.as_deref(), Some("krtek-wg"));
        assert_eq!(
            config.addresses,
            ["10.50.0.2", "fd50::2"].map(|ip| ip.parse::<IpAddr>().unwrap())
        );
        assert_eq!(config.mtu, 1320);
        assert!(config.routes.is_empty());
    }
}
