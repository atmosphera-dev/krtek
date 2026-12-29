// SPDX-License-Identifier: GPL-3.0-or-later
#include "private-networks/editor-texts.h"

namespace krtek::networks {
namespace {

Message problemMessage(EditorProblem problem) {
    switch (problem) {
    case EditorProblem::Conflict:
        return translatable("local-network-rules-feature",
                            "This was also changed somewhere else. Your changes are still here. "
                            "Save replaces the other change.");
    case EditorProblem::InvalidRule:
        return translatable("local-network-rules-feature",
                            "Check the name, local addresses and Wi-Fi names.");
    case EditorProblem::SaveFailed:
        return translatable("local-network-rules-feature",
                            "Not saved. The settings from before still apply.");
    case EditorProblem::ServiceAway:
        return translatable("local-network-rules-feature",
                            "Krtek’s service does not answer. This may not be saved.");
    case EditorProblem::DiskFull:
        return translatable("local-network-rules-feature", "Not saved: the disk is full. The "
                                                           "settings from before still apply.");
    case EditorProblem::DiskNotWritable:
        return translatable("local-network-rules-feature",
                            "Not saved: the disk can’t be written to. The settings from before "
                            "still apply.");
    case EditorProblem::Unsupported:
        return translatable("wireguard-tunnel-feature",
                            "This is not available in this version yet.");
    case EditorProblem::RangeInvalid:
        return translatable("wireguard-tunnel-feature",
                            "Enter a network and prefix length, like 192.168.1.0/24.");
    case EditorProblem::DefaultRoute:
        return translatable("wireguard-tunnel-feature",
                            "Default routes can’t be selected. Choose specific ranges.");
    case EditorProblem::RangeDuplicate:
        return translatable("wireguard-tunnel-feature", "Remove the duplicate routed range.");
    case EditorProblem::RangeIsLocal:
    case EditorProblem::RangeUsedTwice:
        return translatable("wireguard-tunnel-feature",
                            "A routed range is already used by a local network rule.");
    case EditorProblem::WifiNameInvalid:
        return translatable("wireguard-tunnel-feature", "Enter a Wi-Fi name of 1 to 32 bytes.");
    case EditorProblem::ConditionRangeInvalid:
        return translatable("wireguard-tunnel-feature", "Enter an IP range like 192.168.1.0/24.");
    case EditorProblem::Duplicate:
        return translatable("wireguard-tunnel-feature", "Already added");
    case EditorProblem::PendingEntry:
        return translatable("wireguard-tunnel-feature",
                            "Add or clear the pending entry before saving.");
    case EditorProblem::NoCondition:
        return translatable("wireguard-tunnel-feature", "Add a Wi-Fi name or IP range.");
    case EditorProblem::SplitDnsIncomplete:
        return translatable("split-dns-feature", "Check the domains, DNS server IP and network.");
    case EditorProblem::InvalidDomain:
        return translatable("split-dns-feature", "Enter a domain, like home.arpa.");
    case EditorProblem::DuplicateDomain:
        return translatable("split-dns-feature", "This domain is already listed.");
    case EditorProblem::MissingDomain:
        return translatable("split-dns-feature", "Add at least one domain.");
    case EditorProblem::InvalidResolver:
        return translatable("split-dns-feature", "Enter a DNS server IP, like 192.168.1.1.");
    case EditorProblem::ConflictingPaths:
        return translatable("split-dns-feature", "Choose one DNS path.");
    case EditorProblem::MissingTunnel:
        return translatable("split-dns-feature", "Choose a WireGuard tunnel.");
    case EditorProblem::TunnelCannotReachResolver:
        return translatable("split-dns-feature",
                            "This tunnel can’t reach that DNS server. Check the IP or AllowedIPs.");
    case EditorProblem::MissingLocalRule:
        return translatable("split-dns-feature", "Choose a local network.");
    case EditorProblem::ResolverNotCovered:
        return translatable("split-dns-feature", "No local rule includes this IP.");
    }
    Q_UNREACHABLE_RETURN(problemMessage(EditorProblem::SaveFailed));
}

} // namespace

QString problemText(EditorProblem problem, const Catalog &catalog) {
    return catalog.text(problemMessage(problem));
}

QString problemText(const MaybeProblem &problem, const Catalog &catalog) {
    return problem ? problemText(*problem, catalog) : QString();
}

QString policyConditionText(PolicyCondition condition, const Catalog &catalog) {
    switch (condition) {
    case PolicyCondition::Unreadable:
        return catalog.text(translatable("local-network-rules-feature",
                                         "Local rules could not be read. Editing is unavailable; "
                                         "stored rules have not been changed."));
    case PolicyCondition::Invalid:
    case PolicyCondition::SplitDnsInvalid:
        return catalog.text(translatable("local-network-rules-feature",
                                         "Stored Local rules are invalid. Editing is unavailable; "
                                         "stored rules have not been changed."));
    case PolicyCondition::Loading:
    case PolicyCondition::Ready:
        return {};
    }
    Q_UNREACHABLE_RETURN({});
}

} // namespace krtek::networks
