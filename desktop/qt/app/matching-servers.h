// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "locations/server-questions.h"
#include "service-state.h"

namespace krtek::app {

// Which servers fit the settings, for each hop. The service is asked again when the settings change in a way
// that matters, and always when there is a new list of servers. Only the answer to the last question counts.
class MatchingServers : public QObject {
    Q_OBJECT

public:
    MatchingServers(service::DaemonClient &client, const service::ServiceState &service,
                    QObject *parent = nullptr);

    // Empty before the first answer.
    const relays::Partitions &answerFor(locations::Hop hop) const { return hopAt(hop).answer; }

signals:
    void changed();

private:
    struct OfHop {
        std::optional<relays::Query> asked{};
        quint64 number = 0;
        relays::Partitions answer{};
    };
    const OfHop &hopAt(locations::Hop hop) const { return m_hops[size_t(hop)]; }
    void ask();
    void askFor(locations::Hop hop);
    void askAgain();

    service::DaemonClient &m_client;
    const service::ServiceState &m_service;
    std::array<OfHop, 2> m_hops;
};

} // namespace krtek::app
