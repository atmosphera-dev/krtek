// SPDX-License-Identifier: GPL-3.0-or-later
#include "tray.h"

using namespace Qt::StringLiterals;

namespace krtek::app {
namespace {

using desktop::TrayAction;

} // namespace

Tray::Tray(const Catalog &catalog, const Preferences &preferences,
           const service::ServiceState &service, const Account &account, const Home &home,
           Connection &connection, const QDBusConnection &bus, QObject *parent)
    : QObject(parent), m_catalog(catalog), m_preferences(preferences), m_service(service),
      m_account(account), m_home(home), m_connection(connection), m_item(bus), m_lock(pace) {
    m_item.setImages(TrayPictures::placeholder());
    m_item.setTooltip(productName());
    connect(&m_item, &TrayItem::clicked, this, &Tray::clicked);
    connect(&m_item.menu(), &TrayMenu::chosen, this,
            [this](int action) { onChosen(desktop::TrayAction(action)); });
    connect(&m_lock, &desktop::FrameAnimation::frameShown, this, &Tray::showPicture);
    m_steps.setInterval(pace);
    connect(&m_steps, &QTimer::timeout, this, &Tray::step);

    connect(&service, &service::ServiceState::settingsChanged, this, &Tray::update);
    connect(&home, &Home::changed, this, &Tray::update);
    connect(&catalog, &Catalog::languageChanged, this, &Tray::update);
    connect(&preferences, &Preferences::changed, this, &Tray::showPicture);
    connect(&service, &service::ServiceState::connected, this, &Tray::start);
    m_patience.setSingleShot(true);
    connect(&m_patience, &QTimer::timeout, this, &Tray::start);
    m_patience.start(patience);
    update();
}

desktop::TrayState Tray::state() const {
    const auto home = m_home.state();
    return {.home = home,
            .loggedIn = m_account.isLoggedIn(),
            .tunnel = desktop::tunnelForTray(home.known, m_connection.state(),
                                             m_service.settings().lockdownMode)};
}

void Tray::start() {
    if (m_isStarted)
        return;
    m_isStarted = true;
    m_patience.stop();
    m_lockEnd = desktop::lockFrame(state());
    m_lock.play(m_lockEnd, m_lockEnd);
    // Nothing was shown that a wipe could lead away from.
    const auto established = home::hero(m_home.state(), {}, m_catalog).established;
    m_mole = {established, established};
    m_wipe = mascot::Wipe(established);
    update();
    showPicture();
}

void Tray::update() {
    const auto now = state();
    m_item.menu().setItems(desktop::trayMenu(now, m_catalog));
    if (!m_isStarted)
        return;
    m_item.setTooltip(desktop::trayTooltip(now, m_catalog));
    const int end = desktop::lockFrame(now);
    if (std::exchange(m_lockEnd, end) != end)
        m_lock.play(end);
    // The window asks the same function, so the two never say different things.
    const auto hero = home::hero(now.home, m_connection.place(), m_catalog);
    if (const mascot::State mole{hero.established, hero.destination}; mole != m_mole)
        show(mole);
}

void Tray::show(const mascot::State &mole) {
    m_mole = mole;
    m_wipe.show(mole, m_isMotionReduced);
    m_steps.start();
    showPicture();
}

void Tray::step() {
    if (m_wipe.isFinished())
        return m_steps.stop();
    m_wipe.advance(static_cast<int>(pace.count()));
    showPicture();
}

void Tray::showPicture() {
    if (!m_isStarted)
        return;
    m_item.setImages(m_preferences.values().monochromaticIcon
                         ? TrayPictures::lock(m_lock.frame(), m_hasDot)
                         : m_pictures.mole(m_wipe, m_hasDot));
}

void Tray::setDot(bool isShown) {
    m_hasDot = isShown;
    showPicture();
}

// Something may be connecting at this moment.
void Tray::setReducedMotion(bool isReduced) {
    m_isMotionReduced = isReduced;
    show(m_mole);
}

void Tray::onChosen(TrayAction action) {
    switch (action) {
    case TrayAction::Open:
        return emit openRequested();
    case TrayAction::Connect:
        m_connection.connectTunnel();
        return;
    case TrayAction::Reconnect:
        m_connection.reconnectTunnel();
        return;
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
