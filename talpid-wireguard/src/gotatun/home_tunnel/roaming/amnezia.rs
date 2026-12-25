use std::{ops::RangeInclusive, sync::Arc, time::Duration};

use gotatun::noise::TimerParams;
use talpid_types::net::{
    amnezia::{AmneziaConfig, ConfigError, HeaderProtectionKey, Timers, configured_range},
    wireguard::PublicKey,
};
use tunnel_obfuscation::amnezia::Codec;

/// The random delay AmneziaWG and GotaTun add to both handshake timers.
const JITTER: Duration = Duration::from_millis(333);

/// Validated AmneziaWG settings of the Home peer. Deliberately not `Debug`.
#[derive(Clone)]
pub struct Amnezia {
    config: AmneziaConfig,
    header_key: Option<HeaderProtectionKey>,
}

impl Amnezia {
    /// Validate the settings. Errors name the rejected field, never its value.
    pub fn new(
        config: AmneziaConfig,
        header_key: Option<HeaderProtectionKey>,
    ) -> Result<Self, ConfigError> {
        config.validate(header_key.is_some())?;
        Ok(Self { config, header_key })
    }

    /// A codec holds the cookie of one server socket, so every attempt needs a new one.
    pub(super) fn codec(
        &self,
        own: &PublicKey,
        peer: &PublicKey,
    ) -> Result<Arc<Codec>, ConfigError> {
        Codec::new(self.config.clone(), self.header_key.clone(), own, peer).map(Arc::new)
    }

    /// Bytes added in front of every data packet (S4).
    pub(super) fn transport_padding(&self) -> u16 {
        u16::try_from(self.config.padding.transport).unwrap_or(u16::MAX)
    }

    pub(super) fn timer_params(&self) -> TimerParams {
        timer_params(&self.config.timers)
    }
}

fn seconds(range: Option<&RangeInclusive<u32>>, default: u32) -> (Duration, Duration) {
    let (lower, upper) = configured_range(range).unwrap_or((default, default));
    (
        Duration::from_secs(lower.into()),
        Duration::from_secs(upper.into()),
    )
}

/// Map the timers as amneziawg-go does. The peer may stay silent for its longest keepalive
/// timeout, so a new handshake waits for the upper bound of that range.
fn timer_params(timers: &Timers) -> TimerParams {
    let keepalive = seconds(timers.keepalive_timeout.as_ref(), 10);
    let rekey = seconds(timers.rekey_timeout.as_ref(), 5);
    let after = seconds(timers.rekey_after.as_ref(), 120);
    TimerParams {
        keepalive_timeout: keepalive.0..=keepalive.1,
        rekey_timeout: rekey.0..=rekey.1 + JITTER,
        new_handshake_timeout: keepalive.1 + rekey.0..=keepalive.1 + rekey.1 + JITTER,
        rekey_after_time: after.0..=after.1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use talpid_types::net::amnezia::Padding;

    fn amnezia(config: AmneziaConfig) -> Amnezia {
        Amnezia::new(config, None).ok().unwrap()
    }

    fn padded(transport: usize) -> AmneziaConfig {
        AmneziaConfig {
            padding: Padding {
                transport,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    #[test]
    fn amnezia_rejects_invalid_settings_by_field_name() {
        let error = Amnezia::new(padded(845), None).err().unwrap();
        assert_eq!(error, ConfigError::TooLarge("S4"));
        assert!(!error.to_string().contains("845"));
        let key = HeaderProtectionKey::new([7; 32]);
        assert_eq!(
            Amnezia::new(padded(60), key).err(),
            Some(ConfigError::MissingNoncePadding("S1"))
        );
        assert_eq!(amnezia(padded(60)).transport_padding(), 60);
    }

    #[test]
    fn amnezia_unset_and_zero_timers_match_gotatun_defaults() {
        assert_eq!(
            amnezia(AmneziaConfig::default()).timer_params(),
            TimerParams::default()
        );
        let zero = Some(0..=0);
        let timers = Timers {
            rekey_after: zero.clone(),
            rekey_timeout: zero.clone(),
            keepalive_timeout: zero,
            ..Default::default()
        };
        assert_eq!(timer_params(&timers), TimerParams::default());
    }

    #[test]
    fn amnezia_timers_map_seconds_and_jitter() {
        let timers = Timers {
            keepalive_timeout: Some(5..=15),
            rekey_timeout: Some(3..=7),
            rekey_after: Some(100..=120),
            ..Default::default()
        };
        let millis = Duration::from_millis;
        assert_eq!(
            timer_params(&timers),
            TimerParams {
                keepalive_timeout: millis(5_000)..=millis(15_000),
                rekey_timeout: millis(3_000)..=millis(7_333),
                new_handshake_timeout: millis(18_000)..=millis(22_333),
                rekey_after_time: millis(100_000)..=millis(120_000),
            }
        );
        assert_eq!(
            seconds(Some(&(0..=5)), 10),
            (Duration::ZERO, Duration::from_secs(5))
        );
    }
}
