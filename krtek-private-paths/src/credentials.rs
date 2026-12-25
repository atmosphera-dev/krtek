use mullvad_types::settings::local_network_access::home_tunnel::HomeTunnel;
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
    /// Durably remove all credential revisions of a deleted profile. Idempotent.
    fn retire_profile(&self, profile: Uuid) -> Result<(), Unavailable>;
}

#[cfg(test)]
mod tests {
    use super::*;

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
