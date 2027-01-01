// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QDBusConnection>
#include <QDBusMessage>
#include <QDBusPendingCall>
#include <QDBusVariant>
#include <QTest>

// A program of the desktop, for example the panel. As far as the bus can tell it is another one, although
// it lives in the test.
class BusPeer {
public:
    explicit BusPeer(const QString &name)
        : m_name(name), bus(QDBusConnection::connectToBus(QDBusConnection::SessionBus, name)) {
        if (!bus.isConnected())
            qFatal("The test has no session bus");
    }
    ~BusPeer() { QDBusConnection::disconnectFromBus(m_name); }
    Q_DISABLE_COPY_MOVE(BusPeer)

    // Waits for the answer while the rest of the test goes on.
    QDBusMessage ask(const QString &service, const QString &path, const QString &interface,
                     const QString &method, const QVariantList &arguments = {}) const {
        auto question = QDBusMessage::createMethodCall(service, path, interface, method);
        question.setArguments(arguments);
        const QDBusPendingCall answer = bus.asyncCall(question);
        if (!QTest::qWaitFor([&answer] { return answer.isFinished(); }, 20'000))
            qFatal("%ls gives no answer", qUtf16Printable(method));
        return answer.reply();
    }

    QVariant property(const QString &service, const QString &path, const QString &interface,
                      const QString &name) const {
        const auto answer = ask(service, path, QStringLiteral("org.freedesktop.DBus.Properties"),
                                QStringLiteral("Get"), {interface, name});
        if (answer.type() != QDBusMessage::ReplyMessage)
            qFatal("%ls: %ls", qUtf16Printable(name), qUtf16Printable(answer.errorMessage()));
        return answer.arguments().value(0).value<QDBusVariant>().variant();
    }

private:
    const QString m_name;

public:
    QDBusConnection bus;
};
