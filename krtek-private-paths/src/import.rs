//! Parse WireGuard configurations, Amnezia's links and the manual form. Nothing here acts on them.

mod link;

use crate::Credentials;
use base64::{Engine, engine::general_purpose::STANDARD};
use ipnetwork::IpNetwork;
use mullvad_types::settings::local_network_access::home_tunnel::{HomeAmnezia, HomeTunnel};
use std::{
    collections::HashSet,
    net::{IpAddr, Ipv6Addr},
    str,
};
use talpid_types::net::amnezia::{
    ConfigError, HeaderProtectionKey, Parameter, ParameterReader, TextError, parse_range,
};
use uuid::Uuid;
use zeroize::Zeroizing;

const MAX_INPUT_BYTES: usize = 64 * 1024;
/// Amnezia leaves these in the configurations it shares when it has no servers to fill in.
const DNS_PLACEHOLDERS: [&str; 2] = ["$PRIMARY_DNS", "$SECONDARY_DNS"];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Section {
    Interface,
    Peer,
}

impl Section {
    pub fn name(self) -> &'static str {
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
    #[error("invalid AmneziaWG settings: {0}")]
    Amnezia(#[from] ConfigError),
    #[error("invalid Home route; default routes are not permitted")]
    Route,
    #[error("Home policy is invalid or collides with Local policy")]
    Policy,
    #[error("link refused: {0:?}")]
    Link(Refusal),
}

/// What is wrong with a setting.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Fault {
    Missing,
    /// Also one that doesn't fit the others.
    Wrong,
    Twice,
}

/// Why a configuration cannot be imported, in the terms the user is told.
/// It names a setting at most, and never holds anything from the input.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refusal {
    /// Not a configuration, or one without the usual structure.
    Unrecognized,
    TooLarge,
    /// A link that is cut off or changed.
    Damaged,
    NewerFormat,
    Subscription,
    /// A link that carries access to the server itself.
    AdminLink,
    OtherProtocol,
    Ambiguous,
    /// A link without a client configuration.
    Incomplete,
    InvalidField(&'static str, Fault),
}

impl From<&ImportError> for Refusal {
    fn from(error: &ImportError) -> Self {
        match error {
            ImportError::TooLarge => Self::TooLarge,
            ImportError::Missing(field) => Self::InvalidField(field, Fault::Missing),
            ImportError::Field { field, .. } => Self::InvalidField(field, Fault::Wrong),
            ImportError::Duplicate { field, .. } => Self::InvalidField(field, Fault::Twice),
            ImportError::Amnezia(error) => Self::InvalidField(error.field(), Fault::Wrong),
            ImportError::Link(refusal) => *refusal,
            // The last two only concern the review of an imported tunnel.
            ImportError::Encoding
            | ImportError::Structure(_)
            | ImportError::Sections
            | ImportError::Route
            | ImportError::Policy => Self::Unrecognized,
        }
    }
}

#[derive(Debug, Eq, PartialEq)]
pub struct IgnoredDirective {
    pub section: Section,
    pub key: String,
    pub line: usize,
}

// Borrow inputs; never include source text in a Debug or error value.
#[derive(Default)]
pub struct Manual<'a> {
    pub private_key: &'a str,
    pub addresses: &'a str,
    pub dns: &'a str,
    pub mtu: &'a str,
    pub public_key: &'a str,
    pub preshared_key: &'a str,
    pub allowed_ips: &'a str,
    pub endpoint: &'a str,
    pub keepalive: &'a str,
}

#[derive(Clone, Copy)]
enum Field {
    PrivateKey,
    Address,
    Dns,
    Mtu,
    HeaderProtectionKey,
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
            Section::Interface => &[PrivateKey, Address, Dns, Mtu, HeaderProtectionKey],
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
            Self::HeaderProtectionKey => "HeaderProtectionKey",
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
    header_key: Option<Zeroizing<[u8; 32]>>,
    amnezia: ParameterReader,
    public_key: Option<[u8; 32]>,
    preshared_key: Option<Zeroizing<[u8; 32]>>,
    allowed_ips: Vec<IpNetwork>,
    endpoint: Option<(String, u16)>,
    keepalive: Option<u16>,
    ignored: Vec<IgnoredDirective>,
    defaults: Defaults,
}

/// What a link adds to its configuration.
#[derive(Default)]
struct Defaults {
    /// The servers that [`DNS_PLACEHOLDERS`] stand for, in the same order.
    dns: [Option<IpAddr>; 2],
    /// Used if the configuration has none.
    mtu: Option<String>,
}

impl Defaults {
    /// What a part of the DNS list stands for: `None` if it is not a placeholder, and
    /// `Some(None)` if nothing is known for it.
    fn dns_for(&self, part: &str) -> Option<Option<IpAddr>> {
        let index = DNS_PLACEHOLDERS.iter().position(|name| *name == part)?;
        Some(self.dns[index])
    }
}

