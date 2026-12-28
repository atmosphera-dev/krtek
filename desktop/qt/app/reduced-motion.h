// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QDBusConnection>
#include <QDBusVariant>
#include <QObject>
#include <QVariantMap>

namespace krtek::app {

// The settings of the desktop's portal, by namespace and key.
using PortalSettings = QMap<QString, QVariantMap>;

// Whether the desktop asks for less motion. It has a setting for that, and GNOME's older one for
// animations, which is the one that the Electron app follows.
bool asksForReducedMotion(const PortalSettings &settings);

// Asks the portal, and goes on listening. Without a portal nothing is reduced.
class ReducedMotion : public QObject {
    Q_OBJECT

public:
    explicit ReducedMotion(const QDBusConnection &bus, QObject *parent = nullptr);

    bool isReduced() const { return m_isReduced; }

signals:
    void changed();

private slots:
    void onSettingChanged(const QString &space, const QString &key, const QDBusVariant &value);

private:
    void update();

    PortalSettings m_settings;
    bool m_isReduced = false;
};

} // namespace krtek::app
