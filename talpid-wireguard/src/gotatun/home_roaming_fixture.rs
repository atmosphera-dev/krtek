use super::*;
use crate::home_tunnel::{HomeCarrierStatus, HomeRoaming, HomeRoamingConfig, Platform};
use std::{io, net::IpAddr, sync::Mutex};
use talpid_tunnel::packet_attachment::{ConfigurationRequest, TransportPair};
use talpid_types::{home_network::HomeNetworkFeed, relay_flow::RelayTargetId};

const TIMEOUT: Duration = Duration::from_secs(4);

struct Fixture {
    broker: AttachmentBroker,
    capture: CaptureLease,
    ordinary: TransportPair,
    // Only the sibling Ordinary transport needs to retain this request.
    _request: ConfigurationRequest,
}

async fn attachment() -> Fixture {
    let (broker, _, _) = broker();
    let config = config();
    let mut request = broker
        .request_target_capture(tun_config(&config), fixed_config(&config))
        .unwrap();
    let capture = bind(&broker);
    let receipt = request.configured().await.unwrap();
    let ordinary = broker.acquire(&receipt).unwrap();
    ordinary.control.activate().unwrap();
    Fixture {
        broker,
        capture,
        ordinary,
        _request: request,
    }
}

fn home(config: &Config, keepalive: Option<u16>) -> HomeRoamingConfig {
    HomeRoamingConfig {
        endpoint_host: "home.example".into(),
        endpoint_port: config.entry_peer.endpoint.port(),
        private_key: config.tunnel.private_key.clone(),
        public_key: config.entry_peer.public_key.clone(),
        psk: None,
        allowed_ips: config.entry_peer.allowed_ips.clone(),
        keepalive,
        assigned: RelaySources {
            ipv4: config.tunnel_ipv4(),
            ipv6: config.tunnel_ipv6(),
        },
        mtu: 1280,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Resolve(i64),
    Prepare(i64),
}

struct Underlay {
    steps: mpsc::UnboundedSender<Step>,
    unblock: Option<Mutex<std::sync::mpsc::Receiver<()>>>,
}

impl Platform for Underlay {
    fn resolve(&self, token: i64, host: &str) -> io::Result<IpAddr> {
        assert_eq!(host, "home.example");
        self.steps.send(Step::Resolve(token)).unwrap();
        if token == 2
            && let Some(unblock) = &self.unblock
        {
            unblock.lock().unwrap().recv_timeout(TIMEOUT).unwrap();
        }
        if token == 4 {
            return Err(io::ErrorKind::NotFound.into());
        }
        Ok(if token == 3 {
            Ipv6Addr::LOCALHOST.into()
        } else {
            Ipv4Addr::LOCALHOST.into()
        })
    }

    fn protect_and_bind(&self, token: i64, socket: &socket2::Socket) -> io::Result<()> {
        assert_eq!(socket.local_addr()?.as_socket().unwrap().port(), 0);
        self.steps.send(Step::Prepare(token)).unwrap();
        if token == 5 {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Ok(())
    }
}

async fn step(steps: &mut mpsc::UnboundedReceiver<Step>, expected: Step) {
    assert_eq!(
        tokio::time::timeout(TIMEOUT, steps.recv()).await.unwrap(),
        Some(expected)
    );
}

async fn wait_for_status(owner: &HomeRoaming, expected: impl Fn(HomeCarrierStatus) -> bool) {
    tokio::time::timeout(TIMEOUT, async {
        while !expected(owner.status()) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
}

async fn started(owner: &HomeRoaming) {
    tokio::time::timeout(
        TIMEOUT,
        owner
            .changes()
            .wait_for(|a| a.as_ref().is_some_and(|a| a.attempt.current())),
    )
    .await
    .unwrap()
    .unwrap();
}

#[tokio::test]
async fn home_tunnel_roaming_joins_setup_re_resolves_and_retires_old_output() {
    let Fixture {
        broker,
        capture,
        mut ordinary,
        _request,
    } = attachment().await;
    let mut config = config();
    let (remote, mut seen) = remote(&mut config, false).await;
    let feed = HomeNetworkFeed::default();
    let (tx, mut steps) = mpsc::unbounded_channel();
    let (release, blocked) = std::sync::mpsc::channel();
    let owner = HomeRoaming::spawn(
        broker.clone(),
        home(&config, None),
        feed.subscribe(),
        Underlay {
            steps: tx,
            unblock: Some(Mutex::new(blocked)),
        },
    );
    feed.publish(1, true);
    step(&mut steps, Step::Resolve(1)).await;
    step(&mut steps, Step::Prepare(1)).await;
    started(&owner).await;
    let old = owner.attempt().unwrap();
    assert_eq!(owner.status(), HomeCarrierStatus::Connecting);
    let request = packet(&config, false, 17, b"first", false, false);
    capture.try_send_to(RelayTargetId::HOME, &request).unwrap();
    assert_eq!(
        observed(&mut seen).await,
        packet(&config, false, 17, b"first", true, false)
    );
    let mut held = tokio::time::timeout(TIMEOUT, capture.reply())
        .await
        .unwrap()
        .unwrap();
    wait_for_status(
        &owner,
        |status| matches!(status, HomeCarrierStatus::Connected(seconds) if seconds > 0),
    )
    .await;

    feed.publish(2, true);
    assert!(!old.current());
    assert_eq!(owner.status(), HomeCarrierStatus::Connecting);
    assert!(matches!(
        held.write(|_| panic!("retired Home wrote")),
        RelayWriteOutcome::Stale
    ));
    step(&mut steps, Step::Resolve(2)).await;
    // Loss and replacement are not delayed by joining a running resolver.
    feed.publish(3, true);
    assert!(owner.attempt().is_none());
    assert!(steps.try_recv().is_err());
    let sibling = packet(&config, false, 17, b"sibling", false, false);
    capture.try_send(&sibling).unwrap();
    tokio::time::timeout(TIMEOUT, ordinary.receive.recv())
        .await
        .unwrap()
        .unwrap()
        .handoff(|bytes| assert_eq!(bytes, sibling))
        .unwrap();
    release.send(()).unwrap();

    step(&mut steps, Step::Resolve(3)).await;
    step(&mut steps, Step::Prepare(3)).await;
    started(&owner).await;
    assert!(!owner.attempt().unwrap().same_attempt(&old));
    assert_eq!(owner.status(), HomeCarrierStatus::Connecting);
    let request = packet(&config, true, 17, b"replacement", false, false);
    capture.try_send_to(RelayTargetId::HOME, &request).unwrap();
    assert_eq!(
        observed(&mut seen).await,
        packet(&config, true, 17, b"replacement", true, false)
    );
    assert_eq!(capture_bytes(&capture).await, application_reply(&request));
    wait_for_status(&owner, |status| {
        matches!(status, HomeCarrierStatus::Connected(_))
    })
    .await;

    let replacement = owner.attempt().unwrap();
    assert!(ordinary.control.current());
    broker.pause_transport();
    assert!(!ordinary.control.current());
    assert!(replacement.current());

    feed.publish(4, true);
    step(&mut steps, Step::Resolve(4)).await;
    assert!(owner.attempt().is_none());
    wait_for_status(&owner, |status| status == HomeCarrierStatus::Failed).await;
    feed.publish(5, true);
    step(&mut steps, Step::Resolve(5)).await;
    step(&mut steps, Step::Prepare(5)).await;
    assert!(owner.attempt().is_none());
    wait_for_status(&owner, |status| status == HomeCarrierStatus::Failed).await;
    feed.publish(6, false);
    assert_eq!(owner.status(), HomeCarrierStatus::Connecting);
    owner.revoke();
    assert_eq!(owner.status(), HomeCarrierStatus::Connecting);
    assert!(capture.try_send_to(RelayTargetId::HOME, &request).is_err());
    tokio::time::timeout(TIMEOUT, owner.stop())
        .await
        .unwrap()
        .unwrap();
    remote.stop().await;
}

#[tokio::test]
async fn home_tunnel_delete_revokes_running_attempt_and_joins_carrier() {
    let Fixture {
        broker,
        capture,
        ordinary,
        _request,
    } = attachment().await;
    let mut config = config();
    let (remote, mut seen) = remote(&mut config, false).await;
    let feed = HomeNetworkFeed::default();
    let (tx, mut steps) = mpsc::unbounded_channel();
    let owner = HomeRoaming::spawn(
        broker.clone(),
        home(&config, None),
        feed.subscribe(),
        Underlay {
            steps: tx,
            unblock: None,
        },
    );
    feed.publish(1, true);
    step(&mut steps, Step::Resolve(1)).await;
    step(&mut steps, Step::Prepare(1)).await;
    started(&owner).await;
    let attempt = owner.attempt().unwrap();
    let request = packet(&config, false, 17, b"before deletion", false, false);
    capture.try_send_to(RelayTargetId::HOME, &request).unwrap();
    assert_eq!(
        observed(&mut seen).await,
        packet(&config, false, 17, b"before deletion", true, false)
    );
    let mut held_reply = tokio::time::timeout(TIMEOUT, capture.reply())
        .await
        .unwrap()
        .unwrap();

    // Mirrors the daemon observer/worker handoff on committed profile removal:
    // revoke before publishing routes, then join the retired carrier.
    owner.revoke();
    assert!(!attempt.current());
    assert!(capture.try_send_to(RelayTargetId::HOME, &request).is_err());
    assert!(matches!(
        held_reply.write(|_| panic!("deleted Home wrote")),
        RelayWriteOutcome::Stale
    ));
    tokio::time::timeout(TIMEOUT, owner.stop())
        .await
        .unwrap()
        .unwrap();
    assert!(ordinary.control.current());
    assert!(capture.try_send_to(RelayTargetId::HOME, &request).is_err());
    broker
        .acquire_home(broker.home_admission().unwrap(), fixed(), 1280)
        .unwrap();
    remote.stop().await;
}

#[tokio::test]
async fn home_tunnel_roaming_fresh_on_wire_handshake_and_configured_keepalive() {
    for keepalive in [None, Some(1)] {
        let first = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let port = first.local_addr().unwrap().port();
        let second = tokio::net::UdpSocket::bind((Ipv6Addr::LOCALHOST, port))
            .await
            .unwrap();
        let Fixture {
            broker,
            capture,
            _request,
            ..
        } = attachment().await;
        let config = config();
        let feed = HomeNetworkFeed::default();
        let (tx, mut steps) = mpsc::unbounded_channel();
        let mut settings = home(&config, keepalive);
        settings.endpoint_port = port;
        let owner = HomeRoaming::spawn(
            broker,
            settings,
            feed.subscribe(),
            Underlay {
                steps: tx,
                unblock: None,
            },
        );
        let mut frame = [0; 256];
        for (token, peer) in [(1, first), (3, second)] {
            feed.publish(token, true);
            step(&mut steps, Step::Resolve(token)).await;
            step(&mut steps, Step::Prepare(token)).await;
            started(&owner).await;
            if keepalive.is_none() {
                assert!(
                    tokio::time::timeout(Duration::from_millis(400), peer.recv_from(&mut frame))
                        .await
                        .is_err()
                );
                let request = packet(&config, false, 17, b"demand", false, false);
                capture.try_send_to(RelayTargetId::HOME, &request).unwrap();
            }
            let (size, _) = tokio::time::timeout(TIMEOUT, peer.recv_from(&mut frame))
                .await
                .unwrap()
                .unwrap();
            assert_eq!(size, 148);
            assert_eq!(&frame[..4], &[1, 0, 0, 0]);
        }
        tokio::time::timeout(TIMEOUT, owner.stop())
            .await
            .unwrap()
            .unwrap();
    }
}

#[tokio::test]
async fn home_tunnel_roaming_partial_rollback_rebuilds_without_ordinary_change() {
    let (broker, _, _) = broker();
    let capture = broker.open_capture(None).unwrap();
    let mut config = config();
    let (remote, mut seen) = remote(&mut config, false).await;
    let feed = HomeNetworkFeed::default();
    feed.publish(1, true);
    let (tx, mut steps) = mpsc::unbounded_channel();
    let owner = HomeRoaming::spawn(
        broker.clone(),
        home(&config, None),
        feed.subscribe(),
        Underlay {
            steps: tx,
            unblock: None,
        },
    );
    assert!(
        tokio::time::timeout(Duration::from_millis(50), steps.recv())
            .await
            .is_err()
    );
    capture
        .bind_partial_identity("tun17", fixed(), 1280)
        .unwrap();
    step(&mut steps, Step::Resolve(1)).await;
    step(&mut steps, Step::Prepare(1)).await;
    started(&owner).await;
    let old = owner.attempt().unwrap();
    let request = packet(&config, false, 17, b"retired", false, false);
    assert!(capture.try_send(&request).is_err());
    capture.try_send_to(RelayTargetId::HOME, &request).unwrap();
    assert_eq!(
        observed(&mut seen).await,
        packet(&config, false, 17, b"retired", true, false)
    );
    let mut held = tokio::time::timeout(TIMEOUT, capture.reply())
        .await
        .unwrap()
        .unwrap();

    let ordinary_snapshot = broker.snapshot();
    let mut change = capture.begin_handover(None, fixed(), 1280).unwrap();
    assert!(!old.current());
    change.rollback().unwrap();
    // No await between suspension and rollback: the Ordinary snapshot can
    // coalesce to its original value, but the Home incarnation is gone.
    assert_eq!(broker.snapshot(), ordinary_snapshot);
    assert!(matches!(
        held.write(|_| panic!("retired Home wrote")),
        RelayWriteOutcome::Stale
    ));
    step(&mut steps, Step::Resolve(1)).await;
    step(&mut steps, Step::Prepare(1)).await;
    started(&owner).await;
    let replacement = owner.attempt().unwrap();
    assert!(!replacement.same_attempt(&old));
    let request = packet(&config, true, 17, b"restored", false, false);
    capture.try_send_to(RelayTargetId::HOME, &request).unwrap();
    assert_eq!(
        observed(&mut seen).await,
        packet(&config, true, 17, b"restored", true, false)
    );
    assert_eq!(capture_bytes(&capture).await, application_reply(&request));

    owner.revoke();
    assert!(!replacement.current());
    assert!(capture.try_send_to(RelayTargetId::HOME, &request).is_err());
    tokio::time::timeout(TIMEOUT, owner.stop())
        .await
        .unwrap()
        .unwrap();
    remote.stop().await;
}

#[tokio::test]
async fn home_tunnel_roaming_revoked_policy_joins_late_resolver_without_admitting() {
    let (broker, _, _) = broker();
    let capture = broker.open_capture(None).unwrap();
    capture
        .bind_partial_identity("tun17", fixed(), 1280)
        .unwrap();
    let config = config();
    let feed = HomeNetworkFeed::default();
    let (tx, mut steps) = mpsc::unbounded_channel();
    let (release, blocked) = std::sync::mpsc::channel();
    let owner = HomeRoaming::spawn(
        broker.clone(),
        home(&config, None),
        feed.subscribe(),
        Underlay {
            steps: tx,
            unblock: Some(Mutex::new(blocked)),
        },
    );
    feed.publish(2, true);
    step(&mut steps, Step::Resolve(2)).await;
    owner.revoke();
    let mut joining = std::pin::pin!(owner.stop());
    assert!(
        tokio::time::timeout(Duration::from_millis(50), &mut joining)
            .await
            .is_err()
    );
    let request = packet(&config, false, 17, b"disabled", false, false);
    assert!(capture.try_send_to(RelayTargetId::HOME, &request).is_err());
    release.send(()).unwrap();
    step(&mut steps, Step::Prepare(2)).await;
    tokio::time::timeout(TIMEOUT, joining)
        .await
        .unwrap()
        .unwrap();
    assert!(capture.try_send_to(RelayTargetId::HOME, &request).is_err());
    // The revoked owner neither occupies the target slot nor closes capture.
    broker
        .acquire_home(broker.home_admission().unwrap(), fixed(), 1280)
        .unwrap();
}
