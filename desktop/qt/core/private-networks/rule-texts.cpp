// SPDX-License-Identifier: GPL-3.0-or-later
#include "private-networks/rule-texts.h"

#include "private-networks/tunnel-texts.h"
#include "private-networks/wifi-name.h"

#include <algorithm>

using namespace Qt::StringLiterals;

namespace krtek::networks {
namespace {

Message forwardingOffMessage(const Policy &policy) {
    if (!policy.enabled)
        return translatable("local-network-rules-feature",
                            "Local delivery is off. Turn on local network rules to use enabled "
                            "rules.");
    if (policy.rules.isEmpty())
        return translatable("local-network-rules-feature", "Add a rule to start local delivery.");
    if (std::ranges::none_of(policy.rules, &LocalRule::enabled))
        return translatable("local-network-rules-feature",
                            "Enable a rule to start local delivery.");
    return translatable("local-network-rules-feature", "Local delivery is off.");
}

Message inactiveMessage(RuleInactive reason) {
    switch (reason) {
    case RuleInactive::PolicyOff:
        return translatable("local-network-rules-feature", "Local network rules are off");
    case RuleInactive::RuleOff:
        return translatable("local-network-rules-feature", "Rule is off");
    case RuleInactive::LocalPermissionMissing:
        return translatable("local-network-rules-feature", "Needs local network access");
    case RuleInactive::LocationPermissionMissing:
        return translatable("local-network-rules-feature", "Needs precise location access");
    case RuleInactive::BackgroundLocationMissing:
        return translatable("local-network-rules-feature", "Needs location access all the time");
    case RuleInactive::LocationOff:
        return translatable("local-network-rules-feature", "Turn on Location");
    case RuleInactive::NoEligibleNetwork:
        return translatable("local-network-rules-feature", "No matching local network");
    case RuleInactive::WaitingForNetworkDetails:
        return translatable("local-network-rules-feature", "Waiting for network details");
    case RuleInactive::DifferentWifi:
        return translatable("local-network-rules-feature", "Connected to a different Wi-Fi");
    case RuleInactive::WifiNameUnknown:
        return translatable("local-network-rules-feature", "Wi-Fi name is unavailable");
    case RuleInactive::MultipleNetworks:
        return translatable("local-network-rules-feature", "More than one network matches");
    case RuleInactive::ObserverUnavailable:
        return translatable("local-network-rules-feature", "Local network status is unavailable");
    }
    Q_UNREACHABLE_RETURN(inactiveMessage(RuleInactive::ObserverUnavailable));
}

} // namespace

QString forwardingText(const Policy &policy, const std::optional<LocalStatus> &status,
                       const Catalog &catalog) {
    if (!status)
        return {};
    if (status->unprotected)
        return unprotectedText(catalog);
    switch (status->forwarding) {
    case Forwarding::Unknown:
        return {};
    case Forwarding::NotAvailable:
        return catalog.text(translatable("local-network-rules-feature",
                                         "Local forwarding is not available in this version yet."));
    case Forwarding::Off:
        return catalog.text(forwardingOffMessage(policy));
    case Forwarding::Active:
        return catalog.text(translatable(
            "local-network-rules-feature",
            "Local rules are ready, even while Mullvad connects or cannot connect. Traffic is "
            "delivered only when a rule’s conditions are met and the local network is available."));
    case Forwarding::Paused:
        return catalog.text(
            translatable("local-network-rules-feature",
                         "Local delivery is paused. Connect or disconnect Mullvad to resume."));
    case Forwarding::Failed:
        return catalog.text(translatable("local-network-rules-feature",
                                         "Local delivery is unavailable. Change a rule or "
                                         "reconnect Mullvad to try again."));
    }
    Q_UNREACHABLE_RETURN({});
}

QString localGuardText(LocalGuard guard, const Catalog &catalog) {
    switch (guard) {
    case LocalGuard::NotReported:
    case LocalGuard::Closed:
    case LocalGuard::System:
        return {};
    case LocalGuard::BestEffort:
        return catalog.text(translatable(
            "local-network-rules-feature",
            "Best effort: this system can’t tell at once when it is on another network"));
    case LocalGuard::SeveralCables:
        return catalog.text(
            translatable("local-network-rules-feature",
                         "Best effort: with several cables, one that is moved is not noticed"));
    }
    Q_UNREACHABLE_RETURN({});
}

QString enableRulesText(const std::optional<LocalStatus> &status, const Catalog &catalog) {
    if (status && status->forwarding == Forwarding::NotAvailable)
        return catalog.text(translatable("local-network-rules-feature",
                                         "You can add rules now. Local forwarding is not available "
                                         "in this version yet."));
    const QString delivery = catalog.text(translatable(
        "local-network-rules-feature",
        "Krtek delivers addresses in enabled rules when their conditions are met and the local "
        "network is available. Local delivery continues while Mullvad connects, reconnects or "
        "cannot connect."));
    const QString rest = catalog.text(translatable(
        "local-network-rules-feature",
        "While Mullvad is disconnected, other connections are blocked with Lockdown mode on, and "
        "sent normally with it off."));
    return delivery + u"\n\n"_s + rest;
}

QString ruleStateText(const std::optional<RuleStatus> &status, const Catalog &catalog) {
    if (!status)
        return catalog.text(translatable("local-network-rules-feature", "Waiting for rule status"));
    switch (status->phase) {
    case RulePhase::ConditionsMet:
        return catalog.text(translatable("local-network-rules-feature", "Conditions met"));
    case RulePhase::Forwarding:
        return catalog.text(translatable("local-network-rules-feature", "Forwarding"));
    case RulePhase::Inactive:
        return catalog.text(inactiveMessage(status->reason));
    }
    Q_UNREACHABLE_RETURN({});
}

QString damagedRuleText(bool canOnlyBeDeleted, const Catalog &catalog) {
    return catalog.text(
        canOnlyBeDeleted
            ? translatable("local-network-rules-feature", "Damaged, so it is off. Delete it.")
            : translatable("local-network-rules-feature",
                           "Damaged, so it is off. Edit or delete it."));
}

QString ruleName(const LocalRule &rule, const Catalog &catalog) {
    return rule.name.isEmpty()
               ? catalog.text(translatable("local-network-rules-feature", "Unnamed rule"))
               : rule.name;
}

QString ruleNetworkText(const LocalRule &rule, const Catalog &catalog) {
    if (rule.wifiNames.isEmpty())
        return catalog.text(
            translatable("local-network-rules-feature", "Any Wi-Fi or wired network"));
    QStringList names;
    for (const WifiName &name : rule.wifiNames)
        names << wifiNameText(name);
    return catalog.text(translatable("local-network-rules-feature", "Wi-Fi: %(names)s"),
                        {{u"names"_s, names.join(u", "_s)}});
}

QString ruleLabel(const LocalRule &rule, const Catalog &catalog) {
    return ruleName(rule, catalog) + u" - "_s + ruleNetworkText(rule, catalog);
}

WifiRequestProblem wifiRequestProblem(WifiUnknown reason) {
    switch (reason) {
    case WifiUnknown::PermissionMissing:
        return WifiRequestProblem::PermissionMissing;
    case WifiUnknown::LocationOff:
        return WifiRequestProblem::LocationOff;
    case WifiUnknown::NotOnWifi:
        return WifiRequestProblem::NotOnWifi;
    case WifiUnknown::MultipleWifi:
        return WifiRequestProblem::MultipleWifi;
    case WifiUnknown::Pending:
        return WifiRequestProblem::Pending;
    }
    Q_UNREACHABLE_RETURN(WifiRequestProblem::Pending);
}

QString wifiRequestText(WifiRequestProblem problem, const Catalog &catalog) {
    switch (problem) {
    case WifiRequestProblem::PermissionMissing:
        return catalog.text(inactiveMessage(RuleInactive::LocationPermissionMissing));
    case WifiRequestProblem::LocationOff:
        return catalog.text(translatable("local-network-rules-feature",
                                         "Turn on Location to read the Wi-Fi name."));
    case WifiRequestProblem::NotOnWifi:
        return catalog.text(translatable("local-network-rules-feature", "Not connected to Wi-Fi"));
    case WifiRequestProblem::MultipleWifi:
        return catalog.text(
            translatable("local-network-rules-feature", "More than one Wi-Fi is connected"));
    case WifiRequestProblem::Pending:
        return catalog.text(
            translatable("local-network-rules-feature", "Waiting for the Wi-Fi name"));
    case WifiRequestProblem::TimedOut:
        return catalog.text(
            translatable("local-network-rules-feature",
                         "The Wi-Fi name is not available yet. You can type it in."));
    case WifiRequestProblem::TooManyNames:
        return catalog.text(translatable("local-network-rules-feature",
                                         "Remove a Wi-Fi name before adding another."));
    }
    Q_UNREACHABLE_RETURN({});
}

} // namespace krtek::networks
