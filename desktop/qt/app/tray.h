// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "connection.h"
#include "desktop/frame-animation.h"
#include "preferences.h"
#include "tray-item.h"

namespace krtek::app {

// Krtek in the tray: a lock that shows what Mullvad does, and a menu for it.
class Tray : public QObject {
    Q_OBJECT

public:
    // The first icon says nothing. The lock comes with the first state of the service, or after so long
    // without one.
    static constexpr std::chrono::milliseconds patience = std::chrono::seconds(2);
    static constexpr std::chrono::milliseconds pace{100};

    Tray(const Catalog &catalog, const Preferences &preferences,
         const service::ServiceState &service, const Account &account, Connection &connection,
         const QDBusConnection &bus, QObject *parent = nullptr);

    // Something needs the attention of the user.
    void setDot(bool isShown);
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
    void showFrame();
    void onChosen(desktop::TrayAction action);

    const Catalog &m_catalog;
    const Preferences &m_preferences;
    const service::ServiceState &m_service;
    const Account &m_account;
    Connection &m_connection;
    TrayItem m_item;
    desktop::FrameAnimation m_lock;
    QTimer m_patience;
    bool m_isStarted = false;
    int m_end = 0;
    bool m_hasDot = false;
};

} // namespace krtek::app
