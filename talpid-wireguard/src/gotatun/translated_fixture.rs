//! Extends the existing independent crypto peers, not a second network fixture.
use super::*;
use talpid_netstack::address_translation::TranslationError;

#[cfg(unix)]
#[path = "feedback_integration_tests.rs"]
mod feedback_integration_tests;
#[path = "home_roaming_fixture.rs"]
mod home_roaming_fixture;

fn fixed() -> RelaySources {
    RelaySources {
        ipv4: Some("172.27.1.1".parse().unwrap()),
        ipv6: Some("fdf0:ce4a:801d::172:27:1:1".parse().unwrap()),
    }
}

pub(super) fn projected(broker: &AttachmentBroker, config: &Config) -> PendingManaged {
    let capture_config = fixed_config(config);
    let target = tun_config(config);
    let request = broker
        .request_target_capture(target.clone(), capture_config.clone())
        .unwrap();
    PendingManaged::new(talpid_tunnel::tun_provider::transport::ManagedTun {
        broker: broker.clone(),
        config: target,
        capture_config,
        request,
    })
}

pub(super) fn bind(broker: &AttachmentBroker) -> CaptureLease {
    let pending = broker.pending_request().unwrap();
    let capture = broker.open_capture(Some(&pending)).unwrap();
    let receipt = capture
        .bind_observed_identity("tun17", 99, fixed(), 1280)
        .unwrap();
    broker.acknowledge(&pending, &receipt).unwrap();
    capture
}

fn endpoints(
    mut bytes: Vec<u8>,
    source: std::net::IpAddr,
    destination: std::net::IpAddr,
) -> Vec<u8> {
    let v4 = source.is_ipv4();
    match (source, destination) {
        (std::net::IpAddr::V4(source), std::net::IpAddr::V4(destination)) => {
            bytes[12..16].copy_from_slice(&source.octets());
            bytes[16..20].copy_from_slice(&destination.octets());
        }
        (std::net::IpAddr::V6(source), std::net::IpAddr::V6(destination)) => {
            bytes[8..24].copy_from_slice(&source.octets());
            bytes[24..40].copy_from_slice(&destination.octets());
        }
        _ => panic!("mixed test families"),
    }
    let offset = if v4 {
        20
    } else if bytes[6] == 0 {
        48
    } else {
        40
    };
    let protocol = if v4 {
        bytes[9]
    } else if bytes[6] == 0 {
        bytes[40]
    } else {
        bytes[6]
    };
    fix_wire(&mut bytes, offset, protocol);
    bytes
}

fn packet(
    config: &Config,
    v6: bool,
    protocol: u8,
    nonce: &[u8],
    assigned: bool,
    resolver: bool,
) -> Vec<u8> {
    if !v6 {
        return endpoints(
            ipv4(protocol, nonce),
            if assigned {
                config.tunnel_ipv4().unwrap()
            } else {
                fixed().ipv4.unwrap()
            }
            .into(),
            if resolver {
                config.ipv4_gateway
            } else {
                "203.0.113.20".parse().unwrap()
            }
            .into(),
        );
    }
    let mut bytes = vec![0; 60 + nonce.len()];
    bytes[0] = 0x60;
    bytes[6] = protocol;
    bytes[7] = 64;
    let size = (bytes.len() - 40) as u16;
    bytes[4..6].copy_from_slice(&size.to_be_bytes());
    bytes[40..42].copy_from_slice(&43000u16.to_be_bytes());
    bytes[42..44].copy_from_slice(&53u16.to_be_bytes());
    if protocol == 6 {
        bytes[52] = 0x50;
    }
    if protocol == 17 {
        bytes[44..46].copy_from_slice(&size.to_be_bytes());
    }
    if protocol == 58 {
        bytes[40] = 128;
        bytes[41] = 0;
    }
    bytes[60..].copy_from_slice(nonce);
    endpoints(
        bytes,
        if assigned {
            config.tunnel_ipv6().unwrap()
        } else {
            fixed().ipv6.unwrap()
        }
        .into(),
        if resolver {
            config.ipv6_gateway.unwrap()
        } else {
            "2001:db8:240::20".parse().unwrap()
        }
        .into(),
    )
}

