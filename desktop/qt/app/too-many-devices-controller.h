// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "device-list.h"

namespace krtek::app {

// Between two attempts to log in. The page is left by itself when the login goes on or is given up.
class TooManyDevicesController : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")
    Q_PROPERTY(krtek::app::DeviceList *devices READ devices CONSTANT)
    Q_PROPERTY(bool hasRoom READ hasRoom NOTIFY changed)

public:
    explicit TooManyDevicesController(Session &session);

    DeviceList *devices() { return &m_devices; }
    bool hasRoom() const { return m_hasRoom; }

    Q_INVOKABLE void logIn();
    Q_INVOKABLE void cancel();

signals:
    void changed();

private:
    void update();

    Session &m_session;
    DeviceList m_devices;
    bool m_hasRoom = false;
};

} // namespace krtek::app
