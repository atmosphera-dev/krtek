//! Rules for local networks, and which apps they are for.

use super::{
    BooleanOption,
    split_dns::find_rule,
    wireguard::{change_policy, current_policy, line, list_or_none, wifi_name, wifi_names},
};
use anyhow::{Context, Result, bail};
use clap::Subcommand;
use mullvad_management_interface::MullvadProxyClient;
use mullvad_types::settings::local_network_access::{
    LocalBypassRule, LocalCidr, LocalNetworkAccess, PolicyError,
    status::{
        ForwardingAvailability, InactiveReason, LocalGuard, LocalNetworkStatus, RuleState,
        UnprotectedReason,
    },
};

#[derive(Subcommand, Debug)]
pub enum LocalNetwork {
    /// Show the rules, and which of them are in use
    List,

    /// Add a rule. It is on at once, and works while local rules are turned on
    Add {
        /// Name of the rule
        name: String,

        /// Address ranges, for example 192.168.1.0/24. Only private ones are possible
        #[arg(required = true)]
        ranges: Vec<LocalCidr>,

        /// Name of a Wi-Fi network that the rule is for. Can be repeated. Without it, the rule is
        /// for every network that has the ranges
        #[arg(long)]
        wifi: Vec<String>,
    },

    /// Change a rule. What is not given stays as it is
    Change {
        /// Name or ID of the rule
        rule: String,

        /// The new name
        #[arg(long)]
        name: Option<String>,

        /// Replaces the ranges. Can be repeated
        #[arg(long)]
        range: Vec<LocalCidr>,

        /// Replaces the Wi-Fi networks. Can be repeated
        #[arg(long, conflicts_with = "any_network")]
        wifi: Vec<String>,

        /// The rule is for every network that has the ranges
        #[arg(long)]
        any_network: bool,
    },

    /// Remove a rule
    Remove {
        /// Name or ID of the rule
        rule: String,
    },

    /// Turn local rules on, or only one of them
    On {
        /// Name or ID of the rule
        rule: Option<String>,
    },

    /// Turn local rules off, or only one of them
    Off {
        /// Name or ID of the rule
        rule: Option<String>,
    },

    /// Set whether excluded apps skip local rules and the WireGuard tunnel.
    ///
    /// If not, they can use both while Mullvad is disconnected.
    ExcludedAppsSkip { policy: BooleanOption },
}

impl LocalNetwork {
    pub async fn handle(self) -> Result<()> {
        let done = match &self {
            LocalNetwork::List => return list().await,
            LocalNetwork::Add { name, .. } => format!("Added the rule \"{name}\""),
            LocalNetwork::Change { rule, .. } => format!("Changed the rule \"{rule}\""),
            LocalNetwork::Remove { rule } => format!("Removed the rule \"{rule}\""),
            LocalNetwork::On { rule: Some(rule) } => format!("Turned the rule \"{rule}\" on"),
            LocalNetwork::Off { rule: Some(rule) } => format!("Turned the rule \"{rule}\" off"),
            LocalNetwork::On { rule: None } => "Turned local rules on".to_owned(),
            LocalNetwork::Off { rule: None } => "Turned local rules off".to_owned(),
            LocalNetwork::ExcludedAppsSkip { policy } => {
                format!("Set excluded apps skip local rules: {policy}")
            }
        };
        change_policy(|policy| self.change(policy)).await?;
        println!("{done}");
        Ok(())
    }

