use std::cmp::Ordering;
use std::fmt::Display;
use std::str::FromStr;
use std::sync::LazyLock;

use regex_lite::Regex;

/// The Mullvad VPN app product version
#[cfg(has_version)]
pub const VERSION: &str = include_str!(concat!(env!("OUT_DIR"), "/product-version.txt"));

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Version {
    pub year: u32,
    pub incremental: u32,
    /// The third component of a SemVer version; absent in Mullvad CalVer.
    pub patch: Option<u32>,
    /// A version can have an optional pre-stable type, e.g. alpha or beta.
    pub pre_stable: Option<PreStableType>,
    /// All versions may have an optional -dev-[commit hash] suffix.
    pub dev: Option<Hash>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Hash(String);

impl Display for Hash {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub enum PreStableType {
    Alpha(u32),
    Beta(u32),
}

impl Ord for PreStableType {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (PreStableType::Alpha(a), PreStableType::Alpha(b)) => a.cmp(b),
            (PreStableType::Beta(a), PreStableType::Beta(b)) => a.cmp(b),
            (PreStableType::Alpha(_), PreStableType::Beta(_)) => Ordering::Less,
            (PreStableType::Beta(_), PreStableType::Alpha(_)) => Ordering::Greater,
        }
    }
}

impl PartialOrd for PreStableType {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Version {
    /// Returns true if this version is a stable version.
    pub const fn is_stable(&self) -> bool {
        self.pre_stable.is_none() && !self.is_dev()
    }

    /// Returns true if this version is a beta version.
    pub const fn is_beta(&self) -> bool {
        matches!(self.pre_stable, Some(PreStableType::Beta(_)))
    }

    /// Returns true if this version has a -dev suffix, e.g. 2025.2-beta1-dev-123abc
    pub const fn is_dev(&self) -> bool {
        self.dev.is_some()
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        let type_ordering = match (&self.pre_stable, &other.pre_stable) {
            (None, None) => Ordering::Equal,
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (Some(self_pre_stable), Some(other_pre_stable)) => {
                self_pre_stable.cmp(other_pre_stable)
            }
        };

        // The dev vs non-dev ordering.
        let dev_ordering = match (&self.dev, &other.dev) {
            // All else being equal, a dev version is greater than a non-dev version
            (Some(_), None) => Some(Ordering::Greater),
            (None, Some(_)) => Some(Ordering::Less),

            // Dev-suffixes are not ordered, but they can be equal.
            (Some(a), Some(b)) if a != b => None,
            (Some(_), Some(_)) => Some(Ordering::Equal),

            (None, None) => Some(Ordering::Equal),
        };

        let release_ordering = (self.year.cmp(&other.year))
            .then(self.incremental.cmp(&other.incremental))
            .then(self.patch.cmp(&other.patch))
            .then(type_ordering);

        match release_ordering {
            Ordering::Equal => dev_ordering,
            _ => Some(release_ordering),
        }
    }
}

impl Display for Version {
    /// Format either YYYY.N or X.Y.Z with any pre-stable and dev suffixes.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Version {
            year,
            incremental,
            patch,
            pre_stable,
            dev,
        } = &self;

        write!(f, "{year}.{incremental}")?;
        if let Some(patch) = patch {
            write!(f, ".{patch}")?;
        }

        match pre_stable {
            Some(PreStableType::Alpha(version)) => write!(f, "-alpha{version}")?,
            Some(PreStableType::Beta(version)) => write!(f, "-beta{version}")?,
            None => (),
        };

        if let Some(commit_hash) = dev {
            write!(f, "-dev-{commit_hash}")?;
        }

        Ok(())
    }
}

static VERSION_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?x)                                     # enable insignificant whitespace mode
                ^(?:
                  (?<year>\d{4})\.(?<incremental>[1-9]\d?) |
                  (?<major>[0-9]|[12][0-9])\.(?<minor>0|[1-9][0-9]?)\.(?<patch>0|[1-9][0-9]?)
                )
                (?:                                # (optional) alpha or beta
                  -alpha(?<alpha>[1-9]\d?\d?)|
                  -beta(?<beta>[1-9]\d?\d?)
                )?
                (?:
                  -dev-(?<dev>[0-9a-f]+)
                )?$
                ",
    )
    .unwrap()
});

