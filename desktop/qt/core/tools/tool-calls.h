// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "private-networks/types.h"
#include "result.h"

#include <QFuture>

namespace krtek::tools {

// The last two are about the program `ping` itself.
enum class ProbeOutcome { Reply, Timeout, Unreachable, NotInstalled, NotStarted };

struct PingProbe {
    ProbeOutcome outcome = ProbeOutcome::Unreachable;
    // Whether a packet is known to have left.
    bool wasSent = false;
    std::optional<double> latencyMs{}; // with Reply
    QString reason{};                  // with NotStarted, in the words of the system

    bool operator==(const PingProbe &) const = default;
};

// What the tools need from the service and from this computer.
class ToolCalls {
public:
    template <typename Value> using Answer = QFuture<Result<Value, networks::ToolError>>;

    virtual ~ToolCalls() = default;
    virtual Answer<networks::Route> inspectPingRoute(const QString &address) = 0;
    virtual Answer<QList<networks::DnsAnswer>> runDnsCheck(const QString &domain) = 0;
    // Sends one packet, unless the address is blocked by now.
    virtual QFuture<PingProbe> ping(const QString &address) = 0;
    // Ends a ping that is waiting for its reply.
    virtual void stopPing() = 0;
};

} // namespace krtek::tools
