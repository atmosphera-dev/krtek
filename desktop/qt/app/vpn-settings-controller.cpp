// SPDX-License-Identifier: GPL-3.0-or-later
#include "vpn-settings-controller.h"

using namespace Qt::StringLiterals;

namespace krtek::app {
namespace {

// The name that the active features use for it.
const auto blockerSection = u"dns-blocker-setting"_s;

} // namespace

VpnSettingsController::VpnSettingsController(Session &session, const PageEntry &entry)
    : m_session(session), m_pageId(entry.id),
      m_showsBlockers(entry.openSections.value(
          blockerSection, entry.arguments.value(u"section"_s) == blockerSection)) {
    using Service = service::ServiceState;
    connect(&session.service, &Service::settingsChanged, this, &VpnSettingsController::update);
    connect(&session.catalog, &Catalog::languageChanged, this, &VpnSettingsController::update);
    connect(&session.startUp, &StartUp::changed, this, &VpnSettingsController::changed);
    connect(&m_dns, &settings::DnsEditing::changed, this, &VpnSettingsController::updateDns);
    connect(
        &m_dns, &settings::DnsEditing::changeRequested, this,
        [this](const settings::DnsChange &change) { m_session.mullvadSettings.changeDns(change); });
    connect(&m_dns, &settings::DnsEditing::saveRequested, this,
            [this](int save, const settings::DnsChange &change) {
                m_session.mullvadSettings.changeDns(change).then(
                    this, [this, save](bool worked) { m_dns.onSaved(save, worked); });
            });
    update();
}

void VpnSettingsController::update() {
    const auto &settings = m_session.service.settings();
    m_state = settings::vpnPage(settings, m_session.catalog);
    m_blockers.setRows(settings::blockerRows(settings.tunnelOptions.dns, m_session.catalog));
    m_dns.setOptions(settings.tunnelOptions.dns);
    emit changed();
}

void VpnSettingsController::updateDns() {
    m_addresses.setRows(m_dns.rows());
    emit dnsChanged();
}

void VpnSettingsController::showBlockers(bool shown) {
    m_showsBlockers = shown;
    m_session.navigation.rememberSection(m_pageId, blockerSection, shown);
    emit changed();
}

void VpnSettingsController::setBlocker(int row, bool on) {
    m_session.mullvadSettings.changeDns({[row, on](const settings::DnsOptions &newest) {
        return settings::withBlocker(newest, settings::Blocker(row), on);
    }});
}

void VpnSettingsController::chooseIpVersion(int position) {
    m_session.mullvadSettings.changeRelays([position](settings::RelayChoice newest) {
        newest.ipVersion = settings::ipVersionAt(position);
        return newest;
    });
}

void VpnSettingsController::setMtu(const QString &text) {
    const auto mtu = settings::mtuOf(text);
    if (!mtu)
        return;
    m_session.mullvadSettings.setMtu(*mtu).then(this, [this, change = ++m_lastMtu](bool worked) {
        if (!worked && change == m_lastMtu)
            emit mtuNotSaved();
    });
}

} // namespace krtek::app
