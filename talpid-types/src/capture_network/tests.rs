use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

#[test]
fn lockdown_configuration_is_registration_owned_and_unknown_defaults_to_blocking() {
    let feed = CaptureNetworkFeed::new(9);
    assert!(feed.lockdown());
    let mut changes = feed.lockdown_changes();
    assert!(feed.register(|id| {
        feed.publish_lockdown(id, false);
        Ok::<_, ()>(true)
    }));
    assert!(!feed.lockdown());
    assert!(changes.has_changed().unwrap());
    changes.borrow_and_update();
    feed.publish_lockdown(8, true);
    assert!(!feed.lockdown());
    assert!(!changes.has_changed().unwrap());
    feed.publish_lockdown(9, true);
    assert!(feed.lockdown());
    feed.publish_lockdown(9, false);
    feed.close();
    assert!(feed.lockdown());
    feed.publish_lockdown(9, false);
    assert!(
        feed.lockdown(),
        "closed registration cannot revive configuration"
    );
}

#[test]
fn set_up_changes_are_counted_for_the_live_registration_only() {
    let feed = CaptureNetworkFeed::new(9);
    let changes = feed.set_up_changes();
    feed.publish_set_up_change(8, true);
    assert_eq!(*changes.borrow(), SetUpChanges::default());
    feed.publish_set_up_change(9, false);
    feed.publish_set_up_change(9, false);
    feed.publish_set_up_change(9, true);
    let counted = SetUpChanges {
        possible: 2,
        explained: 1,
    };
    assert_eq!(*changes.borrow(), counted);
    feed.close();
    feed.publish_set_up_change(9, true);
    assert_eq!(*changes.borrow(), counted);
}

fn observed() -> CaptureNetworkObservation {
    let prefix = CapturePrefix {
        address: "10.64.0.2".parse().unwrap(),
        prefix_length: 32,
    };
    CaptureNetworkObservation {
        // The entire opaque jlong, including bits outside a 32-bit netId.
        network_handle: i64::MIN + 0x1_0000_0001,
        network: "257".into(),
        interface_name: "tun7".into(),
        owner_uid: Some(10181),
        routes: vec![CaptureRoute {
            destination: prefix.clone(),
            gateway: None,
            interface_name: "tun7".into(),
            route_type: Some(1),
        }],
        addresses: vec![prefix],
        dns_servers: vec!["10.64.0.1".parse().unwrap()],
        mtu: Some(1380),
        fresh: true,
        lost: false,
        api_level: 33,
    }
}

fn expected() -> CaptureExpectation {
    let o = observed();
    CaptureExpectation {
        interface_name: o.interface_name,
        owner_uid: o.owner_uid,
        api_level: o.api_level,
        routes: o.routes,
        addresses: o.addresses,
        dns_servers: o.dns_servers,
        mtu: o.mtu,
    }
}

