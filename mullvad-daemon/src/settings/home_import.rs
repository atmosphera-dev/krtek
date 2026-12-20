//! Parse inert WireGuard configuration and hold one uncommitted, process-local draft.

use super::{
    SettingsPersister,
    home_tunnel::{Credentials, Vault},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use ipnetwork::IpNetwork;
use mullvad_types::settings::local_network_access::{
    LocalNetworkAccess, PolicyError as LocalPolicyError, home_tunnel::HomeTunnel,
    split_dns::SplitDnsPolicy,
};
use std::{
    collections::HashSet,
    net::{IpAddr, Ipv6Addr},
    str,
};
use uuid::Uuid;
use zeroize::Zeroizing;

pub(crate) const MAX_INPUT_BYTES: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Section {
    Interface,
    Peer,
}

impl Section {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Interface => "Interface",
            Self::Peer => "Peer",
        }
    }
}

#[derive(Debug, Eq, PartialEq, thiserror::Error)]
pub enum ImportError {
    #[error("Home import exceeds the byte limit")]
    TooLarge,
    #[error("Home import is not UTF-8")]
    Encoding,
    #[error("invalid configuration structure at line {0}")]
    Structure(usize),
    #[error("expected one Interface and one Peer")]
    Sections,
    #[error("missing {0}")]
    Missing(&'static str),
    #[error("invalid {field} (line {line}; 0 for manual entry)")]
    Field { field: &'static str, line: usize },
    #[error("duplicate {field} at line {line}")]
    Duplicate { field: &'static str, line: usize },
    #[error("invalid Home route; default routes are not permitted")]
    Route,
    #[error("Home policy is invalid or collides with Local policy")]
    Policy,
    #[error("Home draft is no longer pending")]
    NoDraft,
}

#[derive(Debug, Eq, PartialEq)]
pub(crate) struct IgnoredDirective {
    pub(crate) section: Section,
    pub(crate) key: String,
    pub(crate) line: usize,
}

// Borrow inputs; never include source text in a Debug or error value.
#[derive(Default)]
pub(crate) struct Manual<'a> {
    pub(crate) private_key: &'a str,
    pub(crate) addresses: &'a str,
    pub(crate) dns: &'a str,
    pub(crate) mtu: &'a str,
    pub(crate) public_key: &'a str,
    pub(crate) preshared_key: &'a str,
    pub(crate) allowed_ips: &'a str,
    pub(crate) endpoint: &'a str,
    pub(crate) keepalive: &'a str,
}

#[derive(Clone, Copy)]
enum Field {
    PrivateKey,
    Address,
    Dns,
    Mtu,
    PublicKey,
    PresharedKey,
    AllowedIps,
    Endpoint,
    Keepalive,
}

impl Field {
    fn lookup(section: Section, key: &str) -> Option<Self> {
        use Field::*;
        let fields: &[Self] = match section {
            Section::Interface => &[PrivateKey, Address, Dns, Mtu],
            Section::Peer => &[PublicKey, PresharedKey, AllowedIps, Endpoint, Keepalive],
        };
        fields
            .iter()
            .copied()
            .find(|field| key.eq_ignore_ascii_case(field.name()))
    }

    fn name(self) -> &'static str {
        match self {
            Self::PrivateKey => "PrivateKey",
            Self::Address => "Address",
            Self::Dns => "DNS",
            Self::Mtu => "MTU",
            Self::PublicKey => "PublicKey",
            Self::PresharedKey => "PresharedKey",
            Self::AllowedIps => "AllowedIPs",
            Self::Endpoint => "Endpoint",
            Self::Keepalive => "PersistentKeepalive",
        }
    }
}

#[derive(Default)]
struct Fields {
    private_key: Option<Zeroizing<[u8; 32]>>,
    addresses: Vec<IpNetwork>,
    dns_servers: Vec<IpAddr>,
    dns_search: Vec<String>,
    mtu: Option<u16>,
    public_key: Option<[u8; 32]>,
    preshared_key: Option<Zeroizing<[u8; 32]>>,
    allowed_ips: Vec<IpNetwork>,
    endpoint: Option<(String, u16)>,
    keepalive: Option<u16>,
    ignored: Vec<IgnoredDirective>,
}

impl Fields {
    fn insert(&mut self, field: Field, value: &str, line: usize) -> Result<(), ImportError> {
        let invalid = || ImportError::Field {
            field: field.name(),
            line,
        };
        let duplicate = || ImportError::Duplicate {
            field: field.name(),
            line,
        };
        let value = value.trim();
        match field {
            Field::PrivateKey if self.private_key.is_none() => {
                self.private_key = Some(decode_key(value).ok_or_else(invalid)?);
            }
            Field::PublicKey if self.public_key.is_none() => {
                self.public_key = Some(*decode_key(value).ok_or_else(invalid)?);
            }
            Field::PresharedKey if self.preshared_key.is_none() => {
                self.preshared_key = Some(decode_key(value).ok_or_else(invalid)?);
            }
            Field::Address => {
                for addr in value.split(',') {
                    self.addresses
                        .push(prefix(addr.trim()).ok_or_else(invalid)?);
                }
            }
            Field::AllowedIps => {
                for addr in value.split(',') {
                    let network = prefix(addr.trim()).ok_or_else(invalid)?;
                    self.allowed_ips.push(canonical(network));
                }
            }
            Field::Dns => {
                for part in value.split(',').map(str::trim) {
                    if let Ok(ip) = part.parse() {
                        self.dns_servers.push(ip);
                    } else if hostname(part) {
                        self.dns_search
                            .push(part.trim_end_matches('.').to_ascii_lowercase());
                    } else {
                        return Err(invalid());
                    }
                }
            }
            Field::Endpoint if self.endpoint.is_none() => {
                self.endpoint = Some(endpoint(value).ok_or_else(invalid)?);
            }
            Field::Mtu if self.mtu.is_none() => {
                self.mtu = Some(
                    value
                        .parse::<u16>()
                        .ok()
                        .filter(|mtu| *mtu >= 68)
                        .ok_or_else(invalid)?,
                );
            }
            Field::Keepalive if self.keepalive.is_none() => {
                self.keepalive = Some(if value.eq_ignore_ascii_case("off") {
                    0
                } else {
                    value.parse().map_err(|_| invalid())?
                });
            }
            _ => return Err(duplicate()),
        }
        Ok(())
    }

