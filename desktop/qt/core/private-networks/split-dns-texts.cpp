// SPDX-License-Identifier: GPL-3.0-or-later
#include "private-networks/split-dns-texts.h"

#include "private-networks/domain-name.h"
#include "private-networks/rule-texts.h"

using namespace Qt::StringLiterals;

namespace krtek::networks {
namespace {

// The command line also says which server it is.
QString blockedDnsText(const BlockedDns &blocked, const Catalog &catalog) {
    switch (blocked.reason) {
    case BlockedDnsReason::SameDomain:
        return catalog.text(
            translatable("split-dns-feature",
                         "On, but a DNS server is blocked: it is also set for %(domain)s"),
            {{u"domain"_s, blocked.domain}});
    case BlockedDnsReason::OneLabel:
        return catalog.text(
            translatable("split-dns-feature",
                         "On, but a DNS server is blocked: ResolveUnicastSingleLabel=yes would "
                         "send it \"%(name)s\""),
            {{u"name"_s, blocked.domain}});
    case BlockedDnsReason::EarlierLookups:
        return catalog.text(translatable("split-dns-feature",
                                         "On, but a DNS server is blocked for two minutes: earlier "
                                         "lookups could still reach it"));
    }
    Q_UNREACHABLE_RETURN({});
}

} // namespace

QString splitDnsPathText(SplitDnsPath path, const Catalog &catalog) {
    switch (path) {
    case SplitDnsPath::Automatic:
        return catalog.text(translatable("split-dns-feature", "Automatic"));
    case SplitDnsPath::Tunnel:
        return catalog.text(translatable("split-dns-feature", "WireGuard tunnel"));
    case SplitDnsPath::Local:
        return catalog.text(translatable("split-dns-feature", "Local network directly"));
    }
    Q_UNREACHABLE_RETURN({});
}

QString splitDnsPathHelp(SplitDnsPath path, const std::optional<LocalRule> &rule,
                         const Catalog &catalog) {
    switch (path) {
    case SplitDnsPath::Automatic:
        return catalog.text(
            rule && rule->wifiNames.isEmpty()
                ? translatable("split-dns-feature",
                               "Use this rule wherever it applies, otherwise use WireGuard.")
                : translatable("split-dns-feature",
                               "Use the local network at home and WireGuard when away."));
    case SplitDnsPath::Tunnel:
        return catalog.text(translatable(
            "split-dns-feature", "Use WireGuard for these domains, except where it is paused."));
    case SplitDnsPath::Local:
        return catalog.text(translatable("split-dns-feature",
                                         "Use your local network only when this rule applies."));
    }
    Q_UNREACHABLE_RETURN({});
}

QString domainHelp(const QString &text, const Catalog &catalog) {
    const auto domain = text.isEmpty() ? u"home.arpa."_s : normalizeDomain(text);
    if (!domain)
        return {};
    return catalog.text(
        translatable("split-dns-feature", "Includes subdomains, like nas.%(domain)s."),
        {{u"domain"_s, domainText(*domain)}});
}

QString splitDnsUsedOnText(const LocalRule &rule, const Catalog &catalog) {
    if (rule.wifiNames.isEmpty())
        return catalog.text(
            translatable("split-dns-feature", "Used on any Wi-Fi or wired network"));
    return catalog.text(translatable("split-dns-feature", "Used on %(network)s"),
                        {{u"network"_s, ruleNetworkText(rule, catalog)}});
}

QString splitDnsStateText(const SplitDnsReport &report, const Catalog &catalog) {
    switch (report.state) {
    case SplitDnsState::Changing:
        return catalog.text(translatable("split-dns-feature", "Changing"));
    case SplitDnsState::PortInUse:
        return catalog.text(translatable("split-dns-feature",
                                         "On, but another DNS server on this computer uses port "
                                         "53, so system DNS is unchanged"));
    case SplitDnsState::Failed:
        return catalog.text(
            translatable("split-dns-feature", "Failed, trying again. The log says why"));
    case SplitDnsState::Active:
        return report.blocked.isEmpty() ? QString()
                                        : blockedDnsText(report.blocked.first(), catalog);
    case SplitDnsState::NotReported:
    case SplitDnsState::Off:
        return {};
    }
    Q_UNREACHABLE_RETURN({});
}

QString splitDnsAskedText(const std::optional<SplitDnsAnswers> &answers, bool isTunnelConnected,
                          const Catalog &catalog) {
    if (!answers)
        return {};
    const TextArguments servers{{u"servers"_s, answers->servers.join(u", "_s)}};
    switch (answers->way) {
    case SplitDnsWay::Nobody:
        return {};
    case SplitDnsWay::WireGuard:
        return isTunnelConnected
                   ? catalog.text(translatable("split-dns-feature",
                                               "Asked now: %(servers)s, through WireGuard"),
                                  servers)
                   : QString();
    case SplitDnsWay::ThisNetwork:
        return catalog.text(
            translatable("split-dns-feature", "Asked now: %(servers)s, this network’s DNS server"),
            servers);
    case SplitDnsWay::LocalRule:
        return catalog.text(
            translatable("split-dns-feature", "Asked now: %(servers)s, over the local rule"),
            servers);
    case SplitDnsWay::LikeOtherNames:
        return catalog.text(
            translatable("split-dns-feature", "Like other domains: no private DNS server here"));
    }
    Q_UNREACHABLE_RETURN({});
}

QString splitDnsRepairText(const Catalog &catalog) {
    return catalog.text(translatable(
        "split-dns-feature", "The saved split DNS settings are invalid. Edit them to fix this."));
}

QString splitDnsRowText(PolicyCondition condition, bool enabled, const SplitDnsReport &report,
                        const Catalog &catalog) {
    if (splitDnsNeedsAttention(condition, report))
        return catalog.text(translatable("split-dns-feature", "Needs attention"));
    return catalog.text(enabled ? translatable("split-dns-feature", "On")
                                : translatable("split-dns-feature", "Off"));
}

QString localRuleNoteText(LocalRuleNote note, const Catalog &catalog) {
    switch (note) {
    case LocalRuleNote::None:
        return {};
    case LocalRuleNote::NeedsResolver:
        return catalog.text(
            translatable("split-dns-feature", "Enter the DNS server IP to find a local rule."));
    case LocalRuleNote::NotCovered:
        return catalog.text(translatable("split-dns-feature", "No local rule includes this IP."));
    case LocalRuleNote::SelectedNotCovered:
        return catalog.text(
            translatable("split-dns-feature", "The selected local rule doesn’t include this IP."));
    case LocalRuleNote::RuleOff:
        return catalog.text(translatable("split-dns-feature", "This local rule is off."));
    }
    Q_UNREACHABLE_RETURN({});
}

} // namespace krtek::networks