impl FromStr for Version {
    type Err = String;

    fn from_str(version: &str) -> Result<Self, Self::Err> {
        parse_semver_or_calver(version)
    }
}

fn parse_semver_or_calver(version: &str) -> Result<Version, String> {
    let captures = VERSION_REGEX
        .captures(version)
        .ok_or_else(|| format!("Version does not match expected format: {version}"))?;
    let number = |name| {
        captures
            .name(name)
            .map(|part| part.as_str().parse().unwrap())
    };

    Ok(Version {
        year: number("year").or_else(|| number("major")).unwrap(),
        incremental: number("incremental").or_else(|| number("minor")).unwrap(),
        patch: number("patch"),
        pre_stable: number("alpha")
            .map(PreStableType::Alpha)
            .or_else(|| number("beta").map(PreStableType::Beta)),
        dev: captures
            .name("dev")
            .map(|part| Hash(part.as_str().to_owned())),
    })
}

#[cfg(feature = "serde")]
impl<'de> serde::Deserialize<'de> for Version {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let s = String::deserialize(deserializer)?;
        FromStr::from_str(&s).map_err(serde::de::Error::custom)
    }
}

#[cfg(feature = "serde")]
impl serde::Serialize for Version {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}

#[cfg(feature = "arbitrary")]
pub mod arbitrary {
    use super::*;

    use prop::option;
    use prop::string;
    use proptest::prelude::*;

    prop_compose! {
        /// Generate an arbitrary [Version].
        pub fn arb_version()
            (release in arb_release(), pre_stable in option::of(arb_pre_stable()), dev in option::of(arb_hash()))
            -> Version {
                let (year, incremental, patch) = release;
                Version { year, incremental, patch, pre_stable, dev }
        }
    }

    fn arb_release() -> impl Strategy<Value = (u32, u32, Option<u32>)> {
        prop_oneof![
            (arb_year(), arb_incremental()).prop_map(|(year, incremental)| (
                year,
                incremental,
                None
            )),
            (0u32..30, 0u32..100, 0u32..100).prop_map(|(major, minor, patch)| (
                major,
                minor,
                Some(patch)
            )),
        ]
    }

    /// Generate an arbitrary Mullvad App version year.
    fn arb_year() -> impl Strategy<Value = u32> {
        1000u32..=9999
    }

    /// Generate an arbitrary Mullvad App version incremental number.
    fn arb_incremental() -> impl Strategy<Value = u32> {
        1u32..=99
    }

    /// Generate an arbitrary Mullvad App version pre-stable type.
    fn arb_pre_stable() -> impl Strategy<Value = PreStableType> {
        let alpha = |number| Just(PreStableType::Alpha(number));
        let beta = |number| Just(PreStableType::Beta(number));
        (1u32..999).prop_flat_map(move |number| prop_oneof![alpha(number), beta(number)])
    }