#[test]
fn acknowledged_descriptor_blocks_agent_gap_and_resumes_only_current_verified_successor() {
    let feed = CaptureNetworkFeed::new(9);
    let rx = feed.begin(11).unwrap();
    let index = NonZeroU32::new(24).unwrap();
    assert!(feed.bind_descriptor(11, expected(), Some(index)));
    let old = observed();
    assert!(feed.publish(9, 11, old.clone()));
    let revocations = Arc::new(AtomicUsize::new(0));
    let count = revocations.clone();
    assert_eq!(
        feed.acknowledge(
            11,
            Arc::new(move || {
                count.fetch_add(1, Ordering::SeqCst);
            }),
            |_| ()
        ),
        Some(())
    );
    let mut successor = old.clone();
    successor.network_handle += 1;
    assert!(!feed.publish(9, 11, successor.clone()));
    let mut lost = old.clone();
    lost.lost = true;
    assert!(feed.publish(9, 11, lost));
    assert!(
        feed.with_ready(11, || panic!("write in agent gap"))
            .is_none()
    );
    assert!(!feed.publish(9, 11, old.clone()));

    let mismatches: [fn(&mut CaptureNetworkObservation); 6] = [
        |o| o.owner_uid = Some(10182),
        |o| o.interface_name = "tun8".into(),
        |o| o.dns_servers.clear(),
        |o| o.addresses.clear(),
        |o| o.routes.clear(),
        |o| o.mtu = Some(1280),
    ];
    for mutate in mismatches {
        let mut invalid = successor.clone();
        mutate(&mut invalid);
        assert!(!feed.publish(9, 11, invalid));
        assert!(matches!(
            *rx.borrow(),
            CaptureNetworkState::Rebinding {
                candidate: None,
                ..
            }
        ));
    }
    assert!(!feed.publish(9, 10, successor.clone()));
    assert!(feed.publish(9, 11, successor.clone()));
    let CaptureNetworkState::Rebinding {
        candidate: Some(stale),
        ..
    } = rx.borrow().clone()
    else {
        panic!("missing candidate");
    };
    let mut stale_lost = successor.clone();
    stale_lost.lost = true;
    assert!(feed.publish(9, 11, stale_lost));
    assert!(!feed.confirm_rebind(11, &stale, index));
    successor.network_handle += 1;
    assert!(feed.publish(9, 11, successor.clone()));
    let CaptureNetworkState::Rebinding {
        candidate: Some(candidate),
        ..
    } = rx.borrow().clone()
    else {
        panic!("missing successor candidate");
    };
    assert!(!feed.confirm_rebind(11, &candidate, NonZeroU32::new(25).unwrap()));
    assert!(
        feed.with_ready(11, || panic!("same name, different kernel interface"))
            .is_none()
    );
    assert!(feed.confirm_rebind(11, &candidate, index));
    assert!(!feed.publish(9, 11, old));
    assert_eq!(
        feed.with_ready(11, || "retained descriptor"),
        Some("retained descriptor")
    );
    assert_eq!(
        *rx.borrow(),
        CaptureNetworkState::Ready(Arc::new(successor))
    );
    assert_eq!(revocations.load(Ordering::SeqCst), 0);
    feed.invalidate(11);
    assert_eq!(revocations.load(Ordering::SeqCst), 1);
    assert!(!feed.confirm_rebind(11, &candidate, index));
}

#[test]
fn rebind_uses_configured_baseline_after_incomplete_diagnostics() {
    let feed = CaptureNetworkFeed::new(9);
    let rx = feed.begin(11).unwrap();
    let index = NonZeroU32::new(24).unwrap();
    assert!(feed.bind_descriptor(11, expected(), Some(index)));
    let old = observed();
    assert!(feed.publish(9, 11, old.clone()));
    assert_eq!(feed.acknowledge(11, Arc::new(|| {}), |_| ()), Some(()));

    let mut diagnostic = old.clone();
    diagnostic.routes.clear();
    diagnostic.addresses.clear();
    assert!(feed.publish(9, 11, diagnostic.clone()));
    assert_eq!(
        *rx.borrow(),
        CaptureNetworkState::Ready(Arc::new(diagnostic))
    );

    let mut lost = old.clone();
    lost.lost = true;
    assert!(feed.publish(9, 11, lost));
    assert!(
        feed.with_ready(11, || panic!("write during rebind"))
            .is_none()
    );
    let mut successor = old;
    successor.network_handle += 1;
    assert!(
        feed.publish(9, 11, successor.clone()),
        "equivalent agent was rejected"
    );
    let CaptureNetworkState::Rebinding {
        candidate: Some(candidate),
        ..
    } = rx.borrow().clone()
    else {
        panic!("equivalent agent must become a rebind candidate");
    };
    assert!(feed.confirm_rebind(11, &candidate, index));
    assert_eq!(
        *rx.borrow(),
        CaptureNetworkState::Ready(Arc::new(successor))
    );
}

#[test]
fn rebind_accepts_successor_with_unchanged_reported_routes() {
    rebind_with_connected_route(false);
}

#[test]
fn rebind_accepts_successor_with_platform_added_connected_route() {
    rebind_with_connected_route(true);
}

