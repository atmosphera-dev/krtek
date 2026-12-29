// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "desktop/frame-animation.h"
#include "home.h"
#include "preferences.h"
#include "tray-item.h"
#include "tray-pictures.h"

namespace krtek::app {

// Krtek in the tray: the mole of the window, which shows what both connections do, and a menu for Mullvad.
class Tray : public QObject {
    Q_OBJECT

public:
    // The first icon says nothing. The mole comes with the first state of the service, or after so long
    // without one.
    static constexpr std::chrono::milliseconds patience = std::chrono::seconds(2);
    static constexpr std::chrono::milliseconds pace{100};

    Tray(const Catalog &catalog, const Preferences &preferences,
         const service::ServiceState &service, const Account &account, const Home &home,
         Connection &connection, const QDBusConnection &bus, QObject *parent = nullptr);

    // Something needs the attention of the user.
    void setDot(bool isShown);
    // The picture then changes at once.
    void setReducedMotion(bool isReduced);
    // What the panel gets.
    TrayItem &item() { return m_item; }

signals:
    void clicked(const QString &activationToken);
    void openRequested();
    void quitRequested();

private:
    desktop::TrayState state() const;
    void start();
    void update();
    void show(const mascot::State &mole);
    void step();
    void showPicture();
    void onChosen(desktop::TrayAction action);

    const Catalog &m_catalog;
    const Preferences &m_preferences;
    const service::ServiceState &m_service;
    const Account &m_account;
    const Home &m_home;
    Connection &m_connection;
    TrayItem m_item;
    TrayPictures m_pictures;
    mascot::State m_mole;
    mascot::Wipe m_wipe;
    QTimer m_steps;
    // Instead of the mole, without colors.
    desktop::FrameAnimation m_lock;
    int m_lockEnd = 0;
    QTimer m_patience;
    bool m_isStarted = false;
    bool m_isMotionReduced = false;
    bool m_hasDot = false;
};

} // namespace krtek::app
