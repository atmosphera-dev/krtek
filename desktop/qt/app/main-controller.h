// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "home/main-page.h"
#include "session.h"

#include <qqmlregistration.h>

namespace krtek::app {

class MainController : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")
    Q_PROPERTY(krtek::home::MainPage state READ state NOTIFY changed)

public:
    explicit MainController(Session &session);

    const home::MainPage &state() const { return m_state; }

    Q_INVOKABLE void switchMullvad(bool on);
    Q_INVOKABLE void openLocation(); // or the login
    Q_INVOKABLE void reconnect();
    Q_INVOKABLE void openFeatures();
    Q_INVOKABLE void openDetails();
    Q_INVOKABLE void switchWireGuard(bool on);
    Q_INVOKABLE void openWireGuard();

signals:
    void changed();

private:
    void update();

    Session &m_session;
    home::MainPage m_state;
};

} // namespace krtek::app
