// SPDX-License-Identifier: GPL-3.0-or-later
#include "tray.h"

#include <QImage>

using namespace Qt::StringLiterals;

namespace krtek::app {
namespace {

using desktop::TrayAction;

TrayImage readIcon(const QString &file) {
    const QImage image(u":/krtek/tray/"_s + file);
    if (image.isNull())
        qFatal("The icon %ls is missing in the program", qUtf16Printable(file));
    return toTrayImage(image);
}

} // namespace

Tray::Tray(const Catalog &catalog, const Preferences &preferences,
           const service::ServiceState &service, const Account &account, Connection &connection,
           const QDBusConnection &bus, QObject *parent)
    : QObject(parent), m_catalog(catalog), m_preferences(preferences), m_service(service),
      m_account(account), m_connection(connection), m_item(bus), m_lock(pace) {
    m_item.setImage(readIcon(u"lock-placeholder.png"_s));
    m_item.setTooltip(productName());
    connect(&m_item, &TrayItem::clicked, this, &Tray::clicked);
    connect(&m_item.menu(), &TrayMenu::chosen, this, &Tray::onChosen);
    connect(&m_lock, &desktop::FrameAnimation::frameShown, this, &Tray::showFrame);

    connect(&service, &service::ServiceState::contactChanged, this, &Tray::update);
    connect(&service, &service::ServiceState::settingsChanged, this, &Tray::update);
    connect(&account, &Account::changed, this, &Tray::update);
    connect(&connection, &Connection::changed, this, &Tray::update);
    connect(&catalog, &Catalog::languageChanged, this, &Tray::update);
    connect(&preferences, &Preferences::changed, this, &Tray::showFrame);
    connect(&service, &service::ServiceState::connected, this, &Tray::start);
    m_patience.setSingleShot(true);
    connect(&m_patience, &QTimer::timeout, this, &Tray::start);
    m_patience.start(patience);
    update();
}

desktop::TrayState Tray::state() const {
    const bool hasService = m_service.contact() == service::ServiceState::Contact::Connected;
    return {.hasService = hasService,
            .loggedIn = m_account.isLoggedIn(),
            .tunnel = desktop::tunnelForTray(hasService, m_connection.state(),
                                             m_service.settings().lockdownMode)};
}

void Tray::start() {
    if (m_isStarted)
        return;
    m_isStarted = true;
    m_patience.stop();
    m_end = desktop::trayFrame(state().tunnel);
    m_lock.play(m_end, m_end);
    update();
}

void Tray::update() {
    const auto now = state();
    m_item.menu().setItems(desktop::trayMenu(now, m_catalog));
    if (!m_isStarted)
        return;
    m_item.setTooltip(desktop::trayTooltip(now, m_catalog));
    const int end = desktop::trayFrame(now.tunnel);
    if (std::exchange(m_end, end) != end)
        m_lock.play(end);
}

void Tray::showFrame() {
    if (m_isStarted)
        m_item.setImage(readIcon(desktop::trayIconFile(
            m_lock.frame(), m_preferences.values().monochromaticIcon, m_hasDot)));
}

void Tray::setDot(bool isShown) {
    m_hasDot = isShown;
    showFrame();
}

void Tray::onChosen(TrayAction action) {
    switch (action) {
    case TrayAction::Open:
        return emit openRequested();
    case TrayAction::Connect:
        return m_connection.connectTunnel();
    case TrayAction::Reconnect:
        return m_connection.reconnectTunnel();
    case TrayAction::Disconnect:
        m_connection.disconnectTunnel(tunnel::DisconnectSource::TrayDisconnect);
        return;
    case TrayAction::Quit:
        return emit quitRequested();
    case TrayAction::Separator:
        return;
    }
}

} // namespace krtek::app
