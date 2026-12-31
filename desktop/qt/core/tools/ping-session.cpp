// SPDX-License-Identifier: GPL-3.0-or-later
#include "tools/ping-session.h"

#include "private-networks/domain-name.h"
#include "private-networks/ip-range.h"

#include <QTimer>

#include <algorithm>
#include <cmath>

namespace krtek::tools {
namespace {

// How often it looks again before it gives up.
constexpr int longestWait = 60;

} // namespace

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

PingMessage unresolvedMessage(const QList<DnsAnswer> &answers) {
    using networks::DnsOutcome;
    const auto is = [&answers](DnsOutcome outcome) {
        return std::ranges::any_of(
            answers, [outcome](const DnsAnswer &answer) { return answer.outcome == outcome; });
    };
    const auto hasCode = [&answers](uint code) {
        return std::ranges::any_of(answers, [code](const DnsAnswer &answer) {
            return answer.outcome == DnsOutcome::Response && answer.responseCode == code;
        });
    };
    constexpr uint noError = 0;
    constexpr uint serverFailure = 2;
    constexpr uint noSuchDomain = 3;
    if (std::ranges::any_of(answers, [](const DnsAnswer &answer) {
            return answer.route.blockReason == networks::BlockReason::PrivateDns;
        }))
        return PingMessage::EncryptedDns;
    // Without records of one kind, the other one can still have some.
    if (hasCode(noSuchDomain))
        return PingMessage::UnknownName;
    if (is(DnsOutcome::Timeout))
        return PingMessage::NoAnswer;
    return hasCode(noError) && !hasCode(serverFailure) ? PingMessage::NoAddress
                                                       : PingMessage::LookupFailed;
}

PingSession::PingSession(ToolCalls &calls, std::chrono::milliseconds pause, QObject *parent)
    : QObject(parent), m_calls(calls), m_pause(pause) {}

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
    m_waited = 0;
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
              next(result ? std::optional(result.value()) : std::nullopt);
          });
}

void PingSession::lookUp(const QString &domain) {
    await(m_calls.runDnsCheck(domain), [this](const Result<QList<DnsAnswer>, ToolError> &result) {
        if (!result)
            return finish(result.error() == ToolError::Unsupported ? PingMessage::Unsupported
                                                                   : PingMessage::LookupFailed);
        if (const auto address = addressToPing(result.value()))
            return pingAddress(*address);
        finish(unresolvedMessage(result.value()));
    });
}

void PingSession::pingAddress(const QString &address) {
    m_state.destination = address;
    readRoute([this](const std::optional<Route> &route) {
        m_state.route = route.value_or(Route());
        m_state.firstRoute = m_state.route;
        if (m_state.route->kind == networks::RouteKind::Blocked)
            return finish();
        if (announce())
            sendNext();
    });
}

void PingSession::sendNext() {
    if (m_state.probes.size() == pingPackets)
        return finish();
    readRoute([this](const std::optional<Route> &before) {
        if (before && follow(*before) && !announce())
            return;
        if (!before || before->kind == networks::RouteKind::Blocked)
            return lookAgainLater(before.has_value());
        await(m_calls.ping(*m_state.destination), [this](const PingProbe &probe) {
            readRoute(
                [this, probe](const std::optional<Route> &after) { takeProbe(probe, after); });
        });
    });
}

void PingSession::takeProbe(const PingProbe &probe, const std::optional<Route> &after) {
    if (probe.outcome == ProbeOutcome::NotInstalled)
        return finish(PingMessage::NotInstalled);
    if (probe.outcome == ProbeOutcome::NotStarted) {
        m_state.reason = probe.reason;
        return finish(PingMessage::NotStarted);
    }
    if (after && !follow(*after)) {
        m_waited = 0;
        m_state.probes << probe;
    } else {
        m_state.leftOut += probe.wasSent ? 1 : 0;
        if (++m_waited > longestWait)
            return finish(PingMessage::AlwaysChanging);
    }
    if (announce())
        sendNext();
}

bool PingSession::follow(const Route &route) {
    if (route == m_state.route)
        return false;
    m_state.route = route;
    m_state.changes << RouteChange{.route = route, .after = m_state.probes.size()};
    return true;
}

// For example until the tunnel has connected again. The route says why nothing is sent meanwhile.
void PingSession::lookAgainLater(bool isRouteKnown) {
    if (m_waited == longestWait) {
        // Then the last one that was read is not the reason.
        if (!isRouteKnown)
            m_state.route = Route();
        return finish();
    }
    ++m_waited;
    QTimer::singleShot(m_pause, this, [this, run = m_run] {
        if (run == m_run)
            sendNext();
    });
}

void PingSession::finish(const std::optional<PingMessage> &message) {
    ++m_run;
    m_state.isRunning = false;
    m_state.message = message;
    emit changed();
}

} // namespace krtek::tools
