// SPDX-License-Identifier: GPL-3.0-or-later
#include "tools/ping-session.h"

#include "private-networks/domain-name.h"
#include "private-networks/ip-range.h"

#include <algorithm>
#include <cmath>

namespace krtek::tools {

using networks::DnsAnswer;
using networks::Route;
using networks::ToolError;

std::optional<PingTarget> readPingTarget(const QString &input) {
    if (const auto address = networks::normalizeAddress(QStringView(input).trimmed()))
        return PingTarget{.address = address};
    const auto domain = networks::normalizeDomainName(input);
    return domain ? std::optional(PingTarget{.domain = domain}) : std::nullopt;
}

std::optional<QString> addressToPing(const QList<DnsAnswer> &answers) {
    for (const DnsAnswer &answer : answers) {
        if (answer.outcome != networks::DnsOutcome::Response || answer.responseCode != 0u)
            continue;
        for (const QString &text : answer.addresses) {
            if (const auto address = networks::normalizeAddress(text))
                return address;
        }
    }
    return {};
}

PingSummary summarizeProbes(const QList<PingProbe> &probes) {
    PingSummary summary;
    double total = 0;
    for (const PingProbe &probe : probes) {
        summary.sent += probe.wasSent ? 1 : 0;
        summary.received += probe.latencyMs ? 1 : 0;
        total += probe.latencyMs.value_or(0);
    }
    if (summary.sent > 0)
        summary.lossPercent =
            int(std::lround(100.0 * (summary.sent - summary.received) / summary.sent));
    if (summary.received > 0)
        summary.averageMs = total / summary.received;
    return summary;
}

PingSession::PingSession(ToolCalls &calls, QObject *parent) : QObject(parent), m_calls(calls) {}

PingSession::~PingSession() {
    if (!m_state.isRunning)
        return;
    // The packet on its way is answered at once, and nothing may follow it.
    ++m_run;
    m_calls.stopPing();
}

void PingSession::edit(const QString &text) {
    if (m_state.isRunning || text == m_state.text)
        return;
    m_state = {.text = text};
    emit changed();
}

void PingSession::start() {
    if (m_state.isRunning)
        return;
    const auto target = readPingTarget(m_state.text);
    m_state = {.text = m_state.text, .isRunning = target.has_value(), .isInvalid = !target};
    ++m_run;
    if (!announce() || !target)
        return;
    if (target->address)
        pingAddress(*target->address);
    else
        lookUp(*target->domain);
}

void PingSession::stop() {
    if (!m_state.isRunning)
        return;
    ++m_run;
    m_state.isRunning = false;
    m_calls.stopPing();
    emit changed();
}

bool PingSession::announce() {
    const quint64 run = m_run;
    emit changed();
    return run == m_run;
}

template <typename Value, typename Next>
void PingSession::await(const QFuture<Value> &answer, Next next) {
    QFuture<Value>(answer).then(this, [this, run = m_run, next](const Value &value) {
        if (run == m_run)
            next(value);
    });
}

template <typename Next> void PingSession::readRoute(Next next) {
    await(m_calls.inspectPingRoute(*m_state.destination),
          [this, next](const Result<Route, ToolError> &result) {
              if (!result && result.error() == ToolError::Unsupported && !m_state.route) {
                  m_state.destination.reset();
                  return finish(PingMessage::Unsupported);
              }
              next(result ? result.value() : Route());
          });
}

void PingSession::lookUp(const QString &domain) {
    await(m_calls.runDnsCheck(domain), [this](const Result<QList<DnsAnswer>, ToolError> &result) {
        if (!result)
            return finish(result.error() == ToolError::Unsupported ? PingMessage::Unsupported
                                                                   : PingMessage::LookupFailed);
        if (const auto address = addressToPing(result.value()))
            return pingAddress(*address);
        const bool isBlocked = std::ranges::any_of(result.value(), [](const DnsAnswer &answer) {
            return answer.route.blockReason == networks::BlockReason::PrivateDns;
        });
        finish(isBlocked ? PingMessage::EncryptedDns : PingMessage::LookupFailed);
    });
}

void PingSession::pingAddress(const QString &address) {
    m_state.destination = address;
    readRoute([this](const Route &route) {
        m_state.route = route;
        if (route.kind == networks::RouteKind::Blocked)
            return finish();
        if (announce())
            sendNext();
    });
}

void PingSession::sendNext() {
    constexpr qsizetype packets = 4;
    if (m_state.probes.size() == packets)
        return finish();
    readRoute([this](const Route &before) {
        if (before != m_state.route)
            return finish(PingMessage::NetworkChanged);
        await(m_calls.ping(*m_state.destination), [this](const PingProbe &probe) {
            readRoute([this, probe](const Route &after) {
                if (after != m_state.route)
                    return finish(PingMessage::NetworkChanged);
                m_state.probes << probe;
                if (announce())
                    sendNext();
            });
        });
    });
}

void PingSession::finish(const std::optional<PingMessage> &message) {
    ++m_run;
    m_state.isRunning = false;
    m_state.message = message;
    emit changed();
}

} // namespace krtek::tools
