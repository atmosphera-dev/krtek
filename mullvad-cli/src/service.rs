//! What to say when nobody answers because Krtek's system service is off.

use mullvad_management_interface::{Error as ManagementError, MullvadProxyClient};
use std::{fs, io, path::Path, process::Command, time::Duration};

const SETTINGS: &str = "/etc/krtek/settings.json";

/// The error, or what to do about it if it only means that the service is off.
pub fn explain(error: anyhow::Error) -> anyhow::Error {
    if !is_off(&error) {
        return error;
    }
    let text = match is_failing(&unit_state()) {
        true => FAILING.to_owned(),
        false => message(has_lockdown_mode(Path::new(SETTINGS))),
    };
    anyhow::Error::msg(text)
}

/// Ends when the service is there and doesn't answer. Commands can take long, so it is asked something
/// else beside them.
///
/// Only once, because it takes every question for a sign that somebody uses it. If it hangs later,
/// systemd kills it, and that ends the command.
pub async fn hangs() -> anyhow::Error {
    let is_answered = || async {
        // An error is an answer, too. The command itself reports it.
        if let Ok(mut service) = MullvadProxyClient::new().await {
            let _ = service.get_tunnel_state().await;
        }
    };
    until_no_answer(is_answered).await;
    anyhow::Error::msg(match is_failing(&unit_state()) {
        true => HANGING_AGAIN,
        false => HANGING,
    })
}

async fn until_no_answer<F: Future<Output = ()>>(ask: impl FnOnce() -> F) {
    /// Nearly every command is done by then.
    const PAUSE: Duration = Duration::from_secs(3);
    /// The service can be busy, for example for ten seconds with one encrypted DNS question about a way
    /// to Mullvad's servers.
    const PATIENCE: Duration = Duration::from_secs(12);
    tokio::time::sleep(PAUSE).await;
    if tokio::time::timeout(PATIENCE, ask()).await.is_ok() {
        std::future::pending().await
    }
}

const HANGING: &str = "Krtek's system service does not answer. It is started again by itself after \
    about a minute. To do that now:\n    \
    sudo systemctl restart krtek-daemon\n\
    What is blocked stays blocked meanwhile.";

/// systemd starts it again and again, a minute apart. That never reaches its limit for starts.
const HANGING_AGAIN: &str = "Krtek's system service does not answer, and starting it again has not \
    helped. The network can stay blocked until it works. To see what is wrong:\n    \
    journalctl --unit krtek-daemon\n\
    To get back online without Krtek:\n    \
    sudo systemctl disable --now krtek-daemon\n    \
    sudo /opt/Krtek/resources/krtek-setup reset-firewall";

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

/// Turning the service on doesn't help then. What it has blocked stays blocked, and its block for the
/// startup would come back with every restart of the computer.
const FAILING: &str = "Krtek's system service can't be started. The network can stay blocked until \
    it runs again. To see why it fails:\n    \
    journalctl --unit krtek-daemon\n\
    To get back online without Krtek:\n    \
    sudo systemctl disable --now krtek-daemon\n    \
    sudo /opt/Krtek/resources/krtek-setup reset-firewall";

/// What systemd says about the service. Everybody may ask. Empty without systemd.
fn unit_state() -> String {
    let output = Command::new("systemctl")
        .args(["show", "krtek-daemon"])
        .args(["--property", "ActiveState,NRestarts"])
        .output();
    output.map_or_else(
        |_| String::new(),
        |output| String::from_utf8_lossy(&output.stdout).into_owned(),
    )
}

/// It has given up, or starts again and again. One that has failed once and is starting now is fine.
fn is_failing(state: &str) -> bool {
    const MANY_RESTARTS: u32 = 3;
    let value = |name: &str| {
        let mut lines = state.lines();
        lines.find_map(|line| line.strip_prefix(name)?.strip_prefix('='))
    };
    let restarts = value("NRestarts").and_then(|number| number.parse().ok());
    value("ActiveState") == Some("failed") || restarts.unwrap_or(0) >= MANY_RESTARTS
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

    #[tokio::test(start_paused = true)]
    async fn only_silence_counts_as_hanging() {
        let started = tokio::time::Instant::now();
        until_no_answer(std::future::pending).await;
        assert_eq!(started.elapsed(), Duration::from_secs(15));

        // A command that takes an hour, beside a service that is busy but answers.
        let busy = || tokio::time::sleep(Duration::from_secs(11));
        let hour = tokio::time::timeout(Duration::from_secs(3600), until_no_answer(busy));
        assert!(hour.await.is_err());
        // The package tests run exactly what it says.
        assert_eq!(HANGING.matches("\n    sudo ").count(), 1);
    }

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
    fn a_service_that_fails_again_and_again_is_not_just_off() {
        for (state, expected) in [
            ("ActiveState=failed\nNRestarts=5\n", true),
            ("NRestarts=5\nActiveState=failed\n", true),
            ("ActiveState=failed\nNRestarts=0\n", true),
            // A slow one never reaches systemd's limit.
            ("ActiveState=active\nNRestarts=3\n", true),
            ("ActiveState=activating\nNRestarts=12\n", true),
            ("ActiveState=activating\nNRestarts=1\n", false),
            ("ActiveState=inactive\nNRestarts=0\n", false),
            ("", false),
        ] {
            assert_eq!(is_failing(state), expected, "{state}");
        }
        // The package tests run exactly what it says.
        assert_eq!(FAILING.matches("\n    sudo ").count(), 2);
        let commands = |text: &'static str| text.split_once("without Krtek:").unwrap().1;
        assert_eq!(commands(HANGING_AGAIN), commands(FAILING));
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
