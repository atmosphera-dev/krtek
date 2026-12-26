//! AmneziaWG transport parameters. Keep the header protection key separate from settings.

use std::{fmt, ops::RangeInclusive};

use serde::{Deserialize, Serialize};
use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

const MAX_NON_DATA_DATAGRAM: usize = 1452;
const MAX_JUNK_COUNT: usize = 128;
const MAX_TRANSPORT_PADDING: usize = 844;
const HEADER_NONCE_SIZE: usize = 12;

/// Parameters shared by the local AmneziaWG codec and the home tunnel.
#[derive(Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct AmneziaConfig {
    pub junk: Junk,
    pub padding: Padding,
    pub headers: Headers,
    pub signatures: [Option<SignaturePacket>; 5],
    pub random_trailers: bool,
    pub timers: Timers,
}

#[derive(Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct Junk {
    pub count: usize,
    pub min: usize,
    pub max: usize,
}

#[derive(Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct Padding {
    pub init: usize,
    pub response: usize,
    pub cookie: usize,
    pub transport: usize,
}

#[derive(Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct Headers {
    pub init: RangeInclusive<u32>,
    pub response: RangeInclusive<u32>,
    pub cookie: RangeInclusive<u32>,
    pub transport: RangeInclusive<u32>,
}

impl Default for Headers {
    fn default() -> Self {
        Self {
            init: 1..=1,
            response: 2..=2,
            cookie: 3..=3,
            transport: 4..=4,
        }
    }
}

#[derive(Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct Timers {
    pub rekey_after: Option<RangeInclusive<u32>>,
    pub rekey_timeout: Option<RangeInclusive<u32>>,
    pub keepalive_timeout: Option<RangeInclusive<u32>>,
    pub reject_after: Option<RangeInclusive<u32>>,
    pub handshake_attempts: Option<RangeInclusive<u32>>,
}

#[derive(Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct SignaturePacket(Vec<SignatureTag>);

#[derive(Clone, PartialEq, Eq, Deserialize, Serialize)]
pub enum SignatureTag {
    Bytes(Vec<u8>),
    Timestamp,
    Random(usize),
    Letters(usize),
    Digits(usize),
}

/// The optional shared key used to protect AmneziaWG packet headers.
#[derive(Clone)]
pub struct HeaderProtectionKey(Zeroizing<[u8; 32]>);

impl HeaderProtectionKey {
    /// An all-zero key is the reference implementation's sentinel for no key.
    pub fn new(key: [u8; 32]) -> Option<Self> {
        let key = Zeroizing::new(key);
        if bool::from(key.as_slice().ct_eq(&[0; 32])) {
            return None;
        }
        Some(Self(key))
    }

    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

macro_rules! redacted_debug {
    ($($ty:ident),+ $(,)?) => {
        $(
            impl fmt::Debug for $ty {
                fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                    f.write_str(stringify!($ty))
                }
            }
        )+
    };
}

