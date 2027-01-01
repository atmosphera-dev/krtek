// SPDX-License-Identifier: GPL-3.0-or-later
#include "tray-types.h"

#include <QDBusMetaType>
#include <QImage>
#include <QtEndian>

namespace krtek::app {
namespace {

// The order of the values is part of each protocol.
template <typename... Values>
QDBusArgument &write(QDBusArgument &argument, const Values &...values) {
    argument.beginStructure();
    (argument << ... << values);
    argument.endStructure();
    return argument;
}

template <typename... Values>
const QDBusArgument &read(const QDBusArgument &argument, Values &...values) {
    argument.beginStructure();
    (argument >> ... >> values);
    argument.endStructure();
    return argument;
}

} // namespace

TrayImage toTrayImage(const QImage &image) {
    const QImage plain = image.convertToFormat(QImage::Format_ARGB32);
    TrayImage result{plain.width(), plain.height(), {}};
    result.pixels.resize(plain.width() * plain.height() * 4);
    char *next = result.pixels.data();
    for (int y = 0; y < plain.height(); ++y) {
        const auto *line = reinterpret_cast<const QRgb *>(plain.constScanLine(y));
        qToBigEndian<quint32>(line, plain.width(), next);
        next += plain.width() * 4;
    }
    return result;
}

QDBusArgument &operator<<(QDBusArgument &argument, const TrayImage &value) {
    return write(argument, value.width, value.height, value.pixels);
}

const QDBusArgument &operator>>(const QDBusArgument &argument, TrayImage &value) {
    return read(argument, value.width, value.height, value.pixels);
}

QDBusArgument &operator<<(QDBusArgument &argument, const TrayTooltip &value) {
    return write(argument, value.icon, value.images, value.title, value.text);
}

const QDBusArgument &operator>>(const QDBusArgument &argument, TrayTooltip &value) {
    return read(argument, value.icon, value.images, value.title, value.text);
}

QDBusArgument &operator<<(QDBusArgument &argument, const MenuLayout &value) {
    return write(argument, value.id, value.properties, value.children);
}

const QDBusArgument &operator>>(const QDBusArgument &argument, MenuLayout &value) {
    return read(argument, value.id, value.properties, value.children);
}

QDBusArgument &operator<<(QDBusArgument &argument, const MenuProperties &value) {
    return write(argument, value.id, value.properties);
}

const QDBusArgument &operator>>(const QDBusArgument &argument, MenuProperties &value) {
    return read(argument, value.id, value.properties);
}

QDBusArgument &operator<<(QDBusArgument &argument, const MenuRemoved &value) {
    return write(argument, value.id, value.names);
}

const QDBusArgument &operator>>(const QDBusArgument &argument, MenuRemoved &value) {
    return read(argument, value.id, value.names);
}

QDBusArgument &operator<<(QDBusArgument &argument, const MenuEvent &value) {
    return write(argument, value.id, value.event, value.data, value.timestamp);
}

const QDBusArgument &operator>>(const QDBusArgument &argument, MenuEvent &value) {
    return read(argument, value.id, value.event, value.data, value.timestamp);
}

void registerTrayTypes() {
    qDBusRegisterMetaType<TrayImage>();
    qDBusRegisterMetaType<TrayImages>();
    qDBusRegisterMetaType<TrayTooltip>();
    qDBusRegisterMetaType<QList<QDBusVariant>>();
    qDBusRegisterMetaType<MenuLayout>();
    qDBusRegisterMetaType<MenuProperties>();
    qDBusRegisterMetaType<MenuPropertiesList>();
    qDBusRegisterMetaType<MenuRemoved>();
    qDBusRegisterMetaType<MenuRemovedList>();
    qDBusRegisterMetaType<MenuEvent>();
    qDBusRegisterMetaType<MenuEvents>();
    qDBusRegisterMetaType<QList<int>>();
}

} // namespace krtek::app
