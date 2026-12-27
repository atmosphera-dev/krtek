//! Read the links that Amnezia shares. A link only yields the text of a configuration and a few
//! defaults for it. [`super::text`] parses both like any other input.
//!
//! A link is untrusted, and some carry access to other people's servers. Every limit is enforced
//! while reading. Fields with such access are only looked up by name; their values are skipped
//! in place and never copied.

use super::{Defaults, Refusal};
use base64::{
    Engine, alphabet,
    engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig},
};
use flate2::{Decompress, FlushDecompress, Status};
use serde::{
    Deserialize, Deserializer,
    de::{Error, MapAccess, Visitor},
};
use serde_json::value::RawValue;
use std::{
    collections::{HashMap, HashSet},
    fmt, str,
};
use zeroize::Zeroizing;

const SCHEME: &str = "vpn://";
/// Links to servers of other protocols, which Amnezia also imports.
const OTHER_SCHEMES: [&str; 5] = ["vless://", "vmess://", "trojan://", "ss://", "ssd://"];
const MAX_INFLATED_BYTES: usize = 256 * 1024;
const MAX_CONTAINERS: usize = 32;
const MAX_DEPTH: usize = 16;
/// The only version so far. A missing one is older.
const FORMAT_VERSION: f64 = 1.0;
/// Amnezia writes this instead of the size into the keys of its own service.
const SERVICE_KEY_MARK: u32 = 0xff;
const SERVICE_FIELDS: [&str; 3] = ["api_config", "auth_data", "api_key"];
/// Access to the server over SSH.
const ADMIN_FIELDS: [&str; 3] = ["userName", "password", "port"];

/// Amnezia pads the keys of its service, but not its other links.
const BASE64: GeneralPurpose = GeneralPurpose::new(
    &alphabet::URL_SAFE,
    GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

/// What a link holds for this client.
pub(super) struct Link {
    pub config: Zeroizing<String>,
    pub defaults: Defaults,
}

/// Read a link, or return `None` if the input is something else.
pub(super) fn read(input: &str) -> Result<Option<Link>, Refusal> {
    let input = input.trim();
    if OTHER_SCHEMES
        .iter()
        .any(|scheme| after_scheme(input, scheme).is_some())
    {
        return Err(Refusal::OtherProtocol);
    }
    let payload = match after_scheme(input, SCHEME) {
        Some(encoded) => Some(decode(encoded)?),
        None => bare_payload(input),
    };
    payload.map(|payload| connection(&payload)).transpose()
}

/// The rest of the input if it starts with the scheme, in upper or lower case.
fn after_scheme<'a>(input: &'a str, scheme: &str) -> Option<&'a str> {
    let (start, rest) = input.split_at_checked(scheme.len())?;
    start.eq_ignore_ascii_case(scheme).then_some(rest)
}

/// The payload of a link without its scheme. Only one that holds a JSON object counts.
fn bare_payload(input: &str) -> Option<Zeroizing<Vec<u8>>> {
    let payload = (!input.contains(char::is_whitespace))
        .then(|| decode(input).ok())
        .flatten()?;
    object(str::from_utf8(&payload).ok()?).ok()?;
    Some(payload)
}

/// Undo the encoding of a link: Base64url, and usually Qt's compression.
fn decode(encoded: &str) -> Result<Zeroizing<Vec<u8>>, Refusal> {
    // Neither buffer may grow, because that would leave a copy behind.
    let mut compact = Zeroizing::new(Vec::with_capacity(encoded.len()));
    compact.extend(encoded.bytes().filter(|byte| !byte.is_ascii_whitespace()));
    let mut payload = Zeroizing::new(vec![0; base64::decoded_len_estimate(compact.len())]);
    let size = BASE64
        .decode_slice(&compact[..], &mut payload)
        .map_err(|_| Refusal::Damaged)?;
    payload.truncate(size);
    if payload.starts_with(b"{") {
        Ok(payload)
    } else {
        inflate(&payload)
    }
}

/// Undo `qCompress`: the size of the text, and a zlib stream. The size is only compared, never
/// trusted: the text always goes into a buffer of the largest permitted size.
fn inflate(payload: &[u8]) -> Result<Zeroizing<Vec<u8>>, Refusal> {
    let (size, stream) = payload.split_first_chunk().ok_or(Refusal::Damaged)?;
    let size = u32::from_be_bytes(*size);
    let mut text = Zeroizing::new(vec![0; MAX_INFLATED_BYTES + 1]);
    let mut inflater = Decompress::new(true);
    let status = inflater
        .decompress(stream, &mut text, FlushDecompress::Finish)
        .map_err(|_| Refusal::Damaged)?;
    let written = inflater.total_out();
    if written == text.len() as u64 {
        return Err(Refusal::TooLarge);
    }
    let complete = status == Status::StreamEnd && inflater.total_in() == stream.len() as u64;
    if !complete || (size != SERVICE_KEY_MARK && u64::from(size) != written) {
        return Err(Refusal::Damaged);
    }
    text.truncate(usize::try_from(written).map_err(|_| Refusal::Damaged)?);
    Ok(text)
}

/// A JSON object whose values are still text in the payload.
struct Object<'a>(HashMap<String, &'a RawValue>);

impl<'de> Deserialize<'de> for Object<'de> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Entries;

        impl<'de> Visitor<'de> for Entries {
            type Value = Object<'de>;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("an object")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut entries = HashMap::new();
                while let Some((name, value)) = map.next_entry()? {
                    if entries.insert(name, value).is_some() {
                        return Err(A::Error::custom("duplicate name"));
                    }
                }
                Ok(Object(entries))
            }
        }

        deserializer.deserialize_map(Entries)
    }
}

