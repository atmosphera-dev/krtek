// SPDX-License-Identifier: GPL-3.0-or-later
#include "ping-controller.h"

namespace krtek::app {

PingController::PingController(Session &session)
    : m_session(session), m_tool(session.networkCalls) {
    connect(&m_tool, &tools::PingSession::changed, this, &PingController::update);
    connect(&session.service, &service::ServiceState::networksChanged, this,
            &PingController::update);
    connect(&session.catalog, &Catalog::languageChanged, this, &PingController::update);
    update();
}

void PingController::update() {
    const Catalog &catalog = m_session.catalog;
    m_state = tools::pingPage(m_tool.state(), m_session.service.networks().support.ping, catalog);
    m_routes.setRows(tools::pingRouteRows(m_tool.state(), catalog));
    m_probes.setRows(tools::probeRows(m_tool.state(), catalog));
    emit changed();
}

void PingController::edit(const QString &text) {
    m_tool.edit(text);
}

void PingController::start() {
    if (m_state.isAvailable)
        m_tool.start();
}

void PingController::stop() {
    m_tool.stop();
}

} // namespace krtek::app
