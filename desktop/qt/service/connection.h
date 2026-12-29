// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "call-error.h"
#include "management_interface_client.grpc.qpb.h"
#include "relay_selector_client.grpc.qpb.h"

#include <QObject>

#include <deque>
#include <functional>
#include <unordered_map>

namespace krtek::service {

// One connection to the service, from its start to its loss. Nothing of it can arrive later: its
// calls and streams are gone with it, and each call that is still open is answered with NoConnection.
class Connection : public QObject {
    Q_OBJECT

public:
    using Management = mullvad_daemon::management_interface::ManagementService::Client;
    using Selector = mullvad_daemon::relay_selector::RelaySelectorService::Client;
    using StartCall = std::function<std::unique_ptr<QGrpcCallReply>(Connection &)>;
    // Gets the answer, or why there is none.
    using FinishCall = std::function<void(const QGrpcCallReply *, const CallError &)>;

    // The service closes a connection with more than about 100 calls at once.
    static constexpr int mostCalls = 64;

    // `socket` without links in its path.
    explicit Connection(const QString &socket, QObject *parent = nullptr);

    Management &management() { return m_management; }
    Selector &selector() { return m_selector; }

    // More than `mostCalls` wait for their turn.
    void call(StartCall start, FinishCall finish);
    // The connection ends with this stream.
    void listen();
    // Answers all open calls. Nothing is heard of this connection afterwards.
    void close();

signals:
    void heard(); // anything at all
    void daemonEvent(const mullvad_daemon::management_interface::DaemonEvent &event);
    void upgradeEvent(const mullvad_daemon::management_interface::AppUpgradeEvent &event);
    void ended(const krtek::service::CallError &error);

private:
    struct Call {
        std::unique_ptr<QGrpcCallReply> reply;
        FinishCall finish;
    };
    void startWaiting();
    void onFinished(quint64 id, const QGrpcStatus &status);

    std::unique_ptr<QGrpcServerStream> m_events;
    std::unique_ptr<QGrpcServerStream> m_upgradeEvents;
    std::deque<std::pair<StartCall, FinishCall>> m_waiting;
    std::unordered_map<quint64, Call> m_running;
    quint64 m_nextId = 0;
    // They hold the channel. As the last members they go first, so that no reply or stream tries to
    // cancel itself on a socket that is closed.
    Management m_management;
    Selector m_selector;
};

} // namespace krtek::service
