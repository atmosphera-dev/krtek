//! AmneziaWG settings as `Key = value` lines, spelled as in configuration files.
//!
//! The header protection key is not one of them: it is a secret and is stored apart.

use std::ops::RangeInclusive;

use super::{AmneziaConfig, SignaturePacket, SignatureTag, configured_range};

macro_rules! parameters {
    ($($name:ident),+ $(,)?) => {
        /// A setting of the `[Interface]` section, named as in configuration files.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Parameter {
            $($name),+
        }

        impl Parameter {
            /// Every setting, in the order it is written.
            pub const ALL: &[Self] = &[$(Self::$name),+];

            pub fn name(self) -> &'static str {
                match self {
                    $(Self::$name => stringify!($name)),+
                }
            }
        }
    };
}

parameters!(
    Jc,
    Jmin,
    Jmax,
    S1,
    S2,
    S3,
    S4,
    H1,
    H2,
    H3,
    H4,
    I1,
    I2,
    I3,
    I4,
    I5,
    RekeyAfterTime,
    RekeyTimeout,
    RejectAfterTime,
    KeepaliveTimeout,
    MaxHandshakeAttempts,
    RandomTrailers,
    // Only the sender's choice, and Krtek does not use them. Checked, never stored.
    ContentPaddingAddition,
    DisableCookies,
);

impl Parameter {
    /// Find a setting by its name. Upper and lower case are the same.
    pub fn lookup(name: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|parameter| name.eq_ignore_ascii_case(parameter.name()))
    }
}

