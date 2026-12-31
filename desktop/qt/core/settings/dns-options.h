// SPDX-License-Identifier: GPL-3.0-or-later
// The changes that the user makes to the DNS settings. Each is made on the newest ones.
#pragma once

#include "settings-state.h"

#include <functional>

namespace krtek::settings {
// In the order of the page.
enum class Blocker { Ads, Trackers, Malware, Gambling, AdultContent, SocialMedia };

bool isBlocking(const DnsOptions &options, Blocker blocker);
bool isBlockingAny(const DnsOptions &options);

DnsOptions withBlocker(DnsOptions options, Blocker blocker, bool on);
// Without an address there is nothing to turn on.
DnsOptions withCustomDns(DnsOptions options, bool on);
// Turns custom DNS on as well.
DnsOptions withAddress(DnsOptions options, const QString &address);
DnsOptions withOtherAddress(DnsOptions options, const QString &old, const QString &address);
// Without the last address, custom DNS is off.
DnsOptions withoutAddress(DnsOptions options, const QString &address);

struct DnsChange {
    // From what the service has.
    std::function<DnsOptions(const DnsOptions &newest)> make;
    // Called before the next change is made, and only if the service has taken this one.
    std::function<void(const DnsOptions &before, const DnsOptions &after)> accepted{};
};

} // namespace krtek::settings
