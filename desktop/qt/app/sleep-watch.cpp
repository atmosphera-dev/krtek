// SPDX-License-Identifier: GPL-3.0-or-later
#include "sleep-watch.h"

#include "app-info.h"

#include <QDBusMessage>
#include <QDBusPendingCallWatcher>
#include <QDBusPendingReply>
#include <QLoggingCategory>

using namespace Qt::StringLiterals;

namespace krtek::app {
namespace {

Q_LOGGING_CATEGORY(log, "krtek.sleep")

const QString service = u"org.freedesktop.login1"_s;
const QString path = u"/org/freedesktop/login1"_s;
const QString interface = u"org.freedesktop.login1.Manager"_s;

} // namespace

SleepWatch::SleepWatch(const QDBusConnection &systemBus, QObject *parent)
    : QObject(parent), m_bus(systemBus) {
    m_bus.connect(service, path, interface, u"PrepareForSleep"_s, this,
                  SLOT(onPrepareForSleep(bool)));
    askToWait();
}

void SleepWatch::onPrepareForSleep(bool isStarting) {
    if (isStarting) {
        qCInfo(log) << "The computer goes to sleep";
        emit fallsAsleep();
        m_delay = {};
    } else {
        qCInfo(log) << "The computer has woken up";
        askToWait();
        emit wokeUp();
    }
}

void SleepWatch::askToWait() {
    auto question = QDBusMessage::createMethodCall(service, path, interface, u"Inhibit"_s);
    question << u"sleep"_s << productName() << u"Application cleanup before suspend"_s
             << u"delay"_s;
    auto *answer = new QDBusPendingCallWatcher(m_bus.asyncCall(question), this);
    connect(answer, &QDBusPendingCallWatcher::finished, this, [this, answer] {
        answer->deleteLater();
        const QDBusPendingReply<QDBusUnixFileDescriptor> delay = *answer;
        // Without it the app may hear of the sleep only afterwards.
        if (delay.isError())
            qCInfo(log).noquote() << "The computer doesn't wait for the app before it sleeps:"
                                  << delay.error().message();
        else
            m_delay = delay.value();
    });
}

} // namespace krtek::app