fn rebind_with_connected_route(add_connected_route: bool) {
    let expected = CaptureExpectation::requested(
        "tun7".into(),
        10181,
        33,
        &["10.64.0.2".parse().unwrap()],
        &[CapturePrefix {
            address: "0.0.0.0".parse().unwrap(),
            prefix_length: 0,
        }],
        &["10.64.0.1".parse().unwrap(), "10.64.0.3".parse().unwrap()],
        1380,
    )
    .unwrap();
    let mut previous = observed();
    previous.routes = expected.routes.clone();
    previous.addresses = expected.addresses.clone();
    previous.dns_servers = expected.dns_servers.clone();
    assert!(expected.matches_configuration(&previous));

    let feed = CaptureNetworkFeed::new(9);
    let rx = feed.begin(11).unwrap();
    let index = NonZeroU32::new(24).unwrap();
    assert!(feed.bind_descriptor(11, expected.clone(), Some(index)));
    assert!(feed.publish(9, 11, previous.clone()));
    assert_eq!(
        feed.acknowledge(11, Arc::new(|| {}), |o| o.network_handle),
        Some(previous.network_handle)
    );
    let mut lost = previous.clone();
    lost.lost = true;
    assert!(feed.publish(9, 11, lost));
    let gap = CaptureNetworkState::Rebinding {
        previous: Arc::new(previous.clone()),
        candidate: None,
    };
    assert_eq!(*rx.borrow(), gap);
    assert_eq!(feed.with_ready(11, || "ready"), None);

    let mut successor = previous;
    successor.network_handle += 1;
    successor.network = "258".into();
    if add_connected_route {
        // LinkProperties can report a directly connected route for the local
        // address independently of the configured default capture route.
        successor.routes.push(CaptureRoute {
            destination: successor.addresses[0].clone(),
            gateway: None,
            interface_name: successor.interface_name.clone(),
            route_type: Some(1),
        });
    }
    assert!(expected.matches_configuration(&successor));
    let published = feed.publish(9, 11, successor.clone());
    let state = rx.borrow().clone();
    let ready = feed.with_ready(11, || "ready");
    assert!(
        matches!(
            state,
            CaptureNetworkState::Rebinding {
                candidate: Some(_),
                ..
            }
        ),
        "configuration-matching successor must become a rebind candidate; \
         connected_route={add_connected_route}, publish={published}, with_ready={ready:?}, \
         state={state:?}"
    );
    let CaptureNetworkState::Rebinding {
        candidate: Some(candidate),
        ..
    } = state
    else {
        unreachable!("candidate asserted above");
    };
    assert!(published);
    assert_eq!(ready, None);
    assert_eq!(*candidate, successor);
    assert!(feed.confirm_rebind(11, &candidate, index));
    assert_eq!(*rx.borrow(), CaptureNetworkState::Ready(candidate));
    assert_eq!(feed.with_ready(11, || "ready"), Some("ready"));
}

#[test]
fn rebind_accepts_successor_with_platform_route_removed() {
    let feed = CaptureNetworkFeed::new(9);
    let rx = feed.begin(11).unwrap();
    let index = NonZeroU32::new(24).unwrap();
    assert!(feed.bind_descriptor(11, expected(), Some(index)));
    let mut previous = observed();
    previous.routes.push(CaptureRoute {
        destination: CapturePrefix {
            address: "203.0.113.0".parse().unwrap(),
            prefix_length: 24,
        },
        ..previous.routes[0].clone()
    });
    assert!(feed.publish(9, 11, previous.clone()));
    assert_eq!(feed.acknowledge(11, Arc::new(|| {}), |_| ()), Some(()));
    let mut lost = previous.clone();
    lost.lost = true;
    assert!(feed.publish(9, 11, lost));

    let mut successor = observed();
    successor.network_handle += 1;
    successor.network = "258".into();
    assert!(feed.publish(9, 11, successor.clone()));
    let CaptureNetworkState::Rebinding {
        previous: baseline,
        candidate: Some(candidate),
    } = rx.borrow().clone()
    else {
        panic!("removing a platform route must not reject the candidate");
    };
    assert_eq!(*baseline, previous);
    assert_eq!(*candidate, successor);
    assert!(feed.confirm_rebind(11, &candidate, index));
    assert_eq!(*rx.borrow(), CaptureNetworkState::Ready(candidate));
}