impl<'a> Object<'a> {
    fn has(&self, name: &str) -> bool {
        self.0.contains_key(name)
    }

    fn get(&self, name: &str) -> Option<&'a str> {
        self.0.get(name).map(|value| value.get())
    }

    /// A text that is not empty. Empty ones count as missing, as in configurations.
    fn text(&self, name: &str) -> Result<Option<Zeroizing<String>>, Refusal> {
        let text = self.get(name).map(json::<String>).transpose()?;
        Ok(text.map(Zeroizing::new).filter(|text| !text.is_empty()))
    }
}

/// Errors of the JSON parser can quote the input, so they end here.
fn json<'a, T: Deserialize<'a>>(text: &'a str) -> Result<T, Refusal> {
    serde_json::from_str(text).map_err(|_| Refusal::Damaged)
}

fn object(text: &str) -> Result<Object<'_>, Refusal> {
    json(text)
}

/// Read a whole JSON document. Nothing in it may repeat a name or be nested too deeply.
fn document(text: &str) -> Result<Object<'_>, Refusal> {
    check_shape(text.trim_ascii_start(), MAX_DEPTH)?;
    object(text)
}

fn check_shape(value: &str, depth: usize) -> Result<(), Refusal> {
    let inner: Vec<&RawValue> = match value.as_bytes().first() {
        Some(b'{') => object(value)?.0.into_values().collect(),
        Some(b'[') => json(value)?,
        _ => return Ok(()),
    };
    let depth = depth.checked_sub(1).ok_or(Refusal::Damaged)?;
    inner
        .into_iter()
        .try_for_each(|value| check_shape(value.get(), depth))
}

/// Find the connection in a decoded link.
fn connection(payload: &[u8]) -> Result<Link, Refusal> {
    let link = document(str::from_utf8(payload).map_err(|_| Refusal::Damaged)?)?;
    if link.get("format_version").is_some_and(is_newer_format) {
        return Err(Refusal::NewerFormat);
    }
    if is_service_key(&link) {
        return Err(Refusal::Subscription);
    }
    if ADMIN_FIELDS.iter().any(|field| link.has(field)) {
        return Err(Refusal::AdminLink);
    }
    let containers = link.get("containers").ok_or(Refusal::Incomplete)?;
    let preferred = link.text("defaultContainer")?;
    let client = client(containers, preferred.as_deref().map(String::as_str))?;
    Ok(Link {
        config: client.config,
        defaults: Defaults {
            dns: [address(&link, "dns1"), address(&link, "dns2")],
            mtu: client.mtu,
        },
    })
}

/// Whether a version is newer than the one Krtek knows. So is one it cannot read.
fn is_newer_format(version: &str) -> bool {
    version
        .parse::<f64>()
        .map_or(true, |version| version > FORMAT_VERSION)
}

/// Whether this is a key of Amnezia Premium or Free.
fn is_service_key(link: &Object<'_>) -> bool {
    SERVICE_FIELDS.iter().any(|field| link.has(field))
        || link
            .get("config_version")
            .is_some_and(|version| version != "0")
}

/// An IP address, or `None` if the link has none under this name.
fn address(link: &Object<'_>, name: &str) -> Option<std::net::IpAddr> {
    link.text(name).ok()??.parse().ok()
}

struct Client {
    config: Zeroizing<String>,
    mtu: Option<String>,
}

/// The name of the protocol's settings in a container, or `None` if Krtek does not import it.
/// It only says where to look: the text of the configuration decides what the tunnel speaks.
fn supported_protocol(container: &str) -> Option<&'static str> {
    match container {
        "amnezia-awg" | "amnezia-awg2" => Some("awg"),
        "amnezia-wireguard" => Some("wireguard"),
        _ => None,
    }
}

/// Choose the client to import: the preferred one, or else the only one.
fn client(containers: &str, preferred: Option<&str>) -> Result<Client, Refusal> {
    let containers: Vec<&RawValue> = json(containers)?;
    if containers.is_empty() {
        return Err(Refusal::Incomplete);
    }
    if containers.len() > MAX_CONTAINERS {
        return Err(Refusal::TooLarge);
    }
    let mut names = HashSet::new();
    let mut without_client = Refusal::OtherProtocol;
    let mut clients = Vec::new();
    for container in containers {
        let container = object(container.get())?;
        let name = container.text("container")?.ok_or(Refusal::Damaged)?;
        if let Some(protocol) = supported_protocol(&name) {
            without_client = Refusal::Incomplete;
            if let Some(client) = client_of(&container, protocol)? {
                if preferred == Some(name.as_str()) {
                    clients.insert(0, (true, client));
                } else {
                    clients.push((false, client));
                }
            }
        }
        if !names.insert(name.to_string()) {
            return Err(Refusal::Damaged);
        }
    }
    let several = clients.len() > 1;
    match clients.into_iter().next() {
        None => Err(without_client),
        Some((false, _)) if several => Err(Refusal::Ambiguous),
        Some((_, client)) => Ok(client),
    }
}

/// The client configuration in a container, or `None` if it only describes the server.
fn client_of(container: &Object<'_>, protocol: &str) -> Result<Option<Client>, Refusal> {
    let Some(settings) = container.get(protocol) else {
        return Ok(None);
    };
    let Some(last_config) = object(settings)?.text("last_config")? else {
        return Ok(None);
    };
    let last_config = document(&last_config)?;
    let Some(config) = last_config.text("config")? else {
        return Ok(None);
    };
    if after_scheme(config.trim(), SCHEME).is_some() {
        return Err(Refusal::Damaged);
    }
    let mtu = last_config.text("mtu")?.map(|mtu| mtu.to_string());
    Ok(Some(Client { config, mtu }))
}

#[cfg(test)]
mod tests;