    fn change(self, policy: &mut LocalNetworkAccess) -> Result<()> {
        let saved = policy.clone();
        match self {
            LocalNetwork::List => (),
            LocalNetwork::Add { name, ranges, wifi } => {
                if policy.rules.iter().any(|rule| rule.name == name) {
                    bail!("There is a rule \"{name}\" already");
                }
                policy.rules.push(LocalBypassRule {
                    id: uuid::Uuid::new_v4(),
                    name,
                    enabled: true,
                    cidrs: ranges,
                    ssid_ids: wifi_names(&wifi)?,
                });
            }
            LocalNetwork::Change {
                rule,
                name,
                range,
                wifi,
                any_network,
            } => {
                let is_same = name.is_none() && range.is_empty() && wifi.is_empty();
                if is_same && !any_network {
                    bail!("Say what to change, for example with --range");
                }
                let rule = rule_mut(policy, &rule)?;
                if let Some(name) = name {
                    rule.name = name;
                }
                if !range.is_empty() {
                    rule.cidrs = range;
                }
                if any_network || !wifi.is_empty() {
                    rule.ssid_ids = wifi_names(&wifi)?;
                }
            }
            LocalNetwork::Remove { rule } => {
                let id = policy.rules.remove(rule_index(policy, &rule)?).id;
                let is_used =
                    policy.split_dns.enabled && policy.split_dns.local_rule_id == Some(id);
                // A damaged file can have another one with this ID.
                if is_used && !policy.rules.iter().any(|rule| rule.id == id) {
                    bail!("Split DNS uses this rule. Change it first, with \"split-dns through\"");
                }
            }
            LocalNetwork::On { rule: Some(rule) } => rule_mut(policy, &rule)?.enabled = true,
            LocalNetwork::Off { rule: Some(rule) } => rule_mut(policy, &rule)?.enabled = false,
            LocalNetwork::On { rule: None } => policy.enabled = true,
            LocalNetwork::Off { rule: None } => policy.enabled = false,
            LocalNetwork::ExcludedAppsSkip { policy: skip } => {
                policy.skip_local_rules_for_excluded_apps = *skip;
            }
        }
        // Another rule that is damaged already is not in the way.
        match policy.validate_replacement(&saved) {
            Err(PolicyError::EmptyEnabledRule) => bail!("The rule has no ranges"),
            result => result.context("The rule can't be saved"),
        }
    }
}

fn rule_mut<'a>(
    policy: &'a mut LocalNetworkAccess,
    wanted: &str,
) -> Result<&'a mut LocalBypassRule> {
    let index = rule_index(policy, wanted)?;
    Ok(&mut policy.rules[index])
}

/// Not its ID, which two rules of a damaged file can have.
fn rule_index(policy: &LocalNetworkAccess, wanted: &str) -> Result<usize> {
    let found = find_rule(policy, wanted)?;
    let mut rules = policy.rules.iter();
    let index = rules.position(|rule| std::ptr::eq(rule, found));
    index.context("The rule is gone")
}

async fn list() -> Result<()> {
    let mut rpc = MullvadProxyClient::new().await?;
    let policy = current_policy(&mut rpc).await?;
    let status = rpc.get_local_network_status().await?;
    print!("{}", describe(&policy, &status));
    Ok(())
}

fn describe(policy: &LocalNetworkAccess, status: &LocalNetworkStatus) -> String {
    let skip = BooleanOption::from(policy.skip_local_rules_for_excluded_apps);
    let state = match (policy.enabled, status.forwarding) {
        (false, _) => "Off",
        (true, ForwardingAvailability::NotAvailable) => "Not available in this version yet",
        (true, ForwardingAvailability::Failed) => "Failed",
        (true, _) => "On",
    };
    let mut text = line("Local rules", state);
    text += describe_unprotected(status.unprotected);
    text += describe_guard(status.local_guard);
    text += &format!("Excluded apps skip local rules: {skip}\n");
    for (index, rule) in policy.rules.iter().enumerate() {
        let state = status.rules.iter().find(|state| state.id == rule.id);
        let ranges: Vec<_> = rule.cidrs.iter().map(LocalCidr::to_string).collect();
        let networks: Vec<_> = rule.ssid_ids.iter().map(wifi_name).collect();
        let networks = match &networks[..] {
            [] => "any with these ranges".to_owned(),
            names => names.join(", "),
        };
        text += &format!("\n{}\n", rule.name);
        let state = match policy.rule_fault(index) {
            None => describe_rule(state.map(|rule| &rule.state)),
            Some(PolicyError::DuplicateRuleId | PolicyError::TooManyRules) => {
                "Damaged, so it is off. Remove it"
            }
            Some(_) => "Damaged, so it is off. Change or remove it",
        };
        text += &line("  State", state);
        text += &line("  Ranges", &list_or_none(&ranges));
        text += &line("  Wi-Fi", &networks);
        text += &line("  ID", &rule.id.to_string());
    }
    text
}