    fn finish(mut self) -> Result<Draft, ImportError> {
        let private_key = self.private_key.ok_or(ImportError::Missing("PrivateKey"))?;
        let peer_public_key = self.public_key.ok_or(ImportError::Missing("PublicKey"))?;
        let (endpoint_host, endpoint_port) =
            self.endpoint.ok_or(ImportError::Missing("Endpoint"))?;
        if self.addresses.is_empty() {
            return Err(ImportError::Missing("Address"));
        }
        if self.allowed_ips.is_empty() {
            return Err(ImportError::Missing("AllowedIPs"));
        }
        dedup(&mut self.addresses);
        dedup(&mut self.allowed_ips);
        dedup(&mut self.dns_servers);
        dedup(&mut self.dns_search);
        Ok(Draft {
            profile: HomeTunnel {
                id: Uuid::nil(),
                enabled: false,
                route_through_mullvad: false,
                conditions: Default::default(),
                routed_prefixes: self
                    .allowed_ips
                    .iter()
                    .copied()
                    .filter(|net| net.prefix() != 0)
                    .collect(),
                peer_allowed_ips: self.allowed_ips,
                addresses: self.addresses,
                endpoint_host,
                endpoint_port,
                peer_public_key,
                persistent_keepalive: self.keepalive.filter(|seconds| *seconds != 0),
                mtu: self.mtu,
                dns_servers: self.dns_servers,
                secret_ref: Uuid::nil(),
            },
            dns_search: self.dns_search,
            ignored: self.ignored,
            credentials: Credentials::new(&private_key, self.preshared_key.as_deref()),
        })
    }
}

fn decode_key(value: &str) -> Option<Zeroizing<[u8; 32]>> {
    if value.len() != 44 {
        return None;
    }
    let mut scratch = Zeroizing::new([0; 33]);
    if STANDARD.decode_slice(value, &mut scratch[..]).ok()? != 32 {
        return None;
    }
    let mut key = Zeroizing::new([0; 32]);
    key.copy_from_slice(&scratch[..32]);
    Some(key)
}

fn prefix(value: &str) -> Option<IpNetwork> {
    value
        .parse()
        .ok()
        .or_else(|| value.parse::<IpAddr>().ok().map(IpNetwork::from))
}

fn canonical(net: IpNetwork) -> IpNetwork {
    IpNetwork::new(net.network(), net.prefix()).expect("prefix length already validated")
}

fn dedup<T: Clone + Eq + std::hash::Hash>(list: &mut Vec<T>) {
    let mut seen = HashSet::new();
    list.retain(|item| seen.insert(item.clone()));
}

fn hostname(name: &str) -> bool {
    let name = name.strip_suffix('.').unwrap_or(name);
    name.len() <= 253
        && name.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        })
}

fn endpoint(value: &str) -> Option<(String, u16)> {
    let (host, port) = value.rsplit_once(':')?;
    let port = port.parse::<u16>().ok().filter(|port| *port != 0)?;
    let host = if let Some(ip) = host.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        ip.parse::<Ipv6Addr>().ok()?.to_string()
    } else if let Ok(IpAddr::V4(ip)) = host.parse() {
        ip.to_string()
    } else if hostname(host) {
        host.to_ascii_lowercase()
    } else {
        return None;
    };
    Some((host, port))
}

fn bounded(size: usize) -> Result<(), ImportError> {
    if size > MAX_INPUT_BYTES {
        Err(ImportError::TooLarge)
    } else {
        Ok(())
    }
}

