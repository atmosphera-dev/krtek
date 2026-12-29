// SPDX-License-Identifier: GPL-3.0-or-later
// "Mullvad settings".
#pragma once

#include "catalog.h"
#include "settings-state.h"

namespace krtek::settings {

struct BlockerRow {
    Q_GADGET
    Q_PROPERTY(QString key MEMBER key)
    Q_PROPERTY(QString title MEMBER title)
    Q_PROPERTY(bool isOn MEMBER isOn)
    // What a button in the row explains, or nothing.
    Q_PROPERTY(QString help MEMBER help)

public:
    QString key{};
    QString title{};
    bool isOn = false;
    QString help{};

    bool operator==(const BlockerRow &) const = default;
};

// One for each `Blocker`, in the same order. With custom DNS none of them does anything.
QList<BlockerRow> blockerRows(const DnsOptions &dns, const Catalog &catalog);

struct VpnPage {
    Q_GADGET
    Q_PROPERTY(bool canBlock MEMBER canBlock)
    Q_PROPERTY(bool ipv6 MEMBER ipv6)
    Q_PROPERTY(bool quantumResistant MEMBER quantumResistant)
    Q_PROPERTY(QString antiCensorship MEMBER antiCensorship)
    Q_PROPERTY(QVariantList ipVersions MEMBER ipVersions)
    Q_PROPERTY(int ipVersion MEMBER ipVersion)
    Q_PROPERTY(bool canChooseIpVersion MEMBER canChooseIpVersion)
    Q_PROPERTY(QString mtu MEMBER mtu)
    Q_PROPERTY(QString mtuHelp MEMBER mtuHelp)

public:
    bool canBlock = true;
    bool ipv6 = false;
    bool quantumResistant = false;
    QString antiCensorship{};
    // The names of `ipVersionAt()`, and which one is chosen. -1: the app can't read it.
    QVariantList ipVersions{};
    int ipVersion = 0;
    bool canChooseIpVersion = false;
    QString mtu{}; // empty: the default
    QString mtuHelp{};

    bool operator==(const VpnPage &) const = default;
};

VpnPage vpnPage(const Settings &settings, const Catalog &catalog);

// Missing: any.
std::optional<relays::IpVersion> ipVersionAt(int position);

// Empty is the default. Nothing if WireGuard can't have it.
std::optional<uint> mtuOf(const QString &text);

} // namespace krtek::settings