async fn observed(observations: &mut mpsc::Receiver<Vec<u8>>) -> Vec<u8> {
    tokio::time::timeout(Duration::from_secs(2), observations.recv())
        .await
        .unwrap()
        .unwrap()
}
async fn capture_bytes(capture: &CaptureLease) -> Vec<u8> {
    let mut reply = tokio::time::timeout(Duration::from_secs(2), capture.reply())
        .await
        .unwrap()
        .unwrap();
    let mut bytes = None;
    assert!(matches!(
        reply.write(|packet| {
            bytes = Some(packet.to_vec());
            Ok(packet.len())
        }),
        RelayWriteOutcome::Written
    ));
    bytes.unwrap()
}

#[tokio::test]
async fn home_tunnel_second_device_translates_both_families_and_retires_exact_output() {
    use crate::home_tunnel::{HomeDevice, HomeDeviceConfig};
    use talpid_types::relay_flow::RelayTargetId;

    let (broker, _, _) = broker();
    let mullvad = config();
    let mut capture_config = fixed_config(&mullvad);
    capture_config.mtu = mullvad.mtu;
    let mut request = broker
        .request_target_capture(tun_config(&mullvad), capture_config)
        .unwrap();
    let pending = broker.pending_request().unwrap();
    let capture = broker.open_capture(Some(&pending)).unwrap();
    let capture_receipt = capture
        .bind_observed_identity("tun17", 99, fixed(), mullvad.mtu)
        .unwrap();
    broker.acknowledge(&pending, &capture_receipt).unwrap();
    let receipt = request.configured().await.unwrap();
    let mut first = broker.acquire(&receipt).unwrap();
    first.control.activate().unwrap();

    let mut config = config();
    config.tunnel.addresses = vec!["10.77.0.2".parse().unwrap(), "fd77::2".parse().unwrap()];
    let (remote, mut observations) = remote(&mut config, false).await;
    let home = HomeDevice::start(
        &broker,
        &receipt,
        HomeDeviceConfig {
            private_key: config.tunnel.private_key.clone(),
            peer: config.entry_peer.clone(),
            keepalive: None,
            assigned: RelaySources {
                ipv4: config.tunnel_ipv4(),
                ipv6: config.tunnel_ipv6(),
            },
            mtu: 1300,
            timer_params: None,
        },
        gotatun::udp::socket::UdpSocketFactory::default(),
    )
    .await
    .unwrap();
    assert_eq!(home.attempt().target(), RelayTargetId::HOME);
    assert_eq!(home.attempt().mtu(), 1300);
    assert!(!home.has_handshake().await);

    for v6 in [false, true] {
        let overhead = if v6 { 60 } else { 40 };
        let too_big = packet(&config, v6, 17, &vec![0x55; 1301 - overhead], false, false);
        assert_eq!(too_big.len(), 1301);
        capture.try_send_to(RelayTargetId::HOME, &too_big).unwrap();
        let feedback = capture_bytes(&capture).await;
        let (ip_len, code, icmp) = if v6 {
            (40, [2, 0], 58)
        } else {
            (20, [3, 4], 1)
        };
        assert_eq!(feedback[ip_len..ip_len + 2], code);
        assert_eq!(wire_sum(&feedback, ip_len, icmp), [0, 0]);
        assert_eq!(
            &feedback[ip_len + 8..],
            &too_big[..feedback.len() - ip_len - 8]
        );
        let payload = vec![0x42; 1300 - overhead];
        let request = packet(&config, v6, 17, &payload, false, false);
        assert_eq!(request.len(), 1300);
        capture.try_send_to(RelayTargetId::HOME, &request).unwrap();
        assert_eq!(
            observed(&mut observations).await,
            packet(&config, v6, 17, &payload, true, false),
        );
        assert_eq!(capture_bytes(&capture).await, application_reply(&request));
    }
    assert!(home.has_handshake().await);

    let held = packet(&config, false, 17, b"retire", false, false);
    capture.try_send_to(RelayTargetId::HOME, &held).unwrap();
    let mut held = tokio::time::timeout(Duration::from_secs(2), capture.reply())
        .await
        .unwrap()
        .unwrap();
    tokio::time::timeout(Duration::from_secs(2), home.stop())
        .await
        .expect("revoked Home device must join");
    assert!(matches!(
        held.write(|_| panic!("retired Home wrote to capture")),
        RelayWriteOutcome::Stale
    ));
    assert!(first.control.current());
    let ordinary = packet(&mullvad, false, 17, b"mullvad", false, false);
    capture.try_send(&ordinary).unwrap();
    tokio::time::timeout(Duration::from_secs(2), first.receive.recv())
        .await
        .unwrap()
        .unwrap()
        .handoff(|bytes| assert_eq!(bytes, ordinary))
        .unwrap();
    remote.stop().await;
}