#[test]
fn route_subset_readiness_tolerates_incidental_link_properties() {
    for api in [28, 29, 30, 33] {
        let feed = CaptureNetworkFeed::new(9);
        let rx = feed.begin(11).unwrap();
        let mut expectation = expected();
        expectation.api_level = api;
        expectation.owner_uid = (api >= 30).then_some(10181);
        let mut observation = observed();
        observation.api_level = api;
        observation.owner_uid = expectation.owner_uid;
        assert!(feed.bind(11, expectation));
        let mut transient = observation.clone();
        transient.routes.clear();
        feed.publish(9, 11, transient);
        assert_eq!(*rx.borrow(), CaptureNetworkState::Pending);
        observation.routes[0].gateway = Some("10.64.0.1".parse().unwrap());
        observation.routes[0].route_type = None;
        observation.routes[0].interface_name.clear();
        let mut extra = observation.routes[0].clone();
        extra.destination.address = "203.0.113.0".parse().unwrap();
        extra.destination.prefix_length = 24;
        observation.routes.push(extra);
        observation.routes.reverse();
        observation.addresses.clear();
        observation.dns_servers.clear();
        observation.mtu = None;
        assert!(feed.publish(9, 11, observation.clone()));
        assert!(matches!(*rx.borrow(), CaptureNetworkState::Ready(_)));
        let revoked = Arc::new(AtomicUsize::new(0));
        let r = revoked.clone();
        feed.acknowledge(
            11,
            Arc::new(move || {
                r.fetch_add(1, Ordering::SeqCst);
            }),
            |_| (),
        )
        .unwrap();
        let mut transient = observation.clone();
        transient.routes.clear();
        feed.publish(9, 11, transient);
        // Route reports no longer control an already fd-bound healthy sink.
        assert_eq!(revoked.load(Ordering::SeqCst), 0);
        assert_eq!(
            feed.with_ready(11, || b"same-fd-consumer"),
            Some(b"same-fd-consumer")
        );
        feed.publish(9, 11, observation);
        assert_eq!(revoked.load(Ordering::SeqCst), 0);
    }
}

#[test]
fn real_capture_loss_retires_only_exact_epoch() {
    for loss in [false, true] {
        let feed = CaptureNetworkFeed::new(9);
        let rx = feed.begin(11).unwrap();
        feed.bind(11, expected());
        feed.publish(9, 11, observed());
        let revoked = Arc::new(AtomicUsize::new(0));
        let r = revoked.clone();
        feed.acknowledge(
            11,
            Arc::new(move || {
                r.fetch_add(1, Ordering::SeqCst);
            }),
            |_| (),
        )
        .unwrap();
        let mut wrong = observed();
        wrong.network_handle += 1;
        wrong.lost = true;
        assert!(!feed.publish(9, 11, wrong));
        assert!(!feed.publish(8, 11, observed()));
        assert!(!feed.publish(9, 10, observed()));
        assert_eq!(revoked.load(Ordering::SeqCst), 0);
        let mut actual = observed();
        if loss {
            actual.lost = true;
        } else {
            actual.interface_name = "tun-other".into();
        }
        assert!(feed.publish(9, 11, actual));
        assert_eq!(revoked.load(Ordering::SeqCst), 1);
        assert_eq!(*rx.borrow(), CaptureNetworkState::Lost);
        assert!(
            feed.with_ready(11, || panic!("write after exact loss"))
                .is_none()
        );
        assert!(!feed.publish(9, 11, observed()));
        feed.invalidate(11);
        let next = feed.begin(12).unwrap();
        feed.bind(12, expected());
        feed.publish(9, 12, observed());
        feed.invalidate(11);
        assert!(matches!(*next.borrow(), CaptureNetworkState::Ready(_)));
    }
}

#[test]
fn registration_generation_and_fd_binding_refuse_stale_equal_observations() {
    let feed = CaptureNetworkFeed::new(9);
    let mut rx = feed.begin(11).unwrap();
    assert!(!feed.publish(9, 11, observed()));
    assert!(!rx.has_changed().unwrap());
    assert!(feed.bind(11, expected()));
    assert!(!feed.publish(8, 11, observed()));
    assert!(!feed.publish(9, 10, observed()));
    let mut wrong = observed();
    wrong.owner_uid = Some(10182);
    assert!(!feed.publish(9, 11, wrong));
    let mut wrong = observed();
    wrong.interface_name = "tun0".into();
    assert!(!feed.publish(9, 11, wrong));
    assert!(feed.publish(9, 11, observed()));
    assert_eq!(
        *rx.borrow_and_update(),
        CaptureNetworkState::Ready(Arc::new(observed()))
    );
    feed.invalidate(11);
    assert_eq!(*rx.borrow(), CaptureNetworkState::Lost);
    assert!(feed.begin(11).is_none());
    let replacement = feed.begin(12).unwrap();
    assert!(feed.bind(12, expected()));
    assert!(!feed.publish(9, 11, observed()));
    assert_eq!(*replacement.borrow(), CaptureNetworkState::Pending);
    assert!(feed.publish(9, 12, observed()));
    assert!(matches!(
        *replacement.borrow(),
        CaptureNetworkState::Ready(_)
    ));
    feed.invalidate(11);
    assert!(matches!(
        *replacement.borrow(),
        CaptureNetworkState::Ready(_)
    ));
}

