// SPDX-License-Identifier: GPL-3.0-or-later
#include "portal-request.h"

#include <QCoreApplication>
#include <QDBusPendingCallWatcher>
#include <QDBusPendingReply>

#include <utility>

using namespace Qt::StringLiterals;

namespace krtek::app {
namespace {

const QString portalName = u"org.freedesktop.portal.Desktop"_s;
const QString portalPath = u"/org/freedesktop/portal/desktop"_s;
const QString requestInterface = u"org.freedesktop.portal.Request"_s;

QString newToken() {
    static int count = 0;
    return u"krtek%1_%2"_s.arg(QCoreApplication::applicationPid()).arg(++count);
}

} // namespace

PortalRequest::PortalRequest(const QDBusConnection &bus, const ClaimWindow &claimWindow,
                             Question question, QObject *parent)
    : QObject(parent), m_bus(bus), m_portal(portalName, bus), m_question(std::move(question)) {
    connect(&m_portal, &QDBusServiceWatcher::serviceOwnerChanged, this,
            [this](const QString &, const QString &oldOwner) {
                if (m_isAccepted && !oldOwner.isEmpty())
                    emit lost();
            });
    m_window = claimWindow([this](const QString &name) { ask(name); });
}

void PortalRequest::ask(const QString &windowName) {
    const QString token = newToken();
    // Listens before it asks, so that no answer is missed.
    const QString sender = m_bus.baseService().mid(1).replace(u'.', u'_');
    listenTo(portalPath + u"/request/%1/%2"_s.arg(sender, token));

    auto options = m_question.options;
    options.insert(u"handle_token"_s, token);
    auto call = QDBusMessage::createMethodCall(portalName, portalPath,
                                               u"org.freedesktop.portal."_s + m_question.portal,
                                               m_question.method);
    call << windowName << m_question.subject << options;
    auto *answer = new QDBusPendingCallWatcher(m_bus.asyncCall(call), this);
    connect(answer, &QDBusPendingCallWatcher::finished, this, [this, answer] {
        answer->deleteLater();
        const QDBusPendingReply<QDBusObjectPath> reply = *answer;
        if (reply.isError()) {
            if (!m_isAccepted)
                emit refused();
            return;
        }
        if (reply.value().path() != m_path)
            listenTo(reply.value().path()); // an old portal chooses its own path
        accept();
    });
}

void PortalRequest::accept() {
    if (!std::exchange(m_isAccepted, true))
        emit accepted();
}

void PortalRequest::listenTo(const QString &path) {
    const auto slot = SLOT(onResponse(uint, QVariantMap, QDBusMessage));
    if (!m_path.isEmpty())
        m_bus.disconnect(portalName, m_path, requestInterface, u"Response"_s, this, slot);
    m_path = path;
    m_bus.connect(portalName, m_path, requestInterface, u"Response"_s, this, slot);
}

void PortalRequest::onResponse(uint code, const QVariantMap &results, const QDBusMessage &message) {
    if (message.path() != m_path)
        return;
    // The answer can overtake the reply to the question.
    accept();
    emit answered(code, results);
}

} // namespace krtek::app
