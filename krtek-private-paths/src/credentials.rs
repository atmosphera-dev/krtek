use mullvad_types::settings::local_network_access::home_tunnel::{HomeAmnezia, HomeTunnel};
use talpid_types::net::amnezia::{AmneziaConfig, HeaderProtectionKey};
use uuid::Uuid;
use zeroize::Zeroizing;

const PRESHARED_KEY: u8 = 1;
const HEADER_KEY: u8 = 1 << 1;
const PLAIN_SIZE: usize = 1 + 2 * 32;
const AMNEZIA_SIZE: usize = 1 + 3 * 32;

/// Versioned in-memory payload; never serializable or Debug.
///
/// Layout: flags, private key, preshared key, and for AmneziaWG the header protection key.
/// Keys that the flags do not name are zeros. Every AmneziaWG tunnel uses the longer form, even
/// without a header key: older versions refuse it instead of connecting with plain WireGuard.
pub struct Credentials(Zeroizing<Vec<u8>>);

impl Credentials {
    /// Keys of a plain WireGuard tunnel.
    pub fn new(private_key: &[u8; 32], preshared_key: Option<&[u8; 32]>) -> Self {
        Self::with_size(PLAIN_SIZE, private_key, preshared_key)
    }

    /// Keys of an AmneziaWG tunnel.
    pub fn for_amnezia(
        private_key: &[u8; 32],
        preshared_key: Option<&[u8; 32]>,
        header_key: Option<&HeaderProtectionKey>,
    ) -> Self {
        let mut credentials = Self::with_size(AMNEZIA_SIZE, private_key, preshared_key);
        if let Some(header_key) = header_key {
            credentials.0[0] |= HEADER_KEY;
            credentials.0[65..].copy_from_slice(header_key.as_bytes());
        }
        credentials
    }

