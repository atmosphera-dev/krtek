// SPDX-License-Identifier: GPL-3.0-or-later
#include "single-instance.h"

#include "app-info.h"

#include <QDBusConnectionInterface>
#include <QDBusMessage>
#include <QLoggingCategory>

using namespace Qt::StringLiterals;

namespace krtek::app {
namespace {

Q_LOGGING_CATEGORY(log, "krtek.start")

const QString name = QString::fromLatin1(appId);
const QString path = u'/' + QString(name).replace(u'.', u'/');
const QString tokenKey = u"activation-token"_s;

} // namespace

SingleInstance::SingleInstance(const QDBusConnection &bus, QObject *parent)
    : QObject(parent), m_bus(bus) {}

SingleInstance::~SingleInstance() {
    m_bus.unregisterService(name);
    m_bus.unregisterObject(path);
}

SingleInstance::Role SingleInstance::begin(const QString &activationToken) {
    // Whoever sees the name can use the object at once.
    if (!m_bus.registerObject(path, this, QDBusConnection::ExportScriptableSlots)) {
        qCWarning(log).noquote() << "The app can run more than once:"
                                 << m_bus.lastError().message();
        return Role::First;
    }
    // Another one can end just now. Then its place is free.
    constexpr int attempts = 3;
    for (int i = 0; i < attempts; ++i) {
        if (m_bus.registerService(name))
            return Role::First;
        QVariantMap platformData;
        if (!activationToken.isEmpty())
            platformData.insert(tokenKey, activationToken);
        auto call = QDBusMessage::createMethodCall(name, path, u"org.freedesktop.Application"_s,
                                                   u"Activate"_s);
        call.setAutoStartService(false);
        call << platformData;
        constexpr int patience = 5000;
        const auto answer = m_bus.call(call, QDBus::Block, patience);
        if (answer.type() == QDBusMessage::ReplyMessage)
            return Role::Second;
        if (QDBusError(answer).type() != QDBusError::ServiceUnknown)
            break;
    }
    return Role::Unanswered;
}

void SingleInstance::Activate(const QVariantMap &platformData) {
    emit activated(platformData.value(tokenKey).toString());
}

void SingleInstance::Open(const QStringList &, const QVariantMap &platformData) {
    Activate(platformData);
}

void SingleInstance::ActivateAction(const QString &, const QVariantList &,
                                    const QVariantMap &platformData) {
    Activate(platformData);
}

QString takeActivationToken() {
    constexpr auto variable = "XDG_ACTIVATION_TOKEN";
    const QString token = qEnvironmentVariable(variable);
    qunsetenv(variable);
    return token;
}

} // namespace krtek::app