fn quoted_error(config: &Config, v6: bool, protocol: u8, inbound: bool, assigned: bool) -> Vec<u8> {
    let offset = if v6 { 40 } else { 20 };
    let icmp = if v6 { 58 } else { 1 };
    let mut outer = packet(config, v6, icmp, b"", assigned, false);
    let mut quoted = packet(
        config,
        v6,
        protocol,
        b"quoted-wire-payload",
        assigned,
        false,
    );
    if inbound {
        outer = application_reply(&outer);
    } else {
        quoted = application_reply(&quoted);
    }
    outer.truncate(offset + 8);
    outer[offset] = if v6 { 1 } else { 3 };
    outer[offset + 1] = 0;
    outer[offset + 4..offset + 8].fill(0);
    outer.extend_from_slice(&quoted[..offset + 8]);
    let length = (outer.len() - if v6 { 40 } else { 0 }) as u16;
    if v6 {
        outer[4..6].copy_from_slice(&length.to_be_bytes());
    } else {
        outer[2..4].copy_from_slice(&length.to_be_bytes());
    }
    fix_wire(&mut outer, offset, icmp);
    outer
}

#[tokio::test]
async fn translated_singlehop_and_multihop_consumers_see_both_address_domains() {
    for multihop in [false, true] {
        let (broker, _root, credit) = broker();
        let mut config = config();
        let (remote, mut observations, inject) = remote_controlled(&mut config, multihop).await;
        let source = projected(&broker, &config);
        let capture = bind(&broker);
        let mut client = GotaTun::new(
            PlaintextSource::Managed(source),
            Arc::new(NoopBypass),
            None,
            &config,
            None,
            String::new(),
        )
        .await
        .unwrap();
        let owner = client.managed().unwrap();
        let (_cancel, receiver) = CancelToken::new();
        let mut check = Check::new_with_smoltcp(owner.pinger().unwrap(), 0, receiver);
        let early = packet(&config, false, 17, b"early", false, false);
        capture.try_send(&early).unwrap();
        assert_eq!(
            observed(&mut observations).await,
            packet(&config, false, 17, b"early", true, false)
        );
        assert_eq!(capture_bytes(&capture).await, application_reply(&early));
        establish_and_observe(&mut check, &client, &owner, async { Ok(()) })
            .await
            .unwrap();
        for v6 in [false, true] {
            for protocol in [6, 17, if v6 { 58 } else { 1 }, 47, 50, 132, 253] {
                // SCTP's CRC is address independent, GRE/ESP stay opaque.
                let app = packet(
                    &config,
                    v6,
                    protocol,
                    b"crypto-consumer-nonce",
                    false,
                    false,
                );
                let wire = packet(&config, v6, protocol, b"crypto-consumer-nonce", true, false);
                capture.try_send(&app).unwrap();
                let actual = observed(&mut observations).await;
                assert_eq!(actual, wire);
                if [6, 17, 1, 58].contains(&protocol) {
                    assert_eq!(
                        wire_sum(&actual, if v6 { 40 } else { 20 }, protocol),
                        [0, 0]
                    );
                }
                assert_eq!(capture_bytes(&capture).await, application_reply(&app));
            }
            for protocol in [6, 17] {
                let app = packet(&config, v6, protocol, b"actual-resolver-tuple", false, true);
                capture.try_send(&app).unwrap();
                assert_eq!(
                    observed(&mut observations).await,
                    packet(&config, v6, protocol, b"actual-resolver-tuple", true, true)
                );
                assert_eq!(capture_bytes(&capture).await, application_reply(&app));
            }
        }
        // A supported extension is walked, not rejected merely for being IPv6.
        let app = packet(&config, true, 17, b"extension-nonce", false, false);
        let mut extension = app[..40].to_vec();
        extension[6] = 0;
        extension.extend_from_slice(&[17, 0, 0, 0, 0, 0, 0, 0]);
        extension.extend_from_slice(&app[40..]);
        let size = (extension.len() - 40) as u16;
        extension[4..6].copy_from_slice(&size.to_be_bytes());
        capture.try_send(&extension).unwrap();
        let expected = endpoints(
            extension.clone(),
            config.tunnel_ipv6().unwrap().into(),
            "2001:db8:240::20".parse().unwrap(),
        );
        assert_eq!(observed(&mut observations).await, expected);
        assert_eq!(capture_bytes(&capture).await, application_reply(&extension));

        // Both directions and families, with absent TCP checksum words and
        // present UDP checksum words in legal, independently generated quotes.
        for v6 in [false, true] {
            for protocol in [6, 17] {
                let error = quoted_error(&config, v6, protocol, false, false);
                capture.try_send(&error).unwrap();
                assert_eq!(
                    observed(&mut observations).await,
                    quoted_error(&config, v6, protocol, false, true)
                );
                let error = quoted_error(&config, v6, protocol, true, true);
                inject
                    .send(Packet::<[u8]>::copy_from(&error).try_into_ip().unwrap())
                    .await
                    .unwrap();
                assert_eq!(
                    capture_bytes(&capture).await,
                    quoted_error(&config, v6, protocol, true, false)
                );
            }
        }

        // Same private tuple/id/sequence, but not its secret, remains app data.
        let mut public = packet(&config, false, 1, &[0x83; 30], false, true);
        public[24..26].copy_from_slice(&owner.id.to_be_bytes());
        let counter = owner.ledger.lock().unwrap().highest;
        public[26..28].copy_from_slice(&(counter as u16).to_be_bytes());
        fix_wire(&mut public, 20, 1);
        capture.try_send(&public).unwrap();
        assert_eq!(capture_bytes(&capture).await, application_reply(&public));
        client.shutdown().await;
        drop((check, owner, client));
        assert_eq!(credit.used(), 0);
        remote.stop().await;
    }
}