redacted_debug!(
    AmneziaConfig,
    Junk,
    Padding,
    Headers,
    Timers,
    SignaturePacket,
    SignatureTag,
    HeaderProtectionKey,
);

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum ConfigError {
    #[error("{0}: range lower bound exceeds upper bound")]
    ReversedRange(&'static str),
    #[error("{0} overlaps {1}")]
    OverlappingHeaders(&'static str, &'static str),
    #[error("{0}: too large")]
    TooLarge(&'static str),
    #[error("{0}: header protection requires at least 12 bytes of padding")]
    MissingNoncePadding(&'static str),
}

impl AmneziaConfig {
    pub fn validate(&self, has_header_key: bool) -> Result<(), ConfigError> {
        if self.junk.min > self.junk.max {
            return Err(ConfigError::ReversedRange("Jmin/Jmax"));
        }
        if self.junk.count > MAX_JUNK_COUNT {
            return Err(ConfigError::TooLarge("Jc"));
        }
        if self.junk.max > MAX_NON_DATA_DATAGRAM {
            return Err(ConfigError::TooLarge("Jmax"));
        }
        self.headers.validate()?;
        self.padding.validate(has_header_key)?;
        self.timers.validate()?;
        for (field, signature) in ["I1", "I2", "I3", "I4", "I5"]
            .into_iter()
            .zip(&self.signatures)
        {
            if let Some(signature) = signature
                && signature
                    .rendered_len()
                    .is_none_or(|len| len > MAX_NON_DATA_DATAGRAM)
            {
                return Err(ConfigError::TooLarge(field));
            }
        }
        Ok(())
    }

    /// Bytes added in front of every transport data packet (`S4`).
    pub fn transport_overhead(&self) -> u16 {
        u16::try_from(self.padding.transport).unwrap_or(u16::MAX)
    }
}

impl Headers {
    fn validate(&self) -> Result<(), ConfigError> {
        let headers = [
            ("H1", &self.init),
            ("H2", &self.response),
            ("H3", &self.cookie),
            ("H4", &self.transport),
        ];
        for (field, range) in headers {
            if range.is_empty() {
                return Err(ConfigError::ReversedRange(field));
            }
        }
        for (index, (field, range)) in headers.into_iter().enumerate() {
            for (other_field, other) in &headers[index + 1..] {
                if range.start() <= other.end() && other.start() <= range.end() {
                    return Err(ConfigError::OverlappingHeaders(field, other_field));
                }
            }
        }
        Ok(())
    }
}

impl Padding {
    fn validate(&self, has_header_key: bool) -> Result<(), ConfigError> {
        for (field, padding, max) in [
            ("S1", self.init, MAX_NON_DATA_DATAGRAM - 148),
            ("S2", self.response, MAX_NON_DATA_DATAGRAM - 92),
            ("S3", self.cookie, MAX_NON_DATA_DATAGRAM - 64),
            ("S4", self.transport, MAX_TRANSPORT_PADDING),
        ] {
            if has_header_key && padding < HEADER_NONCE_SIZE {
                return Err(ConfigError::MissingNoncePadding(field));
            }
            if padding > max {
                return Err(ConfigError::TooLarge(field));
            }
        }
        Ok(())
    }
}

/// The configured bounds of a timer, or `None` if the default applies.
///
/// amneziawg-go treats `0..=0` like a missing range. A range from zero to a nonzero
/// upper bound is a real one.
pub fn configured_range(range: Option<&RangeInclusive<u32>>) -> Option<(u32, u32)> {
    range
        .map(|range| (*range.start(), *range.end()))
        .filter(|bounds| *bounds != (0, 0))
}

impl Timers {
    fn validate(&self) -> Result<(), ConfigError> {
        for (field, range) in [
            ("RekeyAfterTime", &self.rekey_after),
            ("RekeyTimeout", &self.rekey_timeout),
            ("KeepaliveTimeout", &self.keepalive_timeout),
            ("RejectAfterTime", &self.reject_after),
            ("MaxHandshakeAttempts", &self.handshake_attempts),
        ] {
            if range.as_ref().is_some_and(RangeInclusive::is_empty) {
                return Err(ConfigError::ReversedRange(field));
            }
        }
        Ok(())
    }
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum SignatureError {
    #[error("signature tag is missing its closing >")]
    UnclosedTag,
    #[error("signature tag is empty")]
    EmptyTag,
    #[error("unsupported signature tag")]
    UnsupportedTag,
    #[error("signature bytes must be nonempty hexadecimal byte pairs")]
    InvalidBytes,
    #[error("signature random length must be a nonnegative integer")]
    InvalidLength,
    #[error("signature tag has unexpected extra tokens")]
    UnexpectedArgument,
}

impl SignaturePacket {
    /// Parse I1-I5 as in amneziawg-go: text outside tags is ignored, and a
    /// specification containing no tags leaves the packet unset.
    pub fn parse(mut spec: &str) -> Result<Option<Self>, SignatureError> {
        let mut tags = Vec::new();
        while let Some((_, after_start)) = spec.split_once('<') {
            let (tag, rest) = after_start
                .split_once('>')
                .ok_or(SignatureError::UnclosedTag)?;
            tags.push(SignatureTag::parse(tag)?);
            spec = rest;
        }
        Ok((!tags.is_empty()).then_some(Self(tags)))
    }

    pub fn tags(&self) -> &[SignatureTag] {
        &self.0
    }

    pub fn rendered_len(&self) -> Option<usize> {
        self.0
            .iter()
            .try_fold(0usize, |len, tag| len.checked_add(tag.len()))
    }
}

impl SignatureTag {
    fn parse(tag: &str) -> Result<Self, SignatureError> {
        if tag.contains('<') {
            return Err(SignatureError::UnclosedTag);
        }
        let mut fields = tag.split_whitespace();
        let kind = fields.next().ok_or(SignatureError::EmptyTag)?;
        let value = fields.next();
        if fields.next().is_some() {
            return Err(SignatureError::UnexpectedArgument);
        }
        match kind {
            "b" => {
                let value = value.unwrap_or_default();
                let value = value
                    .strip_prefix("0x")
                    .or_else(|| value.strip_prefix("0X"))
                    .unwrap_or(value);
                if value.is_empty() {
                    return Err(SignatureError::InvalidBytes);
                }
                hex::decode(value)
                    .map(Self::Bytes)
                    .map_err(|_| SignatureError::InvalidBytes)
            }
            "t" => {
                if value.is_some() {
                    return Err(SignatureError::UnexpectedArgument);
                }
                Ok(Self::Timestamp)
            }
            "r" => Self::parse_len(value.unwrap_or_default()).map(Self::Random),
            "rc" => Self::parse_len(value.unwrap_or_default()).map(Self::Letters),
            "rd" => Self::parse_len(value.unwrap_or_default()).map(Self::Digits),
            _ => Err(SignatureError::UnsupportedTag),
        }
    }

    fn parse_len(value: &str) -> Result<usize, SignatureError> {
        if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(SignatureError::InvalidLength);
        }
        value.parse().map_err(|_| SignatureError::InvalidLength)
    }

    fn len(&self) -> usize {
        match self {
            Self::Bytes(bytes) => bytes.len(),
            Self::Timestamp => 4,
            Self::Random(len) | Self::Letters(len) | Self::Digits(len) => *len,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_use_standard_headers_and_allow_short_padding_without_key() {
        let config = AmneziaConfig::default();
        assert_eq!(config.headers.init, 1..=1);
        assert_eq!(config.headers.response, 2..=2);
        assert_eq!(config.headers.cookie, 3..=3);
        assert_eq!(config.headers.transport, 4..=4);
        let zero_key = HeaderProtectionKey::new([0; 32]);
        assert!(zero_key.is_none());
        assert_eq!(config.validate(zero_key.is_some()), Ok(()));
        let key = HeaderProtectionKey::new([0x7f; 32]).unwrap();
        assert_eq!(key.as_bytes(), &[0x7f; 32]);
        assert_eq!(
            config.validate(true),
            Err(ConfigError::MissingNoncePadding("S1"))
        );
    }

    #[test]
    fn validates_every_padding_limit_and_allows_equal_padded_lengths() {
        let config = AmneziaConfig {
            padding: Padding {
                init: 12,
                response: 68,
                cookie: 96,
                transport: 12,
            },
            ..Default::default()
        };
        assert_eq!(config.validate(true), Ok(()));
        type PaddingField = fn(&mut Padding) -> &mut usize;
        let fields: [(&str, PaddingField, usize); 4] = [
            ("S1", |padding| &mut padding.init, 1304),
            ("S2", |padding| &mut padding.response, 1360),
            ("S3", |padding| &mut padding.cookie, 1388),
            ("S4", |padding| &mut padding.transport, 844),
        ];
        for (field, select, max) in fields {
            for (value, expected) in [
                (max, Ok(())),
                (max + 1, Err(ConfigError::TooLarge(field))),
                (11, Err(ConfigError::MissingNoncePadding(field))),
            ] {
                let mut candidate = config.padding.clone();
                *select(&mut candidate) = value;
                assert_eq!(candidate.validate(true), expected);
            }
        }
    }

    #[test]
    fn validates_junk_limits() {
        let mut config = AmneziaConfig {
            junk: Junk {
                count: 128,
                min: 1452,
                max: 1452,
            },
            ..Default::default()
        };
        assert_eq!(config.validate(false), Ok(()));
        config.junk.min += 1;
        assert_eq!(
            config.validate(false),
            Err(ConfigError::ReversedRange("Jmin/Jmax"))
        );
        config.junk.max += 1;
        assert_eq!(config.validate(false), Err(ConfigError::TooLarge("Jmax")));
        config.junk.count += 1;
        assert_eq!(config.validate(false), Err(ConfigError::TooLarge("Jc")));
    }

    #[test]
    fn rejects_reversed_and_intersecting_ranges() {
        let mut config = AmneziaConfig::default();
        config.headers.init = 0..=1;
        config.headers.transport = 4..=u32::MAX;
        assert_eq!(config.validate(false), Ok(()));
        config.headers.init = 0..=2;
        assert_eq!(
            config.validate(false),
            Err(ConfigError::OverlappingHeaders("H1", "H2"))
        );
        config.headers.init = RangeInclusive::new(2, 1);
        assert_eq!(
            config.validate(false),
            Err(ConfigError::ReversedRange("H1"))
        );
        config.headers.init = 1..=1;
        config.timers.reject_after = Some(RangeInclusive::new(4, 3));
        assert_eq!(
            config.validate(false),
            Err(ConfigError::ReversedRange("RejectAfterTime"))
        );
    }

    #[test]
    fn zero_timer_range_is_unset_but_a_zero_lower_bound_is_not() {
        assert_eq!(configured_range(None), None);
        assert_eq!(configured_range(Some(&(0..=0))), None);
        assert_eq!(configured_range(Some(&(0..=5))), Some((0, 5)));
        assert_eq!(configured_range(Some(&(5..=15))), Some((5, 15)));
    }

    #[test]
    fn parses_signature_tags_and_sizes() {
        let spec = "prefix <b 0x00aF><t><r 2><rc 3><rd 4> suffix";
        let packet = SignaturePacket::parse(spec).unwrap().unwrap();
        assert_eq!(
            packet.tags(),
            &[
                SignatureTag::Bytes(vec![0, 0xaf]),
                SignatureTag::Timestamp,
                SignatureTag::Random(2),
                SignatureTag::Letters(3),
                SignatureTag::Digits(4),
            ]
        );
        assert_eq!(packet.rendered_len(), Some(15));
        assert_eq!(SignaturePacket::parse(""), Ok(None));
        assert_eq!(SignaturePacket::parse("ignored text"), Ok(None));
        for (spec, error) in [
            ("<t", SignatureError::UnclosedTag),
            ("< >", SignatureError::EmptyTag),
            ("<b 0x>", SignatureError::InvalidBytes),
            ("<b a>", SignatureError::InvalidBytes),
            ("<r -1>", SignatureError::InvalidLength),
            ("<rd>", SignatureError::InvalidLength),
            ("<d>", SignatureError::UnsupportedTag),
            ("<ds>", SignatureError::UnsupportedTag),
            ("<dz>", SignatureError::UnsupportedTag),
            ("<x>", SignatureError::UnsupportedTag),
            ("<t extra>", SignatureError::UnexpectedArgument),
            ("<r 4 99>", SignatureError::UnexpectedArgument),
            ("<b 0x1234 garbage>", SignatureError::UnexpectedArgument),
            ("<b 0x12 <t>", SignatureError::UnclosedTag),
            ("<r +4>", SignatureError::InvalidLength),
        ] {
            assert_eq!(SignaturePacket::parse(spec), Err(error));
        }
        assert_eq!(
            SignaturePacket::parse("<b 0X0aFF>").unwrap().unwrap().tags(),
            &[SignatureTag::Bytes(vec![0x0a, 0xff])]
        );
    }

    #[test]
    fn validates_signature_size_and_overflow() {
        let mut config = AmneziaConfig::default();
        config.signatures[4] = SignaturePacket::parse("<r 1448><t>").unwrap();
        assert_eq!(config.validate(false), Ok(()));
        config.signatures[4] = SignaturePacket::parse("<r 1449><t>").unwrap();
        assert_eq!(config.validate(false), Err(ConfigError::TooLarge("I5")));
        config.signatures[4] = Some(SignaturePacket(vec![
            SignatureTag::Random(usize::MAX),
            SignatureTag::Timestamp,
        ]));
        assert_eq!(config.validate(false), Err(ConfigError::TooLarge("I5")));
    }

    #[test]
    fn debug_output_only_names_the_type() {
        let config = AmneziaConfig::default();
        let signature = SignaturePacket::parse("<b 0xdeadbeef>").unwrap().unwrap();
        let key = HeaderProtectionKey::new([0xbe; 32]).unwrap();
        assert_eq!(format!("{config:?}"), "AmneziaConfig");
        assert_eq!(format!("{:?}", config.junk), "Junk");
        assert_eq!(format!("{:?}", config.padding), "Padding");
        assert_eq!(format!("{:?}", config.headers), "Headers");
        assert_eq!(format!("{:?}", config.timers), "Timers");
        assert_eq!(format!("{signature:?}"), "SignaturePacket");
        assert_eq!(format!("{:?}", signature.tags()[0]), "SignatureTag");
        assert_eq!(format!("{key:?}"), "HeaderProtectionKey");
    }
}
