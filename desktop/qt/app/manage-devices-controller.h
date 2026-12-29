// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "device-list.h"

namespace krtek::app {

class ManageDevicesController : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")
    Q_PROPERTY(krtek::app::DeviceList *devices READ devices CONSTANT)
    Q_PROPERTY(bool isReading READ isReading NOTIFY changed)
    // There is nothing to show yet.
    Q_PROPERTY(bool isLoading READ isLoading NOTIFY changed)
    // The list could not be read, and there is none from before.
    Q_PROPERTY(bool hasFailed READ hasFailed NOTIFY changed)

public:
    explicit ManageDevicesController(Session &session);

    DeviceList *devices() { return &m_devices; }
    bool isReading() const { return m_isReading; }
    bool isLoading() const;
    bool hasFailed() const;

    Q_INVOKABLE void read();

signals:
    void changed();

private:
    void onAccountChanged();

    Session &m_session;
    DeviceList m_devices;
    // Whose devices were asked for last.
    QString m_number;
    bool m_isReading = false;
    bool m_wasRead = false;
};

} // namespace krtek::app