#[tokio::test]
async fn real_peer_pmtu_errors_reach_the_original_sender_through_crypto() {
    for multihop in [false, true] {
        let (broker, _root, credit) = broker();
        let mut config = config();
        let (remote, mut observations, inject) = remote_controlled(&mut config, multihop).await;
        let source = projected(&broker, &config);
        let capture = bind(&broker);
        let mut client = GotaTun::new(
            PlaintextSource::Managed(source),
            Arc::new(NoopBypass),
            None,
            &config,
            None,
            String::new(),
        )
        .await
        .unwrap();
        let owner = client.managed().unwrap();
        let (_cancel, receiver) = CancelToken::new();
        let mut check = Check::new_with_smoltcp(owner.pinger().unwrap(), 0, receiver);
        establish_and_observe(&mut check, &client, &owner, async { Ok(()) })
            .await
            .unwrap();
        for v6 in [false, true] {
            let offset = if v6 { 40 } else { 20 };
            let icmp = if v6 { 58 } else { 1 };
            let pmtu = |inbound, assigned| {
                let mut error = quoted_error(&config, v6, 17, inbound, assigned);
                error[offset] = if v6 { 2 } else { 3 };
                error[offset + 1] = if v6 { 0 } else { 4 };
                error[offset + 4..offset + 8].copy_from_slice(&1280u32.to_be_bytes());
                fix_wire(&mut error, offset, icmp);
                error
            };
            // These errors originate at the peer/application fixture, never at
            // TargetPacketPath. Both real crypto directions preserve the MTU.
            capture.try_send(&pmtu(false, false)).unwrap();
            let received = observed(&mut observations).await;
            assert_eq!(received, pmtu(false, true));
            assert_eq!(wire_sum(&received, offset, icmp), [0, 0]);
            let inbound = pmtu(true, true);
            inject
                .send(Packet::<[u8]>::copy_from(&inbound).try_into_ip().unwrap())
                .await
                .unwrap();
            let received = capture_bytes(&capture).await;
            assert_eq!(received, pmtu(true, false));
            assert_eq!(wire_sum(&received, offset, icmp), [0, 0]);
        }
        client.shutdown().await;
        drop((owner, check, client));
        assert_eq!(credit.used(), 0);
        remote.stop().await;
    }
}

