// SPDX-License-Identifier: GPL-3.0-or-later
#include "tray-item.h"

#include <QDBusMessage>
#include <QDBusPendingCallWatcher>
#include <QLoggingCategory>

#include <utility>

using namespace Qt::StringLiterals;

namespace krtek::app {
namespace {

Q_LOGGING_CATEGORY(log, "krtek.tray")

const QString watcherName = u"org.kde.StatusNotifierWatcher"_s;
const QString itemPath = u"/StatusNotifierItem"_s;
const QString menuPathName = u"/MenuBar"_s;

} // namespace

TrayItem::TrayItem(const QDBusConnection &bus, QObject *parent)
    : QObject(parent), m_bus(bus), m_panel(watcherName, bus) {
    registerTrayTypes();
    constexpr auto exported =
        QDBusConnection::ExportScriptableContents | QDBusConnection::ExportAllProperties;
    if (!m_bus.registerObject(itemPath, this, exported) ||
        !m_bus.registerObject(menuPathName, &m_menu, exported)) {
        qCWarning(log) << "There is no icon in the tray, because the session bus can't be used";
        return;
    }
    connect(&m_panel, &QDBusServiceWatcher::serviceRegistered, this, &TrayItem::announce);
    announce();
}

TrayItem::~TrayItem() {
    m_bus.unregisterObject(itemPath);
    m_bus.unregisterObject(menuPathName);
}

QDBusObjectPath TrayItem::menuPath() const {
    return QDBusObjectPath(menuPathName);
}

void TrayItem::announce() {
    auto call = QDBusMessage::createMethodCall(watcherName, u"/StatusNotifierWatcher"_s,
                                               watcherName, u"RegisterStatusNotifierItem"_s);
    call << itemPath;
    call.setAutoStartService(false);
    auto *answer = new QDBusPendingCallWatcher(m_bus.asyncCall(call), this);
    connect(answer, &QDBusPendingCallWatcher::finished, this, [answer] {
        answer->deleteLater();
        if (answer->isError())
            qCInfo(log).noquote() << "No tray took the icon:" << answer->error().message();
    });
}

void TrayItem::setImage(const TrayImage &image) {
    if (m_images == TrayImages{image})
        return;
    m_images = {image};
    emit NewIcon();
}

void TrayItem::setTooltip(const QString &text) {
    if (m_tooltip == text)
        return;
    m_tooltip = text;
    emit NewToolTip();
}

void TrayItem::ProvideXdgActivationToken(const QString &token) {
    m_activationToken = token;
}

void TrayItem::Activate(int, int) {
    emit clicked(std::exchange(m_activationToken, QString()));
}

void TrayItem::SecondaryActivate(int x, int y) {
    Activate(x, y);
}

} // namespace krtek::app
