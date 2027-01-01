// SPDX-License-Identifier: GPL-3.0-or-later
#include "settings/dns-options.h"

namespace krtek::settings {
namespace {

bool DnsOptions::*memberOf(Blocker blocker) {
    switch (blocker) {
    case Blocker::Ads:
        return &DnsOptions::blockAds;
    case Blocker::Trackers:
        return &DnsOptions::blockTrackers;
    case Blocker::Malware:
        return &DnsOptions::blockMalware;
    case Blocker::Gambling:
        return &DnsOptions::blockGambling;
    case Blocker::AdultContent:
        return &DnsOptions::blockAdultContent;
    case Blocker::SocialMedia:
        return &DnsOptions::blockSocialMedia;
    }
    Q_UNREACHABLE_RETURN(nullptr);
}

} // namespace

bool isBlocking(const DnsOptions &options, Blocker blocker) {
    return options.*memberOf(blocker);
}

bool isBlockingAny(const DnsOptions &options) {
    return options.blockAds || options.blockTrackers || options.blockMalware ||
           options.blockGambling || options.blockAdultContent || options.blockSocialMedia;
}

DnsOptions withBlocker(DnsOptions options, Blocker blocker, bool on) {
    options.*memberOf(blocker) = on;
    return options;
}

DnsOptions withCustomDns(DnsOptions options, bool on) {
    if (!options.addresses.isEmpty())
        options.state = on ? DnsState::Custom : DnsState::Default;
    return options;
}

DnsOptions withAddress(DnsOptions options, const QString &address) {
    if (!options.addresses.contains(address))
        options.addresses << address;
    options.state = DnsState::Custom;
    return options;
}

DnsOptions withOtherAddress(DnsOptions options, const QString &old, const QString &address) {
    const auto place = options.addresses.indexOf(old);
    if (place >= 0 && !options.addresses.contains(address))
        options.addresses[place] = address;
    return options;
}

DnsOptions withoutAddress(DnsOptions options, const QString &address) {
    options.addresses.removeAll(address);
    if (options.addresses.isEmpty() && options.state == DnsState::Custom)
        options.state = DnsState::Default;
    return options;
}

} // namespace krtek::settings
