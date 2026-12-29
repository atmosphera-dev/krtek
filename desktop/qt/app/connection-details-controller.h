// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "home/connection-details.h"
#include "session.h"

#include <qqmlregistration.h>

namespace krtek::app {

class ConnectionDetailsController : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")
    Q_PROPERTY(krtek::home::ConnectionDetails state READ state NOTIFY changed)

public:
    explicit ConnectionDetailsController(Session &session);

    home::ConnectionDetails state() const;

signals:
    void changed();

private:
    const Connection &m_connection;
};

} // namespace krtek::app
