use super::*;
use std::sync::atomic::{AtomicI64, AtomicUsize};
use talpid_netstack::buffer_budget::BufferBudget;
use talpid_tunnel::{
    android_frontend::{CaptureConfig, CaptureHandover, SystemDnsSnapshot},
    tun_provider::managed_home_dns::MANAGED_HOME_DNS,
};
use talpid_types::{
    capture_network::{CaptureExpectation, CaptureNetworkFeed},
    relay_flow::{RelayBufferAllocator, RelayCaptureGeneration, RelayCaptureOwner, RelaySources},
};

#[test]
fn home_admission_managed_partial_dot_uses_only_ordered_eligible_real_resolvers_and_retires_on_change()
 {
    let (system, platform, capture, original_input) = fixture();
    let buffers = BufferBudget::new(4096);
    let scope = ReceiveScope::new(original_input.source(), MANAGED_HOME_DNS, &buffers).unwrap();
    let resolvers = Arc::new(ManagedResolvers::new(
        MANAGED_HOME_DNS,
        &[
            "192.0.2.54".parse().unwrap(), // Not in the current physical resolver list.
            "fe80::54".parse().unwrap(),
            "10.77.10.54".parse().unwrap(),
        ],
    ));
    let lease = Arc::new(system)
        .pin_managed_home(
            SocketAddr::new(MANAGED_HOME_DNS, 853),
            true,
            scope,
            capture.capability(),
            resolvers.clone(),
        )
        .unwrap();
    let (first, v6) = lease.dot_resolver().unwrap();
    assert_eq!(v6.peer(), "[fe80::54%17]:853".parse().unwrap());
    resolvers.dot_failed(first);
    let (_, v4) = lease.dot_resolver().unwrap();
    assert_eq!(v4.peer(), "10.77.10.54:853".parse().unwrap());
    assert!(v6.current());
    platform.token.fetch_add(1, Ordering::AcqRel);
    assert!(!lease.current());
    assert!(!v6.current());
    assert!(lease.dot_resolver().is_err());
    assert_eq!(platform.prepares.load(Ordering::Acquire), 0);
}

pub(crate) struct Platform {
    token: AtomicI64,
    pub(crate) lockdown: AtomicBool,
    pub(crate) ambiguous: AtomicBool,
    checks: AtomicUsize,
    pub(crate) prepares: AtomicUsize,
}
impl FrontendPlatform for Platform {
    fn system_dns(&self) -> Option<SystemDnsSnapshot> {
        if self.ambiguous.load(Ordering::Acquire) {
            return None;
        }
        Some(SystemDnsSnapshot {
            token: self.token.load(Ordering::Acquire),
            dns_servers: vec!["10.77.10.54".parse().unwrap(), "fe80::54".parse().unwrap()],
            interface_index: 17,
            probe_plaintext_allowed: true,
            network_handle: 17,
            transport: None,
        })
    }
    fn system_dns_current(&self, token: i64) -> bool {
        self.checks.fetch_add(1, Ordering::Relaxed);
        token == self.token.load(Ordering::Acquire)
            && !self.lockdown.load(Ordering::Acquire)
            && !self.ambiguous.load(Ordering::Acquire)
    }
    fn system_dns_failure_token(&self) -> i64 {
        if self.ambiguous.load(Ordering::Acquire) && !self.lockdown.load(Ordering::Acquire) {
            self.token.load(Ordering::Acquire)
        } else {
            0
        }
    }
    fn prepare_system_dns(&self, _: i32, token: i64) -> io::Result<()> {
        if !self.system_dns_current(token) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        self.prepares.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }
    fn open(
        &self,
        _: i64,
        _: &CaptureConfig,
    ) -> io::Result<talpid_tunnel::tun_provider::AppliedTun> {
        unreachable!()
    }
    fn handover(&self, _: i64, _: i64, _: &CaptureConfig) -> CaptureHandover {
        unreachable!()
    }
    fn capture_feed(&self) -> Arc<CaptureNetworkFeed> {
        unreachable!()
    }
    fn expectation(&self, _: &CaptureConfig, _: String) -> io::Result<CaptureExpectation> {
        unreachable!()
    }
    fn bind(&self, _: i64, _: &str) -> io::Result<bool> {
        unreachable!()
    }
    fn closed(&self, _: i64) -> io::Result<()> {
        unreachable!()
    }
}
pub(crate) fn fixture() -> (SystemIo, Arc<Platform>, RelayCaptureOwner, ReceiveScope) {
    let platform = Arc::new(Platform {
        token: AtomicI64::new(7),
        lockdown: AtomicBool::new(false),
        ambiguous: AtomicBool::new(false),
        checks: AtomicUsize::new(0),
        prepares: AtomicUsize::new(0),
    });
    let buffers = Arc::new(BufferBudget::new(4 * 1024 * 1024));
    let owner = RelayCaptureOwner::with_identity(
        RelayCaptureGeneration::fresh().unwrap(),
        "partial",
        None,
        RelaySources {
            ipv4: Some("172.27.1.1".parse().unwrap()),
            ipv6: Some("fdf0:ce4a:801d::172:27:1:1".parse().unwrap()),
        },
        1280,
        &*buffers,
    )
    .unwrap();
    let scope = ReceiveScope::new(
        "172.27.1.1".parse().unwrap(),
        "10.77.10.54".parse().unwrap(),
        &*buffers,
    )
    .unwrap();
    let system = SystemIo::new(platform.clone(), buffers);
    system.partial.store(true, Ordering::Release);
    (system, platform, owner, scope)
}

