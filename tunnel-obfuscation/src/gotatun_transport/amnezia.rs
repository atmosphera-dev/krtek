//! Apply AmneziaWG framing over an already authorized home UDP transport.

use std::{io, net::SocketAddr, sync::Arc};

use gotatun::{
    packet::{Packet, PacketBufPool},
    udp::{UdpRecv, UdpSend, UdpTransportFactory, UdpTransportFactoryParams},
};

use crate::amnezia::Codec;

/// An AmneziaWG sender that leaves the decision to send each datagram to the inner transport.
#[derive(Clone)]
pub struct AmneziaSend<S> {
    inner: S,
    codec: Arc<Codec>,
}

impl<S: UdpSend> UdpSend for AmneziaSend<S> {
    type SendManyBuf = ();

    async fn send_to(&self, mut packet: Packet, destination: SocketAddr) -> io::Result<()> {
        let Some(prelude) = self.codec.encode(packet.buf_mut()) else {
            return Ok(());
        };
        for datagram in prelude {
            self.inner
                .send_to(Packet::from_bytes(datagram), destination)
                .await?;
        }
        self.inner.send_to(packet, destination).await
    }

    fn local_addr(&self) -> io::Result<Option<SocketAddr>> {
        self.inner.local_addr()
    }

    #[cfg(target_os = "linux")]
    fn set_fwmark(&self, mark: u32) -> io::Result<()> {
        self.inner.set_fwmark(mark)
    }
}

/// An AmneziaWG receiver that skips datagrams the codec does not pass to WireGuard.
///
/// The inner transport must deliver one datagram per packet. `enable_udp_gro` is therefore
/// not forwarded: datagrams merged by the kernel would be decoded as a single one.
pub struct AmneziaRecv<R> {
    inner: R,
    codec: Arc<Codec>,
}

impl<R: UdpRecv> UdpRecv for AmneziaRecv<R> {
    type RecvManyBuf = ();

    async fn recv_from(&mut self, pool: &mut PacketBufPool) -> io::Result<(Packet, SocketAddr)> {
        loop {
            let (mut packet, source) = self.inner.recv_from(pool).await?;
            if self.codec.decode(packet.buf_mut()) {
                return Ok((packet, source));
            }
        }
    }
}

/// Wrap a home transport without changing how its socket is bound or which attempt may use it.
/// See [`AmneziaRecv`] for what the inner receiver has to guarantee.
pub struct AmneziaUdpTransportFactory<F> {
    pub inner: F,
    pub codec: Arc<Codec>,
}

impl<F: UdpTransportFactory> UdpTransportFactory for AmneziaUdpTransportFactory<F> {
    type Send = AmneziaSend<F::Send>;
    type Recv = AmneziaRecv<F::Recv>;

    async fn bind(
        &mut self,
        params: &UdpTransportFactoryParams,
    ) -> io::Result<(Self::Send, Self::Recv)> {
        let (send, recv) = self.inner.bind(params).await?;
        Ok((
            AmneziaSend {
                inner: send,
                codec: self.codec.clone(),
            },
            AmneziaRecv {
                inner: recv,
                codec: self.codec.clone(),
            },
        ))
    }
}

#[cfg(test)]
mod tests {
    use std::{
        collections::VecDeque,
        net::{Ipv4Addr, SocketAddrV4},
        sync::Mutex,
    };

    use bytes::BytesMut;
    use talpid_types::net::amnezia::{AmneziaConfig, Headers, Junk, Padding, SignaturePacket};

    use super::*;
    use crate::wireguard::{DATA, DATA_OVERHEAD_SIZE, handshake_initiation};

