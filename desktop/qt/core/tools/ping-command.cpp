// SPDX-License-Identifier: GPL-3.0-or-later
#include "tools/ping-command.h"

#include "private-networks/ip-range.h"

#include <QRegularExpression>

using namespace Qt::StringLiterals;

namespace krtek::tools {

std::optional<QStringList> pingArguments(const QString &target) {
    const auto address = networks::normalizeAddress(target);
    if (!address)
        return {};
    return QStringList{u"-c"_s, u"1"_s, u"-W"_s, u"2"_s, *address};
}

PingProbe readPingOutput(bool succeeded, const QString &output) {
    static const QRegularExpression latency(u"[=<]\\s*(\\d+(?:\\.\\d+)?)\\s*ms"_s);
    static const QRegularExpression sent(u"\\b1 packets? transmitted\\b"_s);
    static const QRegularExpression refusal(u"unreachable|not permitted|no route|network is down"_s,
                                            QRegularExpression::CaseInsensitiveOption);
    if (const auto time = latency.match(output); succeeded && time.hasMatch())
        return {.outcome = ProbeOutcome::Reply,
                .wasSent = true,
                .latencyMs = time.captured(1).toDouble()};
    const bool wasSent = output.contains(sent);
    const bool isUnreachable = succeeded || !wasSent || output.contains(refusal);
    return {.outcome = isUnreachable ? ProbeOutcome::Unreachable : ProbeOutcome::Timeout,
            .wasSent = wasSent};
}

} // namespace krtek::tools
