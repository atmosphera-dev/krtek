use super::*;
use talpid_types::relay_flow::{RelaySources, RelayTargetId};

#[tokio::test]
async fn home_tunnel_mtu_and_saturated_ingress_do_not_block_sibling_capture() {
    use crate::packet_attachment::PACKET_CAPACITY;

    let (platform, peer) = Platform::new();
    let broker = broker();
    let (mut request, mut config) = managed(&broker);
    let CaptureConfig::Secured { disposition, .. } = &mut config else {
        unreachable!()
    };
    *disposition = Arc::new(|_, destination: IpAddr| {
        CaptureDisposition::Tunnel(
            if destination == IpAddr::from([8, 8, 8, 8]) || destination.is_ipv6() {
                RelayTargetId::HOME
            } else {
                RelayTargetId::MULLVAD
            },
        )
    });
    let (_updates, updates) = watch::channel(0);
    let mut owner = FrontendOwner::start(
        platform,
        config,
        managed_forwarder(Arc::new(Authority::default())),
        updates,
        broker.clone(),
    )
    .unwrap();
    bounded(owner.ready()).await.unwrap();
    let outcome = bounded(request.configured_result()).await.unwrap();
    let receipt = outcome.receipt;
    assert_eq!(outcome.applied.mtu, 1440);
    let mut mullvad = broker.acquire(&receipt).unwrap();
    mullvad.control.activate().unwrap();
    let home_sources = RelaySources {
        ipv4: Some("10.77.0.2".parse().unwrap()),
        ipv6: Some("fd77::2".parse().unwrap()),
    };
    let home = broker
        .acquire_target(&receipt, RelayTargetId::HOME, home_sources, 1280)
        .unwrap();
    home.control.activate().unwrap();
    let mut small = raw(253, b"saturated-home");
    small[16..20].copy_from_slice(&[8, 8, 8, 8]);
    for _ in 0..=PACKET_CAPACITY {
        bounded(send(&peer, &small)).await;
    }

    for v4 in [true, false] {
        let mut oversized = if v4 {
            raw(253, &[1; 1301])
        } else {
            raw_ipv6(253, &[1; 1301])
        };
        let header = if v4 { 20 } else { 40 };
        if v4 {
            let len = oversized.len() as u16;
            oversized[2..4].copy_from_slice(&len.to_be_bytes());
            oversized[6..8].copy_from_slice(&0x4000u16.to_be_bytes());
            oversized[16..20].copy_from_slice(&[8, 8, 8, 8]);
        } else {
            oversized[4..6].copy_from_slice(&1301u16.to_be_bytes());
        }
        bounded(send(&peer, &oversized)).await;
        let feedback = bounded(receive(&peer)).await;
        assert_eq!(
            feedback[header..header + 2],
            if v4 { [3, 4] } else { [2, 0] }
        );
        assert_eq!(&feedback[header + 6..header + 8], &1280u16.to_be_bytes());
        assert_eq!(
            &feedback[header + 8..],
            &oversized[..feedback.len() - header - 8]
        );
    }

    // Home still has no consumer; the next full-size Ordinary packet reaches
    // its target and returns via the unchanged descriptor.
    let ordinary = raw(253, &[2; 1420]);
    bounded(send(&peer, &ordinary)).await;
    bounded(mullvad.receive.recv())
        .await
        .unwrap()
        .handoff(|bytes| assert_eq!(bytes, ordinary))
        .unwrap();
    mullvad.send.try_send(&ordinary).unwrap();
    assert_eq!(bounded(receive(&peer)).await, ordinary);
    assert_eq!(mullvad.control.capability().mtu(), 1440);
    home.control.detach();
    assert!(bounded(home.send.ready()).await.is_err());
    assert!(mullvad.control.current());
    request.transport_joined();
    bounded(owner.stop()).await.unwrap();
}

