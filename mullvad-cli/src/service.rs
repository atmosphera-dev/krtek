//! What to say when nobody answers because Krtek's system service is off.

use mullvad_management_interface::Error as ManagementError;
use std::{fs, io, path::Path};

const SETTINGS: &str = "/etc/krtek/settings.json";

/// The error, or what to do about it if it only means that the service is off.
pub fn explain(error: anyhow::Error) -> anyhow::Error {
    if !is_off(&error) {
        return error;
    }
    anyhow::Error::msg(message(has_lockdown_mode(Path::new(SETTINGS))))
}

/// There is no socket, or only one that a killed service has left.
fn is_off(error: &anyhow::Error) -> bool {
    let is_connection = error.chain().any(|cause| {
        matches!(
            cause.downcast_ref(),
            Some(ManagementError::GrpcTransportError(_))
        )
    });
    let is_unanswered = error.chain().any(|cause| {
        cause.downcast_ref::<io::Error>().is_some_and(|error| {
            matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
            )
        })
    });
    is_connection && is_unanswered
}

fn message(has_lockdown_mode: bool) -> String {
    let mut message = "Krtek's system service is not running. To turn it on:\n    \
        sudo systemctl enable --now krtek-daemon"
        .to_owned();
    if has_lockdown_mode {
        message += "\nLockdown mode is on, so the internet can stay blocked without the service. To \
            unblock it, turn the service on, and then run:\n    krtek lockdown-mode set off";
    }
    message
}

/// Everybody can read these settings. In doubt it is off.
fn has_lockdown_mode(settings: &Path) -> bool {
    let settings = fs::read(settings).ok();
    let settings = settings.and_then(|bytes| serde_json::from_slice(&bytes).ok());
    settings.is_some_and(|settings: serde_json::Value| settings["lockdown_mode"] == true)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file of the user's can be missing, too. The package tests turn the service off.
    #[test]
    fn other_errors_stay_as_they_are() {
        let missing = anyhow::Error::new(io::Error::from(io::ErrorKind::NotFound));
        let missing = missing.context("Failed to read the configuration");
        assert!(!is_off(&missing));
        assert_eq!(
            explain(missing).to_string(),
            "Failed to read the configuration"
        );
    }

    #[test]
    fn lockdown_mode_is_a_reason_only_if_it_is_on() {
        let settings = std::env::temp_dir().join(format!("cli-settings-{}", std::process::id()));
        for (contents, expected) in [
            (r#"{"lockdown_mode": true}"#, true),
            (r#"{"lockdown_mode": false}"#, false),
            ("{}", false),
            ("damaged", false),
        ] {
            fs::write(&settings, contents).unwrap();
            assert_eq!(has_lockdown_mode(&settings), expected, "{contents}");
        }
        fs::remove_file(&settings).unwrap();
        assert!(!has_lockdown_mode(&settings));
        assert!(message(true).contains("krtek lockdown-mode set off"));
        assert!(!message(false).contains("ockdown"));
    }
}
