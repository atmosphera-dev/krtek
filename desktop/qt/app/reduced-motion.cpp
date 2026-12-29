// SPDX-License-Identifier: GPL-3.0-or-later
#include "reduced-motion.h"

#include <QDBusArgument>
#include <QDBusMessage>
#include <QDBusMetaType>
#include <QDBusPendingCallWatcher>
#include <QDBusPendingReply>

using namespace Qt::StringLiterals;

namespace krtek::app {

namespace {

const auto service = u"org.freedesktop.portal.Desktop"_s;
const auto path = u"/org/freedesktop/portal/desktop"_s;
const auto interface = u"org.freedesktop.portal.Settings"_s;
const auto appearance = u"org.freedesktop.appearance"_s;
const auto gnome = u"org.gnome.desktop.interface"_s;

} // namespace

bool asksForReducedMotion(const PortalSettings &settings) {
    const bool hasAnimations = settings.value(gnome).value(u"enable-animations"_s, true).toBool();
    return settings.value(appearance).value(u"reduced-motion"_s).toUInt() == 1 || !hasAnimations;
}

ReducedMotion::ReducedMotion(const QDBusConnection &bus, QObject *parent) : QObject(parent) {
    qDBusRegisterMetaType<PortalSettings>();
    QDBusConnection connection = bus;
    connection.connect(service, path, interface, u"SettingChanged"_s, this,
                       SLOT(onSettingChanged(QString, QString, QDBusVariant)));
    auto question = QDBusMessage::createMethodCall(service, path, interface, u"ReadAll"_s);
    question << QStringList{appearance, gnome};
    auto *answer = new QDBusPendingCallWatcher(connection.asyncCall(question), this);
    connect(answer, &QDBusPendingCallWatcher::finished, this, [this, answer] {
        answer->deleteLater();
        const QDBusPendingReply<PortalSettings> reply = *answer;
        if (reply.isError())
            return;
        // What has changed in the meantime is newer.
        auto settings = reply.value();
        for (const auto &[space, values] : m_settings.asKeyValueRange())
            settings[space].insert(values);
        m_settings = settings;
        update();
    });
}

void ReducedMotion::onSettingChanged(const QString &space, const QString &key,
                                     const QDBusVariant &value) {
    m_settings[space][key] = value.variant();
    update();
}

void ReducedMotion::update() {
    const bool isReduced = asksForReducedMotion(m_settings);
    if (isReduced == m_isReduced)
        return;
    m_isReduced = isReduced;
    emit changed();
}

} // namespace krtek::app
