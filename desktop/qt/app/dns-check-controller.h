// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "row-list.h"
#include "session.h"
#include "tools/tool-pages.h"

#include <qqmlregistration.h>

namespace krtek::app {

// "DNS check". It can't be stopped, so its button waits.
class DnsCheckController : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")
    Q_PROPERTY(krtek::tools::DnsCheckPage state READ state NOTIFY changed)
    // Rows of {key, iconName, isBlocked, title, family, details, server, isServerKnown}, with details of
    // {text, isError}
    Q_PROPERTY(QAbstractItemModel *routes READ routes CONSTANT)
    // Rows of {key, family, status, succeeded, detail, addresses, isEmpty}
    Q_PROPERTY(QAbstractItemModel *answers READ answers CONSTANT)

public:
    explicit DnsCheckController(Session &session);

    const tools::DnsCheckPage &state() const { return m_state; }
    QAbstractItemModel *routes() { return &m_routes; }
    QAbstractItemModel *answers() { return &m_answers; }

    Q_INVOKABLE void edit(const QString &text);
    Q_INVOKABLE void start(); // also with Enter

signals:
    void changed();

private:
    void update();

    Session &m_session;
    tools::DnsCheckSession m_tool;
    tools::DnsCheckPage m_state;
    RowsOf<tools::RouteRow> m_routes;
    RowsOf<tools::AnswerRow> m_answers;
};

} // namespace krtek::app
