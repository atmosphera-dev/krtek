// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "tools/tool-calls.h"

#include <QObject>

#include <chrono>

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

// In one run, if the network lets it.
constexpr qsizetype pingPackets = 4;

enum class PingMessage {
    // The name has no address, for one of these reasons.
    LookupFailed,
    UnknownName,
    NoAddress,
    NoAnswer,
    EncryptedDns,
    AlwaysChanging,
    NotInstalled,
    NotStarted,
    Unsupported,
};
// Why there is no address for a name.
PingMessage unresolvedMessage(const QList<networks::DnsAnswer> &answers);

struct RouteChange {
    networks::Route route{};
    qsizetype after = 0; // so many packets

    bool operator==(const RouteChange &) const = default;
};

struct PingState {
    QString text{};
    bool isRunning = false;
    bool isInvalid = false;
    std::optional<QString> destination{};
    std::optional<networks::Route> route{};
    // Of the packets before the first of the `changes`.
    std::optional<networks::Route> firstRoute{};
    QList<PingProbe> probes{};
    QList<RouteChange> changes{};
    // Sent while the network changed. Nobody knows which way they took.
    int leftOut = 0;
    std::optional<PingMessage> message{};
    QString reason{}; // with NotStarted
};

// One page for pings: four packets. The route is read before and after each, so that a result is only
// shown for the route that it really took. It goes on over another network. Nothing is sent while the
// destination is blocked, and that is looked at again for a minute.
class PingSession : public QObject {
    Q_OBJECT

public:
    explicit PingSession(ToolCalls &calls,
                         std::chrono::milliseconds pause = std::chrono::seconds(1),
                         QObject *parent = nullptr);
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
    // Gives nothing for a route that can't be told.
    template <typename Next> void readRoute(Next next);
    // Tells the new route, and whether it is one.
    bool follow(const networks::Route &route);
    void lookAgainLater(bool isRouteKnown);
    void takeProbe(const PingProbe &probe, const std::optional<networks::Route> &after);
    // Tells about a change. False if somebody who heard of it has ended this run.
    bool announce();
    void lookUp(const QString &domain);
    void pingAddress(const QString &address);
    void sendNext();
    void finish(const std::optional<PingMessage> &message = {});

    ToolCalls &m_calls;
    PingState m_state;
    const std::chrono::milliseconds m_pause;
    quint64 m_run = 0;
    int m_waited = 0; // since the last packet that counted
};

} // namespace krtek::tools