#[test]
fn handover_disarms_only_old_epoch_and_requires_fresh_exact_successor_observation() {
    let feed = CaptureNetworkFeed::new(9);
    let old = feed.begin(11).unwrap();
    assert!(feed.bind(11, expected()));
    assert!(feed.publish(9, 11, observed()));
    let revoked = Arc::new(AtomicUsize::new(0));
    let r = revoked.clone();
    assert_eq!(
        feed.acknowledge(
            11,
            Arc::new(move || {
                r.fetch_add(1, Ordering::SeqCst);
            }),
            |_| ()
        ),
        Some(())
    );
    assert!(feed.begin_handover(10, Some(12)).is_none());
    let next = feed.begin_handover(11, Some(12)).unwrap().unwrap();
    assert!(
        feed.with_ready(11, || panic!("predecessor still writable"))
            .is_none()
    );
    assert!(feed.begin(13).is_none());
    assert!(feed.begin_handover(12, Some(13)).is_none());
    assert!(!feed.bind(11, expected()));
    assert!(
        feed.acknowledge(11, Arc::new(|| panic!("old reacknowledged")), |_| ())
            .is_none()
    );
    let mut lost = observed();
    lost.lost = true;
    assert!(feed.publish(9, 11, lost));
    assert_eq!(*old.borrow(), CaptureNetworkState::Lost);
    assert_eq!(
        revoked.load(Ordering::SeqCst),
        0,
        "expected predecessor loss retired session"
    );
    assert!(!feed.rollback_handover(11), "lost old fd falsely restored");
    assert_eq!(*next.borrow(), CaptureNetworkState::Pending);
    assert!(
        !feed.publish(9, 12, observed()),
        "unbound successor acknowledged"
    );
    assert!(feed.bind(12, expected()));
    let mut wrong = observed();
    wrong.interface_name = "tun-old".into();
    assert!(!feed.publish(9, 12, wrong));
    assert_eq!(*next.borrow(), CaptureNetworkState::Pending);
    assert!(feed.publish(9, 12, observed()));
    let r = revoked.clone();
    assert_eq!(
        feed.acknowledge(
            12,
            Arc::new(move || {
                r.fetch_add(1, Ordering::SeqCst);
            }),
            |_| ()
        ),
        Some(())
    );
    feed.invalidate(11);
    assert_eq!(
        feed.with_ready(12, || b"new-sink-consumer"),
        Some(b"new-sink-consumer")
    );
    assert_eq!(revoked.load(Ordering::SeqCst), 0);
    assert!(!feed.publish(9, 11, observed()));
    // Loss of the actual current epoch still revokes synchronously.
    let mut lost = observed();
    lost.lost = true;
    assert!(feed.publish(9, 12, lost));
    assert_eq!(revoked.load(Ordering::SeqCst), 1);
    assert!(
        feed.with_ready(12, || panic!("lost successor write"))
            .is_none()
    );
}

#[test]
fn pre_establish_retention_restores_exact_old_feed_and_close_revokes_during_handover() {
    for partial in [false, true] {
        let feed = CaptureNetworkFeed::new(9);
        let old = feed.begin(11).unwrap();
        assert!(feed.bind(11, expected()));
        assert!(feed.publish(9, 11, observed()));
        let revoked = Arc::new(AtomicUsize::new(0));
        let r = revoked.clone();
        feed.acknowledge(
            11,
            Arc::new(move || {
                r.fetch_add(1, Ordering::SeqCst);
            }),
            |_| (),
        )
        .unwrap();
        let successor = feed.begin_handover(11, (!partial).then_some(12)).unwrap();
        assert_eq!(successor.is_none(), partial);
        assert!(!feed.rollback_handover(10));
        assert!(feed.rollback_handover(11));
        if let Some(successor) = successor {
            assert_eq!(*successor.borrow(), CaptureNetworkState::Lost);
        }
        assert_eq!(
            feed.with_ready(11, || b"retained-consumer"),
            Some(b"retained-consumer")
        );
        assert_eq!(revoked.load(Ordering::SeqCst), 0);
        assert!(matches!(*old.borrow(), CaptureNetworkState::Ready(_)));
        assert!(feed.begin_handover(11, (!partial).then_some(13)).is_some());
        feed.close();
        assert_eq!(
            revoked.load(Ordering::SeqCst),
            1,
            "feed shutdown lost suspended revoker"
        );
        assert_eq!(*old.borrow(), CaptureNetworkState::Lost);
        assert!(!feed.rollback_handover(11));
        assert!(feed.begin(14).is_none());
    }
}

