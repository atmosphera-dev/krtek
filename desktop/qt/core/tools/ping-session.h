// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "tools/tool-calls.h"

#include <QObject>

namespace krtek::tools {

struct PingTarget {
    // One of them.
    std::optional<QString> address{};
    std::optional<QString> domain{};

    bool operator==(const PingTarget &) const = default;
};
std::optional<PingTarget> readPingTarget(const QString &input);
// The first address of a successful answer.
std::optional<QString> addressToPing(const QList<networks::DnsAnswer> &answers);

struct PingSummary {
    int sent = 0;
    int received = 0;
    std::optional<int> lossPercent{}; // missing when nothing was sent
    std::optional<double> averageMs{};

    bool operator==(const PingSummary &) const = default;
};
PingSummary summarizeProbes(const QList<PingProbe> &probes);

enum class PingMessage { LookupFailed, EncryptedDns, NetworkChanged, Unsupported };

struct PingState {
    QString text{};
    bool isRunning = false;
    bool isInvalid = false;
    std::optional<QString> destination{};
    std::optional<networks::Route> route{};
    QList<PingProbe> probes{};
    std::optional<PingMessage> message{};
};

// One page for pings: four packets. The route is read before and after each, so that a result is only
// shown under the route that it really took. Nothing is sent to a destination that is blocked.
class PingSession : public QObject {
    Q_OBJECT

public:
    explicit PingSession(ToolCalls &calls, QObject *parent = nullptr);
    // Leaving the page stops it.
    ~PingSession() override;

    const PingState &state() const { return m_state; }

    // Another text forgets the results.
    void edit(const QString &text);
    void start();
    // Keeps the replies that already came in.
    void stop();

signals:
    void changed();

private:
    // Goes on with `next(value)`, unless the run is over by then.
    template <typename Value, typename Next> void await(const QFuture<Value> &answer, Next next);
    // Gives an unknown route for one that can't be told.
    template <typename Next> void readRoute(Next next);
    // Tells about a change. False if somebody who heard of it has ended this run.
    bool announce();
    void lookUp(const QString &domain);
    void pingAddress(const QString &address);
    void sendNext();
    void finish(const std::optional<PingMessage> &message = {});

    ToolCalls &m_calls;
    PingState m_state;
    quint64 m_run = 0;
};

} // namespace krtek::tools
