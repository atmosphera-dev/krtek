// SPDX-License-Identifier: GPL-3.0-or-later
// What travels over D-Bus between an icon in the tray, its menu and the panel.
#pragma once

#include <QDBusArgument>
#include <QDBusVariant>
#include <QVariantMap>

class QImage;

namespace krtek::app {

// Pixels with alpha, the most significant byte first.
struct TrayImage {
    int width = 0;
    int height = 0;
    QByteArray pixels;

    bool operator==(const TrayImage &) const = default;
};
using TrayImages = QList<TrayImage>;

TrayImage toTrayImage(const QImage &image);

struct TrayTooltip {
    QString icon;
    TrayImages images;
    QString title;
    QString text;
};

struct MenuLayout {
    int id = 0;
    QVariantMap properties;
    QList<QDBusVariant> children;
};

struct MenuProperties {
    int id = 0;
    QVariantMap properties;
};
using MenuPropertiesList = QList<MenuProperties>;

struct MenuRemoved {
    int id = 0;
    QStringList names;
};
using MenuRemovedList = QList<MenuRemoved>;

struct MenuEvent {
    int id = 0;
    QString event;
    QDBusVariant data;
    uint timestamp = 0;
};
using MenuEvents = QList<MenuEvent>;

QDBusArgument &operator<<(QDBusArgument &argument, const TrayImage &value);
const QDBusArgument &operator>>(const QDBusArgument &argument, TrayImage &value);
QDBusArgument &operator<<(QDBusArgument &argument, const TrayTooltip &value);
const QDBusArgument &operator>>(const QDBusArgument &argument, TrayTooltip &value);
QDBusArgument &operator<<(QDBusArgument &argument, const MenuLayout &value);
const QDBusArgument &operator>>(const QDBusArgument &argument, MenuLayout &value);
QDBusArgument &operator<<(QDBusArgument &argument, const MenuProperties &value);
const QDBusArgument &operator>>(const QDBusArgument &argument, MenuProperties &value);
QDBusArgument &operator<<(QDBusArgument &argument, const MenuRemoved &value);
const QDBusArgument &operator>>(const QDBusArgument &argument, MenuRemoved &value);
QDBusArgument &operator<<(QDBusArgument &argument, const MenuEvent &value);
const QDBusArgument &operator>>(const QDBusArgument &argument, MenuEvent &value);

// Has to be called before any of these is sent or received.
void registerTrayTypes();

} // namespace krtek::app
