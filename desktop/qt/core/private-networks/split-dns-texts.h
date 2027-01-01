// SPDX-License-Identifier: GPL-3.0-or-later
// What is said about split DNS. The wording is that of Android.
#pragma once

#include "catalog.h"
#include "private-networks/policy-rules.h"
#include "private-networks/split-dns-draft.h"

namespace krtek::networks {

QString splitDnsPathText(SplitDnsPath path, const Catalog &catalog);
QString splitDnsPathHelp(SplitDnsPath path, const std::optional<LocalRule> &rule,
                         const Catalog &catalog);
// The line under the field of a domain. Empty for a text that is none.
QString domainHelp(const QString &text, const Catalog &catalog);
// Which local network an enabled split DNS uses.
QString splitDnsUsedOnText(const LocalRule &rule, const Catalog &catalog);
// What keeps split DNS from being used, or empty if nothing does.
QString splitDnsStateText(const SplitDnsReport &report, const Catalog &catalog);
// Who is asked for the names right now, or empty if nobody can answer.
QString splitDnsAskedText(const std::optional<SplitDnsAnswers> &answers, bool isTunnelConnected,
                          const Catalog &catalog);
// On its own page, where the settings can be repaired. Other pages can't be edited then.
QString splitDnsRepairText(const Catalog &catalog);
// The value of the rows "Split DNS" on the page of WireGuard and in Settings.
QString splitDnsRowText(PolicyCondition condition, bool enabled, const SplitDnsReport &report,
                        const Catalog &catalog);
// Empty without a note.
QString localRuleNoteText(LocalRuleNote note, const Catalog &catalog);

} // namespace krtek::networks
