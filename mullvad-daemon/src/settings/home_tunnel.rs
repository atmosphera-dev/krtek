//! Credential custody for the daemon's single settings owner.

use super::{Error, MadeChanges, SettingsPersister};
pub use mullvad_types::settings::local_network_access::home_tunnel::PolicyError;
use mullvad_types::settings::local_network_access::{
    LocalNetworkAccess, PolicyError as LocalPolicyError, home_tunnel::HomeTunnel,
};
use uuid::Uuid;
use zeroize::Zeroizing;

/// Versioned in-memory payload; never serializable or Debug.
/// Layout: presence byte, private key, preshared key (zeros when absent).
pub struct Credentials(Zeroizing<[u8; 65]>);

impl Credentials {
    pub fn new(private_key: &[u8; 32], preshared_key: Option<&[u8; 32]>) -> Self {
        let mut bytes = Zeroizing::new([0; 65]);
        bytes[1..33].copy_from_slice(private_key);
        if let Some(preshared_key) = preshared_key {
            bytes[0] = 1;
            bytes[33..].copy_from_slice(preshared_key);
        }
        Self(bytes)
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.0[..]
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, Unavailable> {
        let (presence, keys) = bytes.split_first().ok_or(Unavailable)?;
        let (private, rest) = keys.split_at_checked(32).ok_or(Unavailable)?;
        let private = private.try_into().map_err(|_| Unavailable)?;
        let psk: &[u8; 32] = rest.try_into().map_err(|_| Unavailable)?;
        match presence {
            0 if psk.iter().all(|byte| *byte == 0) => Ok(Self::new(private, None)),
            1 => Ok(Self::new(private, Some(psk))),
            _ => Err(Unavailable),
        }
    }

    #[cfg(target_os = "android")]
    pub(crate) fn into_runtime(
        self,
        profile: HomeTunnel,
    ) -> talpid_wireguard::home_tunnel::HomeRoamingConfig {
        use talpid_types::{net::wireguard::PresharedKey, relay_flow::RelaySources};
        let mut assigned = RelaySources {
            ipv4: None,
            ipv6: None,
        };
        for address in profile.addresses {
            match address.ip() {
                std::net::IpAddr::V4(ip) => assigned.ipv4 = Some(ip),
                std::net::IpAddr::V6(ip) => assigned.ipv6 = Some(ip),
            }
        }
        talpid_wireguard::home_tunnel::HomeRoamingConfig {
            endpoint_host: profile.endpoint_host,
            endpoint_port: profile.endpoint_port,
            private_key: <[u8; 32]>::try_from(&self.0[1..33])
                .expect("fixed key size")
                .into(),
            public_key: profile.peer_public_key.into(),
            psk: (self.0[0] == 1).then(|| {
                let mut key = Box::new([0; 32]);
                key.copy_from_slice(&self.0[33..]);
                PresharedKey::from(key)
            }),
            allowed_ips: profile.peer_allowed_ips,
            keepalive: profile.persistent_keepalive,
            mtu: profile
                .mtu
                .unwrap_or(talpid_tunnel::tun_provider::transport::LOCAL_ONLY_MTU),
            assigned,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
#[error("Home tunnel credentials unavailable")]
pub struct Unavailable;

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
pub struct CredentialRef {
    pub profile: Uuid,
    pub secret: Uuid,
}

impl From<&HomeTunnel> for CredentialRef {
    fn from(profile: &HomeTunnel) -> Self {
        Self {
            profile: profile.id,
            secret: profile.secret_ref,
        }
    }
}

pub trait Vault: Send + Sync {
    fn stage(&self, reference: CredentialRef, credentials: &Credentials)
    -> Result<(), Unavailable>;
    fn read(&self, reference: CredentialRef) -> Result<Credentials, Unavailable>;
    fn discard(&self, reference: CredentialRef);
}

/// A current CAS holder can edit the switch and routes, not replace an import.
pub(super) fn allows_policy_update(
    current: &[HomeTunnel],
    next: &[HomeTunnel],
    compared: bool,
) -> bool {
    if current == next {
        return true;
    }
    match (current, next) {
        ([current], [next]) if compared => {
            let mut editable = current.clone();
            editable.enabled = next.enabled;
            editable.routed_prefixes.clone_from(&next.routed_prefixes);
            editable == *next
        }
        _ => false,
    }
}

impl SettingsPersister {
    /// Commit metadata only after an immutable, authenticated secret has been
    /// staged. Keep the old reference through disk persistence and publication.
    pub async fn save_home_tunnel(
        &mut self,
        vault: &dyn Vault,
        mut profile: HomeTunnel,
        credentials: Credentials,
        expected: &LocalNetworkAccess,
    ) -> Result<MadeChanges, Error> {
        let current = &self.settings.local_network_access;
        if expected != current {
            return Err(Error::UpdateFailed(Box::new(LocalPolicyError::Conflict)));
        }
        let previous = current.home_tunnels.first().map(CredentialRef::from);
        profile.id = previous.map_or_else(Uuid::new_v4, |reference| reference.profile);
        profile.secret_ref = Uuid::new_v4();
        let reference = CredentialRef::from(&profile);
        let mut next = current.clone();
        next.home_tunnels = vec![profile];
        next.validate()
            .map_err(|err| Error::UpdateFailed(Box::new(err)))?;
        vault
            .stage(reference, &credentials)
            .map_err(|err| Error::UpdateFailed(Box::new(err)))?;
        let result = self
            .update(|settings| settings.local_network_access = next)
            .await;
        // A settings rename is atomic but its parent directory is not synced
        // by the shared persister. An older pair must survive power loss.
        if result.is_err() {
            vault.discard(reference);
        }
        result
    }

    pub fn read_home_credentials(
        &self,
        vault: &dyn Vault,
        id: Uuid,
    ) -> Result<Credentials, Unavailable> {
        let policy = &self.settings.local_network_access;
        if policy.home_tunnels.len() != 1 || policy.validate().is_err() {
            return Err(Unavailable);
        }
        let profile = &policy.home_tunnels[0];
        if profile.id != id {
            return Err(Unavailable);
        }
        vault.read(profile.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mullvad_types::settings::local_network_access::LocalBypassRule;
    use std::{collections::HashMap, sync::Mutex};

    #[derive(Default)]
    struct FakeVault(Mutex<HashMap<CredentialRef, Option<Credentials>>>);

    impl Vault for FakeVault {
        fn stage(
            &self,
            reference: CredentialRef,
            credentials: &Credentials,
        ) -> Result<(), Unavailable> {
            self.0.lock().unwrap().insert(
                reference,
                Some(Credentials::decode(credentials.as_bytes())?),
            );
            Ok(())
        }

        fn read(&self, reference: CredentialRef) -> Result<Credentials, Unavailable> {
            let entries = self.0.lock().unwrap();
            Credentials::decode(
                entries
                    .get(&reference)
                    .and_then(Option::as_ref)
                    .ok_or(Unavailable)?
                    .as_bytes(),
            )
        }

        fn discard(&self, reference: CredentialRef) {
            self.0.lock().unwrap().remove(&reference);
        }
    }

    fn profile() -> HomeTunnel {
        HomeTunnel {
            id: Uuid::nil(),
            enabled: false,
            routed_prefixes: vec!["192.168.100.0/24".parse().unwrap()],
            peer_allowed_ips: vec!["0.0.0.0/0".parse().unwrap()],
            addresses: vec!["10.0.0.2/24".parse().unwrap()],
            endpoint_host: "home.example".into(),
            endpoint_port: 51820,
            peer_public_key: [10; 32],
            persistent_keepalive: None,
            mtu: None,
            dns_servers: vec![],
            secret_ref: Uuid::nil(),
        }
    }

    fn local_rule() -> LocalBypassRule {
        LocalBypassRule {
            id: Uuid::new_v4(),
            name: "Local".into(),
            enabled: false,
            cidrs: vec!["192.168.100.0/24".parse().unwrap()],
            ssid_ids: vec![],
        }
    }

    struct TestSettingsDir(std::path::PathBuf);

    impl TestSettingsDir {
        fn new() -> Self {
            let root = std::env::var_os("TMPDIR")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| std::env::current_dir().unwrap());
            let path = root.join(format!("home-tunnel-{}", Uuid::new_v4()));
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
    async fn home_tunnel_old_pair_survives_failed_write_and_cas_is_exact() {
        let work = TestSettingsDir::new();
        let mut persister = SettingsPersister::load(&work.0).await;
        let vault = FakeVault::default();
        let empty = persister.local_network_access.clone();
        let key = *b"RUN12_HOME_CREDENTIAL_CANARY_012";
        let credentials = || Credentials::new(&key, None);
        assert!(
            persister
                .save_home_tunnel(&vault, profile(), credentials(), &empty)
                .await
                .unwrap()
        );
        let first = persister.local_network_access.clone();
        let reference = CredentialRef::from(&first.home_tunnels[0]);
        assert_eq!(
            persister
                .read_home_credentials(&vault, reference.profile)
                .unwrap()
                .as_bytes(),
            credentials().as_bytes()
        );
        let path = persister.path.clone();
        let disk = tokio::fs::read_to_string(&path).await.unwrap();
        assert!(!disk.contains("RUN12_HOME_CREDENTIAL_CANARY"));
        assert!(!disk.contains("private_key") && !disk.contains("preshared_key"));
        assert!(!format!("{first:?}").contains("CANARY"));
        assert_eq!(
            SettingsPersister::load(&work.0).await.local_network_access,
            first
        );
        assert!(
            persister
                .save_home_tunnel(&vault, profile(), credentials(), &empty)
                .await
                .is_err()
        );
        persister.path = work.0.join("does-not-exist/settings.json");
        assert!(
            persister
                .save_home_tunnel(&vault, profile(), credentials(), &first)
                .await
                .is_err()
        );
        assert_eq!(persister.local_network_access, first);
        assert_eq!(vault.0.lock().unwrap().len(), 1);
        assert_eq!(tokio::fs::read_to_string(&path).await.unwrap(), disk);
        persister.path = path;
        assert!(
            persister
                .save_home_tunnel(&vault, profile(), credentials(), &first)
                .await
                .unwrap()
        );
        let second = CredentialRef::from(&persister.local_network_access.home_tunnels[0]);
        assert_eq!(reference.profile, second.profile);
        assert_ne!(reference.secret, second.secret);
        vault.0.lock().unwrap().insert(second, None);
        assert!(
            persister
                .read_home_credentials(&vault, second.profile)
                .is_err()
        );
        vault.discard(second);
        assert!(
            persister
                .read_home_credentials(&vault, second.profile)
                .is_err()
        );
    }

    #[tokio::test]
    async fn home_tunnel_controls_keep_the_installed_credential_pair() {
        let work = TestSettingsDir::new();
        let mut persister = SettingsPersister::load(&work.0).await;
        let vault = FakeVault::default();
        let credentials = || Credentials::new(&[42; 32], Some(&[43; 32]));
        let empty = persister.local_network_access.clone();
        persister
            .save_home_tunnel(&vault, profile(), credentials(), &empty)
            .await
            .unwrap();
        let current = persister.local_network_access.clone();
        let reference = CredentialRef::from(&current.home_tunnels[0]);
        let mut updated = current.clone();
        updated.home_tunnels[0].enabled = true;
        updated.home_tunnels[0].routed_prefixes = vec!["192.168.101.0/24".parse().unwrap()];
        assert!(
            persister
                .set_local_network_access(updated.clone(), None)
                .await
                .is_err()
        );
        assert!(
            persister
                .set_local_network_access(updated.clone(), Some(empty))
                .await
                .is_err()
        );
        let mut replaced = updated.clone();
        replaced.home_tunnels[0].secret_ref = Uuid::new_v4();
        assert!(
            persister
                .set_local_network_access(replaced, Some(current.clone()))
                .await
                .is_err()
        );
        assert_eq!(persister.local_network_access, current);
        assert!(
            persister
                .set_local_network_access(updated.clone(), Some(current))
                .await
                .unwrap()
        );
        assert_eq!(
            SettingsPersister::load(&work.0).await.local_network_access,
            updated,
        );
        assert_eq!(vault.0.lock().unwrap().len(), 1);
        assert_eq!(
            persister
                .read_home_credentials(&vault, reference.profile)
                .unwrap()
                .as_bytes(),
            credentials().as_bytes(),
        );
    }

    #[tokio::test]
    async fn home_tunnel_equal_prefix_refused_in_both_save_orders() {
        let work = TestSettingsDir::new();
        let mut persister = SettingsPersister::load(&work.0).await;
        let vault = FakeVault::default();
        let empty = persister.local_network_access.clone();
        let mut local = empty.clone();
        local.rules.push(local_rule());
        assert!(
            persister
                .set_local_network_access(local.clone(), Some(empty.clone()))
                .await
                .unwrap()
        );
        let creds = || Credentials::new(&[42; 32], None);
        let attempt = persister
            .save_home_tunnel(&vault, profile(), creds(), &local)
            .await;
        assert!(
            matches!(attempt, Err(Error::UpdateFailed(error)) if error.downcast_ref::<LocalPolicyError>() == Some(&PolicyError::LocalCollision.into()))
        );
        assert!(vault.0.lock().unwrap().is_empty());
        assert!(
            persister
                .set_local_network_access(empty.clone(), Some(local))
                .await
                .unwrap()
        );
        assert!(
            persister
                .save_home_tunnel(&vault, profile(), creds(), &empty)
                .await
                .unwrap()
        );
        let current = persister.local_network_access.clone();
        let mut collision = current.clone();
        collision.rules.push(local_rule());
        let attempt = persister
            .set_local_network_access(collision, Some(current.clone()))
            .await;
        assert!(
            matches!(attempt, Err(Error::UpdateFailed(error)) if error.downcast_ref::<LocalPolicyError>() == Some(&PolicyError::LocalCollision.into()))
        );
        assert_eq!(persister.local_network_access, current);
    }
}