#[test]
fn exact_config_and_loss_revoke_before_notification_and_cannot_recover_in_place() {
    let mutations: [fn(&mut CaptureNetworkObservation); 10] = [
        |o| o.routes.clear(),
        |o| {
            let mut extra = o.routes[0].clone();
            extra.route_type = Some(7);
            o.routes.push(extra);
        },
        |o| o.routes[0].gateway = Some("10.64.0.1".parse().unwrap()),
        |o| o.routes[0].interface_name = "tun0".into(),
        |o| o.addresses[0].address = "192.0.2.2".parse().unwrap(),
        |o| o.dns_servers.clear(),
        |o| o.mtu = Some(1280),
        |o| o.owner_uid = Some(10182),
        |o| o.fresh = false,
        |o| o.lost = true,
    ];
    for (index, mutate) in mutations.into_iter().enumerate() {
        let feed = CaptureNetworkFeed::new(9);
        let mut rx = feed.begin(11).unwrap();
        assert!(feed.bind(11, expected()));
        assert!(feed.publish(9, 11, observed()));
        rx.borrow_and_update();
        let revocations = Arc::new(AtomicUsize::new(0));
        let r = revocations.clone();
        assert_eq!(
            feed.acknowledge(
                11,
                Arc::new(move || {
                    r.fetch_add(1, Ordering::SeqCst);
                }),
                |o| o.network_handle
            ),
            Some(observed().network_handle)
        );
        let mut wrong = observed();
        mutate(&mut wrong);
        assert!(feed.publish(9, 11, wrong));
        if index >= 7 {
            assert_eq!(revocations.load(Ordering::SeqCst), 1);
            assert_eq!(*rx.borrow(), CaptureNetworkState::Lost);
            assert!(!feed.publish(9, 11, observed()));
        } else {
            assert_eq!(revocations.load(Ordering::SeqCst), 0);
            assert!(matches!(*rx.borrow(), CaptureNetworkState::Ready(_)));
            feed.publish(9, 11, observed());
        }
        assert!(feed.acknowledge(11, Arc::new(|| {}), |_| ()).is_none());
        feed.invalidate(11);
        assert_eq!(revocations.load(Ordering::SeqCst), 1);
    }
}

#[test]
fn pinned_full_handle_and_semantic_duplicates_do_not_rebind_or_wake() {
    let feed = CaptureNetworkFeed::new(9);
    let mut rx = feed.begin(11).unwrap();
    feed.bind(11, expected());
    assert!(feed.publish(9, 11, observed()));
    rx.borrow_and_update();
    let mut duplicate = observed();
    duplicate.routes.push(duplicate.routes[0].clone());
    assert!(!feed.publish(9, 11, duplicate));
    let mut stale = observed();
    stale.network_handle = (stale.network_handle as i32) as i64;
    stale.lost = true;
    assert!(!feed.publish(9, 11, stale));
    assert!(!rx.has_changed().unwrap());
    assert_eq!(
        *rx.borrow(),
        CaptureNetworkState::Ready(Arc::new(observed()))
    );
}

#[test]
fn checked_local_output_is_ordered_against_capture_loss_and_refuses_later_writes() {
    use std::{sync::mpsc, time::Duration};
    let feed = CaptureNetworkFeed::new(9);
    let rx = feed.begin(11).unwrap();
    feed.bind(11, expected());
    feed.publish(9, 11, observed());
    let (entered, in_write) = mpsc::channel();
    let (release, released) = mpsc::channel();
    let (consumer, consumed) = mpsc::channel();
    let writer = feed.clone();
    let write = std::thread::spawn(move || {
        writer.with_ready(11, || {
            entered.send(()).unwrap();
            released.recv_timeout(Duration::from_secs(2)).unwrap();
            consumer.send(b"checked-current-local-nonce").unwrap();
        })
    });
    in_write.recv_timeout(Duration::from_secs(2)).unwrap();
    let publisher = feed.clone();
    let (attempted, attempt) = mpsc::channel();
    let (lost, loss) = mpsc::channel();
    let publication = std::thread::spawn(move || {
        attempted.send(()).unwrap();
        let mut observation = observed();
        observation.lost = true;
        publisher.publish(9, 11, observation);
        lost.send(()).unwrap();
    });
    attempt.recv_timeout(Duration::from_secs(2)).unwrap();
    assert!(loss.recv_timeout(Duration::from_millis(50)).is_err());
    release.send(()).unwrap();
    assert_eq!(write.join().unwrap(), Some(()));
    assert_eq!(
        consumed.recv_timeout(Duration::from_secs(2)).unwrap(),
        b"checked-current-local-nonce"
    );
    loss.recv_timeout(Duration::from_secs(2)).unwrap();
    publication.join().unwrap();
    assert_eq!(*rx.borrow(), CaptureNetworkState::Lost);
    assert!(
        feed.with_ready(11, || panic!("revoked local write ran"))
            .is_none()
    );
    assert!(
        feed.with_ready(12, || panic!("wrong generation wrote"))
            .is_none()
    );
}

