// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QObject>

namespace krtek::app {

// Whether the desktop starts the app when the user logs in.
class Autostart : public QObject {
    Q_OBJECT

public:
    using QObject::QObject;

    virtual bool isOn() const = 0;
    // Stays as it is when that is not possible.
    virtual void setOn(bool on) = 0;

signals:
    void changed();
};

// Remembers it until the app ends. The one that writes the file of the desktop takes its place.
class AutostartStandIn : public Autostart {
    Q_OBJECT

public:
    using Autostart::Autostart;

    bool isOn() const override { return m_isOn; }
    void setOn(bool on) override {
        if (on == m_isOn)
            return;
        m_isOn = on;
        emit changed();
    }

private:
    bool m_isOn = false;
};

} // namespace krtek::app
