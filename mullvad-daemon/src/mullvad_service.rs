//! Detects Mullvad's own VPN app.
//!
//! Krtek and Mullvad VPN use the same names in the kernel (firewall table, tunnel interface,
//! routing table), so only one of them can run at a time. Krtek is the one that steps back. It
//! only asks systemd about Mullvad's service and never contacts, changes or stops it.

use std::{fs, path::Path, process::Command};

const SERVICE: &str = "mullvad-daemon.service";
const UNIT_PATH: &str = "/usr/lib/systemd/system/mullvad-daemon.service";

/// Exists while the firewall rules may be Krtek's. Like the rules, it is gone after a reboot.
const FIREWALL_CLAIM_PATH: &str = "/run/krtek-firewall";

/// Exit code when Mullvad is in the way. The systemd units use it to not try again.
pub const CONFLICT_EXIT_CODE: i32 = 3;

pub const CONFLICT_MESSAGE: &str = "Mullvad VPN's service is running or starts with the computer. \
    Krtek can't run at the same time and will not start.";

/// Whether Mullvad's service is running, or is about to.
pub fn is_running() -> bool {
    ask_systemd("is-active").is_some_and(|state| is_running_state(&state))
}

/// Whether Mullvad's service is started when the computer boots.
pub fn starts_at_boot() -> bool {
    ask_systemd("is-enabled").is_some_and(|state| state == "enabled")
}

/// Remember that Krtek is about to replace whatever is in the firewall table.
///
/// Mullvad replaces the table in turn when it starts, without telling anyone. So keep the time of
/// Mullvad's last start. As long as that stays the same, the rules are still Krtek's.
pub fn claim_firewall() {
    if let Err(error) = fs::write(FIREWALL_CLAIM_PATH, last_start().unwrap_or_default()) {
        eprintln!("Failed to write {FIREWALL_CLAIM_PATH}: {error}");
    }
}

/// Whether the rules in the firewall table can be removed without taking them from Mullvad.
pub fn krtek_owns_firewall() -> bool {
    !Path::new(UNIT_PATH).exists()
        || is_claim_valid(
            fs::read_to_string(FIREWALL_CLAIM_PATH).ok().as_deref(),
            last_start().as_deref(),
        )
}

/// `claim` is the time of Mullvad's last start when Krtek took over, if it did since the computer
/// was started. systemd forgets the time, and answers 0, if the service is stopped and disabled.
fn is_claim_valid(claim: Option<&str>, last_start: Option<&str>) -> bool {
    match (claim, last_start) {
        (None, _) => false,
        (Some(_), None | Some("0")) => true,
        (Some(claim), Some(last_start)) => claim == last_start,
    }
}

fn last_start() -> Option<String> {
    systemctl(&[
        "show",
        "--value",
        "--property=ActiveEnterTimestampMonotonic",
        SERVICE,
    ])
}

fn ask_systemd(question: &str) -> Option<String> {
    systemctl(&[question, SERVICE])
}

/// Returns the output only. The exit code just says yes or no, but the state is needed to notice a
/// service which is starting, or waiting to be restarted.
fn systemctl(args: &[&str]) -> Option<String> {
    let output = Command::new("systemctl").args(args).output().ok()?;
    Some(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn is_running_state(state: &str) -> bool {
    matches!(
        state,
        "active" | "activating" | "reloading" | "refreshing" | "deactivating"
    )
}

#[cfg(test)]
mod tests {
    use super::{is_claim_valid, is_running_state};

    #[test]
    fn a_starting_or_stopping_service_counts_as_running() {
        for state in ["active", "activating", "reloading", "deactivating"] {
            assert!(is_running_state(state), "{state}");
        }
    }

    #[test]
    fn rules_are_krteks_until_mullvad_starts_again() {
        // Mullvad has not run, or last ran before Krtek took over
        assert!(is_claim_valid(Some("0"), Some("0")));
        assert!(is_claim_valid(Some("123"), Some("123")));
        // Mullvad was turned off for good, so systemd has forgotten about it
        assert!(is_claim_valid(Some("123"), Some("0")));
        assert!(is_claim_valid(Some("123"), None));

        assert!(!is_claim_valid(Some("0"), Some("456")));
        assert!(!is_claim_valid(Some("123"), Some("456")));
    }

    #[test]
    fn rules_are_not_krteks_if_it_never_ran() {
        assert!(!is_claim_valid(None, Some("0")));
        assert!(!is_claim_valid(None, Some("123")));
        assert!(!is_claim_valid(None, None));
    }

    #[test]
    fn a_stopped_or_missing_service_does_not() {
        for state in ["inactive", "failed", "unknown", ""] {
            assert!(!is_running_state(state), "{state}");
        }
    }
}
