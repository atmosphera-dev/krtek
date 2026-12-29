// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "session.h"

#include <qqmlregistration.h>

namespace krtek::app {

// Stands in for a page that doesn't exist yet.
class PlaceholderController : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")
    Q_PROPERTY(QString title READ title NOTIFY titleChanged)

public:
    PlaceholderController(Session &session, const PageEntry &entry);

    QString title() const;

signals:
    void titleChanged();

private:
    const Catalog &m_catalog;
    const Route m_route;
};

} // namespace krtek::app
