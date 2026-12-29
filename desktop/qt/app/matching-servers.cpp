// SPDX-License-Identifier: GPL-3.0-or-later
#include "matching-servers.h"

#include <QLoggingCategory>

namespace krtek::app {
namespace {

Q_LOGGING_CATEGORY(log, "krtek.servers")

} // namespace

using locations::Hop;
using Service = service::ServiceState;

MatchingServers::MatchingServers(service::DaemonClient &client,
                                 const service::ServiceState &service, QObject *parent)
    : QObject(parent), m_client(client), m_service(service) {
    connect(&service, &Service::settingsChanged, this, &MatchingServers::ask);
    connect(&service, &Service::relayListChanged, this, &MatchingServers::askAgain);
    connect(&service, &Service::connected, this, &MatchingServers::askWhatHasFailed);
    for (const auto hop : {Hop::Entry, Hop::Exit}) {
        auto &retry = m_hops[size_t(hop)].retry;
        retry.setSingleShot(true);
        connect(&retry, &QTimer::timeout, this, [this, hop] { askFor(hop); });
    }
}

void MatchingServers::neededBy(const QObject *page) {
    ++m_pages;
    connect(page, &QObject::destroyed, this, [this] { --m_pages; });
    askWhatHasFailed();
}

void MatchingServers::askWhatHasFailed() {
    for (auto &hop : m_hops)
        hop.pause = firstPause;
    ask();
}

void MatchingServers::ask() {
    askFor(Hop::Entry);
    askFor(Hop::Exit);
}

void MatchingServers::askAgain() {
    for (auto &hop : m_hops)
        hop.asked.reset();
    ask();
}

void MatchingServers::askFor(Hop hop) {
    auto &state = m_hops[size_t(hop)];
    const auto question = locations::questionFor(hop, m_service.settings());
    if (!question)
        return;
    const auto lists = locations::listsIn(*question, m_service.settings());
    if (state.asked == question && state.lists == lists)
        return;
    state.asked = question;
    state.lists = lists;
    state.retry.stop();
    const auto number = ++state.number;
    m_client.partitionRelays(*question).then(
        this, [this, &state, number](const Result<relays::Partitions, service::CallError> &result) {
            if (number != state.number)
                return;
            if (!result) {
                qCWarning(log).noquote()
                    << "Asking for the servers failed:" << result.error().message;
                onFailed(state);
                return;
            }
            state.pause = firstPause;
            state.answer = result.value();
            emit changed();
        });
}

// Without a connection, the next one asks.
void MatchingServers::onFailed(OfHop &hop) {
    hop.asked.reset();
    if (m_pages == 0 || m_service.contact() != Service::Contact::Connected)
        return;
    hop.retry.start(hop.pause);
    hop.pause = std::min(hop.pause * 2, longestPause);
}

} // namespace krtek::app
