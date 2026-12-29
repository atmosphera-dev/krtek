// SPDX-License-Identifier: GPL-3.0-or-later
#include "connection-details-controller.h"

namespace krtek::app {

ConnectionDetailsController::ConnectionDetailsController(Session &session)
    : m_connection(session.connection) {
    connect(&m_connection, &Connection::changed, this, &ConnectionDetailsController::changed);
}

home::ConnectionDetails ConnectionDetailsController::state() const {
    return home::connectionDetails(m_connection.state(), m_connection.place());
}

} // namespace krtek::app