fn fragments(bytes: &[u8], quantum: usize) -> Vec<Vec<u8>> {
    let v4 = bytes[0] >> 4 == 4;
    let prefix = if v4 { 20 } else { 40 };
    bytes[prefix..]
        .chunks(quantum)
        .enumerate()
        .map(|(index, piece)| {
            let offset = index * quantum;
            let more = prefix + offset + piece.len() < bytes.len();
            let mut packet = bytes[..prefix].to_vec();
            if v4 {
                packet[2..4].copy_from_slice(&((prefix + piece.len()) as u16).to_be_bytes());
                packet[6..8].copy_from_slice(
                    &((offset as u16 / 8) | if more { 0x2000 } else { 0 }).to_be_bytes(),
                );
                packet[10..12].fill(0);
                let sum = internet_checksum::checksum(&packet);
                packet[10..12].copy_from_slice(&sum);
            } else {
                packet[6] = 44;
                packet[4..6].copy_from_slice(&((8 + piece.len()) as u16).to_be_bytes());
                packet.extend_from_slice(&[bytes[6], 0]);
                packet.extend_from_slice(&((offset as u16) | u16::from(more)).to_be_bytes());
                packet.extend_from_slice(&0x24681357u32.to_be_bytes());
            }
            packet.extend_from_slice(piece);
            packet
        })
        .collect()
}
fn rejoin(mut packets: Vec<Vec<u8>>) -> Vec<u8> {
    let v4 = packets[0][0] >> 4 == 4;
    let offset = |packet: &Vec<u8>| {
        if v4 {
            usize::from(u16::from_be_bytes([packet[6], packet[7]]) & 0x1fff) * 8
        } else {
            usize::from(u16::from_be_bytes([packet[42], packet[43]]) & 0xfff8)
        }
    };
    packets.sort_by_key(&offset);
    let mut result = packets[0][..if v4 { 20 } else { 40 }].to_vec();
    if !v4 {
        result[6] = packets[0][40];
    }
    let prefix = result.len();
    for packet in packets {
        assert_eq!(offset(&packet), result.len() - prefix);
        if v4 {
            assert_eq!(internet_checksum::checksum(&packet[..20]), [0, 0]);
        }
        result.extend_from_slice(&packet[if v4 { 20 } else { 48 }..]);
    }
    let length = result.len();
    if v4 {
        result[2..4].copy_from_slice(&(length as u16).to_be_bytes());
        result[6..8].fill(0);
        result[10..12].fill(0);
        let sum = internet_checksum::checksum(&result[..20]);
        result[10..12].copy_from_slice(&sum);
    } else {
        result[4..6].copy_from_slice(&((length - 40) as u16).to_be_bytes());
    }
    result
}

#[tokio::test]
async fn translated_fragments_keep_exact_size_in_both_crypto_directions() {
    for multihop in [false, true] {
        let (broker, _root, credit) = broker();
        let mut config = config();
        let (remote, mut observations, inject) = remote_controlled(&mut config, multihop).await;
        let source = projected(&broker, &config);
        let capture = bind(&broker);
        let mut client = GotaTun::new(
            PlaintextSource::Managed(source),
            Arc::new(NoopBypass),
            None,
            &config,
            None,
            String::new(),
        )
        .await
        .unwrap();
        let owner = client.managed().unwrap();
        let (_cancel, receiver) = CancelToken::new();
        let mut check = Check::new_with_smoltcp(owner.pinger().unwrap(), 0, receiver);
        establish_and_observe(&mut check, &client, &owner, async { Ok(()) })
            .await
            .unwrap();
        for (v6, source_fragmented) in [(false, false), (true, false), (false, true), (true, true)]
        {
            let app = packet(&config, v6, 17, &vec![0x97; 1600], false, false);
            // Ordinary packets and source fragments each cross as one input.
            let mut wire_fragments = Vec::new();
            if source_fragmented {
                let expected = fragments(
                    &packet(&config, v6, 17, &vec![0x97; 1600], true, false),
                    1328,
                );
                for (fragment, expected) in fragments(&app, 1328).into_iter().zip(expected).rev() {
                    capture.try_send(&fragment).unwrap();
                    let received = observed(&mut observations).await;
                    assert_eq!(
                        received, expected,
                        "fragment must arrive before the next send"
                    );
                    wire_fragments.push(received);
                }
            } else {
                capture.try_send(&app).unwrap();
                wire_fragments.push(observed(&mut observations).await);
            }
            assert_eq!(wire_fragments.len(), if source_fragmented { 2 } else { 1 });
            let wire = if source_fragmented {
                rejoin(std::mem::take(&mut wire_fragments))
            } else {
                wire_fragments.remove(0)
            };
            assert_eq!(
                wire,
                packet(&config, v6, 17, &vec![0x97; 1600], true, false)
            );
            assert_eq!(wire_sum(&wire, if v6 { 40 } else { 20 }, 17), [0, 0]);
            if !source_fragmented {
                // The independent peer echoes ordinary unfragmented UDP too.
                // Consume and verify that real return before the separate
                // explicit inbound-arrival proof below, not in the next vector.
                assert_eq!(capture_bytes(&capture).await, application_reply(&app));
            }
            let inbound = application_reply(&wire);
            let mut captured = Vec::new();
            if source_fragmented {
                let expected = fragments(&application_reply(&app), 1328);
                for (fragment, expected) in
                    fragments(&inbound, 1328).into_iter().zip(expected).rev()
                {
                    inject
                        .send(Packet::<[u8]>::copy_from(&fragment).try_into_ip().unwrap())
                        .await
                        .unwrap();
                    let received = capture_bytes(&capture).await;
                    assert_eq!(
                        received, expected,
                        "return fragment must arrive before the next send"
                    );
                    captured.push(received);
                }
            } else {
                inject
                    .send(Packet::<[u8]>::copy_from(&inbound).try_into_ip().unwrap())
                    .await
                    .unwrap();
                captured.push(capture_bytes(&capture).await);
            }
            assert_eq!(captured.len(), if source_fragmented { 2 } else { 1 });
            let joined = if source_fragmented {
                rejoin(captured)
            } else {
                captured.remove(0)
            };
            assert_eq!(joined, application_reply(&app));
            assert_eq!(wire_sum(&joined, if v6 { 40 } else { 20 }, 17), [0, 0]);
        }
        client.shutdown().await;
        drop((owner, check, client));
        assert_eq!(credit.used(), 0);
        remote.stop().await;
    }
}

