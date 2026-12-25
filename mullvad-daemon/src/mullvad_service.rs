//! Detects Mullvad's own VPN app.
//!
//! Krtek and Mullvad VPN use the same names in the kernel (tunnel interface, routing table,
//! firewall mark, cgroup), so only one of them can run at a time. Krtek is the one that steps
//! back. It only asks systemd about Mullvad's service and never contacts, changes or stops it.
//!
//! The firewall tables are separate, and Krtek never changes Mullvad's.

use std::process::Command;

const SERVICE: &str = "mullvad-daemon.service";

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

/// Returns the output only. The exit code just says yes or no, but the state is needed to notice a
/// service which is starting, or waiting to be restarted.
fn ask_systemd(question: &str) -> Option<String> {
    let output = Command::new("systemctl")
        .args([question, SERVICE])
        .output()
        .ok()?;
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
    use super::is_running_state;

    #[test]
    fn a_starting_or_stopping_service_counts_as_running() {
        for state in ["active", "activating", "reloading", "deactivating"] {
            assert!(is_running_state(state), "{state}");
        }
    }

    #[test]
    fn a_stopped_or_missing_service_does_not() {
        for state in ["inactive", "failed", "unknown", ""] {
            assert!(!is_running_state(state), "{state}");
        }
    }
}