#[tokio::test]
async fn one_local_tcp_and_udp_engine_outlives_target_cancel_detach_and_replacement() {
    let (platform, peer) = Platform::new();
    let broker = broker();
    let (mut request, mut config) = managed(&broker);
    let second = RelayTargetId::new(2).unwrap();
    if let CaptureConfig::Secured { disposition, .. } = &mut config {
        *disposition = Arc::new(move |_, destination: IpAddr| {
            if destination.is_loopback() {
                CaptureDisposition::Local
            } else if destination == "8.8.8.8".parse::<IpAddr>().unwrap() {
                CaptureDisposition::Tunnel(second)
            } else {
                CaptureDisposition::Tunnel(RelayTargetId::MULLVAD)
            }
        });
    }
    let (_updates, updates) = watch::channel(0);
    let authority = Arc::new(Authority::default());
    let mut owner = FrontendOwner::start(
        platform.clone(),
        config,
        managed_forwarder(authority.clone()),
        updates,
        broker.clone(),
    )
    .unwrap();
    bounded(owner.ready()).await.unwrap();
    let receipt = request.configured().await.unwrap();
    let (tcp, mut accepts, server) = tcp_echo(false).await;
    let (address, mut hits, echo) = udp_echo(false).await;
    let local = Flow {
        source: "172.27.1.1:48700".parse().unwrap(),
        destination: address,
        transport: Transport::Udp,
    };
    let mut app = App::new(Flow {
        source: "172.27.1.1:48701".parse().unwrap(),
        destination: tcp,
        transport: Transport::Tcp,
    });
    let mut first = None;
    let mut old_cleanup = None;
    let mut replacement_request = None;
    let sources = RelaySources {
        ipv4: Some("10.77.0.2".parse().unwrap()),
        ipv6: None,
    };
    let mut other = broker
        .acquire_target(&receipt, second, sources, 1300)
        .unwrap();
    assert_eq!(other.control.capability().sources(), sources);
    assert_eq!(other.control.capability().mtu(), 1300);
    let mut stale = None;
    for stage in [
        "no-mullvad",
        "ready",
        "detached",
        "cancelled",
        "replacement",
        "provider-close",
    ] {
        match stage {
            "ready" => {
                let pair = broker.acquire(&receipt).unwrap();
                pair.control.activate().unwrap();
                pair.send.try_send(&raw(253, b"stale-return")).unwrap();
                // Let the capture own this return across target retirement.
                assert_eq!(bounded(receive(&peer)).await, raw(253, b"stale-return"));
                first = Some(pair);
            }
            "detached" => {
                first.as_ref().unwrap().control.detach();
                assert!(!first.as_ref().unwrap().control.current());
                assert!(
                    other.control.current(),
                    "detaching one target retired its sibling"
                );
            }
            "cancelled" => {
                let pair = broker.acquire(&receipt).unwrap();
                pair.control.activate().unwrap();
                first = Some(pair);
                old_cleanup = Some(broker.transport_cleanup());
                first
                    .as_ref()
                    .unwrap()
                    .send
                    .try_send(&raw(253, b"held-before-cancel"))
                    .unwrap();
                // Retain an outbound item across cancellation too.
                send(&peer, &raw(253, b"old-outbound")).await;
                stale = Some(
                    bounded(first.as_mut().unwrap().receive.recv())
                        .await
                        .unwrap(),
                );
                request.cancel();
                assert!(receipt.current());
                assert!(!first.as_ref().unwrap().control.current());
            }
            "replacement" => {
                let target = assigned();
                let mut next = broker
                    .request_target_capture(
                        target.clone(),
                        crate::tun_provider::transport::router_config(&target, vec![]),
                    )
                    .unwrap();
                receipt
                    .acknowledge(&broker.pending_request().unwrap())
                    .unwrap();
                let next_receipt = next.configured().await.unwrap();
                let pair = broker.acquire(&next_receipt).unwrap();
                pair.control.activate().unwrap();
                drop(first.take());
                request.cancel();
                assert!(pair.control.current(), "old request cancelled replacement");
                old_cleanup.take().unwrap().cancel();
                assert!(
                    pair.control.current(),
                    "old provider cleanup cancelled replacement"
                );
                assert!(
                    stale
                        .take()
                        .unwrap()
                        .handoff(|_| panic!("old bytes reached replacement"))
                        .is_err()
                );
                first = Some(pair);
                replacement_request = Some(next);
            }
            "provider-close" => {
                broker.transport_cleanup().cancel();
                assert!(receipt.current());
                assert!(!first.as_ref().unwrap().control.current());
            }
            _ => {}
        }
        app.nonce(&peer, stage.as_bytes()).await;
        send(&peer, &udp(local, stage.as_bytes())).await;
        assert_eq!(bounded(hits.recv()).await.unwrap(), stage.as_bytes());
        loop {
            let bytes = bounded(receive(&peer)).await;
            if bytes == raw(253, b"held-before-cancel") {
                continue;
            }
            assert_eq!(packet::parse(&bytes).unwrap().payload, stage.as_bytes());
            break;
        }
        // Even with no active target at all, the same Local sockets progress.
        // The stand-in becomes ready only after this first Local round trip.
        other.control.activate().unwrap();
        let mut selected = raw(253, stage.as_bytes());
        selected[16..20].copy_from_slice(&[8, 8, 8, 8]);
        send(&peer, &selected).await;
        bounded(other.receive.recv())
            .await
            .unwrap()
            .handoff(|bytes| assert_eq!(bytes, selected))
            .unwrap();
        other.send.try_send(&selected).unwrap();
        assert_eq!(bounded(receive(&peer)).await, selected);
        assert_eq!(*owner.state().borrow(), FrontendState::Running);
        assert_eq!(platform.closed.load(SeqCst), 0);
    }
    bounded(accepts.recv()).await.unwrap();
    assert!(accepts.try_recv().is_err(), "Local TCP reopened");
    assert_eq!(
        authority.prepares.load(SeqCst),
        2,
        "Local physical TCP/UDP sockets reopened"
    );
    request.transport_joined();
    replacement_request.as_ref().unwrap().transport_joined();
    other.control.detach();
    owner.stop().await.unwrap();
    assert_eq!(platform.closed.load(SeqCst), 1);
    echo.abort();
    server.abort();
}