#[tokio::test]
async fn unavailable_family_and_translation_refusals_never_reach_crypto_consumers() {
    let (broker, _root, credit) = broker();
    let mut config = config();
    config.tunnel.addresses.retain(|address| address.is_ipv4());
    config.ipv6_gateway = None;
    let (remote, mut observations, _inject) = remote_controlled(&mut config, false).await;
    let source = projected(&broker, &config);
    let capture = bind(&broker);
    let mut client = GotaTun::new(
        PlaintextSource::Managed(source),
        Arc::new(NoopBypass),
        None,
        &config,
        None,
        String::new(),
    )
    .await
    .unwrap();
    let owner = client.managed().unwrap();
    let (_cancel, receiver) = CancelToken::new();
    let mut check = Check::new_with_smoltcp(owner.pinger().unwrap(), 0, receiver);
    establish_and_observe(&mut check, &client, &owner, async { Ok(()) })
        .await
        .unwrap();
    capture
        .try_send(&packet(&config, true, 17, b"no-v6-target", false, false))
        .unwrap();
    capture
        .try_send(&packet(
            &config,
            false,
            51,
            b"ah-needs-authentication-key",
            false,
            false,
        ))
        .unwrap();
    assert!(
        tokio::time::timeout(Duration::from_millis(50), observations.recv())
            .await
            .is_err()
    );
    {
        let path = owner.path.lock().unwrap();
        assert_eq!(path.summary().refused(TranslationError::Family), 1);
        assert_eq!(
            path.summary()
                .refused(TranslationError::UnsupportedTranslation),
            1
        );
        assert_eq!(path.summary().refused(TranslationError::BackendRefused), 0);
    }
    let opaque = packet(&config, false, 253, b"opaque-after-refusal", false, false);
    capture.try_send(&opaque).unwrap();
    assert_eq!(
        observed(&mut observations).await,
        packet(&config, false, 253, b"opaque-after-refusal", true, false)
    );
    assert_eq!(capture_bytes(&capture).await, application_reply(&opaque));
    let app = packet(&config, false, 17, b"supported-after-refusal", false, false);
    capture.try_send(&app).unwrap();
    observed(&mut observations).await;
    assert_eq!(capture_bytes(&capture).await, application_reply(&app));
    client.shutdown().await;
    drop((owner, check, client));
    assert_eq!(credit.used(), 0);
    remote.stop().await;
}

