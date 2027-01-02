use super::*;
use crate::settings::home_tunnel::{CredentialRef, KeyError, StoreError, Unavailable};
use std::{
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

const ADDRESSES: &str = "10.0.0.2/24, fd00::2/64";

fn config() -> String {
    format!(
        "[Interface]\nPrivateKey = AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE=\nAddress = {ADDRESSES}\nDNS = 10.0.0.1, HOME.Example., fd00::1\nMTU = 1420\nPostUp = true\n\
             [Peer]\nPublicKey = AgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgI=\nPresharedKey = AwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwM=\nAllowedIPs = 0.0.0.0/0, ::/0, 192.168.1.88/24, fd01::2/64\nEndpoint = [2001:db8::1]:51820\nPersistentKeepalive = 25\n"
    )
}

#[test]
fn preview_shows_what_was_parsed_and_only_the_newest_draft_is_kept() {
    let policy = LocalNetworkAccess::default();
    let mut imports = Imports::default();
    let first = imports
        .preview(text(config().as_bytes()).unwrap(), &policy)
        .unwrap();
    let parsed = text(config().as_bytes()).unwrap();
    assert_eq!(first.profile, parsed.profile);
    assert_eq!(first.dns_search, ["home.example"]);
    assert_eq!(first.ignored, parsed.ignored);
    assert_eq!(first.ignored[0].key, "PostUp");
    let second = imports.preview(parsed, &policy).unwrap();
    assert_ne!(first.id, second.id);
    imports.cancel(first.id);
    assert_eq!(imports.0.as_ref().unwrap().id, second.id);
    imports.cancel(second.id);
    assert!(imports.0.is_none());
}

struct TestSettingsDir(PathBuf);

impl TestSettingsDir {
    fn new() -> Self {
        let root = std::env::var_os("TMPDIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| std::env::current_dir().unwrap());
        let path = root.join(format!("home-import-{}", Uuid::new_v4()));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for TestSettingsDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[tokio::test]
async fn replacement_preview_defers_split_dns_validation_to_confirmation() {
    use mullvad_types::settings::local_network_access::split_dns::{
        SplitDnsPolicy, TunnelDnsAssociation,
    };

    let wire = config();
    let mut saved = text(wire.as_bytes()).unwrap().profile;
    let id = Uuid::from_u128(1);
    saved.id = id;
    saved.secret_ref = Uuid::from_u128(2);
    let policy = LocalNetworkAccess {
        home_tunnels: vec![saved],
        split_dns: SplitDnsPolicy {
            enabled: true,
            suffixes: vec!["home.example".to_owned()],
            home_resolver: Some("10.0.0.1".parse().unwrap()),
            home_tunnel: Some(TunnelDnsAssociation {
                profile_id: Some(id),
            }),
            ..Default::default()
        },
        ..Default::default()
    };
    policy.validate().unwrap();
    let mut imports = Imports::default();

    imports
        .preview(text(wire.as_bytes()).unwrap(), &policy)
        .expect("an unchanged import must preserve its referenced profile");

    let ipv6_only = wire.replace(ADDRESSES, "fd00::2/64");
    let preview = imports
        .preview(text(ipv6_only.as_bytes()).unwrap(), &policy)
        .unwrap();
    let dir = TestSettingsDir::new();
    let mut settings = SettingsPersister::load(&dir.0).await;
    settings
        .update(|settings| settings.local_network_access = policy.clone())
        .await
        .unwrap();
    let before = std::fs::read(dir.0.join("settings.json")).unwrap();
    let vault = TestVault::default();
    assert!(matches!(
        imports
            .confirm(preview.id, None, None, &mut settings, &vault)
            .await,
        Err(ConfirmError::Save(_))
    ));
    assert_eq!(settings.local_network_access, policy);
    assert_eq!(std::fs::read(dir.0.join("settings.json")).unwrap(), before);
    assert_eq!(vault.1.load(Ordering::Relaxed), 0);
}

#[tokio::test]
async fn invalid_candidate_routes_leave_the_preview_available_to_retry() {
    let policy = LocalNetworkAccess {
        rules: vec![
            mullvad_types::settings::local_network_access::LocalBypassRule {
                id: Uuid::new_v4(),
                name: "Local".into(),
                enabled: true,
                cidrs: vec!["192.168.45.0/24".parse().unwrap()],
                ssid_ids: vec![],
            },
        ],
        ..Default::default()
    };
    let dir = TestSettingsDir::new();
    let mut settings = SettingsPersister::load(&dir.0).await;
    settings
        .update(|settings| settings.local_network_access = policy.clone())
        .await
        .unwrap();
    let before = std::fs::read(dir.0.join("settings.json")).unwrap();
    let vault = TestVault::default();
    let mut imports = Imports::default();
    let preview = imports
        .preview(text(config().as_bytes()).unwrap(), &policy)
        .unwrap();

    assert!(matches!(
        imports
            .confirm(
                preview.id,
                Some(vec!["192.168.45.0/24".into()]),
                None,
                &mut settings,
                &vault,
            )
            .await,
        Err(ConfirmError::Save(_))
    ));
    assert_eq!(settings.local_network_access, policy);
    assert_eq!(std::fs::read(dir.0.join("settings.json")).unwrap(), before);
    assert_eq!(vault.1.load(Ordering::Relaxed), 0);

    imports
        .confirm(
            preview.id,
            Some(vec!["192.168.46.0/24".into()]),
            None,
            &mut settings,
            &vault,
        )
        .await
        .expect("correcting a candidate route must not require a new preview");
    assert_eq!(
        settings.local_network_access.home_tunnels[0].routed_prefixes,
        ["192.168.46.0/24".parse().unwrap()]
    );
    assert_eq!(settings.local_network_access.rules, policy.rules);
    assert_eq!(vault.1.load(Ordering::Relaxed), 1);
}

#[derive(Default)]
struct TestVault(Mutex<Option<(CredentialRef, Credentials)>>, AtomicUsize);

#[tokio::test]
async fn inline_split_dns_and_home_import_publish_and_persist_one_policy() {
    use mullvad_types::settings::local_network_access::{
        LocalBypassRule, split_dns::SplitDnsPathMode,
    };
    use std::sync::Arc;

    let dir = TestSettingsDir::new();
    let mut settings = SettingsPersister::load(&dir.0).await;
    let rule = LocalBypassRule {
        id: Uuid::new_v4(),
        name: "Home".into(),
        enabled: false,
        cidrs: vec!["10.0.0.0/24".parse().unwrap()],
        ssid_ids: vec![],
    };
    settings
        .update(|settings| settings.local_network_access.rules = vec![rule.clone()])
        .await
        .unwrap();
    let before = settings.local_network_access.clone();
    let bytes = std::fs::read(&settings.path).unwrap();
    let mut imports = Imports::default();
    let preview = imports
        .preview(text(config().as_bytes()).unwrap(), &before)
        .unwrap();
    let valid = SplitDnsPolicy {
        suffixes: vec![".HOME.EXAMPLE.".into()],
        home_resolver: Some("10.0.0.1".parse().unwrap()),
        local_rule_id: Some(rule.id),
        path_mode: Some(SplitDnsPathMode::Automatic),
        ..Default::default()
    };
    let invalid = SplitDnsPolicy {
        home_resolver: Some("10.0.0.2".parse().unwrap()),
        ..valid.clone()
    };
    let vault = TestVault::default();
    let publications = Arc::new(Mutex::new(Vec::new()));
    settings.register_change_listener({
        let publications = publications.clone();
        move |settings| {
            publications
                .lock()
                .unwrap()
                .push(settings.local_network_access.clone())
        }
    });
    assert!(
        imports
            .confirm(preview.id, None, Some(invalid), &mut settings, &vault)
            .await
            .is_err()
    );
    assert_eq!(vault.1.load(Ordering::Relaxed), 0);
    let path = settings.path.clone();
    settings.path = dir.0.join("missing/settings.json");
    assert!(
        imports
            .confirm(preview.id, None, Some(valid.clone()), &mut settings, &vault)
            .await
            .is_err()
    );
    settings.path = path;
    assert_eq!(settings.local_network_access, before);
    assert_eq!(std::fs::read(&settings.path).unwrap(), bytes);
    assert!(vault.0.lock().unwrap().is_none());
    assert!(publications.lock().unwrap().is_empty());

    imports
        .confirm(preview.id, None, Some(valid), &mut settings, &vault)
        .await
        .unwrap();
    let committed = SettingsPersister::read_only(&dir.0)
        .await
        .local_network_access;
    assert_eq!(
        publications.lock().unwrap().as_slice(),
        std::slice::from_ref(&committed)
    );
    assert_eq!(committed, settings.local_network_access);
    let saved = &committed.home_tunnels[0];
    assert!(!saved.enabled);
    assert!(!committed.enabled);
    assert_eq!(committed.rules, [rule]);
    assert!(committed.split_dns.enabled);
    assert_eq!(committed.split_dns.suffixes, ["home.example."]);
    assert_eq!(
        committed.split_dns.tunnel_association().unwrap().profile_id,
        Some(saved.id)
    );
}

impl Vault for TestVault {
    fn stage(&self, r: CredentialRef, c: &Credentials) -> Result<(), StoreError> {
        self.1.fetch_add(1, Ordering::Relaxed);
        *self.0.lock().unwrap() = Some((r, Credentials::decode(c.as_bytes()).unwrap()));
        Ok(())
    }

    fn read(&self, r: CredentialRef) -> Result<Credentials, KeyError> {
        let guard = self.0.lock().unwrap();
        let (reference, credentials) = guard.as_ref().ok_or(KeyError::Missing)?;
        if *reference != r {
            return Err(KeyError::Missing);
        }
        Ok(Credentials::decode(credentials.as_bytes())?)
    }

    fn discard(&self, _: CredentialRef) {
        *self.0.lock().unwrap() = None;
    }

    fn retire_profile(&self, profile: Uuid) -> Result<(), Unavailable> {
        let mut entry = self.0.lock().unwrap();
        if entry
            .as_ref()
            .is_some_and(|(reference, _)| reference.profile == profile)
        {
            *entry = None;
        }
        Ok(())
    }

    fn delete_unused(&self, is_used: &dyn Fn(CredentialRef) -> bool) -> Result<(), Unavailable> {
        let mut entry = self.0.lock().unwrap();
        *entry = entry.take().filter(|(reference, _)| is_used(*reference));
        Ok(())
    }
}

#[tokio::test]
async fn colliding_preview_can_be_corrected_but_unchanged_collision_never_stages_or_persists() {
    use mullvad_types::settings::local_network_access::{
        LocalBypassRule, PolicyError as LocalPolicyError, home_tunnel::PolicyError,
    };

    let dir = TestSettingsDir::new();
    let mut settings = SettingsPersister::load(&dir.0).await;
    let empty = settings.local_network_access.clone();
    let mut policy = empty.clone();
    policy.rules.push(LocalBypassRule {
        id: Uuid::new_v4(),
        name: "Local".into(),
        enabled: false,
        cidrs: vec!["192.168.1.0/24".parse().unwrap()],
        ssid_ids: vec![],
    });
    settings
        .set_local_network_access(policy.clone(), Some(empty))
        .await
        .unwrap();
    let before = std::fs::read(dir.0.join("settings.json")).unwrap();
    let vault = TestVault::default();
    let mut imports = Imports::default();
    let preview = imports
        .preview(text(config().as_bytes()).unwrap(), &policy)
        .unwrap();
    assert_eq!(
        preview.profile.routed_prefixes[0],
        policy.rules[0].cidrs[0].network()
    );
    assert!(matches!(
        imports.confirm(preview.id, None, None, &mut settings, &vault).await,
        Err(ConfirmError::Save(super::super::Error::UpdateFailed(error)))
            if error.downcast_ref::<LocalPolicyError>() == Some(&PolicyError::LocalCollision.into())
    ));
    assert_eq!(settings.local_network_access, policy);
    assert_eq!(std::fs::read(dir.0.join("settings.json")).unwrap(), before);
    assert_eq!(vault.1.load(Ordering::Relaxed), 0);
    assert!(matches!(
        imports
            .confirm(preview.id, None, None, &mut settings, &vault)
            .await,
        Err(ConfirmError::Save(super::super::Error::UpdateFailed(error)))
            if error.downcast_ref::<LocalPolicyError>() == Some(&PolicyError::LocalCollision.into())
    ));
    assert_eq!(settings.local_network_access, policy);
    assert_eq!(std::fs::read(dir.0.join("settings.json")).unwrap(), before);
    assert_eq!(vault.1.load(Ordering::Relaxed), 0);

    imports
        .confirm(
            preview.id,
            Some(vec!["192.168.1.0/28".into()]),
            None,
            &mut settings,
            &vault,
        )
        .await
        .unwrap();
    let reloaded = SettingsPersister::load(&dir.0).await;
    assert_eq!(reloaded.local_network_access.rules, policy.rules);
    let saved = &reloaded.local_network_access.home_tunnels[0];
    assert_eq!(
        saved.routed_prefixes,
        vec!["192.168.1.0/28".parse().unwrap()]
    );
    assert_eq!(saved.peer_allowed_ips, preview.profile.peer_allowed_ips);
    assert!(!saved.enabled);
    assert!(reloaded.read_home_credentials(&vault, saved.id).is_ok());
    assert_eq!(vault.1.load(Ordering::Relaxed), 1);
    assert!(matches!(
        imports
            .confirm(preview.id, None, None, &mut settings, &vault)
            .await,
        Err(ConfirmError::Import(ImportError::NoDraft))
    ));
}

#[tokio::test]
async fn an_import_is_saved_into_settings_that_changed_during_the_review() {
    use mullvad_types::settings::local_network_access::LocalBypassRule;

    let dir = TestSettingsDir::new();
    let mut settings = SettingsPersister::load(&dir.0).await;
    let mut policy = settings.local_network_access.clone();
    let mut imports = Imports::default();
    let preview = imports
        .preview(text(config().as_bytes()).unwrap(), &policy)
        .unwrap();
    policy.enabled = true;
    policy.rules.push(LocalBypassRule {
        id: Uuid::new_v4(),
        name: "New".into(),
        enabled: true,
        cidrs: vec!["192.168.1.0/24".parse().unwrap()],
        ssid_ids: vec![],
    });
    settings
        .set_local_network_access(policy.clone(), None)
        .await
        .unwrap();
    let vault = TestVault::default();
    // The new rule counts, too.
    let mut save = async |routes| {
        imports
            .confirm(preview.id, routes, None, &mut settings, &vault)
            .await
    };
    assert!(matches!(save(None).await, Err(ConfirmError::Save(_))));
    save(Some(vec!["192.168.2.0/24".into()])).await.unwrap();
    let saved = SettingsPersister::load(&dir.0).await;
    assert_eq!(saved.local_network_access.rules, policy.rules);
    assert!(saved.local_network_access.enabled);
    assert_eq!(saved.local_network_access.home_tunnels.len(), 1);
}

#[tokio::test]
async fn another_tunnel_is_only_replaced_once_the_user_knows_of_it() {
    use mullvad_types::settings::local_network_access::PolicyError as LocalPolicyError;

    let dir = TestSettingsDir::new();
    let mut settings = SettingsPersister::load(&dir.0).await;
    let empty = settings.local_network_access.clone();
    let vault = TestVault::default();
    let mut imports = Imports::default();
    let mut other = Imports::default();
    let preview = imports
        .preview(text(config().as_bytes()).unwrap(), &empty)
        .unwrap();
    for host in ["198.51.100.1:1", "198.51.100.2:2"] {
        let config = config().replace("[2001:db8::1]:51820", host);
        let current = settings.local_network_access.clone();
        let newer = other
            .preview(text(config.as_bytes()).unwrap(), &current)
            .unwrap();
        other
            .confirm(newer.id, None, None, &mut settings, &vault)
            .await
            .unwrap();
        let before = std::fs::read(dir.0.join("settings.json")).unwrap();
        let count = vault.1.load(Ordering::Relaxed);
        // Refused for each change.
        assert!(matches!(
            imports.confirm(preview.id, None, None, &mut settings, &vault).await,
            Err(ConfirmError::Save(super::super::Error::UpdateFailed(error)))
                if error.downcast_ref::<LocalPolicyError>() == Some(&LocalPolicyError::Conflict)
        ));
        assert_eq!(std::fs::read(dir.0.join("settings.json")).unwrap(), before);
        assert_eq!(vault.1.load(Ordering::Relaxed), count);
    }
    imports
        .confirm(preview.id, None, None, &mut settings, &vault)
        .await
        .unwrap();
    let saved = &settings.local_network_access.home_tunnels[0];
    assert_eq!(saved.endpoint_port, 51820);
    assert!(settings.read_home_credentials(&vault, saved.id).is_ok());
}

#[tokio::test(start_paused = true)]
async fn an_import_is_forgotten_after_ten_minutes() {
    let mut imports = Imports::default();
    let long = Duration::from_secs(24 * 60 * 60);
    assert!(
        tokio::time::timeout(long, imports.is_too_old())
            .await
            .is_err()
    );
    let start = Instant::now();
    imports
        .preview(
            text(config().as_bytes()).unwrap(),
            &LocalNetworkAccess::default(),
        )
        .unwrap();
    imports.is_too_old().await;
    assert_eq!(start.elapsed(), Duration::from_secs(600));
    // Also if a confirmation comes first.
    let dir = TestSettingsDir::new();
    let mut settings = SettingsPersister::load(&dir.0).await;
    let vault = TestVault::default();
    let id = imports.0.as_ref().unwrap().id;
    let result = imports.confirm(id, None, None, &mut settings, &vault).await;
    assert!(matches!(
        result,
        Err(ConfirmError::Import(ImportError::NoDraft))
    ));
    assert_eq!(vault.1.load(Ordering::Relaxed), 0);
    assert!(imports.0.is_none());
    assert!(
        tokio::time::timeout(long, imports.is_too_old())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn cancel_and_invalid_routes_do_not_write_confirm_does_and_keeps_allowed_ips() {
    let dir = TestSettingsDir::new();
    let mut settings = SettingsPersister::load(&dir.0).await;
    let vault = TestVault::default();
    let path = dir.0.join("settings.json");
    let before = std::fs::read(&path).ok();
    let mut imports = Imports::default();
    let policy = settings.local_network_access.clone();
    let preview = imports
        .preview(text(config().as_bytes()).unwrap(), &policy)
        .unwrap();
    imports.cancel(preview.id);
    assert!(matches!(
        imports
            .confirm(preview.id, None, None, &mut settings, &vault)
            .await,
        Err(ConfirmError::Import(ImportError::NoDraft))
    ));
    let next = imports
        .preview(text(config().as_bytes()).unwrap(), &policy)
        .unwrap();
    imports.cancel(preview.id); // a delayed cancel must not cancel the current draft
    for default in ["::/0", "0.0.0.0/0"] {
        assert!(matches!(
            imports
                .confirm(
                    next.id,
                    Some(vec![default.into()]),
                    None,
                    &mut settings,
                    &vault
                )
                .await,
            Err(ConfirmError::Import(ImportError::Input(
                import::ImportError::Route
            )))
        ));
    }
    assert_eq!(settings.local_network_access, policy);
    assert_eq!(std::fs::read(&path).ok(), before);
    assert!(vault.0.lock().unwrap().is_none());
    assert_eq!(vault.1.load(Ordering::Relaxed), 0);
    imports
        .confirm(
            next.id,
            Some(vec!["192.168.1.4/28".into()]),
            None,
            &mut settings,
            &vault,
        )
        .await
        .unwrap();
    let reloaded = SettingsPersister::load(&dir.0).await;
    let saved = &reloaded.local_network_access.home_tunnels[0];
    assert_eq!(saved.peer_allowed_ips, next.profile.peer_allowed_ips);
    assert_eq!(saved.routed_prefixes, ["192.168.1.0/28".parse().unwrap()]);
    assert_eq!(saved.dns_servers, next.profile.dns_servers);
    assert_eq!(reloaded.local_network_access.split_dns, policy.split_dns);
    assert!(!saved.enabled);
    assert_eq!(
        reloaded
            .read_home_credentials(&vault, saved.id)
            .unwrap()
            .as_bytes()[1..33],
        [1; 32]
    );
    assert!(matches!(
        imports
            .confirm(next.id, None, None, &mut settings, &vault)
            .await,
        Err(ConfirmError::Import(ImportError::NoDraft))
    ));
}

/// Amnezia's own client templates, `client/server_scripts/{awg_legacy,awg}/template.conf`.
#[cfg(target_os = "linux")]
mod amnezia_templates {
    use super::*;
    use crate::settings::home_tunnel::{into_runtime, runtime_parts};
    use mullvad_types::settings::local_network_access::home_tunnel::HomeAmnezia;
    use talpid_types::net::amnezia::{
        AmneziaConfig, HeaderProtectionKey, Headers, Junk, Padding, SignaturePacket, Timers,
    };

    const LEGACY: &str = include_str!("amnezia_legacy_template.conf");
    const CURRENT: &str = include_str!("amnezia_template.conf");
    const I1: &str = "<r 2><b 0x858000010001000000000669636c6f756403636f6d0000010001c00c000100010000105a00044d583737>";
    const HEADER_KEY: &str = "BAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQ=";
    const CONNECTION: [(&str, &str); 6] = [
        ("WIREGUARD_CLIENT_IP", "10.8.1.2"),
        (
            "WIREGUARD_CLIENT_PRIVATE_KEY",
            "AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE=",
        ),
        (
            "WIREGUARD_SERVER_PUBLIC_KEY",
            "AgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgI=",
        ),
        (
            "WIREGUARD_PSK",
            "AwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwM=",
        ),
        ("SERVER_IP_ADDRESS", "192.0.2.10"),
        ("AWG_SERVER_PORT", "55424"),
    ];

    /// Fill in a template. Variables without a value become empty, except the DNS ones, which
    /// stay as they are in connections that Amnezia shares.
    fn filled(template: &str, values: &[(&str, &str)]) -> String {
        let mut parts = template.split('$');
        let mut text = parts.next().unwrap().to_owned();
        for part in parts {
            let end = part
                .find(|c: char| !c.is_ascii_uppercase() && !c.is_ascii_digit() && c != '_')
                .unwrap_or(part.len());
            let (name, rest) = part.split_at(end);
            if ["PRIMARY_DNS", "SECONDARY_DNS"].contains(&name) {
                text += &format!("${name}");
            } else {
                let mut all = CONNECTION.iter().chain(values);
                text += all
                    .find(|(key, _)| *key == name)
                    .map_or("", |(_, value)| value);
            }
            text += rest;
        }
        text
    }

    fn signature(text: &str) -> Option<SignaturePacket> {
        SignaturePacket::parse(text).unwrap()
    }

    fn versions() -> [(&'static str, String, AmneziaConfig, bool); 4] {
        let obfuscation = [
            ("JUNK_PACKET_COUNT", "4"),
            ("JUNK_PACKET_MIN_SIZE", "10"),
            ("JUNK_PACKET_MAX_SIZE", "50"),
            ("INIT_PACKET_JUNK_SIZE", "86"),
            ("RESPONSE_PACKET_JUNK_SIZE", "118"),
        ];
        let fixed_headers = [
            ("INIT_PACKET_MAGIC_HEADER", "1148596731"),
            ("RESPONSE_PACKET_MAGIC_HEADER", "4001234567"),
            ("UNDERLOAD_PACKET_MAGIC_HEADER", "91234567"),
            ("TRANSPORT_PACKET_MAGIC_HEADER", "2987654321"),
        ];
        let first = AmneziaConfig {
            junk: Junk {
                count: 4,
                min: 10,
                max: 50,
            },
            padding: Padding {
                init: 86,
                response: 118,
                ..Default::default()
            },
            headers: Headers {
                init: 1_148_596_731..=1_148_596_731,
                response: 4_001_234_567..=4_001_234_567,
                cookie: 91_234_567..=91_234_567,
                transport: 2_987_654_321..=2_987_654_321,
            },
            ..Default::default()
        };
        let mut with_signatures = first.clone();
        with_signatures.signatures[0] = signature(I1);
        with_signatures.signatures[1] = signature("<t><rc 8><rd 4>");
        let second = AmneziaConfig {
            padding: Padding {
                init: 86,
                response: 118,
                cookie: 32,
                transport: 16,
            },
            headers: Headers {
                init: 100_000..=199_999,
                response: 200_000..=299_999,
                cookie: 300_000..=399_999,
                transport: 400_000..=499_999,
            },
            signatures: [signature(I1), None, None, None, None],
            ..first.clone()
        };
        let third = AmneziaConfig {
            junk: Junk {
                count: 5,
                min: 10,
                max: 50,
            },
            padding: Padding {
                init: 12,
                response: 12,
                cookie: 12,
                transport: 12,
            },
            headers: Headers::default(),
            signatures: [signature(I1), None, None, None, None],
            random_trailers: true,
            timers: Timers {
                rekey_after: Some(100..=120),
                rekey_timeout: Some(3..=7),
                reject_after: Some(150..=180),
                keepalive_timeout: Some(5..=15),
                handshake_attempts: Some(15..=20),
            },
        };
        let version_1_0 = [&obfuscation[..], &fixed_headers].concat();
        let version_1_5 = [
            &version_1_0[..],
            &[
                ("SPECIAL_JUNK_1", I1),
                ("SPECIAL_JUNK_2", "<t><rc 8><rd 4>"),
            ],
        ]
        .concat();
        let version_2_0 = [
            &obfuscation[..],
            &[
                ("COOKIE_REPLY_PACKET_JUNK_SIZE", "32"),
                ("TRANSPORT_PACKET_JUNK_SIZE", "16"),
                ("INIT_PACKET_MAGIC_HEADER", "100000-199999"),
                ("RESPONSE_PACKET_MAGIC_HEADER", "200000-299999"),
                ("UNDERLOAD_PACKET_MAGIC_HEADER", "300000-399999"),
                ("TRANSPORT_PACKET_MAGIC_HEADER", "400000-499999"),
                ("SPECIAL_JUNK_1", I1),
                ("PERSISTENT_KEEPALIVE", "25"),
            ],
        ]
        .concat();
        // The defaults of Amnezia's installer.
        let version_3_1 = [
            ("JUNK_PACKET_COUNT", "5"),
            ("JUNK_PACKET_MIN_SIZE", "10"),
            ("JUNK_PACKET_MAX_SIZE", "50"),
            ("INIT_PACKET_JUNK_SIZE", "12"),
            ("RESPONSE_PACKET_JUNK_SIZE", "12"),
            ("COOKIE_REPLY_PACKET_JUNK_SIZE", "12"),
            ("TRANSPORT_PACKET_JUNK_SIZE", "12"),
            ("INIT_PACKET_MAGIC_HEADER", "1"),
            ("RESPONSE_PACKET_MAGIC_HEADER", "2"),
            ("UNDERLOAD_PACKET_MAGIC_HEADER", "3"),
            ("TRANSPORT_PACKET_MAGIC_HEADER", "4"),
            ("SPECIAL_JUNK_1", I1),
            ("HEADER_PROTECTION_KEY", HEADER_KEY),
            ("CONTENT_PADDING_ADDITION", "10-100"),
            ("REKEY_AFTER_TIME", "100-120"),
            ("REKEY_TIMEOUT", "3-7"),
            ("REJECT_AFTER_TIME", "150-180"),
            ("KEEPALIVE_TIMEOUT", "5-15"),
            ("MAX_HANDSHAKE_ATTEMPTS", "15-20"),
            ("RANDOM_TRAILERS", "on"),
            ("DISABLE_COOKIES", "on"),
            ("PERSISTENT_KEEPALIVE", "25-35"),
        ];
        [
            ("1.0", filled(LEGACY, &version_1_0), first, false),
            ("1.5", filled(LEGACY, &version_1_5), with_signatures, false),
            ("2.0", filled(CURRENT, &version_2_0), second, false),
            ("3.1", filled(CURRENT, &version_3_1), third, true),
        ]
    }

    #[tokio::test]
    async fn every_version_reaches_the_engine_exactly_after_a_save_and_reload() {
        for (version, wire, expected, header_protection) in versions() {
            let (tunnel, credentials) = imported_and_reloaded(&wire).await;
            let parts =
                runtime_parts(&credentials, &tunnel.addresses, tunnel.amnezia.as_ref()).unwrap();
            let (config, header_key) = parts.amnezia.unwrap();
            assert!(config == expected, "{version}: {}", config.to_text());
            assert_eq!(
                header_key.as_ref().map(HeaderProtectionKey::as_bytes),
                header_protection.then_some(&[4; 32]),
                "{version}"
            );
            assert_eq!(parts.private_key.to_bytes(), [1; 32]);
            assert_eq!(parts.psk.unwrap().as_bytes(), &[3; 32]);
            assert_eq!(parts.assigned.ipv4, Some("10.8.1.2".parse().unwrap()));
            assert_eq!(tunnel.peer_public_key, [2; 32]);
            assert_eq!(tunnel.endpoint_host, "192.0.2.10");
            assert_eq!(tunnel.endpoint_port, 55424);
            assert_eq!(tunnel.persistent_keepalive, Some(25), "{version}");
            assert!(tunnel.dns_servers.is_empty());
            // Default routes are still chosen in the review, never imported.
            assert_eq!(tunnel.peer_allowed_ips.len(), 2);
            assert!(tunnel.routed_prefixes.is_empty());
        }
    }

    /// Without its disguise, a tunnel must not start.
    #[tokio::test]
    async fn an_imported_tunnel_has_its_disguise_or_none_starts() {
        for (version, wire, _, header_protection) in versions() {
            let (tunnel, credentials) = imported_and_reloaded(&wire).await;
            let keys = || Credentials::decode(credentials.as_bytes()).unwrap();
            let config = into_runtime(keys(), tunnel.clone()).ok().unwrap();
            assert!(config.amnezia.is_some(), "{version}");

            let with = |amnezia| HomeTunnel {
                amnezia,
                ..tunnel.clone()
            };
            let settings = tunnel.amnezia.clone().unwrap();
            let lost = with(None);
            let damaged = with(Some(HomeAmnezia {
                parameters: "Later = 1\n".into(),
                ..settings.clone()
            }));
            let other_key = with(Some(HomeAmnezia {
                header_protection: !header_protection,
                ..settings
            }));
            for broken in [lost, damaged, other_key] {
                assert!(into_runtime(keys(), broken).is_err(), "{version}");
            }
            let plain_keys = Credentials::new(&[1; 32], None);
            assert!(into_runtime(plain_keys, tunnel).is_err(), "{version}");
        }
    }

    #[tokio::test]
    async fn neither_the_settings_file_nor_debug_text_has_the_header_key() {
        let [.., (_, wire, _, _)] = versions();
        let dir = TestSettingsDir::new();
        let mut settings = SettingsPersister::load(&dir.0).await;
        let policy = settings.local_network_access.clone();
        let mut imports = Imports::default();
        let preview = imports
            .preview(text(wire.as_bytes()).unwrap(), &policy)
            .unwrap();
        assert!(preview.ignored.is_empty(), "every setting is supported");
        imports
            .confirm(preview.id, None, None, &mut settings, &TestVault::default())
            .await
            .unwrap();
        let disk = std::fs::read_to_string(dir.0.join("settings.json")).unwrap();
        assert!(disk.contains("RekeyAfterTime = 100-120"));
        let shown = format!("{:?}", settings.settings);
        let compact = disk.split_whitespace().collect::<Vec<_>>().join(" ");
        for secret in [HEADER_KEY, "HeaderProtectionKey", "4, 4, 4, 4"] {
            assert!(!compact.contains(secret) && !shown.contains(secret));
        }
        assert!(!shown.contains("RekeyAfterTime") && !shown.contains("100-120"));
    }
}

/// Import the configuration of `test/scripts/amneziawg_peer.sh` and write what a client gets back
/// after saving it. The engine's reference test connects with exactly these values.
#[cfg(target_os = "linux")]
#[tokio::test]
#[ignore = "requires a configuration from test/scripts/amneziawg_peer.sh"]
async fn import_amneziawg_reference_config() {
    use crate::settings::home_tunnel::runtime_parts;
    use talpid_types::net::wireguard::PrivateKey;

    let base64 = |key: &[u8; 32]| PrivateKey::from(*key).to_base64();
    let path = |name| std::env::var_os(name).expect("run this test through amneziawg_peer.sh");
    let wire = std::fs::read_to_string(path("KRTEK_AWG_CONFIG")).unwrap();
    let (tunnel, credentials) = imported_and_reloaded(&wire).await;
    let parts = runtime_parts(&credentials, &tunnel.addresses, tunnel.amnezia.as_ref()).unwrap();
    let (config, header_key) = parts.amnezia.unwrap();
    let mut lines = vec![
        format!("endpoint={}:{}", tunnel.endpoint_host, tunnel.endpoint_port),
        format!("private_key={}", parts.private_key.to_base64()),
        format!("public_key={}", base64(&tunnel.peer_public_key)),
        format!("preshared_key={}", base64(parts.psk.unwrap().as_bytes())),
        format!("ipv4={}", parts.assigned.ipv4.unwrap()),
        format!("ipv6={}", parts.assigned.ipv6.unwrap()),
    ];
    if let Some(header_key) = header_key {
        lines.push(format!("header_key={}", base64(header_key.as_bytes())));
    }
    if let Some(seconds) = tunnel.persistent_keepalive {
        lines.push(format!("keepalive={seconds}"));
    }
    assert_eq!(tunnel.mtu, None);
    lines.push(format!("parameters\n{}", config.to_text()));
    std::fs::write(path("KRTEK_AWG_IMPORTED"), lines.join("\n")).unwrap();
}

/// Import a configuration, save it, and read it back from the disk and the key store.
#[cfg(target_os = "linux")]
async fn imported_and_reloaded(wire: &str) -> (HomeTunnel, Credentials) {
    let dir = TestSettingsDir::new();
    let mut settings = SettingsPersister::load(&dir.0).await;
    let vault = TestVault::default();
    let mut imports = Imports::default();
    let policy = settings.local_network_access.clone();
    let preview = imports
        .preview(text(wire.as_bytes()).unwrap(), &policy)
        .unwrap();
    imports
        .confirm(preview.id, None, None, &mut settings, &vault)
        .await
        .unwrap();
    let reloaded = SettingsPersister::load(&dir.0).await;
    let tunnel = reloaded.local_network_access.home_tunnels[0].clone();
    let credentials = reloaded.read_home_credentials(&vault, tunnel.id).unwrap();
    (tunnel, credentials)
}
