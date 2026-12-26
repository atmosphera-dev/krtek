//! Detects Mullvad's own VPN app.
//!
//! Krtek and Mullvad VPN use the same names in the kernel (tunnel interface, routing table,
//! firewall mark, cgroup), so only one of them can run at a time. Krtek is the one that steps
//! back. It only asks systemd about Mullvad's service and never contacts, changes or stops it.
//!
//! The firewall tables are separate. Krtek looks whether Mullvad's exists, and never changes it.

use std::{ffi::CStr, process::Command};

use talpid_core::firewall::{self, linux::Firewall};
use talpid_error::ErrorExt;

const SERVICE: &str = "mullvad-daemon.service";
const FIREWALL_TABLE: &CStr = c"mullvad";

/// Exit code when Mullvad is in the way. The systemd units use it to not try again.
pub const CONFLICT_EXIT_CODE: i32 = 3;

pub const CONFLICT_MESSAGE: &str = "Mullvad VPN's service is running or starts with the computer. \
    Krtek can't run at the same time and will not start.";

const LEFTOVER_FIREWALL_MESSAGE: &str = "Mullvad VPN is not running, but its firewall rules are \
    still in place (nftables table \"mullvad\"). They can block Krtek and the whole internet \
    connection. Krtek leaves them alone. To remove them, stop Krtek and start Mullvad VPN, then \
    turn off its Lockdown mode and disconnect it.";

/// Whether Mullvad's service is running, or is about to.
pub fn is_running() -> bool {
    ask_systemd("is-active").is_some_and(|state| is_running_state(&state))
}

/// Whether Mullvad's service is started when the computer boots.
pub fn starts_at_boot() -> bool {
    ask_systemd("is-enabled").is_some_and(|state| state == "enabled")
}

/// Say so in the log if a stopped Mullvad has left its firewall rules up.
///
/// They apply on top of Krtek's, so nothing gets through that Mullvad blocks. They may be there on
/// purpose, and are not Krtek's to remove.
pub fn log_leftover_firewall() {
    if let Some(message) = leftover_firewall_message(Firewall::table_exists(FIREWALL_TABLE)) {
        log::warn!("{message}");
    }
}

fn leftover_firewall_message(table_exists: Result<bool, firewall::Error>) -> Option<String> {
    match table_exists {
        Ok(true) => Some(LEFTOVER_FIREWALL_MESSAGE.to_owned()),
        Ok(false) => None,
        Err(error) => {
            Some(error.display_chain_with_msg("Failed to look for Mullvad VPN's firewall rules"))
        }
    }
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
    use super::{is_running_state, leftover_firewall_message};
    use talpid_core::firewall;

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

    #[test]
    fn only_leftover_rules_are_reported() {
        let message = leftover_firewall_message(Ok(true)).unwrap();
        assert!(message.contains("nftables table \"mullvad\""), "{message}");
        assert_eq!(leftover_firewall_message(Ok(false)), None);
    }

    #[test]
    fn not_knowing_about_leftover_rules_is_reported() {
        let error = firewall::Error::NetfilterTableNotSetError;
        let message = leftover_firewall_message(Err(error)).unwrap();
        assert!(
            message.starts_with("Error: Failed to look for"),
            "{message}"
        );
    }
}