#[cfg(unix)]
#[tokio::test]
async fn retired_translated_bytes_and_assembly_never_enter_an_identical_or_rotated_successor() {
    for rotate in [false, true] {
        let (broker, _root, credit) = broker();
        let mut config = config();
        let (remote, mut observations, _inject) = remote_controlled(&mut config, false).await;
        let source = projected(&broker, &config);
        let capture = bind(&broker);
        let session = capture.capability().unwrap();
        let sink = session.sink().unwrap();
        let mut client = GotaTun::new(
            PlaintextSource::Managed(source),
            Arc::new(NoopBypass),
            None,
            &config,
            None,
            String::new(),
        )
        .await
        .unwrap();
        let owner = client.managed().unwrap();
        let old = owner.control.capability();
        let (_cancel, receiver) = CancelToken::new();
        let mut check = Check::new_with_smoltcp(owner.pinger().unwrap(), 0, receiver);
        establish_and_observe(&mut check, &client, &owner, async { Ok(()) })
            .await
            .unwrap();
        let app = packet(&config, false, 17, b"blocked-old-return", false, false);
        capture.try_send(&app).unwrap();
        observed(&mut observations).await;
        let mut blocked = tokio::time::timeout(Duration::from_secs(2), capture.reply())
            .await
            .unwrap()
            .unwrap();
        assert!(matches!(
            blocked.write(|_| Err(io::ErrorKind::WouldBlock.into())),
            RelayWriteOutcome::Retry
        ));
        let incomplete = packet(&config, false, 17, &[0x79; 900], false, false);
        let pieces = fragments(&incomplete, 480);
        capture.try_send(&pieces[0]).unwrap();
        let expected = fragments(&packet(&config, false, 17, &[0x79; 900], true, false), 480);
        assert_eq!(observed(&mut observations).await, expected[0]);
        let mut queued = {
            owner
                .path
                .lock()
                .unwrap()
                .process(
                    &pieces[0],
                    talpid_netstack::address_translation::Direction::Outbound,
                )
                .unwrap()
        };
        assert!(matches!(
            queued.write(|_| Err(io::ErrorKind::WouldBlock.into())),
            RelayWriteOutcome::Retry
        ));
        client.shutdown().await;
        assert!(session.current());
        assert!(!old.current());
        drop((owner, check, client));
        assert_eq!(credit.used(), 0);
        remote.stop().await;

        if rotate {
            config.tunnel.addresses = vec![
                "10.12.34.57".parse().unwrap(),
                "fd00:1234::57".parse().unwrap(),
            ];
        }
        let (remote, mut observations, _inject) = remote_controlled(&mut config, false).await;
        let source = projected(&broker, &config);
        capture
            .acknowledge_request(&broker.pending_request().unwrap())
            .unwrap();
        let mut client = GotaTun::new(
            PlaintextSource::Managed(source),
            Arc::new(NoopBypass),
            None,
            &config,
            None,
            String::new(),
        )
        .await
        .unwrap();
        let owner = client.managed().unwrap();
        assert!(!old.same_attempt(&owner.control.capability()));
        let (_cancel, receiver) = CancelToken::new();
        let mut check = Check::new_with_smoltcp(owner.pinger().unwrap(), 0, receiver);
        establish_and_observe(&mut check, &client, &owner, async { Ok(()) })
            .await
            .unwrap();
        assert!(matches!(
            blocked.write_to(&sink, |_| panic!("old bytes reached successor")),
            RelayWriteOutcome::Stale
        ));
        assert!(matches!(
            queued.write(|_| panic!("old queued fragment reached successor")),
            RelayWriteOutcome::Stale
        ));
        drop(queued);
        capture.try_send(&pieces[1]).unwrap();
        let expected = fragments(&packet(&config, false, 17, &[0x79; 900], true, false), 480);
        assert_eq!(
            observed(&mut observations).await,
            expected[1],
            "a fresh tail is independently translatable under the successor"
        );
        let app = packet(&config, false, 17, b"fresh-successor-nonce", false, false);
        capture.try_send(&app).unwrap();
        assert_eq!(
            observed(&mut observations).await,
            packet(&config, false, 17, b"fresh-successor-nonce", true, false)
        );
        assert_eq!(capture_bytes(&capture).await, application_reply(&app));
        // Local uses the same session and current sink, not the retired target.
        let (fd, consumer) = std::os::unix::net::UnixDatagram::pair().unwrap();
        session
            .with_sink(&sink, || fd.send(b"local-stand-in"))
            .unwrap()
            .unwrap();
        consumer
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        let mut local = [0; 32];
        let count = consumer.recv(&mut local).unwrap();
        assert_eq!(&local[..count], b"local-stand-in");
        client.shutdown().await;
        drop((owner, check, client));
        assert_eq!(credit.used(), 0);
        remote.stop().await;
    }
}
