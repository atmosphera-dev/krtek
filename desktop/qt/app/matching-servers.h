// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "locations/server-questions.h"
#include "service-state.h"

#include <QTimer>

namespace krtek::app {

// Which servers fit the settings, for each hop. The service is asked again when the settings change in a way
// that matters, and always when there is a new list of servers. Only the answer to the last question counts.
// A question that has failed is asked again: in growing pauses while a page needs the answer, when a page
// starts to need it, and after the next connect.
class MatchingServers : public QObject {
    Q_OBJECT

public:
    MatchingServers(service::DaemonClient &client, const service::ServiceState &service,
                    QObject *parent = nullptr);

    // For as long as the page exists.
    void neededBy(const QObject *page);
    // Empty before the first answer.
    const relays::Partitions &answerFor(locations::Hop hop) const { return hopAt(hop).answer; }

signals:
    void changed();

private:
    static constexpr std::chrono::milliseconds firstPause{500};
    static constexpr std::chrono::milliseconds longestPause{30000};
    struct OfHop {
        std::optional<relays::Query> asked{};
        QList<relays::CustomList> lists{}; // that the question names
        quint64 number = 0;
        relays::Partitions answer{};
        QTimer retry{};
        std::chrono::milliseconds pause = firstPause;
    };
    const OfHop &hopAt(locations::Hop hop) const { return m_hops[size_t(hop)]; }
    void ask();
    void askFor(locations::Hop hop);
    void askAgain();
    void askWhatHasFailed();
    void onFailed(OfHop &hop);

    service::DaemonClient &m_client;
    const service::ServiceState &m_service;
    std::array<OfHop, 2> m_hops;
    int m_pages = 0; // that need the answers
};

} // namespace krtek::app
