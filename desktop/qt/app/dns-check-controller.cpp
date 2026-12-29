// SPDX-License-Identifier: GPL-3.0-or-later
#include "dns-check-controller.h"

namespace krtek::app {

DnsCheckController::DnsCheckController(Session &session)
    : m_session(session), m_tool(session.networkCalls) {
    connect(&m_tool, &tools::DnsCheckSession::changed, this, &DnsCheckController::update);
    connect(&session.service, &service::ServiceState::networksChanged, this,
            &DnsCheckController::update);
    connect(&session.catalog, &Catalog::languageChanged, this, &DnsCheckController::update);
    update();
}

void DnsCheckController::update() {
    const Catalog &catalog = m_session.catalog;
    m_state =
        tools::dnsCheckPage(m_tool.state(), m_session.service.networks().support.dnsCheck, catalog);
    m_routes.setRows(tools::dnsRouteRows(m_tool.state(), catalog));
    m_answers.setRows(tools::answerRows(m_tool.state(), catalog));
    emit changed();
}

void DnsCheckController::edit(const QString &text) {
    m_tool.edit(text);
}

void DnsCheckController::start() {
    if (m_state.isAvailable)
        m_tool.start();
}

} // namespace krtek::app
