use super::*;
use std::sync::OnceLock;
use talpid_lan_forwarder::ReceiveScope;
use talpid_netstack::{
    home_tcp_ports::{HomeTcpPorts, TcpPorts},
    home_udp_ports::Namespace,
    smoltcp_network::{SmoltcpHandle, home_dns_network},
};
use talpid_tunnel::{
    packet_attachment::AttemptControl,
    tun_provider::{managed_home_dns::MANAGED_HOME_DNS, transport::ROUTER_IPV4},
};
use talpid_types::relay_flow::{RelayCapture, RelaySocketContext, RelaySources};

struct NativePath {
    control: OnceLock<Arc<AttemptControl>>,
    stack: SmoltcpHandle,
    ports: TcpPorts,
    wire: Namespace,
    buffers: Arc<dyn RelayBufferAllocator>,
}

struct NativeQuery {
    scope: ReceiveScope,
    fence: RelaySocketContext,
    control: Arc<AttemptControl>,
    stack: SmoltcpHandle,
    ports: TcpPorts,
    wire: Namespace,
    buffers: Arc<dyn RelayBufferAllocator>,
}

impl HomeDnsPath for NativePath {
    fn pin_tcp(
        &self,
        input: &super::super::home_dns::DnsInput,
        _: SocketAddr,
        capture: &RelayCapture,
    ) -> Option<Result<Box<dyn HomeDnsQuery>, ExchangeError>> {
        let control = self.control.get().unwrap();
        let fence = control.capability().socket_context().unwrap();
        assert!(capture.sink().unwrap().same_sink(fence.sink()));
        Some(Ok(Box::new(NativeQuery {
            scope: input.scope().clone(),
            fence,
            control: control.clone(),
            stack: self.stack.clone(),
            ports: self.ports.clone(),
            wire: self.wire,
            buffers: self.buffers.clone(),
        })))
    }

    fn authorize(
        &self,
        _: &super::super::home_dns::DnsInput,
        _: SocketAddr,
        _: Protocol,
    ) -> Result<Box<dyn HomeDnsQuery>, ExchangeError> {
        panic!("managed Home must not authorize another path")
    }

    fn close(&self) -> PathFuture<'_, io::Result<()>> {
        Box::pin(async { Ok(()) })
    }
}

impl HomeDnsQuery for NativeQuery {
    fn current(&self) -> bool {
        self.fence.current() && self.scope.current()
    }

    fn retired(&self) -> PathFuture<'_, ()> {
        Box::pin(self.control.cancelled())
    }

    fn output_fence(&self) -> Option<(&RelaySocketContext, &ReceiveScope)> {
        Some((&self.fence, &self.scope))
    }

    fn exchange(&self, query: Message) -> PathFuture<'_, Result<DnsResponse, ExchangeError>> {
        Box::pin(async move {
            let port = self
                .fence
                .with_current(|| self.ports.reserve(self.wire, std::time::Instant::now()))
                .unwrap()
                .unwrap();
            crate::split_dns::transport::exchange_home_tcp(
                query,
                SocketAddr::new(self.wire.resolver, 53),
                self.stack.home_tcp_connect(port, &*self.buffers),
            )
            .await
        })
    }
}

async fn start_query(peer: &UnixDatagram, port: u16) -> Flow {
    let flow = Flow {
        source: SocketAddr::new(ROUTER_IPV4.into(), port),
        destination: SocketAddr::new(MANAGED_HOME_DNS, 53),
        transport: Transport::Tcp,
    };
    peer.send(&tcp_wire(flow, 100, 0, 2, &[])).await.unwrap();
    let syn = bounded(async {
        loop {
            let bytes = capture_reply(peer).await;
            let reply = packet::parse(&bytes).unwrap();
            if reply.flow.destination == flow.source && bytes[33] & 0x12 == 0x12 {
                break bytes;
            }
        }
    })
    .await;
    assert_eq!(syn[33] & 0x12, 0x12);
    let ack = u32::from_be_bytes(syn[24..28].try_into().unwrap()).wrapping_add(1);
    let udp = request("silent.home.", port, flow.destination);
    let query = packet::parse(&udp).unwrap().payload;
    let mut frame = (query.len() as u16).to_be_bytes().to_vec();
    frame.extend(query);
    peer.send(&tcp_wire(flow, 101, ack, 0x18, &frame))
        .await
        .unwrap();
    flow
}