    /// Generate an arbitrary git short-hash.
    fn arb_hash() -> impl Strategy<Value = Hash> {
        string::string_regex("([0-9a-f]+)").unwrap().prop_map(Hash)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use arbitrary::arb_version;
    use proptest::prelude::*;

    // Helper to parse a version string
    fn parse(version: &str) -> Version {
        version.parse().unwrap()
    }

    #[test]
    fn test_product_version() {
        parse(VERSION);
    }

    #[test]
    fn test_version_ordering() {
        // Test year comparison
        assert!(parse("2022.1") > parse("2021.1"),);

        // Test incremental comparison
        assert!(parse("2021.2") > parse("2021.1"),);

        // Test stable vs pre-release
        assert!(parse("2021.1") > parse("2021.1-beta1"),);
        assert!(parse("2021.1") > parse("2021.1-alpha1"),);

        // Test beta vs alpha
        assert!(parse("2021.1-beta1") > parse("2021.1-alpha1"),);
        assert!(parse("2021.1-beta1") > parse("2021.1-alpha2"),);
        assert!(parse("2021.2-alpha1") > parse("2021.1-beta2"),);

        // Test version numbers within same type
        assert!(parse("2021.1-beta2") > parse("2021.1-beta1"),);
        assert!(parse("2021.1-alpha2") > parse("2021.1-alpha1"),);

        // Test dev versions
        assert!(parse("2021.1-dev-abc") > parse("2021.1"),);
        assert!(parse("2021.2") > parse("2021.1-dev-abc"),);
        assert!(parse("2021.1-dev-abc") > parse("2021.1-beta1"),);
        assert!(parse("2021.1-dev-abc") > parse("2021.1-alpha1"),);
        assert!(parse("2025.1-dev-abc") > parse("2025.1-beta1-dev-abc"),);
        assert!(parse("2025.1-dev-abc") > parse("2025.1-beta2-dev-abc"),);
        assert!(parse("2025.1-dev-abc") > parse("2025.1-alpha2-dev-abc"),);
        assert!(parse("2025.1-beta1-dev-abc") > parse("2025.1-alpha7-dev-abc"),);
        assert!(parse("2025.2-alpha1-dev-abc") > parse("2025.1-beta7-dev-abc"),);

        // Test version equality
        assert_eq!(parse("2021.1"), parse("2021.1"));
        assert_eq!(parse("2021.1-beta1"), parse("2021.1-beta1"));
        assert_eq!(parse("2021.1-alpha7"), parse("2021.1-alpha7"));
        assert_eq!(parse("2021.1-dev-abc123"), parse("2021.1-dev-abc123"));
        assert_ne!(parse("2021.1-dev-abc123"), parse("2021.1-dev-def123"));
    }

    #[test]
    fn test_version_ordering_and_equality() {
        let v = parse("2021.3");

        // A version is equal to itself
        assert_eq!(v, v);
        assert_eq!(v.partial_cmp(&v), Some(Ordering::Equal));
    }

    #[test]
    fn test_version_ordering_and_equality_dev() {
        let v1 = parse("2021.3-dev-abc");
        let v2 = parse("2021.3-dev-def");

        // A dev version is equal to itself
        assert_eq!(v1, v1);
        assert_eq!(v1.partial_cmp(&v1), Some(Ordering::Equal));

        // Equal down to the dev suffix are not equal, and has no ordering
        assert_ne!(v1, v2);
        assert!(v1.partial_cmp(&v2).is_none());
    }

    #[test]
    fn test_parse() {
        assert_eq!(
            parse("2021.34"),
            Version {
                year: 2021,
                incremental: 34,
                patch: None,
                pre_stable: None,
                dev: None,
            }
        );
    }

    #[test]
    fn test_parse_with_alpha() {
        assert_eq!(
            parse("2023.1-alpha77"),
            Version {
                year: 2023,
                incremental: 1,
                patch: None,
                pre_stable: Some(PreStableType::Alpha(77)),
                dev: None,
            }
        );

        assert_eq!(
            parse("2021.34-alpha777"),
            Version {
                year: 2021,
                incremental: 34,
                patch: None,
                pre_stable: Some(PreStableType::Alpha(777)),
                dev: None,
            }
        );
    }

    #[test]
    fn test_parse_with_beta() {
        assert_eq!(
            parse("2021.34-beta5"),
            Version {
                year: 2021,
                incremental: 34,
                patch: None,
                pre_stable: Some(PreStableType::Beta(5)),
                dev: None,
            }
        );

        assert_eq!(
            parse("2021.34-beta453"),
            Version {
                year: 2021,
                incremental: 34,
                patch: None,
                pre_stable: Some(PreStableType::Beta(453)),
                dev: None,
            }
        );
    }

    #[test]
    fn test_parse_with_dev() {
        assert_eq!(
            parse("2021.34-dev-0b60e4d87"),
            Version {
                year: 2021,
                incremental: 34,
                patch: None,
                pre_stable: None,
                dev: Some(Hash("0b60e4d87".to_string())),
            }
        );
    }

    #[test]
    fn test_parse_both_beta_and_dev() {
        assert_eq!(
            parse("2024.8-beta1-dev-e5483d"),
            Version {
                year: 2024,
                incremental: 8,
                patch: None,
                pre_stable: Some(PreStableType::Beta(1)),
                dev: Some(Hash("e5483d".to_string())),
            }
        );
    }

    #[test]
    fn test_returns_error_on_invalid_version() {
        assert!("2021".parse::<Version>().is_err());
        assert!("not-a-version".parse::<Version>().is_err());
        assert!("prefix2025.1".parse::<Version>().is_err());
        assert!("".parse::<Version>().is_err());
    }

    #[test]
    fn test_returns_error_on_invalid_incremental() {
        assert!("2021.2a".parse::<Version>().is_err());
    }

    #[test]
    fn test_returns_error_on_invalid_version_type() {
        assert!("2021.2-omega".parse::<Version>().is_err());
    }

    #[test]
    fn test_returns_error_on_invalid_version_type_number() {
        assert!("2021.1-beta001".parse::<Version>().is_err());
    }

    #[test]
    fn test_returns_error_on_alpha_and_beta_in_same_version() {
        assert!("2021.1-beta5-alpha2".parse::<Version>().is_err());
    }

    #[test]
    fn test_returns_error_on_dev_without_commit_hash() {
        assert!("2021.1-dev".parse::<Version>().is_err())
    }

    #[test]
    fn test_parse_semver() {
        assert_eq!(
            parse("0.1.0-beta2-dev-e5483d"),
            Version {
                year: 0,
                incremental: 1,
                patch: Some(0),
                pre_stable: Some(PreStableType::Beta(2)),
                dev: Some(Hash("e5483d".to_owned())),
            }
        );
        assert_eq!(parse("29.99.99").patch, Some(99));
        assert_eq!(parse("0.0.0").patch, Some(0));
    }

    #[test]
    fn test_reject_invalid_semver() {
        for version in [
            "0.1",
            "00.1.0",
            "0.01.0",
            "0.1.00",
            "30.0.0",
            "0.100.0",
            "0.1.100",
            "2026.12.0",
            "0.1.0-dev-ABC",
            "0.1.0-alpha001",
        ] {
            assert!(version.parse::<Version>().is_err(), "{version}");
        }
    }

    #[test]
    fn test_semver_ordering() {
        assert!(parse("0.1.0-alpha1") < parse("0.1.0-beta1"));
        assert!(parse("0.1.0-beta1") < parse("0.1.0"));
        assert!(parse("0.1.0") < parse("0.1.0-dev-abc"));
        assert!(parse("0.1.0-dev-abc") < parse("0.1.1-alpha1"));
        assert!(parse("0.1.99") < parse("0.2.0"));
        assert!(parse("0.99.99") < parse("1.0.0"));
        assert!(
            parse("0.1.0-dev-abc")
                .partial_cmp(&parse("0.1.0-dev-def"))
                .is_none()
        );
    }

    #[test]
    fn test_version_display() {
        let assert_same_display = |version: &str| {
            let parsed = Version::from_str(version).unwrap();
            assert_eq!(parsed.to_string(), version);
        };

        assert_same_display("2024.8-beta1-dev-e5483d");
        assert_same_display("2024.8-beta1");
        assert_same_display("2024.8-alpha77-dev-85483d");
        assert_same_display("2024.12");
        assert_same_display("2045.2-dev-123");
        assert_same_display("0.1.0");
        assert_same_display("0.1.0-alpha1");
        assert_same_display("0.1.0-beta2-dev-e5483d");
        assert_same_display("0.1.0-dev-123");
    }

    proptest! {
        #[test]
        fn parse_all_version_numbers(version in arb_version()) {
            assert_eq!(parse(&version.to_string()), version);
        }
    }
}

#[cfg(test)]
#[path = "release_tags.rs"]
mod release_tags;
