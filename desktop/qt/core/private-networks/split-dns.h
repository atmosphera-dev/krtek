// SPDX-License-Identifier: GPL-3.0-or-later
// Which settings of split DNS can work.
#pragma once

#include "private-networks/types.h"

namespace krtek::networks {

// The parts of a saved or previewed tunnel that decide whether it can reach a DNS server.
struct DnsTunnel {
    QString id{};
    bool enabled = false;
    QStringList dnsServers{};
    QStringList addresses{};
    QStringList allowedIps{};

    bool operator==(const DnsTunnel &) const = default;
};
DnsTunnel dnsTunnel(const Tunnel &tunnel);
// It has no id before it is saved, so it goes by the one of its draft.
DnsTunnel dnsTunnel(const ImportPreview &preview);

bool usesLocal(SplitDnsPath path);
bool usesTunnel(SplitDnsPath path);

// The peer has to accept the server's address, whatever is routed for apps.
bool canReachThrough(const DnsTunnel &tunnel, const QString &resolver);
bool ruleCovers(const LocalRule &rule, const QString &resolver);

// Nothing when the settings point to a path that they don't use.
std::optional<SplitDnsPath> effectivePath(const SplitDns &splitDns);

enum class SplitDnsFault {
    InvalidDomain,
    MissingDomain,
    MissingResolver,
    MissingAssociation,
    UnknownAssociation,
    ConflictingPaths,
    ResolverNotCovered,
    TunnelCannotReachResolver,
};

std::optional<SplitDnsFault> splitDnsFault(const SplitDns &splitDns, const QList<LocalRule> &rules,
                                           const QList<Tunnel> &tunnels);

} // namespace krtek::networks