#[test]
fn optional_registration_failure_and_close_invalidate_only_the_capture_feed() {
    for outcome in 0..3 {
        let feed = CaptureNetworkFeed::new(9);
        let rx = feed.begin(11).unwrap();
        feed.bind(11, expected());
        feed.publish(9, 11, observed());
        assert!(!feed.register(|_| -> Result<bool, ()> {
            match outcome {
                0 => Ok(false),
                1 => Err(()),
                _ => panic!("missing capture class"),
            }
        }));
        assert_eq!(*rx.borrow(), CaptureNetworkState::Lost);
        assert!(feed.begin(12).is_none());
        assert!(!feed.publish(9, 11, observed()));
        feed.close();
    }
}

#[test]
fn registration_failure_without_a_network_identity_retires_before_binding() {
    let feed = CaptureNetworkFeed::new(9);
    let rx = feed.begin(11).unwrap();
    let mut failed = observed();
    failed.network_handle = 0;
    failed.lost = true;
    failed.fresh = false;
    assert!(feed.publish(9, 11, failed.clone()));
    assert_eq!(*rx.borrow(), CaptureNetworkState::Lost);
    assert!(!feed.publish(9, 11, failed));
    assert!(feed.acknowledge(11, Arc::new(|| {}), |_| ()).is_none());
}

#[test]
fn requested_os_projection_has_only_explicit_bookkeeping_and_disabled_family_routes() {
    for (sources, routes, dns, wanted) in [
        (
            vec!["10.64.0.2"],
            vec!["0.0.0.0/0"],
            vec!["10.64.0.1"],
            vec![("0.0.0.0/0", 1)],
        ),
        (
            vec!["fd42::2"],
            vec!["::/0"],
            vec!["fd42::1"],
            vec![("::/0", 1)],
        ),
        (
            vec!["172.27.1.1", "fdf0:ce4a:801d::172:27:1:1"],
            vec!["10.0.2.2/32"],
            vec![],
            vec![("10.0.2.2/32", 1)],
        ),
    ] {
        let prefix = |text: &str| {
            let network: ipnetwork::IpNetwork = text.parse().unwrap();
            CapturePrefix {
                address: network.ip(),
                prefix_length: i16::from(network.prefix()),
            }
        };
        let requested = CaptureExpectation::requested(
            "tun7".into(),
            10181,
            33,
            &sources
                .iter()
                .map(|s| s.parse().unwrap())
                .collect::<Vec<_>>(),
            &routes.iter().map(|r| prefix(r)).collect::<Vec<_>>(),
            &dns.iter().map(|s| s.parse().unwrap()).collect::<Vec<_>>(),
            1420,
        )
        .unwrap();
        let mut expected: Vec<_> = wanted
            .iter()
            .map(|(p, route_type)| CaptureRoute {
                destination: prefix(p),
                gateway: None,
                interface_name: "tun7".into(),
                route_type: Some(*route_type),
            })
            .collect();
        expected.sort();
        assert_eq!(requested.routes, expected);
        let mut observation = observed();
        observation.routes = expected;
        observation.addresses = requested.addresses.clone();
        observation.dns_servers = requested.dns_servers.clone();
        observation.mtu = requested.mtu;
        let feed = CaptureNetworkFeed::new(9);
        let rx = feed.begin(11).unwrap();
        assert!(feed.bind(11, requested));
        assert!(feed.publish(9, 11, observation.clone()));
        assert!(matches!(*rx.borrow(), CaptureNetworkState::Ready(_)));
        observation.routes.push(CaptureRoute {
            destination: prefix("203.0.113.0/24"),
            gateway: None,
            interface_name: "tun7".into(),
            route_type: Some(1),
        });
        assert!(feed.publish(9, 11, observation));
        assert!(matches!(*rx.borrow(), CaptureNetworkState::Ready(_)));
    }
}