// The display filename and import origin are not parser inputs. Paste, file
// and eventually QR provide the same bytes and get the same diagnostics.
pub(crate) fn text(bytes: &[u8]) -> Result<Draft, ImportError> {
    bounded(bytes.len())?;
    let input = str::from_utf8(bytes).map_err(|_| ImportError::Encoding)?;
    let input = input.strip_prefix('\u{feff}').unwrap_or(input);
    let mut fields = Fields::default();
    let mut section = None;
    for (index, raw) in input.lines().enumerate() {
        let number = index + 1;
        let line = raw.split_once('#').map_or(raw, |(data, _)| data).trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') {
            section = match (section, line) {
                (None, s) if s.eq_ignore_ascii_case("[Interface]") => Some(Section::Interface),
                (Some(Section::Interface), s) if s.eq_ignore_ascii_case("[Peer]") => {
                    Some(Section::Peer)
                }
                _ => return Err(ImportError::Structure(number)),
            };
            continue;
        }
        let scope = section.ok_or(ImportError::Structure(number))?;
        let (key, value) = line.split_once('=').ok_or(ImportError::Structure(number))?;
        let key = key.trim();
        if key.is_empty()
            || !key
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
        {
            return Err(ImportError::Structure(number));
        }
        if let Some(field) = Field::lookup(scope, key) {
            fields.insert(field, value, number)?;
        } else {
            fields.ignored.push(IgnoredDirective {
                section: scope,
                key: key.to_owned(),
                line: number,
            });
        }
    }
    if section != Some(Section::Peer) {
        return Err(ImportError::Sections);
    }
    fields.finish()
}

pub(crate) fn manual(input: Manual<'_>) -> Result<Draft, ImportError> {
    let entries = [
        (Field::PrivateKey, input.private_key),
        (Field::Address, input.addresses),
        (Field::Dns, input.dns),
        (Field::Mtu, input.mtu),
        (Field::PublicKey, input.public_key),
        (Field::PresharedKey, input.preshared_key),
        (Field::AllowedIps, input.allowed_ips),
        (Field::Endpoint, input.endpoint),
        (Field::Keepalive, input.keepalive),
    ];
    bounded(entries.iter().map(|(_, value)| value.len()).sum())?;
    let mut fields = Fields::default();
    for (field, value) in entries {
        if !value.trim().is_empty() {
            fields.insert(field, value, 0)?;
        }
    }
    fields.finish()
}

pub struct Draft {
    profile: HomeTunnel,
    dns_search: Vec<String>,
    ignored: Vec<IgnoredDirective>,
    credentials: Credentials,
}

pub struct Preview {
    pub(crate) id: Uuid,
    pub(crate) profile: HomeTunnel,
    pub(crate) dns_search: Vec<String>,
    pub(crate) ignored: Vec<IgnoredDirective>,
}

struct Pending {
    id: Uuid,
    expected: LocalNetworkAccess,
    profile: HomeTunnel,
    credentials: Credentials,
}

#[derive(Default)]
pub(crate) struct Imports(Option<Pending>);

#[derive(Debug, thiserror::Error)]
pub enum ConfirmError {
    #[error(transparent)]
    Import(#[from] ImportError),
    #[error(transparent)]
    Save(#[from] super::Error),
}

impl Imports {
    pub(crate) fn preview(
        &mut self,
        draft: Draft,
        expected: &LocalNetworkAccess,
    ) -> Result<Preview, ImportError> {
        // Routes are editable in review. Validate the complete candidate at confirmation,
        // against this exact expected policy, before staging credentials or persisting.
        let id = Uuid::new_v4();
        self.0 = Some(Pending {
            id,
            expected: expected.clone(),
            profile: draft.profile.clone(),
            credentials: draft.credentials,
        });
        Ok(Preview {
            id,
            profile: draft.profile,
            dns_search: draft.dns_search,
            ignored: draft.ignored,
        })
    }

    pub(crate) fn cancel(&mut self, id: Uuid) {
        if self.0.as_ref().is_some_and(|draft| draft.id == id) {
            self.0 = None;
        }
    }

    pub(crate) async fn confirm(
        &mut self,
        id: Uuid,
        routes: Option<Vec<String>>,
        split_dns: Option<SplitDnsPolicy>,
        settings: &mut SettingsPersister,
        vault: &dyn Vault,
    ) -> Result<(), ConfirmError> {
        let pending = self
            .0
            .as_ref()
            .filter(|draft| draft.id == id)
            .ok_or(ImportError::NoDraft)?;
        let current = &settings.local_network_access;
        if pending.expected != *current {
            self.0 = None;
            return Err(super::Error::UpdateFailed(Box::new(LocalPolicyError::Conflict)).into());
        }

        let mut profile = pending.profile.clone();
        if let Some(routes) = routes {
            bounded(routes.iter().map(String::len).sum())?;
            let mut routes = routes
                .iter()
                .map(|route| {
                    prefix(route.trim())
                        .filter(|net| net.prefix() != 0)
                        .map(canonical)
                        .ok_or(ImportError::Route)
                })
                .collect::<Result<Vec<_>, _>>()?;
            dedup(&mut routes);
            profile.routed_prefixes = routes;
        }
        // Keep the reviewed preview on failed writes or validation. The
        // persister checks the complete candidate and stages the secret once.
        settings
            .save_home_tunnel(
                vault,
                profile,
                &pending.credentials,
                &pending.expected,
                split_dns,
            )
            .await?;
        self.0 = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