#[tokio::test]
async fn split_dns_partial_ambiguous_udp_replies_servfail_without_network_and_rechecks_output() {
    use super::super::{transport::decode_message, udp::UdpQuery};
    use hickory_proto::{
        op::{Edns, Message, Query, ResponseCode},
        rr::{Name, RecordType},
    };
    for ipv6 in [false, true] {
        let (system, platform, capture, _) = fixture();
        platform.ambiguous.store(true, Ordering::Release);
        let buffers = BufferBudget::new(1024 * 1024);
        let flow = talpid_lan_forwarder::Flow {
            source: if ipv6 {
                "[fdf0:ce4a:801d::172:27:1:1]:49000"
            } else {
                "172.27.1.1:49000"
            }
            .parse()
            .unwrap(),
            destination: if ipv6 {
                "[fd71:7274:656b:10::54]:53"
            } else {
                "10.77.10.54:53"
            }
            .parse()
            .unwrap(),
            transport: talpid_lan_forwarder::Transport::Udp,
        };
        let scope = ReceiveScope::new(flow.source.ip(), flow.destination.ip(), &buffers).unwrap();
        let mut request = Message::query();
        request.metadata.id = 778;
        request.set_edns(Edns::new());
        request.add_query(Query::query(
            Name::from_ascii("ordinary.example.").unwrap(),
            RecordType::A,
        ));
        let reply = tokio::time::timeout(
            Duration::from_millis(200),
            UdpQuery::system_answer(
                flow,
                request.to_vec().unwrap(),
                scope.clone(),
                &system,
                capture.capability(),
                buffers.try_reserve(4096).unwrap(),
            ),
        )
        .await
        .unwrap()
        .expect("ambiguous UDP must reply immediately, not drop");
        reply
            .with_current(|source, destination, bytes| {
                assert_eq!(source, flow.destination);
                assert_eq!(destination, flow.source);
                let response = decode_message(bytes).unwrap();
                assert_eq!(response.metadata.response_code, ResponseCode::ServFail);
                assert_eq!(response.metadata.id, request.metadata.id);
                assert_eq!(response.queries, request.queries);
                assert!(response.answers.is_empty());
                assert_eq!(response.edns.unwrap().max_payload(), 1232);
            })
            .unwrap();
        platform.lockdown.store(true, Ordering::Release);
        assert!(
            reply
                .with_current(|_, _, _| panic!("denied output"))
                .is_err()
        );
        assert!(
            system
                .authorize(flow.destination, false, scope, capture.capability())
                .is_err()
        );
        platform.lockdown.store(false, Ordering::Release);
        assert!(
            reply
                .with_current(|_, _, _| panic!("revived output"))
                .is_err()
        );
        assert_eq!(platform.prepares.load(Ordering::Acquire), 0);
    }
}
#[test]
fn split_dns_partial_queries_read_lockdown_and_never_revive_denied_work() {
    let (system, platform, capture, scope) = fixture();
    for tcp in [false, true] {
        let query = system
            .authorize(
                "10.77.10.54:53".parse().unwrap(),
                tcp,
                scope.clone(),
                capture.capability(),
            )
            .unwrap();
        assert!(query.current());
        platform.lockdown.store(true, Ordering::Release);
        assert!(!query.current());
        assert!(
            system
                .authorize(
                    "10.77.10.54:53".parse().unwrap(),
                    tcp,
                    scope.clone(),
                    capture.capability()
                )
                .is_err()
        );
        platform.lockdown.store(false, Ordering::Release);
        assert!(!query.current());
    }
    assert!(platform.checks.load(Ordering::Acquire) >= 6);
    assert_eq!(platform.prepares.load(Ordering::Acquire), 0);
}

