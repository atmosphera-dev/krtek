use std::{io, net::SocketAddr, sync::Arc};

use gotatun::{
    packet::{Packet, PacketBufPool},
    udp::{UdpRecv, UdpSend, UdpTransportFactory, UdpTransportFactoryParams},
};
use talpid_tunnel::packet_attachment::{AttemptControl, ManagedUdpSend, ManagedUdpSocket};
#[cfg(test)]
use tunnel_obfuscation::amnezia::Codec;

use crate::gotatun::home_carrier::{self, SendPermission, retired};

type DirectUdp = home_carrier::DirectUdp<AttemptControl>;
pub(super) type WireUdp = home_carrier::WireUdp<PreparedUdp>;

impl SendPermission for AttemptControl {
    fn with_live<T>(&self, apply: impl FnOnce() -> T) -> Option<T> {
        AttemptControl::with_live(self, apply)
    }
}

/// A one-shot factory: refusing a rebind is preferable to silently creating a
/// socket which has no current protected/bound preparation. Roaming rebuilds
/// the entire Home device with a new factory and empty cryptographic session.
pub(super) struct PreparedUdp(Option<(CarrierSend, CarrierRecv)>);

impl PreparedUdp {
    pub(super) fn new(socket: tokio::net::UdpSocket, attempt: Arc<AttemptControl>) -> Self {
        let udp = DirectUdp {
            socket: Arc::new(socket),
            attempt,
        };
        Self(Some((
            CarrierSend::Direct(udp.clone()),
            CarrierRecv::Direct(udp),
        )))
    }

    pub(super) fn inside_mullvad(socket: ManagedUdpSocket, attempt: Arc<AttemptControl>) -> Self {
        let send = socket.sender();
        Self(Some((
            CarrierSend::Mullvad(send, attempt.clone()),
            CarrierRecv::Mullvad(socket, attempt),
        )))
    }
}

impl UdpTransportFactory for PreparedUdp {
    type Send = CarrierSend;
    type Recv = CarrierRecv;

    async fn bind(
        &mut self,
        _: &UdpTransportFactoryParams,
    ) -> io::Result<(Self::Send, Self::Recv)> {
        let (send, recv) = self.0.take().ok_or_else(retired)?;
        let attempt = match &send {
            CarrierSend::Direct(udp) => &udp.attempt,
            CarrierSend::Mullvad(_, attempt) => attempt,
        };
        attempt.live().then_some((send, recv)).ok_or_else(retired)
    }
}

#[derive(Clone)]
pub(super) enum CarrierSend {
    Direct(DirectUdp),
    Mullvad(ManagedUdpSend, Arc<AttemptControl>),
}

pub(super) enum CarrierRecv {
    Direct(DirectUdp),
    Mullvad(ManagedUdpSocket, Arc<AttemptControl>),
}

impl UdpSend for CarrierSend {
    type SendManyBuf = ();

    async fn send_to(&self, packet: Packet, destination: SocketAddr) -> io::Result<()> {
        match self {
            Self::Direct(udp) => udp.send_to(packet, destination).await,
            Self::Mullvad(udp, attempt) => {
                if udp.peer_addr() != destination {
                    return Err(io::ErrorKind::PermissionDenied.into());
                }
                tokio::select! { biased;
                    _ = attempt.cancelled() => Err(retired()),
                    result = udp.send_to(packet.as_ref()) => result,
                }
            }
        }
    }

    fn local_addr(&self) -> io::Result<Option<SocketAddr>> {
        match self {
            Self::Direct(udp) => udp.local_addr(),
            Self::Mullvad(udp, _) => Ok(Some(udp.local_addr())),
        }
    }
}

impl UdpRecv for CarrierRecv {
    type RecvManyBuf = ();

    async fn recv_from(&mut self, pool: &mut PacketBufPool) -> io::Result<(Packet, SocketAddr)> {
        match self {
            Self::Direct(udp) => udp.recv_from(pool).await,
            Self::Mullvad(udp, attempt) => {
                let mut packet = pool.get();
                let (size, source) = tokio::select! { biased;
                    _ = attempt.cancelled() => return Err(retired()),
                    result = udp.recv_from(packet.buf_mut()) => result?,
                };
                packet.truncate(size);
                Ok((packet, source))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use talpid_types::net::amnezia::AmneziaConfig;

    #[test]
    fn home_without_amnezia_uses_the_plain_transport() {
        assert!(matches!(
            WireUdp::new(PreparedUdp(None), None),
            WireUdp::Plain(_)
        ));
        let (own, peer) = ([1; 32].into(), [2; 32].into());
        let codec = Codec::new(AmneziaConfig::default(), None, &own, &peer).unwrap();
        assert!(matches!(
            WireUdp::new(PreparedUdp(None), Some(Arc::new(codec))),
            WireUdp::Amnezia(_)
        ));
    }
}
