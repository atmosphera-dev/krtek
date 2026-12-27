use super::*;
use talpid_tunnel::tun_provider::managed_home_dns::MANAGED_HOME_DNS;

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