#[tokio::test]
async fn home_admission_alias_dot_preserves_resolver_and_fails_closed() {
    let (system, platform, capture, original_scope) = fixture();
    let buffers = BufferBudget::new(4096);
    let alias = "198.18.0.54".parse().unwrap();
    let scope = ReceiveScope::new(original_scope.source(), alias, &buffers).unwrap();
    let endpoint = SocketAddr::new(alias, 853);
    let resolver = "fe80::54".parse().unwrap();
    let query = system
        .authorize_managed_home(
            endpoint,
            alias,
            resolver,
            true,
            scope.clone(),
            capture.capability(),
        )
        .unwrap();
    let SocketAddr::V6(destination) = query.destination else {
        panic!("the real resolver remains IPv6");
    };
    assert_eq!((destination.scope_id(), destination.port()), (17, 853));
    assert!(query.permits(true));
    assert!(!query.permits(false));
    assert!(matches!(
        query.exchange(&system.io, vec![]).await,
        Err(ExchangeError::Closed)
    ));

    assert!(
        system
            .authorize_managed_home(
                endpoint,
                alias,
                resolver,
                false,
                scope.clone(),
                capture.capability()
            )
            .is_err()
    );
    assert!(
        system
            .authorize_managed_home(
                endpoint,
                alias,
                resolver,
                true,
                original_scope,
                capture.capability()
            )
            .is_err()
    );
    assert!(
        system
            .authorize_managed_home(
                endpoint,
                alias,
                "10.77.10.53".parse().unwrap(),
                true,
                scope.clone(),
                capture.capability()
            )
            .is_err()
    );
    assert!(
        managed_home_destination(
            SocketAddr::new(MANAGED_HOME_DNS, 853),
            alias,
            resolver,
            true
        )
        .is_err()
    );
    assert!(managed_home_destination(endpoint, alias, alias, true).is_err());
    assert_eq!(
        managed_home_destination(endpoint, alias, MANAGED_HOME_DNS, true).unwrap(),
        SocketAddr::new(MANAGED_HOME_DNS, 853)
    );

    platform.lockdown.store(true, Ordering::Release);
    assert!(!query.current());
    assert!(
        system
            .authorize_managed_home(
                endpoint,
                alias,
                resolver,
                true,
                scope.clone(),
                capture.capability()
            )
            .is_err()
    );
    platform.lockdown.store(false, Ordering::Release);
    assert!(!query.current());
    platform.ambiguous.store(true, Ordering::Release);
    assert!(
        system
            .authorize_managed_home(endpoint, alias, resolver, true, scope, capture.capability())
            .is_err()
    );
    assert_eq!(platform.prepares.load(Ordering::Acquire), 0);
}

