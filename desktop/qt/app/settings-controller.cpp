// SPDX-License-Identifier: GPL-3.0-or-later
#include "settings-controller.h"

#include "private-networks/editor-texts.h"

namespace krtek::app {

SettingsController::SettingsController(Session &session) : m_session(session) {
    using Service = service::ServiceState;
    connect(&session.home, &Home::changed, this, &SettingsController::update);
    connect(&session.service, &Service::settingsChanged, this, &SettingsController::update);
    connect(&session.versions, &Versions::changed, this, &SettingsController::update);
    connect(&session.catalog, &Catalog::languageChanged, this, &SettingsController::update);
    connect(&session.quit, &Quit::changed, this, &SettingsController::quitChanged);
    connect(&session.catalog, &Catalog::languageChanged, this, &SettingsController::quitChanged);
    update();
}

void SettingsController::update() {
    using enum settings::OverviewGroup;
    const auto &service = m_session.service;
    const auto &local = service.networks().local;
    const bool hasService = service.contact() == service::ServiceState::Contact::Connected;
    const settings::OverviewInput input{.hasAccount = hasService && m_session.account.isLoggedIn(),
                                        .settings = service.settings(),
                                        .condition = m_session.policySaver.condition(),
                                        .splitDns = networks::splitDnsReport(local),
                                        .version = m_session.versions.current(),
                                        .hasUpdate =
                                            m_session.versions.info().suggested.has_value()};
    const auto rowsOf = [&](settings::OverviewGroup group) {
        return settings::overviewRows(group, input, m_session.catalog);
    };
    m_mullvad.setRows(rowsOf(Mullvad));
    m_wireGuard.setRows(rowsOf(WireGuard));
    m_vpn.setRows(rowsOf(Vpn));
    m_tools.setRows(rowsOf(Tools));
    m_application.setRows(rowsOf(Application));
    m_support.setRows(rowsOf(Support));
}

QString SettingsController::quitProblem() const {
    return networks::problemText(m_session.quit.problem(), m_session.catalog);
}

void SettingsController::open(const QString &key) {
    for (const auto *group :
         {&m_mullvad, &m_wireGuard, &m_vpn, &m_tools, &m_application, &m_support}) {
        for (const auto &row : group->rows()) {
            if (row.key != key)
                continue;
            if (const auto *url = std::get_if<QUrl>(&row.target))
                m_session.links.open(*url);
            else
                m_session.navigation.push(std::get<Route>(row.target));
            return;
        }
    }
}

} // namespace krtek::app
