// SPDX-License-Identifier: GPL-3.0-or-later
#include "desktop-notifications.h"

#include "app-info.h"

#include <QDBusArgument>
#include <QDBusMessage>
#include <QDBusMetaType>
#include <QDBusPendingCallWatcher>
#include <QDBusPendingReply>
#include <QImage>
#include <QLoggingCategory>

using namespace Qt::StringLiterals;

namespace krtek::app {

// Pixels in the order red, green, blue, alpha.
struct NotificationImage {
    QImage image;
};

QDBusArgument &operator<<(QDBusArgument &argument, const NotificationImage &value) {
    const QImage &image = value.image;
    constexpr int bitsPerColor = 8;
    constexpr int colors = 4;
    argument.beginStructure();
    argument << image.width() << image.height() << static_cast<int>(image.bytesPerLine()) << true
             << bitsPerColor << colors
             << QByteArray(reinterpret_cast<const char *>(image.constBits()), image.sizeInBytes());
    argument.endStructure();
    return argument;
}

// Nobody sends one to the app, but QtDBus wants to know how to read what it writes.
const QDBusArgument &operator>>(const QDBusArgument &argument, NotificationImage &) {
    return argument;
}

namespace {

Q_LOGGING_CATEGORY(log, "krtek.notifications")

const QString service = u"org.freedesktop.Notifications"_s;
const QString path = u"/org/freedesktop/Notifications"_s;

QVariant appIcon() {
    static const QImage image =
        QImage(u":/krtek/icon-notification.png"_s).convertToFormat(QImage::Format_RGBA8888);
    if (image.isNull())
        qFatal("The icon of the notifications is missing in the program");
    return QVariant::fromValue(NotificationImage{image});
}

// The text can have tags for some desktops, and ours is without them.
QString withoutTags(const QString &text) {
    return QString(text)
        .replace(u'&', u"&amp;"_s)
        .replace(u'<', u"&lt;"_s)
        .replace(u'>', u"&gt;"_s);
}

} // namespace

DesktopNotifications::DesktopNotifications(const QDBusConnection &bus, QObject *parent)
    : QObject(parent), m_bus(bus),
      m_watcher(service, bus, QDBusServiceWatcher::WatchForOwnerChange) {
    qDBusRegisterMetaType<NotificationImage>();
    m_bus.connect(service, path, service, u"NotificationClosed"_s, this, SLOT(onClosed(uint)));
    m_bus.connect(service, path, service, u"ActionInvoked"_s, this, SLOT(onAction(uint, QString)));
    m_bus.connect(service, path, service, u"ActivationToken"_s, this, SLOT(onToken(uint, QString)));
    connect(&m_watcher, &QDBusServiceWatcher::serviceOwnerChanged, this,
            &DesktopNotifications::onGone);
}

void DesktopNotifications::show(quint64 id, const desktop::Notification &notification) {
    m_numbers.insert(id, 0);
    constexpr int never = 0;
    constexpr int asTheDesktopLikes = -1;
    auto call = QDBusMessage::createMethodCall(service, path, service, u"Notify"_s);
    call << productName() << 0U << QString() << productName() << withoutTags(notification.text)
         << QStringList{u"default"_s, QString()}
         << QVariantMap{{u"desktop-entry"_s, QString::fromLatin1(appId)},
                        {u"suppress-sound"_s, true},
                        {u"image-data"_s, appIcon()}}
         << (notification.severity == desktop::Severity::High ? never : asTheDesktopLikes);
    auto *answer = new QDBusPendingCallWatcher(m_bus.asyncCall(call), this);
    connect(answer, &QDBusPendingCallWatcher::finished, this, [this, answer, id] {
        answer->deleteLater();
        const QDBusPendingReply<uint> number = *answer;
        if (!number.isError())
            return onShown(id, number.value());
        qCInfo(log).noquote() << "A notification could not be shown:" << number.error().message();
        if (m_numbers.remove(id))
            emit closed(id);
    });
}

void DesktopNotifications::onShown(quint64 id, uint number) {
    if (m_numbers.contains(id))
        m_numbers.insert(id, number);
    else
        closeNumber(number); // it was not wanted any more before it was there
}

void DesktopNotifications::close(quint64 id) {
    if (const uint number = m_numbers.take(id))
        closeNumber(number);
}

void DesktopNotifications::closeNumber(uint number) {
    auto call = QDBusMessage::createMethodCall(service, path, service, u"CloseNotification"_s);
    call << number;
    m_bus.asyncCall(call);
}

void DesktopNotifications::onClosed(uint number) {
    m_tokens.remove(number);
    // One that is known but not answered yet has the number 0, which is no notification.
    const quint64 id = number ? m_numbers.key(number) : 0;
    if (m_numbers.remove(id))
        emit closed(id);
}

void DesktopNotifications::onToken(uint number, const QString &token) {
    if (number && m_numbers.key(number))
        m_tokens.insert(number, token);
}

void DesktopNotifications::onAction(uint number, const QString &action) {
    const quint64 id = number ? m_numbers.key(number) : 0;
    if (id && action == u"default")
        emit clicked(id, m_tokens.take(number));
}

// All that it has shown went with it.
void DesktopNotifications::onGone(const QString &, const QString &before) {
    if (before.isEmpty())
        return;
    m_tokens.clear();
    const auto numbers = m_numbers;
    for (const auto &[id, number] : numbers.asKeyValueRange()) {
        if (number)
            onClosed(number);
    }
}

} // namespace krtek::app
