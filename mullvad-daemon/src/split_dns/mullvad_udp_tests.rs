use super::*;
use hickory_proto::{
    op::Query,
    rr::{Name, RecordType},
};
use std::future::{Ready, ready};

fn request() -> Message {
    let mut request = Message::query();
    request.add_query(Query::query(
        Name::from_ascii("ordinary.example.").unwrap(),
        RecordType::AAAA,
    ));
    request
}

#[tokio::test]
async fn home_admission_mullvad_udp_retries_same_wire_query_and_preserves_matching_answer() {
    let request = request();
    let wire = request.to_vec().unwrap();
    let reply = failure(&request, ResponseCode::NXDomain).unwrap();
    let resolvers = ["fd00::53".parse().unwrap(), "192.0.2.53".parse().unwrap()];
    let mut attempted = Vec::new();
    let got = exchange_mullvad_udp(
        resolvers,
        || true,
        wire.clone(),
        &request,
        |peer, bytes| {
            assert_eq!(peer.port(), 53);
            assert_eq!(bytes, wire);
            attempted.push(peer.ip());
            ready(if peer.is_ipv6() {
                Err(io::ErrorKind::AddrNotAvailable.into())
            } else {
                Ok(reply.clone())
            })
        },
    )
    .await
    .unwrap();
    assert_eq!(attempted, resolvers);
    assert_eq!(got, reply);
}

#[tokio::test]
async fn home_admission_mullvad_udp_never_retries_a_wrong_response_identity() {
    let request = request();
    let wire = request.to_vec().unwrap();
    let mut wrong = request.clone();
    wrong.metadata.id ^= 1;
    let reply = failure(&wrong, ResponseCode::NXDomain).unwrap();
    let resolvers = ["fd00::53".parse().unwrap(), "192.0.2.53".parse().unwrap()];
    let result = exchange_mullvad_udp(
        resolvers,
        || true,
        wire,
        &request,
        |peer, _| {
            assert_eq!(peer.ip(), resolvers[0]);
            ready(Ok(reply.clone()))
        },
    )
    .await;
    assert!(matches!(result, Err(ExchangeError::Identity)));
}

#[tokio::test]
async fn home_admission_mullvad_udp_only_emits_exhaustion_servfail_under_a_live_lease() {
    let request = request();
    let wire = request.to_vec().unwrap();
    let resolvers = ["192.0.2.53".parse().unwrap()];
    let result = exchange_mullvad_udp(
        resolvers,
        || true,
        wire.clone(),
        &request,
        |_, _| ready(Err(io::ErrorKind::ConnectionRefused.into())),
    )
    .await
    .unwrap();
    let response = decode_message(&result).unwrap();
    assert_eq!(response.metadata.response_code, ResponseCode::ServFail);
    super::super::tcp::check(&response, &request).unwrap();

    let result = exchange_mullvad_udp(
        resolvers,
        || false,
        wire,
        &request,
        |_, _| -> Ready<io::Result<Vec<u8>>> { panic!("a retired lease cannot call the broker") },
    )
    .await;
    assert!(matches!(result, Err(ExchangeError::Closed)));
}
