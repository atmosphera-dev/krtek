use super::*;
use hickory_proto::op::ResponseCode;
use std::cell::RefCell;
use talpid_tunnel::tun_provider::managed_home_dns::MANAGED_HOME_DNS;

#[tokio::test(start_paused = true)]
async fn home_admission_managed_plain_query_tries_the_same_order_after_unreachable_and_deadline() {
    let attempts = RefCell::new(Vec::new());
    let result = ordered_exchange(
        [1, 2, 3],
        || true,
        |candidate| {
            let attempts = &attempts;
            async move {
                attempts.borrow_mut().push(candidate);
                match candidate {
                    1 => Err(io::Error::from(io::ErrorKind::NetworkUnreachable).into()),
                    2 => std::future::pending().await,
                    _ => Ok(ResponseCode::NXDomain),
                }
            }
        },
    )
    .await
    .unwrap();
    assert_eq!(result, Some(ResponseCode::NXDomain));
    assert_eq!(attempts.into_inner(), [1, 2, 3]);
}

#[tokio::test]
async fn home_admission_managed_plain_query_keeps_a_negative_reply_and_exhaustion_is_distinct() {
    let first = ordered_exchange(
        [1, 2],
        || true,
        |candidate| async move {
            assert_eq!(candidate, 1);
            Ok(ResponseCode::ServFail)
        },
    )
    .await
    .unwrap();
    assert_eq!(first, Some(ResponseCode::ServFail));

    let exhausted = ordered_exchange(
        [1, 2],
        || true,
        |_| async { Err::<(), _>(io::Error::from(io::ErrorKind::ConnectionRefused).into()) },
    )
    .await
    .unwrap();
    assert_eq!(exhausted, None);
}

#[tokio::test]
async fn home_admission_managed_plain_query_does_not_retry_an_invalid_reply_or_a_retired_lane() {
    let current = AtomicBool::new(true);
    let result = ordered_exchange(
        [1, 2],
        || current.load(Ordering::Acquire),
        |candidate| {
            let current = &current;
            async move {
                assert_eq!(candidate, 1);
                current.store(false, Ordering::Release);
                Err::<(), _>(io::Error::from(io::ErrorKind::ConnectionRefused).into())
            }
        },
    )
    .await;
    assert!(matches!(result, Err(ExchangeError::Closed)));
    let result = ordered_exchange(
        [1, 2],
        || true,
        |candidate| async move {
            assert_eq!(candidate, 1);
            Err::<(), _>(ExchangeError::Identity)
        },
    )
    .await;
    assert!(matches!(result, Err(ExchangeError::Identity)));
}

#[test]
fn home_admission_managed_dot_rotates_only_new_streams_and_retired_profiles_never_revive() {
    let addresses = ["fd00::53".parse().unwrap(), "192.0.2.53".parse().unwrap()];
    let state = ManagedResolvers::new(MANAGED_HOME_DNS, &addresses);
    let pinned = state.dot_order().next().unwrap();
    state.dot_failed(pinned.0);
    assert_eq!(pinned.1, addresses[0]);
    let alternate = state.dot_order().next().unwrap();
    assert_eq!(alternate.1, addresses[1]);
    state.dot_failed(pinned.0);
    assert_eq!(state.dot_order().next(), Some(alternate));
    state.dot_failed(alternate.0);
    let wrapped = state.dot_order().next().unwrap();
    assert_eq!(wrapped.1, addresses[0]);
    assert_ne!(wrapped.0, pinned.0);
    state.dot_failed(pinned.0);
    assert_eq!(state.dot_order().next(), Some(wrapped));
    assert_eq!(&*state.addresses, &addresses);
    state.retire();
    assert!(!state.current());
    assert!(ManagedResolvers::new(MANAGED_HOME_DNS, &addresses).current());
}

#[test]
fn home_admission_managed_dot_advances_past_a_failed_resolver_when_the_first_is_ineligible() {
    let addresses = [
        "fd00::53".parse().unwrap(),
        "192.0.2.53".parse().unwrap(),
        "192.0.2.54".parse().unwrap(),
    ];
    let state = ManagedResolvers::new(MANAGED_HOME_DNS, &addresses);
    let (attempt, peer) = state.dot_order().find(|(_, peer)| peer.is_ipv4()).unwrap();
    assert_eq!(peer, addresses[1]);
    state.dot_failed(attempt);
    assert_eq!(state.dot_order().next().unwrap().1, addresses[2]);
    assert!(
        ManagedResolvers::new(MANAGED_HOME_DNS, &[])
            .dot_order()
            .next()
            .is_none()
    );
}