#[test]
fn home_admission_alias_plain_dns_can_use_either_existing_address_family() {
    let (system, _, capture, original_scope) = fixture();
    let buffers = BufferBudget::new(4096);
    let scope = ReceiveScope::new(original_scope.source(), MANAGED_HOME_DNS, &buffers).unwrap();
    for resolver in ["10.77.10.54", "fe80::54"] {
        let real = resolver.parse().unwrap();
        for tcp in [false, true] {
            let query = system
                .authorize_managed_home(
                    SocketAddr::new(MANAGED_HOME_DNS, 53),
                    MANAGED_HOME_DNS,
                    real,
                    tcp,
                    scope.clone(),
                    capture.capability(),
                )
                .unwrap();
            assert_eq!(query.destination().ip(), real);
            assert_eq!(query.destination().port(), 53);
            assert!(query.permits(tcp));
            assert!(!query.permits(!tcp));
        }
    }
}
#[test]
fn split_dns_partial_network_incarnation_and_capture_mode_fence_queries() {
    let (system, platform, capture, scope) = fixture();
    let query = system
        .authorize(
            "10.77.10.54:53".parse().unwrap(),
            false,
            scope.clone(),
            capture.capability(),
        )
        .unwrap();
    platform.token.store(8, Ordering::Release);
    assert!(!query.current());
    platform.token.store(7, Ordering::Release);
    assert!(!query.current());
    let query = system
        .authorize(
            "10.77.10.54:53".parse().unwrap(),
            true,
            scope.clone(),
            capture.capability(),
        )
        .unwrap();
    system.partial.store(false, Ordering::Release);
    assert!(!query.current());
    system.partial.store(true, Ordering::Release);
    assert!(!query.current());
    assert!(
        system
            .authorize(
                "10.77.10.53:53".parse().unwrap(),
                false,
                scope,
                capture.capability()
            )
            .is_err()
    );
}

#[test]
fn split_dns_partial_link_local_resolver_keeps_underlying_interface_scope() {
    let (system, _, capture, _) = fixture();
    let buffers = BufferBudget::new(4096);
    let scope = ReceiveScope::new(
        "fdf0:ce4a:801d::172:27:1:1".parse().unwrap(),
        "fe80::54".parse().unwrap(),
        &buffers,
    )
    .unwrap();
    let query = system
        .authorize(
            "[fe80::54]:53".parse().unwrap(),
            false,
            scope,
            capture.capability(),
        )
        .unwrap();
    let SocketAddr::V6(destination) = query.destination else {
        panic!("IPv6 resolver")
    };
    assert_eq!(destination.scope_id(), 17);
    assert_eq!(
        destination.ip(),
        &"fe80::54".parse::<std::net::Ipv6Addr>().unwrap()
    );
}

#[test]
fn split_dns_partial_ambiguous_reply_authority_cannot_forward_or_survive_retirement() {
    for fence in 0..4 {
        let (system, platform, capture, scope) = fixture();
        platform.ambiguous.store(true, Ordering::Release);
        let query = system
            .authorize(
                "10.77.10.54:53".parse().unwrap(),
                false,
                scope.clone(),
                capture.capability(),
            )
            .unwrap();
        assert!(!query.permits(false));
        assert!(!query.permits(true));
        let socket =
            socket2::Socket::new(socket2::Domain::IPV4, socket2::Type::DGRAM, None).unwrap();
        assert!(query.prepare(&socket).is_err());
        assert_eq!(platform.prepares.load(Ordering::Acquire), 0);
        match fence {
            0 => {
                platform.token.store(8, Ordering::Release);
            }
            1 => {
                system.partial.store(false, Ordering::Release);
            }
            2 => scope.revoke(),
            _ => {
                capture.suspend_sink(&query.sink).unwrap();
            }
        }
        assert!(!query.current());
        platform.token.store(7, Ordering::Release);
        system.partial.store(true, Ordering::Release);
        if fence == 3 {
            capture.resume_sink(&query.sink).unwrap();
        }
        assert!(!query.current(), "retirement is irreversible");
    }
}