#[test]
fn requested_projection_does_not_normalize_malformed_requested_prefixes() {
    for prefix in [-1, 33, 128] {
        assert!(
            CaptureExpectation::requested(
                "tun7".into(),
                10181,
                33,
                &["10.64.0.2".parse().unwrap()],
                &[CapturePrefix {
                    address: "10.0.2.2".parse().unwrap(),
                    prefix_length: prefix,
                }],
                &[],
                1380
            )
            .is_none()
        );
    }
    assert!(
        CaptureExpectation::requested(
            "tun7".into(),
            10181,
            33,
            &["10.64.0.2".parse().unwrap()],
            &[CapturePrefix {
                address: "10.0.2.2".parse().unwrap(),
                prefix_length: 24,
            }],
            &[],
            1380
        )
        .is_none()
    );
}

#[test]
fn watched_interface_reports_only_its_own_loss_and_only_once() {
    let feed = CaptureNetworkFeed::new(9);
    let mut old = feed.watch_loss(11).unwrap();
    let mut current = feed.watch_loss(12).unwrap();
    let missing = CaptureNetworkObservation {
        fresh: false,
        lost: true,
        ..observed()
    };
    let revoked = CaptureNetworkObservation {
        network_handle: 0,
        ..missing.clone()
    };
    assert!(
        !feed.publish(8, 12, revoked.clone()),
        "foreign registration"
    );
    // Android replaces the network of the same interface.
    assert!(feed.publish(9, 12, missing.clone()));
    assert_eq!(*current.borrow_and_update(), CaptureWatch::Missing);
    assert!(feed.publish(9, 12, observed()));
    assert_eq!(*current.borrow_and_update(), CaptureWatch::Present);
    // A late report for the older interface.
    assert!(feed.publish(9, 11, revoked.clone()));
    assert_eq!(*old.borrow_and_update(), CaptureWatch::Lost);
    assert!(!current.has_changed().unwrap());
    // Revocation and the network callback report the same loss.
    assert!(feed.publish(9, 12, revoked.clone()));
    assert!(!feed.publish(9, 12, missing));
    assert!(!feed.publish(9, 12, revoked.clone()));
    assert_eq!(*current.borrow_and_update(), CaptureWatch::Lost);
    feed.invalidate(12);
    assert!(!feed.publish(9, 12, revoked), "finished interface");
    feed.close();
    assert!(old.has_changed().is_err(), "nothing more to report");
    assert!(feed.watch_loss(13).is_none());
}

#[test]
fn api_scoped_projection_requires_every_reported_property_without_inventing_absent_ones() {
    for api in [28, 29, 30, 32, 33] {
        let expected = CaptureExpectation::requested(
            "tun7".into(),
            10181,
            api,
            &["10.64.0.2".parse().unwrap()],
            &[CapturePrefix {
                address: "0.0.0.0".parse().unwrap(),
                prefix_length: 0,
            }],
            &["10.64.0.1".parse().unwrap()],
            1380,
        )
        .unwrap();
        assert_eq!(expected.owner_uid, (api >= 30).then_some(10181));
        assert_eq!(expected.mtu, (api >= 29).then_some(1380));
        assert!(
            expected
                .routes
                .iter()
                .all(|route| route.route_type.is_some() == (api >= 33))
        );
        let mut observation = observed();
        observation.api_level = api;
        observation.owner_uid = expected.owner_uid;
        observation.mtu = expected.mtu;
        observation.routes = expected.routes.clone();
        assert!(expected.matches(&observation));
        let mut wrong = observation.clone();
        wrong.routes.push(CaptureRoute {
            destination: CapturePrefix {
                address: "203.0.113.0".parse().unwrap(),
                prefix_length: 24,
            },
            gateway: None,
            interface_name: "tun7".into(),
            route_type: (api >= 33).then_some(1),
        });
        assert!(expected.matches(&wrong));
        wrong = observation.clone();
        wrong.api_level = api + 1;
        assert!(!expected.matches(&wrong));
        wrong = observation.clone();
        wrong.owner_uid = if api >= 30 { None } else { Some(10181) };
        assert!(!expected.matches(&wrong));
        wrong = observation.clone();
        wrong.mtu = if api >= 29 { None } else { Some(1380) };
        assert!(expected.matches(&wrong));
        wrong = observation.clone();
        wrong.routes[0].route_type = if api >= 33 { None } else { Some(1) };
        assert!(expected.matches(&wrong));
        if api >= 33 {
            wrong = observation;
            wrong.routes[0].route_type = Some(7);
            assert!(expected.matches(&wrong));
        }
    }
}