    const PEER: SocketAddr = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 54321));
    const TRANSPORT_TYPE: u32 = 4321;

    #[derive(Clone, Default)]
    struct MockSend(Arc<Mutex<SendState>>);

    #[derive(Default)]
    struct SendState {
        send_calls: usize,
        allowed_sends: Option<usize>,
        sent: Vec<(Packet, SocketAddr)>,
        #[cfg(target_os = "linux")]
        marks: Vec<u32>,
    }

    impl UdpSend for MockSend {
        type SendManyBuf = ();

        async fn send_to(&self, packet: Packet, address: SocketAddr) -> io::Result<()> {
            let mut state = self.0.lock().unwrap();
            state.send_calls += 1;
            if state.allowed_sends == Some(state.sent.len()) {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            state.sent.push((packet, address));
            Ok(())
        }

        fn local_addr(&self) -> io::Result<Option<SocketAddr>> {
            Ok(Some(PEER))
        }

        #[cfg(target_os = "linux")]
        fn set_fwmark(&self, mark: u32) -> io::Result<()> {
            self.0.lock().unwrap().marks.push(mark);
            Ok(())
        }
    }

    struct MockRecv(VecDeque<(Packet, SocketAddr)>);

    impl UdpRecv for MockRecv {
        type RecvManyBuf = ();

        async fn recv_from(&mut self, _: &mut PacketBufPool) -> io::Result<(Packet, SocketAddr)> {
            self.0
                .pop_front()
                .ok_or_else(|| io::ErrorKind::UnexpectedEof.into())
        }

        fn enable_udp_gro(&self) -> io::Result<()> {
            Err(io::ErrorKind::Unsupported.into())
        }
    }

    struct MockFactory {
        recv: Option<MockRecv>,
        send: MockSend,
    }

    impl UdpTransportFactory for MockFactory {
        type Send = MockSend;
        type Recv = MockRecv;

        async fn bind(
            &mut self,
            params: &UdpTransportFactoryParams,
        ) -> io::Result<(Self::Send, Self::Recv)> {
            assert_eq!(params.port, PEER.port());
            let recv = self
                .recv
                .take()
                .ok_or_else(|| io::Error::from(io::ErrorKind::NotConnected))?;
            Ok((self.send.clone(), recv))
        }
    }

    fn config() -> AmneziaConfig {
        let mut config = AmneziaConfig {
            headers: Headers {
                init: 1111..=1111,
                transport: TRANSPORT_TYPE..=TRANSPORT_TYPE,
                ..Default::default()
            },
            padding: Padding {
                init: 3,
                transport: 5,
                ..Default::default()
            },
            junk: Junk {
                count: 2,
                min: 11,
                max: 11,
            },
            ..Default::default()
        };
        config.signatures[0] = SignaturePacket::parse("<b 0x1234>").unwrap();
        config.signatures[4] = SignaturePacket::parse("<b 0x5678>").unwrap();
        config
    }

    fn factory(
        incoming: VecDeque<(Packet, SocketAddr)>,
    ) -> AmneziaUdpTransportFactory<MockFactory> {
        AmneziaUdpTransportFactory {
            inner: MockFactory {
                recv: Some(MockRecv(incoming)),
                send: MockSend::default(),
            },
            codec: Arc::new(Codec::new(config(), None, &[1; 32].into(), &[2; 32].into()).unwrap()),
        }
    }

    fn params() -> UdpTransportFactoryParams {
        UdpTransportFactoryParams {
            addr: Some(PEER.ip()),
            port: PEER.port(),
            #[cfg(target_os = "linux")]
            fwmark: None,
        }
    }

    fn initiation() -> Packet {
        Packet::copy_from(handshake_initiation(7).as_slice())
    }

    #[tokio::test]
    async fn bind_and_each_initiation_send_signatures_junk_then_handshake() {
        let (send, recv) = factory(VecDeque::new()).bind(&params()).await.unwrap();
        assert!(Arc::ptr_eq(&send.codec, &recv.codec));
        assert_eq!(send.local_addr().unwrap(), Some(PEER));
        #[cfg(target_os = "linux")]
        send.set_fwmark(9).unwrap();
        // The mock fails this call, so success means that it was not forwarded.
        recv.enable_udp_gro().unwrap();
        assert_eq!(send.max_number_of_packets_to_send(), 1);
        let mut batch = vec![(initiation(), PEER)];
        send.send_many_to(&mut (), &mut batch).await.unwrap();
        assert!(batch.is_empty());
        send.send_to(initiation(), PEER).await.unwrap();
        let state = send.inner.0.lock().unwrap();
        #[cfg(target_os = "linux")]
        assert_eq!(state.marks, [9]);
        assert_eq!(state.send_calls, 10);
        for batch in state.sent.chunks_exact(5) {
            assert!(batch.iter().all(|(_, destination)| *destination == PEER));
            assert_eq!(batch[0].0.as_ref(), &[0x12, 0x34]);
            assert_eq!(batch[1].0.as_ref(), &[0x56, 0x78]);
            assert_eq!(batch[2].0.as_ref().len(), 11);
            assert_eq!(batch[3].0.as_ref().len(), 11);
            assert_eq!(batch[4].0.as_ref()[3..7], 1111u32.to_le_bytes());
        }
    }

    #[tokio::test]
    async fn retired_inner_sender_refuses_junk_and_stops_the_prelude() {
        let (send, _) = factory(VecDeque::new()).bind(&params()).await.unwrap();
        send.inner.0.lock().unwrap().allowed_sends = Some(2);
        let error = send.send_to(initiation(), PEER).await.unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
        let state = send.inner.0.lock().unwrap();
        assert_eq!(state.send_calls, 3);
        assert_eq!(state.sent.len(), 2);
    }

    #[tokio::test]
    async fn outgoing_drops_are_successful_without_touching_inner_sender() {
        let (send, _) = factory(VecDeque::new()).bind(&params()).await.unwrap();
        let mut cookie = BytesMut::zeroed(64);
        cookie[0] = 3;
        send.send_to(Packet::from_bytes(cookie), PEER)
            .await
            .unwrap();
        send.send_to(Packet::copy_from(b"unrecognized".as_slice()), PEER)
            .await
            .unwrap();
        assert_eq!(send.inner.0.lock().unwrap().send_calls, 0);
    }

    #[tokio::test]
    async fn receive_skips_unrecognized_datagrams_and_preserves_source_and_payload() {
        let mut plain = BytesMut::zeroed(DATA_OVERHEAD_SIZE + 16);
        plain[0] = DATA;
        plain[16..].fill(0x42);
        let server = Codec::new(config(), None, &[2; 32].into(), &[1; 32].into()).unwrap();
        let mut wire = plain.clone();
        server.encode(&mut wire).unwrap();
        let incoming = VecDeque::from([
            (Packet::copy_from(b"junk".as_slice()), PEER),
            (Packet::from_bytes(wire), PEER),
        ]);
        let (_, mut recv) = factory(incoming).bind(&params()).await.unwrap();
        let mut pool = PacketBufPool::new(0);
        let mut output = Vec::new();
        recv.recv_many_from(&mut (), &mut pool, &mut output)
            .await
            .unwrap();
        assert_eq!(output.len(), 1);
        assert_eq!(output[0].0.as_ref(), plain.as_ref());
        assert_eq!(output[0].1, PEER);
        assert_eq!(
            recv.recv_from(&mut pool).await.err().unwrap().kind(),
            io::ErrorKind::UnexpectedEof
        );
    }
}
