use super::*;
use crate::settings::home_tunnel::{CredentialRef, Unavailable};
use std::{
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

fn source() -> (String, String, String) {
    let private = STANDARD.encode([1; 32]);
    let public = STANDARD.encode([2; 32]);
    let psk = STANDARD.encode([3; 32]);
    (private, public, psk)
}

const ADDRESSES: &str = "10.0.0.2/24, fd00::2/64";
const ALLOWED: &str = "0.0.0.0/0, ::/0, 192.168.1.88/24, fd01::2/64";
const ENDPOINT: &str = "[2001:db8::1]:51820";
const DNS: &str = "10.0.0.1, HOME.Example., fd00::1";
const HOOK: &str = "inert hook canary, must not appear in the preview";

fn config() -> String {
    let (private, public, psk) = source();
    format!(
        "[Interface]\nPrivateKey = {private}\nAddress = {ADDRESSES}\nDNS = {DNS}\nMTU = 1420\nPostUp = {HOOK}\n\
             [Peer]\nPublicKey = {public}\nPresharedKey = {psk}\nAllowedIPs = {ALLOWED}\nEndpoint = {ENDPOINT}\nPersistentKeepalive = 25\n"
    )
}

#[test]
fn paste_file_and_manual_share_normalization_and_only_report_hook_names() {
    let (private, public, psk) = source();
    let wire = config();
    let pasted = text(wire.as_bytes()).unwrap();
    let file = text(format!("\u{feff}{}", wire.replace('\n', "\r\n")).as_bytes()).unwrap();
    let manual = manual(Manual {
        private_key: &private,
        public_key: &public,
        preshared_key: &psk,
        addresses: ADDRESSES,
        dns: DNS,
        mtu: "1420",
        allowed_ips: ALLOWED,
        endpoint: ENDPOINT,
        keepalive: "25",
    })
    .unwrap();
    assert_eq!(pasted.profile, file.profile);
    assert_eq!(pasted.profile, manual.profile);
    assert_eq!(pasted.credentials.as_bytes(), manual.credentials.as_bytes());
    assert_eq!(pasted.dns_search, manual.dns_search);
    assert_eq!(pasted.dns_search, ["home.example"]);
    assert_eq!(pasted.profile.dns_servers.len(), 2);
    assert_eq!(pasted.profile.addresses[0].ip().to_string(), "10.0.0.2");
    assert_eq!(pasted.profile.endpoint_host, "2001:db8::1");
    assert_eq!(pasted.profile.peer_allowed_ips.len(), 4);
    assert_eq!(
        pasted.profile.routed_prefixes,
        [
            "192.168.1.0/24".parse().unwrap(),
            "fd01::/64".parse().unwrap()
        ]
    );
    let preview = Imports::default()
        .preview(pasted, &LocalNetworkAccess::default())
        .unwrap();
    assert_eq!(preview.ignored[0].section.name(), "Interface");
    assert_eq!(preview.ignored[0].key, "PostUp");
    assert_eq!(preview.ignored[0].line, 6);
    assert_eq!(preview.dns_search, ["home.example"]);
    let projected =
        serde_json::to_string(&preview.profile).unwrap() + &format!("{:?}", preview.ignored);
    for canary in [private.as_str(), psk.as_str(), HOOK] {
        assert!(!projected.contains(canary));
    }
}

#[test]
fn malformed_input_errors_are_scoped_without_values() {
    assert_eq!(text(&[0xff]).err(), Some(ImportError::Encoding));
    assert_eq!(
        text(&vec![b' '; MAX_INPUT_BYTES + 1]).err(),
        Some(ImportError::TooLarge)
    );
    for input in [
        config() + "[Peer]\n",
        config() + "[Interface]\n",
        config() + "garbage\n",
    ] {
        assert!(matches!(
            text(input.as_bytes()),
            Err(ImportError::Structure(_))
        ));
    }
    let (private, _, _) = source();
    let invalid = config().replace(&private, "malformed-private-canary");
    let error = text(invalid.as_bytes()).err().unwrap();
    assert_eq!(
        error,
        ImportError::Field {
            field: "PrivateKey",
            line: 2
        }
    );
    assert!(!error.to_string().contains("malformed-private-canary"));
    assert!(matches!(
        text((config() + "PersistentKeepalive = 25").as_bytes()),
        Err(ImportError::Duplicate { .. })
    ));
    for input in ["2001:db8::1:51820", "bad host:51820", "home.example:0"] {
        assert!(matches!(
            text(config().replace(ENDPOINT, input).as_bytes()),
            Err(ImportError::Field {
                field: "Endpoint",
                ..
            })
        ));
    }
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
    fn stage(&self, r: CredentialRef, c: &Credentials) -> Result<(), Unavailable> {
        self.1.fetch_add(1, Ordering::Relaxed);
        *self.0.lock().unwrap() = Some((r, Credentials::decode(c.as_bytes())?));
        Ok(())
    }

    fn read(&self, r: CredentialRef) -> Result<Credentials, Unavailable> {
        let guard = self.0.lock().unwrap();
        let (reference, credentials) = guard.as_ref().ok_or(Unavailable)?;
        if *reference != r {
            return Err(Unavailable);
        }
        Credentials::decode(credentials.as_bytes())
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
async fn edited_routes_do_not_rebase_preview_expected_policy() {
    use mullvad_types::settings::local_network_access::PolicyError as LocalPolicyError;

    let dir = TestSettingsDir::new();
    let mut settings = SettingsPersister::load(&dir.0).await;
    let expected = settings.local_network_access.clone();
    let mut imports = Imports::default();
    let preview = imports
        .preview(text(config().as_bytes()).unwrap(), &expected)
        .unwrap();
    let mut current = expected.clone();
    current.enabled = !current.enabled;
    settings
        .set_local_network_access(current.clone(), Some(expected))
        .await
        .unwrap();
    let before = std::fs::read(dir.0.join("settings.json")).unwrap();
    let vault = TestVault::default();
    assert!(matches!(
        imports.confirm(
            preview.id,
            Some(vec!["192.168.1.0/28".into()]),
            Some(SplitDnsPolicy {
                suffixes: vec!["home.example".into()],
                home_resolver: Some("10.0.0.1".parse().unwrap()),
                ..Default::default()
            }),
            &mut settings,
            &vault,
        ).await,
        Err(ConfirmError::Save(super::super::Error::UpdateFailed(error)))
            if error.downcast_ref::<LocalPolicyError>() == Some(&LocalPolicyError::Conflict)
    ));
    assert_eq!(settings.local_network_access, current);
    assert_eq!(std::fs::read(dir.0.join("settings.json")).unwrap(), before);
    assert_eq!(vault.1.load(Ordering::Relaxed), 0);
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
            Err(ConfirmError::Import(ImportError::Route))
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
