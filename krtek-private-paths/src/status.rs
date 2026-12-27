use mullvad_types::settings::local_network_access::status::{
    ForwardingAvailability, LocalNetworkStatus,
};

/// State of whatever captures and forwards Local packets.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OwnerState {
    Running,
    Stopped,
    Failed,
}

/// `ranges_to_hold` counts WireGuard ranges too: a failure concerns them even
/// when there is no Local rule.
pub fn availability(
    platform_supported: bool,
    ranges_to_hold: bool,
    rules_on: bool,
    has_routes: bool,
    endpoint: bool,
    owner: Option<OwnerState>,
    last_start_failed: bool,
) -> ForwardingAvailability {
    use ForwardingAvailability::*;
    if !platform_supported {
        NotAvailable
    } else if ranges_to_hold && (last_start_failed || owner == Some(OwnerState::Failed)) {
        Failed
    } else if !rules_on || !has_routes {
        Off
    } else if endpoint && owner == Some(OwnerState::Running) {
        Active
    } else {
        PausedWhileConnected
    }
}

/// Store and return a sample only if it differs from the current one. Its
/// revision is then one higher.
pub fn publish_status(
    current: &mut LocalNetworkStatus,
    mut sample: LocalNetworkStatus,
) -> Option<LocalNetworkStatus> {
    sample.revision = current.revision;
    if sample == *current {
        return None;
    }
    sample.revision = sample
        .revision
        .checked_add(1)
        .expect("local status revision exhausted");
    *current = sample.clone();
    Some(sample)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mullvad_types::settings::local_network_access::LocalNetworkAccess;

    #[test]
    fn availability_reports_the_first_reason_that_applies() {
        use ForwardingAvailability::*;
        let running = Some(OwnerState::Running);
        let failed = Some(OwnerState::Failed);
        for (facts, expected) in [
            ((false, true, true, true, true, running, true), NotAvailable),
            // Nothing to hold: an old failure concerns no range.
            ((true, false, false, true, true, failed, true), Off),
            ((true, false, true, false, true, failed, true), Off),
            // WireGuard ranges only.
            ((true, true, false, false, true, running, false), Off),
            ((true, true, false, false, true, running, true), Failed),
            ((true, true, true, false, true, failed, false), Failed),
            ((true, true, true, true, true, running, true), Failed),
            ((true, true, true, true, true, failed, false), Failed),
            ((true, true, true, true, true, running, false), Active),
            (
                (true, true, true, true, false, running, false),
                PausedWhileConnected,
            ),
            (
                (
                    true,
                    true,
                    true,
                    true,
                    true,
                    Some(OwnerState::Stopped),
                    false,
                ),
                PausedWhileConnected,
            ),
            (
                (true, true, true, true, true, None, false),
                PausedWhileConnected,
            ),
        ] {
            let (supported, ranges, rules, routes, endpoint, owner, start_failed) = facts;
            assert_eq!(
                availability(
                    supported,
                    ranges,
                    rules,
                    routes,
                    endpoint,
                    owner,
                    start_failed
                ),
                expected,
                "{facts:?}"
            );
        }
    }

    #[test]
    fn only_a_changed_status_gets_a_new_revision() {
        let sample = LocalNetworkStatus::from_observation(&LocalNetworkAccess::default(), None);
        let mut current = sample.clone();
        current.revision = 7;
        assert_eq!(publish_status(&mut current, sample.clone()), None);
        assert_eq!(current.revision, 7);

        let mut changed = sample;
        changed.observer_available = true;
        let published = publish_status(&mut current, changed).unwrap();
        assert_eq!(published.revision, 8);
        assert!(published.observer_available);
        assert_eq!(current, published);
    }
}