/// Errors name the setting, never its value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum TextError {
    #[error("{0}: invalid value")]
    Invalid(&'static str),
    #[error("{0}: given twice")]
    Duplicate(&'static str),
    #[error("line {0} is not an AmneziaWG setting")]
    Line(usize),
}

/// Collects settings one at a time. Settings that are not given keep their defaults.
#[derive(Default)]
pub struct ParameterReader {
    config: AmneziaConfig,
    seen: Vec<Parameter>,
}

impl ParameterReader {
    /// Read one setting. An empty value counts as a missing line.
    pub fn read(&mut self, parameter: Parameter, value: &str) -> Result<(), TextError> {
        let value = value.trim();
        if value.is_empty() {
            return Ok(());
        }
        if self.seen.contains(&parameter) {
            return Err(TextError::Duplicate(parameter.name()));
        }
        self.config
            .set(parameter, value)
            .ok_or(TextError::Invalid(parameter.name()))?;
        self.seen.push(parameter);
        Ok(())
    }

    /// The settings read so far. They still need [`AmneziaConfig::validate`].
    pub fn finish(self) -> AmneziaConfig {
        self.config
    }
}

impl AmneziaConfig {
    /// Read the lines written by [`Self::to_text`]. Anything unknown is an error, because
    /// dropping a setting would silently change what is sent.
    pub fn from_text(text: &str) -> Result<Self, TextError> {
        let mut reader = ParameterReader::default();
        for (index, line) in text.lines().enumerate() {
            let (parameter, value) = line
                .split_once('=')
                .and_then(|(name, value)| Some((Parameter::lookup(name.trim())?, value)))
                .ok_or(TextError::Line(index + 1))?;
            reader.read(parameter, value)?;
        }
        Ok(reader.finish())
    }

    /// Write every setting that differs from its default, one per line and in a fixed order.
    /// The defaults, which are plain WireGuard, give an empty text.
    pub fn to_text(&self) -> String {
        let defaults = Self::default();
        Parameter::ALL
            .iter()
            .filter_map(|parameter| {
                let value = self.get(*parameter)?;
                (defaults.get(*parameter).as_ref() != Some(&value))
                    .then(|| format!("{} = {value}\n", parameter.name()))
            })
            .collect()
    }

    fn set(&mut self, parameter: Parameter, value: &str) -> Option<()> {
        match parameter {
            Parameter::Jc => self.junk.count = parse_size(value)?,
            Parameter::Jmin => self.junk.min = parse_size(value)?,
            Parameter::Jmax => self.junk.max = parse_size(value)?,
            Parameter::S1 => self.padding.init = parse_size(value)?,
            Parameter::S2 => self.padding.response = parse_size(value)?,
            Parameter::S3 => self.padding.cookie = parse_size(value)?,
            Parameter::S4 => self.padding.transport = parse_size(value)?,
            Parameter::H1 => self.headers.init = parse_bounds(value)?,
            Parameter::H2 => self.headers.response = parse_bounds(value)?,
            Parameter::H3 => self.headers.cookie = parse_bounds(value)?,
            Parameter::H4 => self.headers.transport = parse_bounds(value)?,
            Parameter::I1 => self.signatures[0] = SignaturePacket::parse(value).ok()?,
            Parameter::I2 => self.signatures[1] = SignaturePacket::parse(value).ok()?,
            Parameter::I3 => self.signatures[2] = SignaturePacket::parse(value).ok()?,
            Parameter::I4 => self.signatures[3] = SignaturePacket::parse(value).ok()?,
            Parameter::I5 => self.signatures[4] = SignaturePacket::parse(value).ok()?,
            Parameter::RekeyAfterTime => self.timers.rekey_after = parse_timer(value)?,
            Parameter::RekeyTimeout => self.timers.rekey_timeout = parse_timer(value)?,
            Parameter::RejectAfterTime => self.timers.reject_after = parse_timer(value)?,
            Parameter::KeepaliveTimeout => self.timers.keepalive_timeout = parse_timer(value)?,
            Parameter::MaxHandshakeAttempts => self.timers.handshake_attempts = parse_timer(value)?,
            Parameter::RandomTrailers => self.random_trailers = parse_switch(value)?,
            Parameter::ContentPaddingAddition => {
                parse_range(value)?;
            }
            Parameter::DisableCookies => {
                parse_switch(value)?;
            }
        }
        Some(())
    }

    /// The text of one setting, or `None` if it is unset or never stored.
    fn get(&self, parameter: Parameter) -> Option<String> {
        let signature = |index: usize| self.signatures[index].as_ref().map(format_signature);
        match parameter {
            Parameter::Jc => Some(self.junk.count.to_string()),
            Parameter::Jmin => Some(self.junk.min.to_string()),
            Parameter::Jmax => Some(self.junk.max.to_string()),
            Parameter::S1 => Some(self.padding.init.to_string()),
            Parameter::S2 => Some(self.padding.response.to_string()),
            Parameter::S3 => Some(self.padding.cookie.to_string()),
            Parameter::S4 => Some(self.padding.transport.to_string()),
            Parameter::H1 => Some(format_range(&self.headers.init)),
            Parameter::H2 => Some(format_range(&self.headers.response)),
            Parameter::H3 => Some(format_range(&self.headers.cookie)),
            Parameter::H4 => Some(format_range(&self.headers.transport)),
            Parameter::I1 => signature(0),
            Parameter::I2 => signature(1),
            Parameter::I3 => signature(2),
            Parameter::I4 => signature(3),
            Parameter::I5 => signature(4),
            Parameter::RekeyAfterTime => format_timer(self.timers.rekey_after.as_ref()),
            Parameter::RekeyTimeout => format_timer(self.timers.rekey_timeout.as_ref()),
            Parameter::RejectAfterTime => format_timer(self.timers.reject_after.as_ref()),
            Parameter::KeepaliveTimeout => format_timer(self.timers.keepalive_timeout.as_ref()),
            Parameter::MaxHandshakeAttempts => {
                format_timer(self.timers.handshake_attempts.as_ref())
            }
            Parameter::RandomTrailers => {
                Some(if self.random_trailers { "on" } else { "off" }.to_owned())
            }
            Parameter::ContentPaddingAddition | Parameter::DisableCookies => None,
        }
    }
}

/// Read a number, a range `a-b`, or `off` for zero.
pub fn parse_range(value: &str) -> Option<RangeInclusive<u32>> {
    let value = value.trim();
    if ["off", "(off)"]
        .iter()
        .any(|off| value.eq_ignore_ascii_case(off))
    {
        return Some(0..=0);
    }
    parse_bounds(value)
}

/// Read a number or a range `a-b`. Spaces around the dash are fine, a reversed range is not.
fn parse_bounds(value: &str) -> Option<RangeInclusive<u32>> {
    let (start, end) = value.split_once('-').unwrap_or((value, value));
    let range = parse_number(start)?..=parse_number(end)?;
    (!range.is_empty()).then_some(range)
}

/// Digits only: `parse` alone would also take a sign.
fn parse_number(value: &str) -> Option<u32> {
    let value = value.trim();
    value
        .bytes()
        .all(|byte| byte.is_ascii_digit())
        .then(|| value.parse().ok())
        .flatten()
}

fn parse_size(value: &str) -> Option<usize> {
    u16::try_from(parse_number(value)?).ok().map(usize::from)
}

/// The outer `None` is an invalid value, the inner one an unset timer.
fn parse_timer(value: &str) -> Option<Option<RangeInclusive<u32>>> {
    let range = parse_range(value)?;
    Some(configured_range(Some(&range)).map(|(start, end)| start..=end))
}

fn parse_switch(value: &str) -> Option<bool> {
    if value.eq_ignore_ascii_case("on") {
        Some(true)
    } else if value.eq_ignore_ascii_case("off") {
        Some(false)
    } else {
        parse_number(value).map(|number| number != 0)
    }
}

fn format_range(range: &RangeInclusive<u32>) -> String {
    if range.start() == range.end() {
        range.start().to_string()
    } else {
        format!("{}-{}", range.start(), range.end())
    }
}

fn format_timer(range: Option<&RangeInclusive<u32>>) -> Option<String> {
    configured_range(range).map(|(start, end)| format_range(&(start..=end)))
}

fn format_signature(packet: &SignaturePacket) -> String {
    packet
        .tags()
        .iter()
        .map(|tag| match tag {
            SignatureTag::Bytes(bytes) => format!("<b 0x{}>", hex::encode(bytes)),
            SignatureTag::Timestamp => "<t>".to_owned(),
            SignatureTag::Random(len) => format!("<r {len}>"),
            SignatureTag::Letters(len) => format!("<rc {len}>"),
            SignatureTag::Digits(len) => format!("<rd {len}>"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::{Headers, Junk, Padding, Timers};
    use super::*;

    /// Every stored setting, each with a value of its own, in canonical form.
    const EVERY: &str = "\
Jc = 4
Jmin = 10
Jmax = 50
S1 = 15
S2 = 33
S3 = 47
S4 = 60
H1 = 100000-199999
H2 = 200000
H3 = 300000-399999
H4 = 4000000000-4294967295
I1 = <r 2><b 0x00af><t>
I2 = <rc 3>
I3 = <rd 4>
I4 = <t>
I5 = <b 0xff>
RekeyAfterTime = 100-120
RekeyTimeout = 3-7
RejectAfterTime = 150-180
KeepaliveTimeout = 0-15
MaxHandshakeAttempts = 15
RandomTrailers = on
";

    fn every() -> AmneziaConfig {
        AmneziaConfig {
            junk: Junk {
                count: 4,
                min: 10,
                max: 50,
            },
            padding: Padding {
                init: 15,
                response: 33,
                cookie: 47,
                transport: 60,
            },
            headers: Headers {
                init: 100_000..=199_999,
                response: 200_000..=200_000,
                cookie: 300_000..=399_999,
                transport: 4_000_000_000..=u32::MAX,
            },
            signatures: ["<r 2><b 0x00af><t>", "<rc 3>", "<rd 4>", "<t>", "<b 0xff>"]
                .map(|spec| SignaturePacket::parse(spec).unwrap()),
            random_trailers: true,
            timers: Timers {
                rekey_after: Some(100..=120),
                rekey_timeout: Some(3..=7),
                reject_after: Some(150..=180),
                keepalive_timeout: Some(0..=15),
                handshake_attempts: Some(15..=15),
            },
        }
    }

    fn read(parameter: Parameter, value: &str) -> Result<AmneziaConfig, TextError> {
        let mut reader = ParameterReader::default();
        reader.read(parameter, value)?;
        Ok(reader.finish())
    }

    #[test]
    fn every_setting_is_read_and_written_exactly() {
        assert!(AmneziaConfig::from_text(EVERY).unwrap() == every());
        assert_eq!(every().to_text(), EVERY);
        let named = EVERY.lines().map(|line| line.split_once(" = ").unwrap().0);
        assert!(named.eq(Parameter::ALL[..22].iter().map(|key| key.name())));
        assert_eq!(every().validate(true), Ok(()));
    }

    #[test]
    fn defaults_are_an_empty_text_and_zero_timers_are_unset() {
        assert_eq!(AmneziaConfig::default().to_text(), "");
        assert!(AmneziaConfig::from_text("").unwrap() == AmneziaConfig::default());
        let spelled_out = "Jc = 0\nS4 = 0\nH1 = 1\nH2 = 2-2\nH3 = 3\nH4 = 4\nI1 =\n\
            RekeyTimeout = 0\nRekeyAfterTime = 0-0\nKeepaliveTimeout = (off)\n\
            RandomTrailers = off\nContentPaddingAddition = 10-100\nDisableCookies = on\n";
        let config = AmneziaConfig::from_text(spelled_out).unwrap();
        assert!(config == AmneziaConfig::default());
        let mut zero = AmneziaConfig::default();
        zero.timers.rekey_timeout = Some(0..=0);
        assert_eq!(zero.to_text(), "");
    }

    #[test]
    fn names_ignore_case_and_unknown_names_are_not_found() {
        for parameter in Parameter::ALL {
            let name = parameter.name();
            for name in [name.to_owned(), name.to_lowercase(), name.to_uppercase()] {
                assert_eq!(Parameter::lookup(&name), Some(*parameter));
            }
        }
        for name in ["", "S5", "HeaderProtectionKey", "PrivateKey"] {
            assert_eq!(Parameter::lookup(name), None);
        }
    }

    #[test]
    fn ranges_take_spaces_and_off_but_no_signs_or_reversed_bounds() {
        for (value, expected) in [
            ("25", 25..=25),
            (" 25-35 ", 25..=35),
            ("25 - 35", 25..=35),
            ("0-35", 0..=35),
            ("off", 0..=0),
            ("(OFF)", 0..=0),
            ("4294967295", u32::MAX..=u32::MAX),
        ] {
            assert_eq!(parse_range(value), Some(expected), "{value}");
        }
        for value in [
            "",
            "-",
            "5-",
            "-5",
            "+5",
            "1-2-3",
            "35-25",
            "4294967296",
            "0x10",
            "on",
            "1,2",
        ] {
            assert_eq!(parse_range(value), None, "{value}");
        }
    }

    #[test]
    fn switches_take_on_off_and_numbers() {
        for (value, expected) in [
            ("on", Some(true)),
            ("On", Some(true)),
            ("1", Some(true)),
            ("off", Some(false)),
            ("0", Some(false)),
            ("yes", None),
            ("-1", None),
            ("", None),
        ] {
            assert_eq!(parse_switch(value), expected, "{value}");
        }
    }

    #[test]
    fn invalid_values_are_refused_by_name_only() {
        for (parameter, value) in [
            (Parameter::Jc, "65536"),
            (Parameter::S1, "off"),
            (Parameter::H1, "off"),
            (Parameter::H4, "9-8"),
            (Parameter::I5, "<b 0xSECRET>"),
            (Parameter::RekeyTimeout, "7-3"),
            (Parameter::RandomTrailers, "maybe"),
            (Parameter::ContentPaddingAddition, "100-10"),
            (Parameter::DisableCookies, "maybe"),
        ] {
            let error = read(parameter, value).err().unwrap();
            assert_eq!(error, TextError::Invalid(parameter.name()));
            for shown in [error.to_string(), format!("{error:?}")] {
                assert!(!shown.contains(value), "{}", parameter.name());
            }
        }
    }

    #[test]
    fn stored_text_with_unknown_or_repeated_settings_is_refused() {
        for (text, error) in [
            ("Jc = 4\nS5 = 1\n", TextError::Line(2)),
            ("Jc 4\n", TextError::Line(1)),
            ("Jc = 4\n\nJmin = 1\n", TextError::Line(2)),
            ("HeaderProtectionKey = secret\n", TextError::Line(1)),
            ("Jc = 4\njc = 4\n", TextError::Duplicate("Jc")),
            ("Jc = four\n", TextError::Invalid("Jc")),
        ] {
            assert_eq!(AmneziaConfig::from_text(text).err(), Some(error));
        }
        // An empty value is a missing line, not a first one.
        assert!(AmneziaConfig::from_text("Jc =\nJc = 4\n").is_ok());
    }
}
