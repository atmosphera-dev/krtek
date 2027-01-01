// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QDBusConnection>
#include <QObject>
#include <QVariantMap>

namespace krtek::app {

// Lets the app run only once for each user. The one that runs is `org.freedesktop.Application` on the
// session bus, so the desktop can bring its window up too.
class SingleInstance : public QObject {
    Q_OBJECT
    Q_CLASSINFO("D-Bus Interface", "org.freedesktop.Application")

public:
    enum class Role {
        First,
        // The one that runs opens its window now.
        Second,
        // There is another one, but it doesn't answer.
        Unanswered,
    };

    explicit SingleInstance(const QDBusConnection &bus, QObject *parent = nullptr);
    ~SingleInstance() override;

    // Waits for the other one, if there is one. The token lets its window come to the front.
    Role begin(const QString &activationToken);

public slots:
    Q_SCRIPTABLE void Activate(const QVariantMap &platformData);
    // The app has no files and no actions of its own, so these open the window too.
    Q_SCRIPTABLE void Open(const QStringList &files, const QVariantMap &platformData);
    Q_SCRIPTABLE void ActivateAction(const QString &action, const QVariantList &parameters,
                                     const QVariantMap &platformData);

signals:
    void activated(const QString &activationToken);

private:
    QDBusConnection m_bus;
};

// The one that whoever has started the app gave it. Nothing else may use it, also no program that the
// app starts.
QString takeActivationToken();

} // namespace krtek::app
