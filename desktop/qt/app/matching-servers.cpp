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
    // What was asked while the service went away has failed.
    connect(&service, &Service::connected, this, &MatchingServers::ask);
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
    if (!question || state.asked == question)
        return;
    state.asked = question;
    const auto number = ++state.number;
    m_client.partitionRelays(*question).then(
        this, [this, &state, number](const Result<relays::Partitions, service::CallError> &result) {
            if (number != state.number)
                return;
            if (!result) {
                qCWarning(log).noquote()
                    << "Asking for the servers failed:" << result.error().message;
                state.asked.reset();
                return;
            }
            state.answer = result.value();
            emit changed();
        });
}

} // namespace krtek::app
