use super::*;
use crate::{
    address_translation::tests::{
        ASSIGNED, FIXED, address, fix_checksums, oracle, packet, remote, wire_checksum,
    },
    buffer_budget::BufferBudget,
};
use talpid_types::relay_flow::{
    RelayAttemptOwner, RelayCaptureGeneration, RelayCaptureOwner, RelayTargetId,
};

const HOME_MTU: u16 = 1280;

fn setup() -> (BufferBudget, RelayCaptureOwner, RelayAttemptOwner) {
    let budget = BufferBudget::new(16 * 1024);
    let owner = RelayCaptureOwner::new(
        RelayCaptureGeneration::fresh().unwrap(),
        "tun0",
        17,
        FIXED,
        1420,
        &budget,
    )
    .unwrap();
    let home = owner
        .open_target(RelayTargetId::HOME, ASSIGNED, HOME_MTU, &budget)
        .unwrap();
    home.activate().unwrap();
    (budget, owner, home)
}

#[test]
fn home_tunnel_feedback_uses_actual_size_and_quotes_fixed_endpoints() {
    let (budget, owner, home) = setup();
    let sink = owner.capability().sink().unwrap();
    let attempt = home.capability();
    let ordinary = owner.open_attempt(&budget).unwrap();
    ordinary.activate().unwrap();
    for (v4, ip_len, icmp, limit) in [(true, 20, 1, 576), (false, 40, 58, 1280)] {
        let mut invoking = packet(
            address(FIXED, v4),
            remote(v4),
            17,
            &vec![0x35; HOME_MTU as usize - ip_len],
        );
        // At the threshold, preserve the entire packet for the carrier.
        assert!(
            home_tunnel_mtu_feedback(&invoking, &attempt, &sink, &budget)
                .unwrap()
                .is_none()
        );
        // Plain TUN bytes are preserved by the translator: a shorter declared
        // length must not hide an over-limit backing buffer from the gate.
        invoking.push(0xff);
        let baseline = budget.used();
        let reply = home_tunnel_mtu_feedback(&invoking, &attempt, &sink, &budget)
            .unwrap()
            .unwrap();
        assert_eq!(reply.len(), limit);
        assert_eq!(&reply[ip_len + 8..], &invoking[..limit - ip_len - 8]);
        assert_eq!(wire_checksum(&reply, ip_len, icmp), 0);
        let header = Header::base(&reply).unwrap();
        assert_eq!(header.source, remote(v4));
        assert_eq!(header.destination, address(FIXED, v4));
        assert_eq!(header.declared, limit);
        assert_eq!(header.protocol, icmp);
        if v4 {
            assert_eq!(oracle(&reply[..ip_len]), 0);
            assert_eq!(&reply[20..22], &[3, 4]);
            assert_eq!(&reply[26..28], &HOME_MTU.to_be_bytes());
        } else {
            assert_eq!(&reply[40..42], &[2, 0]);
            assert_eq!(&reply[44..48], &u32::from(HOME_MTU).to_be_bytes());
        }
        drop(reply);
        assert_eq!(budget.used(), baseline);
        invoking.resize(1421, 0);
        assert!(
            home_tunnel_mtu_feedback(&invoking, &ordinary.capability(), &sink, &budget)
                .unwrap()
                .is_none()
        );
    }
}

#[test]
fn home_tunnel_feedback_preserves_fragment_quotes_and_suppresses_icmp_errors() {
    let (budget, owner, home) = setup();
    let sink = owner.capability().sink().unwrap();
    let attempt = home.capability();
    let feedback =
        |bytes: &[u8]| home_tunnel_mtu_feedback(bytes, &attempt, &sink, &budget).unwrap();

    let mut v4 = packet(address(FIXED, true), remote(true), 17, &[1; 1272]);
    v4[6..8].copy_from_slice(&0x2000u16.to_be_bytes());
    fix_checksums(&mut v4, 20, 17);
    assert_eq!(&feedback(&v4).unwrap()[28..], &v4[..548]);
    v4[7] = 1;
    assert!(
        feedback(&v4).is_none(),
        "never answer an IPv4 tail fragment"
    );

    let mut tail = [1; 1272];
    tail[..8].copy_from_slice(&[17, 0, 0, 8, 0, 0, 1, 2]);
    let v6 = packet(address(FIXED, false), remote(false), 44, &tail);
    assert_eq!(&feedback(&v6).unwrap()[48..], &v6[..1232]);
    tail[0] = 58;
    let opaque_icmp_tail = packet(address(FIXED, false), remote(false), 44, &tail);
    assert!(feedback(&opaque_icmp_tail).is_none());

    for (v4, icmp, error) in [(true, 1, 3), (false, 58, 1)] {
        let mut payload = [0; 1280];
        payload[0] = error;
        let invoking = packet(address(FIXED, v4), remote(v4), icmp, &payload);
        assert!(feedback(&invoking).is_none());
    }
}