#[tokio::test]
async fn home_dns_managed_tcp_deadline_wakes_the_sole_fd_owner_with_another_worker_pending() {
    let platform = platform();
    let buffers = DeliveryBuffers::new();
    let wire = Namespace {
        assigned: "10.0.3.2".parse().unwrap(),
        resolver: "10.0.3.53".parse().unwrap(),
    };
    let IpAddr::V4(assigned) = wire.assigned else {
        unreachable!()
    };
    let sources = RelaySources {
        ipv4: Some(assigned),
        ipv6: None,
    };
    let (stack, mut outgoing, _incoming, mut stack_owner) =
        home_dns_network(sources, 1280, &*buffers.local).unwrap();
    let path = Arc::new(NativePath {
        control: OnceLock::new(),
        stack,
        wire,
        ports: HomeTcpPorts::new(&*buffers.local)
            .unwrap()
            .attempt(Some(wire.resolver), std::time::Instant::now()),
        buffers: buffers.local.clone(),
    });
    let mut policy = super::super::home_routing_tests::home_only_policy();
    policy.split_dns.enabled = true;
    policy.split_dns.suffixes = vec!["home".into()];
    policy.split_dns.home_resolver = Some(wire.resolver);
    policy.split_dns.home_tunnel = Some(
        mullvad_types::settings::local_network_access::split_dns::TunnelDnsAssociation {
            profile_id: Some(policy.home_tunnels[0].id),
        },
    );
    assert!(policy.validate().is_ok());
    let authority = Arc::new(DeliveryAuthority::new(
        &policy,
        Arc::new(|_, _| panic!("not a Local probe")),
    ));
    authority.set_dns_phase(false, true);
    let broker = broker();
    broker.set_mode(AttachmentMode::ManagedRequired).unwrap();
    let target = assigned_config();
    let projection = talpid_tunnel::tun_provider::transport::router_config(&target, vec![]);
    let mut request = broker.request_target_capture(target, projection).unwrap();
    let delivery = DeliveryConfig::ManagedHome {
        base: Box::new(DeliveryConfig::Secured {
            broker: broker.clone(),
            request: broker.pending_request().unwrap(),
        }),
        reserved: vec![],
    };
    authority.install(delivery.authority(&broker));
    let capture = delivery.into_frontend(authority.clone()).unwrap();
    let dns = CaptureDns::new(authority.clone(), buffers.local.clone(), path.clone())
        .with_broker(broker.clone());
    let a = authority.clone();
    let forwarder =
        LocalReceiver::new(move |mtu| Forwarder::with_mtu(a.clone(), buffers.local.clone(), mtu))
            .with_dns(dns);
    let mut owner = FrontendOwner::start(
        platform.clone(),
        capture,
        forwarder,
        authority.subscribe(),
        broker.clone(),
    )
    .unwrap();
    bounded(owner.ready()).await.unwrap();
    let receipt = bounded(request.configured()).await.unwrap();
    let mullvad = broker.acquire(&receipt).unwrap();
    mullvad.control.activate().unwrap();
    let home = broker
        .acquire_home(broker.home_admission().unwrap(), sources, 1280)
        .unwrap();
    home.control.activate().unwrap();
    let home_control = Arc::new(home.control);
    assert!(path.control.set(home_control.clone()).is_ok());
    let peer = UnixDatagram::from_std(platform.peer.lock().unwrap().take().unwrap()).unwrap();

    use futures::FutureExt;
    let result = std::panic::AssertUnwindSafe(async {
        let first = start_query(&peer, 45123).await;
        let _first_syn = bounded(outgoing.recv_packet()).await.unwrap();
        let second = start_query(&peer, 45124).await;
        let _second_syn = bounded(outgoing.recv_packet()).await.unwrap();
        authority.update(&policy, Some(observation()));
        for flow in [first, second] {
            loop {
                let bytes = capture_reply(&peer).await;
                let packet = packet::parse(&bytes).unwrap();
                if packet.payload.is_empty() {
                    continue;
                }
                assert_eq!(packet.flow.destination, flow.source);
                let response = decode_message(&packet.payload[2..]).unwrap();
                assert_eq!(response.metadata.id, flow.source.port());
                assert_eq!(response.metadata.response_code, ResponseCode::ServFail);
                break;
            }
        }
        assert!(home_control.current());
    })
    .catch_unwind()
    .await;
    home_control.detach();
    request.transport_joined();
    mullvad.control.detach();
    owner.stop().await.unwrap();
    stack_owner.stop().await;
    if let Err(error) = result {
        std::panic::resume_unwind(error);
    }
}