/// Android has words of its own, about its VPN interface.
pub(super) fn describe_unprotected(reason: Option<UnprotectedReason>) -> &'static str {
    match reason {
        None => "",
        Some(_) => {
            "Not protected: the system refused the firewall rules that block your WireGuard and \
             local ranges. Until they are in place, traffic can go out directly. The log says why\n"
        }
    }
}

/// Only what the user has to know. Where the system does it, nothing is missing.
fn describe_guard(guard: LocalGuard) -> &'static str {
    match guard {
        LocalGuard::NotReported | LocalGuard::Closed | LocalGuard::System => "",
        LocalGuard::BestEffort => {
            "Best effort: this system can't tell at once when it is on another network\n"
        }
        LocalGuard::SeveralCables => {
            "Best effort: with several cables, one that is moved is not noticed\n"
        }
    }
}

fn describe_rule(state: Option<&RuleState>) -> &'static str {
    let reason = match state {
        None => return "Not reported",
        Some(RuleState::Forwarding) => return "In use",
        Some(RuleState::ConditionsMet) => return "Its network is there",
        Some(RuleState::Inactive(reason)) => reason,
    };
    match reason {
        InactiveReason::PolicyOff => "Local rules are off",
        InactiveReason::RuleOff => "Off",
        InactiveReason::NoEligibleNetwork => "Not on its network",
        InactiveReason::WaitingForNetworkDetails => "Waiting until the network is known",
        InactiveReason::DifferentWifi => "On another Wi-Fi network",
        InactiveReason::WifiNameUnknown => "The Wi-Fi name is not known",
        InactiveReason::MultipleNetworks => "Several networks have its ranges",
        InactiveReason::ObserverUnavailable => "The networks are not known",
        InactiveReason::LocalPermissionMissing
        | InactiveReason::LocationPermissionMissing
        | InactiveReason::BackgroundLocationMissing
        | InactiveReason::LocationOff => "The system does not tell the network",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Cli;
    use clap::Parser;

    fn parse(arguments: &str) -> Result<LocalNetwork, clap::Error> {
        let arguments = ["krtek", "local-network"]
            .into_iter()
            .chain(arguments.split(' '));
        Cli::try_parse_from(arguments).map(|cli| match cli {
            Cli::LocalNetwork(command) => command,
            other => panic!("another command: {other:?}"),
        })
    }

    /// Runs the commands one after the other. The last one's result counts.
    fn run(policy: &mut LocalNetworkAccess, commands: &[&str]) -> Result<()> {
        let mut result = Ok(());
        for command in commands {
            result = parse(command).unwrap().change(policy);
        }
        result
    }

    #[test]
    fn rules_are_added_changed_and_removed() {
        let mut policy = LocalNetworkAccess::default();
        let add = "add Printer 192.168.1.0/24 fd01::/64 --wifi Home";
        run(&mut policy, &[add]).unwrap();
        let rule = policy.rules[0].clone();
        assert!(rule.enabled && !policy.enabled);
        assert_eq!(
            (rule.cidrs.len(), rule.ssid_ids[0].bytes()),
            (2, &b"Home"[..])
        );

        run(&mut policy, &["change Printer --name Office --any-network"]).unwrap();
        let changed = &policy.rules[0];
        assert_eq!(changed.id, rule.id);
        assert_eq!(changed.name, "Office");
        assert!(changed.ssid_ids.is_empty() && changed.cidrs == rule.cidrs);

        run(&mut policy, &["on", "off Office"]).unwrap();
        assert!(policy.enabled && !policy.rules[0].enabled);
        run(&mut policy, &["off", &format!("on {}", rule.id)]).unwrap();
        assert!(!policy.enabled && policy.rules[0].enabled);
        run(&mut policy, &["remove Office"]).unwrap();
        assert!(policy.rules.is_empty());

        assert!(policy.skip_local_rules_for_excluded_apps);
        run(&mut policy, &["excluded-apps-skip off"]).unwrap();
        assert!(!policy.skip_local_rules_for_excluded_apps);
    }

    #[test]
    fn what_can_not_be_done_is_said() {
        let mut policy = LocalNetworkAccess::default();
        run(&mut policy, &["add Printer 192.168.1.0/24"]).unwrap();
        for wrong in [
            "add Printer 192.168.2.0/24",
            "change Printer",
            "remove Scanner",
            "on Scanner",
        ] {
            assert!(run(&mut policy, &[wrong]).is_err(), "{wrong}");
        }
        for wrong in [
            "add Printer",
            "add Web 192.0.2.0/24",
            "change Printer --wifi Home --any-network",
        ] {
            assert!(parse(wrong).is_err(), "{wrong}");
        }
        policy.split_dns.enabled = true;
        policy.split_dns.local_rule_id = Some(policy.rules[0].id);
        assert!(run(&mut policy, &["remove Printer"]).is_err());
    }

    #[test]
    fn of_two_rules_with_one_id_only_the_named_one_changes() {
        let mut policy = LocalNetworkAccess::default();
        run(&mut policy, &["add First 192.168.1.0/24"]).unwrap();
        let mut twin = policy.rules[0].clone();
        twin.name = "Twin".into();
        policy.rules.push(twin);
        let damaged = policy.clone();

        let id = policy.rules[0].id;
        assert!(run(&mut policy, &[&format!("remove {id}")]).is_err());
        assert!(policy == damaged);
        // It keeps the ID, so changing it can't repair it.
        assert!(run(&mut policy, &["change Twin --name Other"]).is_err());
        policy = damaged.clone();
        run(&mut policy, &["off Twin"]).unwrap();
        assert!(policy.rules[0].enabled && !policy.rules[1].enabled);
        run(&mut policy, &["change First --name Other"]).unwrap();
        assert_eq!(policy.rules[0].name, "Other");
        assert_eq!(policy.rules[1].name, "Twin");
        run(&mut policy, &["remove Twin"]).unwrap();
        assert_eq!(policy.rules.len(), 1);
        assert_eq!(policy.rules[0].name, "Other");
        assert!(policy.validate().is_ok());
    }

    #[test]
    fn the_list_says_why_a_rule_is_not_in_use() {
        let mut policy = LocalNetworkAccess::default();
        run(&mut policy, &["add Printer 192.168.1.0/24"]).unwrap();
        let status = LocalNetworkStatus::from_observation(&policy, None);
        let id = policy.rules[0].id;
        assert_eq!(
            describe(&policy, &status),
            format!(
                "Local rules:     Off\n\
                 Excluded apps skip local rules: on\n\
                 \n\
                 Printer\n\
                 \u{20} State:         Local rules are off\n\
                 \u{20} Ranges:        192.168.1.0/24\n\
                 \u{20} Wi-Fi:         any with these ranges\n\
                 \u{20} ID:            {id}\n"
            )
        );
        let mut status = status;
        for (guard, is_said) in [
            (LocalGuard::System, false),
            (LocalGuard::BestEffort, true),
            (LocalGuard::SeveralCables, true),
        ] {
            status.local_guard = guard;
            let text = describe(&policy, &status);
            assert_eq!(text.contains("\nBest effort: "), is_said, "{guard:?}");
        }
        let says_unprotected =
            |status: &LocalNetworkStatus| describe(&policy, status).contains("\nNot protected: ");
        assert!(!says_unprotected(&status));
        status.unprotected = Some(UnprotectedReason::Interrupted);
        assert!(says_unprotected(&status));
    }
}
