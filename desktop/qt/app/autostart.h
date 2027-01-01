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

} // namespace krtek::app
