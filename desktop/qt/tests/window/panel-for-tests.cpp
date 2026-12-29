// SPDX-License-Identifier: GPL-3.0-or-later
#include "panel-for-tests.h"

#include <QImage>

using namespace Qt::StringLiterals;
using namespace krtek;
using app::MenuLayout;
using app::TrayImages;

TrayImages imagesOf(const QString &icon) {
    const auto read = [](const QString &file) {
        const QImage image(u":/krtek/tray/"_s + file);
        if (image.isNull())
            qFatal("There is no %ls", qUtf16Printable(file));
        return app::toTrayImage(image);
    };
    if (icon.endsWith(u".png"))
        return {read(icon)};
    TrayImages images;
    for (const int size : {16, 32, 48, 64})
        images << read(u"%1-%2.png"_s.arg(icon).arg(size));
    return images;
}

Panel::Panel() {
    if (!m_peer.bus.registerObject(u"/StatusNotifierWatcher"_s, this,
                                   QDBusConnection::ExportScriptableSlots))
        qFatal("The panel can't start");
    start();
}

void Panel::start() {
    m_peer.bus.registerService(watcherName);
}

void Panel::stop() {
    m_peer.bus.unregisterService(watcherName);
    registrations = 0;
}

QVariant Panel::property(const QString &name) const {
    return m_peer.property(m_service, m_path, itemInterface, name);
}

QDBusMessage Panel::item(const QString &method, const QVariantList &arguments) const {
    return m_peer.ask(m_service, m_path, itemInterface, method, arguments);
}

QDBusMessage Panel::menu(const QString &method, const QVariantList &arguments) const {
    const auto path = property(u"Menu"_s).value<QDBusObjectPath>().path();
    return m_peer.ask(m_service, path, menuInterface, method, arguments);
}

bool Panel::shows(const QString &icon) const {
    return qdbus_cast<TrayImages>(property(u"IconPixmap"_s)) == imagesOf(icon);
}

QString Panel::tooltip() const {
    return qdbus_cast<app::TrayTooltip>(property(u"ToolTip"_s)).title;
}

QStringList Panel::items() const {
    const auto answer = menu(u"GetLayout"_s, {0, -1, QStringList()});
    const auto layout = qdbus_cast<MenuLayout>(answer.arguments().value(1));
    QStringList texts;
    for (const auto &child : layout.children) {
        const auto item = qdbus_cast<MenuLayout>(child.variant()).properties;
        const bool isEnabled = item.value(u"enabled"_s, true).toBool();
        texts << (item.value(u"type"_s) == u"separator"_s
                      ? u"-"_s
                      : (isEnabled ? QString() : u"*"_s) + item.value(u"label"_s).toString());
    }
    return texts;
}

void Panel::choose(const QString &text) const {
    const auto id = static_cast<int>(items().indexOf(text)) + 1;
    if (id == 0)
        qFatal("The menu has no %ls", qUtf16Printable(text));
    menu(u"Event"_s, {id, u"clicked"_s, QVariant::fromValue(QDBusVariant(QString())), 0U});
}

void Panel::RegisterStatusNotifierItem(const QString &path) {
    ++registrations;
    m_service = message().service();
    m_path = path;
}
