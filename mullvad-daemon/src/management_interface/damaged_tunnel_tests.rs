//! What the user can still change while the AmneziaWG settings of the saved tunnel cannot be
//! read. Every change is made twice: at the persister, and through the gRPC service.

use super::*;
use crate::{InternalDaemonEvent, settings::SettingsPersister};
use mullvad_types::settings::local_network_access::{
    LocalBypassRule, LocalNetworkAccess, SsidIdentity,
    home_tunnel::{GroupNetwork, HomeAmnezia, HomeConditionGroup, HomeConditions, HomeTunnel},
    split_dns::{SplitDnsPolicy, TunnelDnsAssociation},
};
use uuid::Uuid;

#[derive(Clone, Copy, Debug)]
enum Route {
    Persister,
    Grpc,
}

struct Saved {
    dir: PathBuf,
    settings: SettingsPersister,
}

impl Drop for Saved {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Saved {
    async fn load(policy: LocalNetworkAccess) -> Self {
        let root = std::env::var_os("TMPDIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| std::env::current_dir().unwrap());
        let dir = root.join(format!("damaged-tunnel-{}", Uuid::new_v4()));
        std::fs::create_dir(&dir).unwrap();
        let stored = Settings {
            local_network_access: policy.clone(),
            ..Settings::default()
        };
        let bytes = serde_json::to_vec(&stored).unwrap();
        std::fs::write(dir.join("settings.json"), bytes).unwrap();
        let settings = SettingsPersister::load(&dir).await;
        assert_eq!(settings.local_network_access, policy);
        Self { dir, settings }
    }

    async fn on_disk(&self) -> LocalNetworkAccess {
        SettingsPersister::read_only(&self.dir)
            .await
            .local_network_access
    }

    async fn replace(&mut self, route: Route, next: &LocalNetworkAccess) -> Result<(), Status> {
        let expected = self.settings.local_network_access.clone();
        match route {
            Route::Persister => {
                self.settings
                    .set_local_network_access(next.clone(), Some(expected))
                    .await?;
                Ok(())
            }
            Route::Grpc => {
                let update = types::LocalNetworkPolicyUpdate {
                    policy: Some(next.into()),
                    expected: Some((&expected).into()),
                };
                set_through_grpc(&mut self.settings, update).await
            }
        }
    }
}

/// Call the service, and answer its command as the daemon does. A refused request sends none.
async fn set_through_grpc(
    settings: &mut SettingsPersister,
    update: types::LocalNetworkPolicyUpdate,
) -> Result<(), Status> {
    through_grpc(settings, async |service| {
        service.set_local_network_access(Request::new(update)).await
    })
    .await
}

async fn through_grpc(
    settings: &mut SettingsPersister,
    call: impl AsyncFnOnce(&ManagementServiceImpl) -> ServiceResult<()>,
) -> Result<(), Status> {
    through_grpc_while(settings, None, call).await
}

/// `read` is what somebody else has saved only for the moment in which the service reads the settings.
async fn through_grpc_while(
    settings: &mut SettingsPersister,
    read: Option<&LocalNetworkAccess>,
    call: impl AsyncFnOnce(&ManagementServiceImpl) -> ServiceResult<()>,
) -> Result<(), Status> {
    let (daemon_tx, mut commands) = mpsc::unbounded();
    let service = ManagementServiceImpl {
        daemon_tx: DaemonCommandSender(Arc::new(daemon_tx)),
        subscriptions: Arc::default(),
        app_upgrade_broadcast: tokio::sync::broadcast::channel(1).0,
        log_reload_handle: crate::logging::LogHandle::detached(),
    };
    let call = async move { call(&service).await.map(Response::into_inner) };
    let daemon = async {
        while let Some(event) = commands.next().await {
            let InternalDaemonEvent::Command(command) = event else {
                panic!("unexpected daemon event");
            };
            let (tx, policy, expected) = match command {
                DaemonCommand::GetSettings(tx) => {
                    let mut answer = settings.to_settings();
                    if let Some(read) = read {
                        answer.local_network_access = read.clone();
                    }
                    let _ = tx.send(answer);
                    continue;
                }
                DaemonCommand::SetLocalNetworkAccess(tx, policy, expected) => {
                    (tx, policy, expected)
                }
                // Without the vault.
                #[cfg(any(target_os = "android", target_os = "linux"))]
                DaemonCommand::DeleteHomeTunnel(tx, expected) => {
                    let saved = &settings.local_network_access;
                    let deletable = krtek_private_paths::deletable_profile(saved, &expected);
                    let _ = tx.send(deletable.map(|_| ()).map_err(Into::into));
                    continue;
                }
                _ => panic!("unexpected daemon command"),
            };
            let result = settings.set_local_network_access(policy, expected).await;
            let _ = tx.send(result.map(|_| ()));
        }
    };
    futures::join!(call, daemon).0
}

/// A damaged tunnel that split DNS uses, and a Local rule that covers the same resolver.
fn damaged(enabled: bool) -> LocalNetworkAccess {
    let id = Uuid::from_u128(1);
    LocalNetworkAccess {
        enabled: true,
        rules: vec![LocalBypassRule {
            id: Uuid::from_u128(3),
            name: "Local".into(),
            enabled: true,
            cidrs: vec!["10.0.0.0/28".parse().unwrap()],
            ssid_ids: vec![],
        }],
        split_dns: SplitDnsPolicy {
            enabled: true,
            suffixes: vec!["home.example.".into()],
            home_resolver: Some("10.0.0.1".parse().unwrap()),
            home_tunnel: Some(TunnelDnsAssociation {
                profile_id: Some(id),
            }),
            ..Default::default()
        },
        home_tunnels: vec![HomeTunnel {
            id,
            enabled,
            route_through_mullvad: false,
            conditions: Default::default(),
            routed_prefixes: vec!["192.168.100.0/24".parse().unwrap()],
            peer_allowed_ips: vec!["0.0.0.0/0".parse().unwrap()],
            addresses: vec!["10.0.0.2/24".parse().unwrap()],
            endpoint_host: "home.example".into(),
            endpoint_port: 51820,
            peer_public_key: [10; 32],
            persistent_keepalive: None,
            mtu: None,
            dns_servers: vec![],
            secret_ref: Uuid::from_u128(2),
            amnezia: Some(HomeAmnezia {
                parameters: "Later = 4711\n".into(),
                header_protection: true,
            }),
        }],
        ..Default::default()
    }
}

type Edit = fn(&mut LocalNetworkAccess);

#[tokio::test]
async fn a_damaged_tunnel_can_be_turned_off_and_does_not_block_other_changes() {
    let turn_off: Edit = |policy| policy.home_tunnels[0].enabled = false;
    let changes: [(&str, bool, Edit); 5] = [
        ("turn the tunnel off", true, turn_off),
        ("turn split DNS off", false, |policy| {
            policy.split_dns.enabled = false;
        }),
        ("move split DNS to a Local rule", false, |policy| {
            policy.split_dns.home_tunnel = None;
            policy.split_dns.local_rule_id = Some(policy.rules[0].id);
        }),
        ("change a Local rule", false, |policy| {
            policy.rules[0].cidrs = vec!["10.0.0.0/24".parse().unwrap()];
        }),
        ("turn off the tunnel and split DNS", true, |policy| {
            policy.home_tunnels[0].enabled = false;
            policy.split_dns.enabled = false;
        }),
    ];
    let mut refused = vec![];
    for route in [Route::Persister, Route::Grpc] {
        for (name, enabled, edit) in changes {
            let mut saved = Saved::load(damaged(enabled)).await;
            let mut next = damaged(enabled);
            edit(&mut next);
            if let Err(status) = saved.replace(route, &next).await {
                refused.push(format!("{route:?}: {name}: {}", status.message()));
                continue;
            }
            assert_eq!(saved.settings.local_network_access, next, "{name}");
            assert_eq!(saved.on_disk().await, next, "{route:?}: {name}");
        }
    }
    assert!(refused.is_empty(), "{refused:#?}");
}

#[tokio::test]
async fn a_damaged_tunnel_is_never_turned_on_or_edited_and_hides_no_other_fault() {
    let refusals: [(&str, Edit); 9] = [
        ("turn it on", |policy| policy.home_tunnels[0].enabled = true),
        ("other unreadable text", |policy| {
            amnezia(policy).parameters = "Later = 4712\n".into();
        }),
        ("readable text", |policy| {
            *amnezia(policy) = HomeAmnezia {
                parameters: "S1 = 12\n".into(),
                header_protection: false,
            };
        }),
        ("another header key flag", |policy| {
            amnezia(policy).header_protection = false;
        }),
        ("plain WireGuard", |policy| {
            policy.home_tunnels[0].amnezia = None;
        }),
        ("a second fault in the conditions", |policy| {
            policy.home_tunnels[0].conditions.enabled = true;
        }),
        ("a second fault in the routes", |policy| {
            policy.home_tunnels[0].routed_prefixes = vec!["0.0.0.0/0".parse().unwrap()];
        }),
        ("a second fault in a Local rule", |policy| {
            policy.rules[0].cidrs.clear();
        }),
        ("a second fault in split DNS", |policy| {
            policy.split_dns.home_resolver = None;
        }),
    ];
    for route in [Route::Persister, Route::Grpc] {
        for (name, edit) in refusals {
            let mut saved = Saved::load(damaged(false)).await;
            let mut next = damaged(false);
            edit(&mut next);
            let status = saved.replace(route, &next).await.unwrap_err();
            assert_eq!(status.code(), Code::InvalidArgument, "{route:?}: {name}");
            assert!(!status.message().contains("471"), "{route:?}: {name}");
            assert_eq!(saved.settings.local_network_access, damaged(false));
            assert_eq!(saved.on_disk().await, damaged(false), "{route:?}: {name}");
        }
        // It does not run anyway, so it is no reason to refuse a change of something else.
        let mut saved = Saved::load(damaged(true)).await;
        let mut next = damaged(true);
        next.split_dns.enabled = false;
        saved.replace(route, &next).await.unwrap();
        assert_eq!(saved.on_disk().await, next, "{route:?}");
    }
}

fn amnezia(policy: &mut LocalNetworkAccess) -> &mut HomeAmnezia {
    policy.home_tunnels[0].amnezia.as_mut().unwrap()
}

/// A tunnel that pauses where one of these groups matches.
fn with_groups(groups: &[(GroupNetwork, Option<&str>)]) -> LocalNetworkAccess {
    let groups = groups.iter().map(|(network, cidr)| HomeConditionGroup {
        network: network.clone(),
        cidr: cidr.map(|cidr| cidr.parse().unwrap()),
    });
    let mut saved = damaged(false);
    saved.split_dns.enabled = false;
    saved.home_tunnels[0].amnezia = None;
    saved.home_tunnels[0].conditions = HomeConditions {
        enabled: true,
        groups: groups.collect(),
        ..Default::default()
    };
    saved
}

fn wifi(name: &str) -> GroupNetwork {
    GroupNetwork::Wifi(SsidIdentity::from_bytes(name.into()).unwrap())
}

/// What a client sends that only knows the old form of the groups.
fn without_groups(policy: &LocalNetworkAccess) -> types::LocalNetworkAccess {
    let mut wire = types::LocalNetworkAccess::from(policy);
    let conditions = wire.home_tunnels[0].conditions.as_mut().unwrap();
    conditions.groups.clear();
    wire
}

/// The Electron app returns the policy that it has read as it was, and makes the new one from what it
/// knows. The Android app does that with both, and there the old form says all that is saved.
#[tokio::test]
async fn a_client_that_does_not_know_groups_changes_another_setting_and_keeps_them() {
    const RANGE: Option<&str> = Some("10.4.0.0/16");
    let of_electron = with_groups(&[(GroupNetwork::Ethernet, RANGE), (wifi("alpine"), RANGE)]);
    let of_android = with_groups(&[(wifi("alpine"), None), (GroupNetwork::Any, RANGE)]);
    for (saved, expected) in [
        (&of_electron, (&of_electron).into()),
        (&of_android, without_groups(&of_android)),
    ] {
        let mut loaded = Saved::load(saved.clone()).await;
        let mut next = saved.clone();
        next.home_tunnels[0].enabled = true;
        let update = types::LocalNetworkPolicyUpdate {
            policy: Some(without_groups(&next)),
            expected: Some(expected),
        };
        let result = set_through_grpc(&mut loaded.settings, update).await;
        assert!(result.is_ok(), "{result:?}");
        assert!(loaded.on_disk().await == next);
    }
}

/// The client has read the name alone. Then somebody has added a range, and the old form is the same.
#[tokio::test]
async fn a_client_that_has_not_seen_the_groups_can_not_overwrite_or_delete_them() {
    let seen = with_groups(&[(wifi("alpine"), None)]);
    let saved = with_groups(&[(wifi("alpine"), Some("10.4.0.0/16"))]);
    let mut loaded = Saved::load(saved.clone()).await;
    let mut renamed = with_groups(&[(wifi("office"), None)]);
    renamed.home_tunnels[0].enabled = true;
    for next in [renamed, seen.clone()] {
        let update = types::LocalNetworkPolicyUpdate {
            policy: Some(without_groups(&next)),
            expected: Some(without_groups(&seen)),
        };
        let refused = set_through_grpc(&mut loaded.settings, update).await;
        assert_eq!(refused.unwrap_err().code(), Code::Aborted);
    }
    // Only these systems can delete one.
    #[cfg(any(target_os = "android", target_os = "linux"))]
    for (expected, code) in [
        (without_groups(&seen), Some(Code::Aborted)),
        ((&saved).into(), None),
    ] {
        let request = types::DeleteHomeTunnelRequest {
            expected: Some(expected),
        };
        let result = through_grpc(&mut loaded.settings, async |service| {
            service.delete_home_tunnel(Request::new(request)).await
        });
        assert_eq!(result.await.err().map(|status| status.code()), code);
    }
    assert!(loaded.on_disk().await == saved);
}

/// Somebody adds a range and takes it away again while the service works on the request.
#[tokio::test]
async fn the_groups_that_are_kept_are_those_that_the_client_expects() {
    let saved = with_groups(&[(wifi("alpine"), Some("10.4.0.0/16"))]);
    let for_a_moment = with_groups(&[(wifi("alpine"), None)]);
    let mut next = saved.clone();
    next.home_tunnels[0].enabled = true;
    let update = types::LocalNetworkPolicyUpdate {
        policy: Some(without_groups(&next)),
        expected: Some((&saved).into()),
    };
    let mut loaded = Saved::load(saved).await;
    let result = through_grpc_while(&mut loaded.settings, Some(&for_a_moment), async |service| {
        service.set_local_network_access(Request::new(update)).await
    });
    assert!(result.await.is_ok());
    assert!(loaded.on_disk().await == next);
}