    fn with_size(size: usize, private_key: &[u8; 32], preshared_key: Option<&[u8; 32]>) -> Self {
        let mut bytes = Zeroizing::new(vec![0; size]);
        bytes[1..33].copy_from_slice(private_key);
        if let Some(preshared_key) = preshared_key {
            bytes[0] = PRESHARED_KEY;
            bytes[33..65].copy_from_slice(preshared_key);
        }
        Self(bytes)
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    pub fn private_key(&self) -> &[u8; 32] {
        self.key(1)
    }

    pub fn preshared_key(&self) -> Option<&[u8; 32]> {
        (self.0[0] & PRESHARED_KEY != 0).then(|| self.key(33))
    }

    fn header_key(&self) -> Option<HeaderProtectionKey> {
        (self.0[0] & HEADER_KEY != 0)
            .then(|| HeaderProtectionKey::new(*self.key(65)))
            .flatten()
    }

    fn key(&self, start: usize) -> &[u8; 32] {
        self.0[start..start + 32]
            .try_into()
            .expect("fixed key size")
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, Unavailable> {
        let allowed = match bytes.len() {
            PLAIN_SIZE => PRESHARED_KEY,
            AMNEZIA_SIZE => PRESHARED_KEY | HEADER_KEY,
            _ => return Err(Unavailable),
        };
        let flags = bytes[0];
        if flags & !allowed != 0 {
            return Err(Unavailable);
        }
        let credentials = Self(Zeroizing::new(bytes.to_vec()));
        let zeros = |start| credentials.key(start).iter().all(|byte| *byte == 0);
        if flags & PRESHARED_KEY == 0 && !zeros(33) {
            return Err(Unavailable);
        }
        // A header key of zeros means no key, so it must not be marked as present.
        if bytes.len() == AMNEZIA_SIZE && (flags & HEADER_KEY == 0) != zeros(65) {
            return Err(Unavailable);
        }
        Ok(credentials)
    }

    /// The AmneziaWG settings and header key these credentials belong to, or `None` for plain
    /// WireGuard. Anything unreadable or not matching is an error: a tunnel must never fall back
    /// to plain WireGuard.
    pub fn amnezia(
        &self,
        settings: Option<&HomeAmnezia>,
    ) -> Result<Option<(AmneziaConfig, Option<HeaderProtectionKey>)>, Unavailable> {
        if settings.is_some() != (self.0.len() == AMNEZIA_SIZE) {
            return Err(Unavailable);
        }
        let Some(settings) = settings else {
            return Ok(None);
        };
        let header_key = self.header_key();
        if header_key.is_some() != settings.header_protection {
            return Err(Unavailable);
        }
        let config = settings.config().map_err(|_| Unavailable)?;
        Ok(Some((config, header_key)))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
#[error("Home tunnel credentials unavailable")]
pub struct Unavailable;

/// Why keys were not stored.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum StoreError {
    #[error("There is no room for the keys")]
    Full,
    #[error("The keys can't be stored")]
    Unknown,
    #[error("The keys can't be written")]
    NotWritable,
}

/// Why stored keys can't be used.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum KeyError {
    #[error("The keys are gone")]
    Missing,
    /// They are there, and they are not the keys of this tunnel, or not complete.
    #[error("The keys are damaged")]
    Damaged,
    /// They may be there. Another try can help.
    #[error("The keys can't be read now")]
    Unreadable,
}

/// What was read is of no use.
impl From<Unavailable> for KeyError {
    fn from(_: Unavailable) -> Self {
        Self::Damaged
    }
}

impl From<KeyError> for Unavailable {
    fn from(_: KeyError) -> Self {
        Self
    }
}

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
pub struct CredentialRef {
    pub profile: Uuid,
    pub secret: Uuid,
}

impl CredentialRef {
    /// How Android's key store names it.
    pub fn label(&self) -> String {
        format!("{}/{}", self.profile, self.secret)
    }

    /// The labels of the keys that are used, of those in `stored`. One per line. Fails if one is
    /// no label, since it is not known then what would be deleted.
    pub fn used_labels(
        stored: &str,
        is_used: &dyn Fn(Self) -> bool,
    ) -> Result<String, Unavailable> {
        let mut used = vec![];
        for label in stored.lines() {
            let (profile, secret) = label.split_once('/').ok_or(Unavailable)?;
            let id = |text: &str| text.parse().map_err(|_| Unavailable);
            let key = Self {
                profile: id(profile)?,
                secret: id(secret)?,
            };
            if is_used(key) {
                used.push(key.label());
            }
        }
        Ok(used.join("\n"))
    }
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
    fn stage(&self, reference: CredentialRef, credentials: &Credentials) -> Result<(), StoreError>;
    fn read(&self, reference: CredentialRef) -> Result<Credentials, KeyError>;
    fn discard(&self, reference: CredentialRef);
    /// Durably remove all credential revisions of a deleted profile. Idempotent.
    fn retire_profile(&self, profile: Uuid) -> Result<(), Unavailable>;
    /// Durably delete every key that is not used, and what is left of keys that were not stored
    /// completely. Never at the same time as `stage`.
    fn delete_unused(&self, is_used: &dyn Fn(CredentialRef) -> bool) -> Result<(), Unavailable>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_labels_of_used_keys_are_kept() {
        let key = |secret| CredentialRef {
            profile: Uuid::from_u128(1),
            secret: Uuid::from_u128(secret),
        };
        let labels = |secrets: &[u128]| {
            let labels: Vec<_> = secrets.iter().map(|secret| key(*secret).label()).collect();
            labels.join("\n")
        };
        let used = CredentialRef::used_labels(&labels(&[1, 2, 3]), &|found| found != key(2));
        assert_eq!(used.unwrap(), labels(&[1, 3]));
        assert_eq!(CredentialRef::used_labels("", &|_| true).unwrap(), "");
        assert!(CredentialRef::used_labels("something else", &|_| true).is_err());
    }

    #[test]
    fn stored_keys_are_read_back_and_malformed_ones_refused() {
        let with_psk = Credentials::new(&[1; 32], Some(&[2; 32]));
        let without = Credentials::new(&[1; 32], None);
        for credentials in [&with_psk, &without] {
            let read = Credentials::decode(credentials.as_bytes()).unwrap();
            assert_eq!(read.as_bytes(), credentials.as_bytes());
        }
        assert_eq!(with_psk.as_bytes()[0], 1);
        assert_eq!(with_psk.as_bytes()[1..33], [1; 32]);
        assert_eq!(with_psk.as_bytes()[33..], [2; 32]);
        assert_eq!(without.as_bytes()[33..], [0; 32]);

        // A key that is not marked as present, an unknown mark, a wrong size.
        let mut unmarked = with_psk.as_bytes().to_vec();
        unmarked[0] = 0;
        let mut unknown = with_psk.as_bytes().to_vec();
        unknown[0] = 2;
        for bytes in [&[][..], &unmarked, &unknown, &with_psk.as_bytes()[..64]] {
            assert_eq!(Credentials::decode(bytes).err(), Some(Unavailable));
        }
    }

    fn header_key() -> HeaderProtectionKey {
        HeaderProtectionKey::new([3; 32]).unwrap()
    }

    fn settings(header_protection: bool) -> HomeAmnezia {
        HomeAmnezia {
            parameters: "S1 = 12\nS2 = 12\nS3 = 12\nS4 = 12\n".into(),
            header_protection,
        }
    }

    #[test]
    fn the_plain_form_keeps_its_exact_bytes() {
        let mut expected = [0; 65];
        expected[1..33].fill(1);
        assert_eq!(Credentials::new(&[1; 32], None).as_bytes(), expected);
        expected[0] = 1;
        expected[33..].fill(2);
        let with_psk = Credentials::new(&[1; 32], Some(&[2; 32]));
        assert_eq!(with_psk.as_bytes(), expected);
        assert_eq!(with_psk.private_key(), &[1; 32]);
        assert_eq!(with_psk.preshared_key(), Some(&[2; 32]));
    }

    #[test]
    fn amnezia_keys_use_the_long_form_with_or_without_a_header_key() {
        for (psk, key, flags) in [
            (None, None, 0),
            (Some([2; 32]), None, 1),
            (None, Some(header_key()), 2),
            (Some([2; 32]), Some(header_key()), 3),
        ] {
            let stored = Credentials::for_amnezia(&[1; 32], psk.as_ref(), key.as_ref());
            let mut expected = vec![flags];
            expected.extend([1; 32]);
            expected.extend(psk.unwrap_or_default());
            expected.extend(key.as_ref().map_or([0; 32], |key| *key.as_bytes()));
            assert_eq!(stored.as_bytes(), expected);
            let read = Credentials::decode(stored.as_bytes()).unwrap();
            assert_eq!(read.as_bytes(), expected);
            assert_eq!(read.preshared_key(), psk.as_ref());
            let (_, header) = read
                .amnezia(Some(&settings(key.is_some())))
                .unwrap()
                .unwrap();
            assert_eq!(
                header.map(|key| *key.as_bytes()),
                key.map(|key| *key.as_bytes())
            );
        }
    }

    #[test]
    fn malformed_amnezia_keys_are_refused() {
        let good = Credentials::for_amnezia(&[1; 32], Some(&[2; 32]), Some(&header_key()));
        let with = |change: fn(&mut Vec<u8>)| {
            let mut bytes = good.as_bytes().to_vec();
            change(&mut bytes);
            bytes
        };
        for (case, bytes) in [
            ("unknown flag", with(|bytes| bytes[0] = 7)),
            ("unmarked preshared key", with(|bytes| bytes[0] = 2)),
            ("unmarked header key", with(|bytes| bytes[0] = 1)),
            ("header key of zeros", with(|bytes| bytes[65..].fill(0))),
            ("too short", with(|bytes| bytes.truncate(96))),
            ("too long", with(|bytes| bytes.push(0))),
            (
                "header flag in the short form",
                with(|bytes| bytes.truncate(65)),
            ),
        ] {
            assert_eq!(
                Credentials::decode(&bytes).err(),
                Some(Unavailable),
                "{case}"
            );
        }
    }

    #[test]
    fn keys_and_settings_must_match_and_never_become_plain_wireguard() {
        let plain = Credentials::new(&[1; 32], None);
        let without_key = Credentials::for_amnezia(&[1; 32], None, None);
        let with_key = Credentials::for_amnezia(&[1; 32], None, Some(&header_key()));
        let broken = HomeAmnezia {
            parameters: "S1 = broken".into(),
            header_protection: false,
        };
        assert!(plain.amnezia(None).unwrap().is_none());
        for (credentials, header_protection) in [(&without_key, false), (&with_key, true)] {
            let settings = settings(header_protection);
            let (config, _) = credentials.amnezia(Some(&settings)).unwrap().unwrap();
            assert_eq!(config.to_text(), settings.parameters);
        }
        for (credentials, settings) in [
            (&plain, Some(settings(false))),
            (&plain, Some(settings(true))),
            (&without_key, None),
            (&with_key, None),
            (&without_key, Some(settings(true))),
            (&with_key, Some(settings(false))),
            (&without_key, Some(broken)),
        ] {
            assert_eq!(
                credentials.amnezia(settings.as_ref()).err(),
                Some(Unavailable)
            );
        }
    }

    #[test]
    fn a_reference_names_the_profile_and_its_key() {
        let profile = crate::fixtures::home_profile(true);
        let reference = CredentialRef::from(&profile);
        assert_eq!(
            (reference.profile, reference.secret),
            (profile.id, profile.secret_ref)
        );
    }
}
