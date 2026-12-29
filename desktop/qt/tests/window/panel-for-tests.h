// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "bus-peer.h"
#include "tray-types.h"

#include <QDBusContext>

inline const QString watcherName = QStringLiteral("org.kde.StatusNotifierWatcher");
inline const QString itemInterface = QStringLiteral("org.kde.StatusNotifierItem");
inline const QString menuInterface = QStringLiteral("com.canonical.dbusmenu");

// A mole in all its sizes, or a single picture.
krtek::app::TrayImages imagesOf(const QString &icon);

// The panel of a desktop, with only the part that a program sees.
class Panel : public QObject, protected QDBusContext {
    Q_OBJECT
    Q_CLASSINFO("D-Bus Interface", "org.kde.StatusNotifierWatcher")

public:
    Panel();

    void start();
    void stop();

    QVariant property(const QString &name) const;
    QDBusMessage item(const QString &method, const QVariantList &arguments) const;
    QDBusMessage menu(const QString &method, const QVariantList &arguments) const;

    bool shows(const QString &icon) const;
    QString tooltip() const;
    // The items as a panel lists them, with a star before those that can't be chosen.
    QStringList items() const;
    void choose(const QString &text) const;

    int registrations = 0;

public slots:
    Q_SCRIPTABLE void RegisterStatusNotifierItem(const QString &path);

private:
    BusPeer m_peer{QStringLiteral("panel")};
    QString m_service;
    QString m_path;
};