impl Fields {
    /// An empty value counts as a missing line.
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
        if value.is_empty() {
            return Ok(());
        }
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
                for addr in list(value) {
                    self.addresses.push(prefix(addr).ok_or_else(invalid)?);
                }
            }
            Field::AllowedIps => {
                for addr in list(value) {
                    let network = prefix(addr).ok_or_else(invalid)?;
                    self.allowed_ips.push(canonical(network));
                }
            }
            Field::Dns => {
                for part in list(value) {
                    if let Some(server) = self.defaults.dns_for(part) {
                        self.dns_servers.extend(server);
                    } else if let Ok(ip) = part.parse() {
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
            Field::HeaderProtectionKey if self.header_key.is_none() => {
                self.header_key = Some(decode_key(value).ok_or_else(invalid)?);
            }
            Field::Keepalive if self.keepalive.is_none() => {
                self.keepalive = Some(keepalive(value).ok_or_else(invalid)?);
            }
            _ => return Err(duplicate()),
        }
        Ok(())
    }

    /// Read an AmneziaWG setting. In `[Peer]` it is an error: ignoring it would import a tunnel
    /// that speaks another protocol than its server.
    fn insert_amnezia(
        &mut self,
        parameter: Parameter,
        section: Section,
        value: &str,
        line: usize,
    ) -> Result<(), ImportError> {
        if section != Section::Interface {
            return Err(ImportError::Field {
                field: parameter.name(),
                line,
            });
        }
        self.amnezia
            .read(parameter, value)
            .map_err(|error| match error {
                TextError::Invalid(field) => ImportError::Field { field, line },
                TextError::Duplicate(field) => ImportError::Duplicate { field, line },
                TextError::Line(_) => ImportError::Structure(line),
            })
    }

    fn finish(mut self) -> Result<Draft, ImportError> {
        if self.mtu.is_none()
            && let Some(mtu) = self.defaults.mtu.take()
        {
            self.insert(Field::Mtu, &mtu, 0)?;
        }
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
        let header_key = self
            .header_key
            .and_then(|key| HeaderProtectionKey::new(*key));
        let config = self.amnezia.finish();
        config.validate(header_key.is_some())?;
        let amnezia = HomeAmnezia::new(&config, header_key.is_some());
        let preshared_key = self.preshared_key.as_deref();
        let credentials = if amnezia.is_some() {
            Credentials::for_amnezia(&private_key, preshared_key, header_key.as_ref())
        } else {
            Credentials::new(&private_key, preshared_key)
        };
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
                amnezia,
            },
            dns_search: self.dns_search,
            ignored: self.ignored,
            credentials,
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

/// The entries of a comma-separated list, without empty ones.
fn list(value: &str) -> impl Iterator<Item = &str> {
    value
        .split(',')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
}

/// Seconds between keepalives. Krtek sends them at a fixed pace, so a range gives its lower end,
/// or the upper one if the lower is zero, which would turn them off.
fn keepalive(value: &str) -> Option<u16> {
    if let Ok(seconds) = value.parse() {
        return Some(seconds);
    }
    let range = parse_range(value)?;
    let lower = u16::try_from(*range.start()).ok()?;
    let upper = u16::try_from(*range.end()).ok()?;
    Some(if lower == 0 { upper } else { lower })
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
pub fn text(bytes: &[u8]) -> Result<Draft, ImportError> {
    bounded(bytes.len())?;
    let input = str::from_utf8(bytes).map_err(|_| ImportError::Encoding)?;
    let input = input.strip_prefix('\u{feff}').unwrap_or(input);
    let Some(link) = link::read(input).map_err(ImportError::Link)? else {
        return configuration(input, Defaults::default());
    };
    bounded(link.config.len())?;
    configuration(&link.config, link.defaults).map_err(|error| match error {
        ImportError::Field { line, .. } if is_open(&link.config, line) => {
            ImportError::Link(Refusal::Incomplete)
        }
        error => error,
    })
}

/// Whether the line of an error has an open variable. Line 0 stands for no line.
fn is_open(config: &str, line: usize) -> bool {
    line.checked_sub(1)
        .and_then(|index| config.lines().nth(index))
        .is_some_and(has_open_variable)
}

/// Whether a line still has a variable of Amnezia's templates that nothing fills in.
fn has_open_variable(line: &str) -> bool {
    let data = line.split_once('#').map_or(line, |(data, _)| data);
    data.split('$').skip(1).any(|rest| {
        let end = rest
            .find(|c: char| !(c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_'))
            .unwrap_or(rest.len());
        let name = &rest[..end];
        let known = |placeholder: &&str| placeholder.strip_prefix('$') == Some(name);
        !name.is_empty() && !DNS_PLACEHOLDERS.iter().any(known)
    })
}

fn configuration(input: &str, defaults: Defaults) -> Result<Draft, ImportError> {
    let mut fields = Fields {
        defaults,
        ..Fields::default()
    };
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
        } else if let Some(parameter) = Parameter::lookup(key) {
            fields.insert_amnezia(parameter, scope, value, number)?;
        } else if key.eq_ignore_ascii_case(Field::HeaderProtectionKey.name()) {
            return Err(ImportError::Field {
                field: Field::HeaderProtectionKey.name(),
                line: number,
            });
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

pub fn manual(input: Manual<'_>) -> Result<Draft, ImportError> {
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
        fields.insert(field, value, 0)?;
    }
    fields.finish()
}

/// A parsed tunnel that nobody has confirmed yet.
pub struct Draft {
    pub profile: HomeTunnel,
    pub dns_search: Vec<String>,
    pub ignored: Vec<IgnoredDirective>,
    pub credentials: Credentials,
}

/// Routes as edited in the review. A default route is refused.
pub fn edited_routes(routes: &[String]) -> Result<Vec<IpNetwork>, ImportError> {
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
    Ok(routes)
}

#[cfg(test)]
mod tests;
