// SPDX-License-Identifier: GPL-3.0-or-later
#include "tools/dns-check-session.h"

#include "private-networks/domain-name.h"

#include <algorithm>

namespace krtek::tools {

using networks::DnsAnswer;

DnsCheckSession::DnsCheckSession(ToolCalls &calls, QObject *parent)
    : QObject(parent), m_calls(calls) {}

void DnsCheckSession::edit(const QString &text) {
    if (m_state.isRunning || text == m_state.text)
        return;
    m_state = {.text = text};
    emit changed();
}

void DnsCheckSession::start() {
    if (m_state.isRunning)
        return;
    const auto domain = networks::normalizeDomainName(m_state.text);
    m_state = {.text = m_state.text, .isRunning = domain.has_value(), .isInvalid = !domain};
    emit changed();
    if (!domain)
        return;
    m_calls.runDnsCheck(*domain).then(
        this, [this](const Result<QList<DnsAnswer>, networks::ToolError> &result) {
            m_state.isRunning = false;
            m_state.answers = result ? result.value() : QList<DnsAnswer>();
            if (!result)
                m_state.error = result.error();
            emit changed();
        });
}

QList<DnsRoute> dnsRoutes(const QList<DnsAnswer> &answers) {
    QList<DnsRoute> routes;
    QList<int> questions;
    for (const DnsAnswer &answer : answers) {
        const DnsRoute route{.route = answer.route, .server = answer.server};
        const auto same = std::ranges::find_if(routes, [&route](const DnsRoute &other) {
            return other.route == route.route && other.server == route.server;
        });
        if (same == routes.end()) {
            routes << route;
            routes.last().ipv6 = answer.ipv6;
            questions << 1;
        } else {
            ++questions[same - routes.begin()];
        }
    }
    for (qsizetype i = 0; i < routes.size(); ++i) {
        if (routes.size() == 1 || questions[i] > 1)
            routes[i].ipv6.reset();
    }
    return routes;
}

std::optional<quint64> dnsLatency(const QList<DnsAnswer> &answers) {
    std::optional<quint64> slowest;
    for (const DnsAnswer &answer : answers) {
        if (answer.server && !answer.server->isEmpty())
            slowest = std::max(slowest.value_or(0), answer.latencyMs);
    }
    return slowest;
}

} // namespace krtek::tools
