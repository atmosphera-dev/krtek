// SPDX-License-Identifier: GPL-3.0-or-later
#include "connection.h"

#include "channel.h"
#include "status-message.h"

#include <QGrpcHttp2Channel>

using namespace Qt::StringLiterals;

namespace krtek::service {
namespace {

static_assert(int(StatusCode::Unauthenticated) == int(QtGrpc::StatusCode::Unauthenticated));

CallError readStatus(const QGrpcStatus &status, const QGrpcOperation &operation) {
    return {.code = StatusCode(int(status.code())),
            .message = decodeStatusMessage(status.message()),
            .details = statusDetails(operation)};
}

} // namespace

Connection::Connection(const QString &socket, QObject *parent) : QObject(parent) {
    const auto channel = openChannel(socket);
    m_management.attachChannel(channel);
    m_selector.attachChannel(channel);
}

void Connection::listen() {
    m_events = m_management.EventsListen({});
    connect(m_events.get(), &QGrpcServerStream::messageReceived, this, [this] {
        emit heard();
        if (!m_events)
            return;
        if (const auto event = m_events->read<mullvad_daemon::management_interface::DaemonEvent>())
            emit daemonEvent(*event);
    });
    connect(m_events.get(), &QGrpcServerStream::finished, this,
            [this](const QGrpcStatus &status) { emit ended(readStatus(status, *m_events)); });

    // Not every service has upgrades, so the end of this one means nothing.
    m_upgradeEvents = m_management.AppUpgradeEventsListen({});
    connect(m_upgradeEvents.get(), &QGrpcServerStream::messageReceived, this, [this] {
        if (const auto event =
                m_upgradeEvents->read<mullvad_daemon::management_interface::AppUpgradeEvent>())
            emit upgradeEvent(*event);
    });
}

void Connection::call(StartCall start, FinishCall finish) {
    m_waiting.emplace_back(std::move(start), std::move(finish));
    startWaiting();
}

void Connection::startWaiting() {
    while (!m_waiting.empty() && int(m_running.size()) < mostCalls) {
        auto [start, finish] = std::move(m_waiting.front());
        m_waiting.pop_front();
        const quint64 id = m_nextId++;
        auto reply = start(*this);
        connect(reply.get(), &QGrpcCallReply::finished, this,
                [this, id](const QGrpcStatus &status) { onFinished(id, status); });
        m_running.emplace(id, Call{std::move(reply), std::move(finish)});
    }
}

void Connection::onFinished(quint64 id, const QGrpcStatus &status) {
    auto call = m_running.extract(id);
    if (call.empty())
        return;
    // This is a signal of the reply itself, so it has to live a little longer.
    auto *reply = call.mapped().reply.release();
    reply->deleteLater();
    startWaiting();
    emit heard();
    if (status.isOk())
        call.mapped().finish(reply, {.code = StatusCode::Ok});
    else
        call.mapped().finish(nullptr, readStatus(status, *reply));
}

void Connection::close() {
    disconnect(); // from those who listen
    for (auto *stream : {m_events.get(), m_upgradeEvents.get()}) {
        if (stream)
            stream->disconnect(this);
    }
    for (const auto &[id, call] : m_running)
        call.reply->disconnect(this);

    const CallError lost{.code = StatusCode::NoConnection,
                         .message = u"The connection to the service is lost"_s};
    // The replies and streams stay until this object goes: one of them may be the one that has just
    // told of the loss.
    for (const auto &[id, call] : m_running)
        call.finish(nullptr, lost);
    for (const auto &[start, finish] : std::exchange(m_waiting, {}))
        finish(nullptr, lost);
}

} // namespace krtek::service
