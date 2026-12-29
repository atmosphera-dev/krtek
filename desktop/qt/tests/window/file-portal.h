// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QDBusConnection>
#include <QDBusMessage>
#include <QDBusObjectPath>
#include <QObject>
#include <QUrl>

#include <memory>
#include <optional>

// Answers a question for a file with this one, or as if the user had cancelled.
class FilePortal : public QObject {
    Q_OBJECT
    Q_CLASSINFO("D-Bus Interface", "org.freedesktop.portal.FileChooser")

public:
    std::optional<QString> file;
    // As while the dialog is open.
    bool keepsWaiting = false;

public slots:
    Q_SCRIPTABLE QDBusObjectPath OpenFile(const QString &, const QString &,
                                          const QVariantMap &options, const QDBusMessage &message) {
        const QString sender = message.service().mid(1).replace(u'.', u'_');
        const QString path = QStringLiteral("/org/freedesktop/portal/desktop/request/%1/%2")
                                 .arg(sender, options[QStringLiteral("handle_token")].toString());
        if (keepsWaiting)
            return QDBusObjectPath(path);
        auto answer = QDBusMessage::createSignal(
            path, QStringLiteral("org.freedesktop.portal.Request"), QStringLiteral("Response"));
        QVariantMap results;
        if (file)
            results[QStringLiteral("uris")] = QStringList{QUrl::fromLocalFile(*file).toString()};
        answer << (file ? 0u : 1u) << results;
        QDBusConnection::sessionBus().send(answer);
        return QDBusObjectPath(path);
    }
};

// On the bus of the test, for as long as it exists.
struct PortalOnBus {
    PortalOnBus() {
        auto bus = QDBusConnection::sessionBus();
        if (!bus.registerObject(QStringLiteral("/org/freedesktop/portal/desktop"), portal.get(),
                                QDBusConnection::ExportScriptableSlots) ||
            !bus.registerService(QStringLiteral("org.freedesktop.portal.Desktop")))
            qFatal("The portal can't be on the bus");
    }
    ~PortalOnBus() {
        auto bus = QDBusConnection::sessionBus();
        bus.unregisterService(QStringLiteral("org.freedesktop.portal.Desktop"));
        bus.unregisterObject(QStringLiteral("/org/freedesktop/portal/desktop"));
    }
    std::unique_ptr<FilePortal> portal = std::make_unique<FilePortal>();
};
