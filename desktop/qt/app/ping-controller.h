// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "row-list.h"
#include "session.h"
#include "tools/tool-pages.h"

#include <qqmlregistration.h>

namespace krtek::app {

// "Ping": one button that starts and stops.
class PingController : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")
    Q_PROPERTY(krtek::tools::PingPage state READ state NOTIFY changed)
    // Rows of {key, iconName, isBlocked, title, family, details, server, isServerKnown}, with details of
    // {text, isError}
    Q_PROPERTY(QAbstractItemModel *routes READ routes CONSTANT)
    // Rows of {key, number, text, isError}
    Q_PROPERTY(QAbstractItemModel *probes READ probes CONSTANT)

public:
    explicit PingController(Session &session);

    const tools::PingPage &state() const { return m_state; }
    QAbstractItemModel *routes() { return &m_routes; }
    QAbstractItemModel *probes() { return &m_probes; }

    Q_INVOKABLE void edit(const QString &text);
    Q_INVOKABLE void start(); // also with Enter
    // Keeps the replies that already came in. Leaving the page stops it too.
    Q_INVOKABLE void stop();

signals:
    void changed();

private:
    void update();

    Session &m_session;
    tools::PingSession m_tool;
    tools::PingPage m_state;
    RowsOf<tools::RouteRow> m_routes;
    RowsOf<tools::ProbeRow> m_probes;
};

} // namespace krtek::app
