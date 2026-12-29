// SPDX-License-Identifier: GPL-3.0-or-later
#include "session-for-tests.h"

#include <QAbstractItemModel>
#include <QMetaProperty>
#include <QSignalSpy>

using namespace Qt::StringLiterals;
using namespace krtek;

namespace {

constexpr int patience = 20'000;

app::SessionOptions optionsWith(const FakeService &service, const QString &pingProgram,
                                const app::Account::Clock &clock, QList<QUrl> &openedLinks) {
    return {.client = optionsFor(service),
            .serviceCommand = {u"true"_s},
            .openLink = [&openedLinks](const QUrl &url) { openedLinks << url; },
            .endApp = [] {},
            .pingProgram = pingProgram,
            .clock = clock,
            .isDevelopment = false};
}

bool start(FakeService &service, const QString &scene) {
    service.start(scene);
    return true;
}

QString textOf(const QVariant &value);

QString textOf(const QMetaObject &type,
               const std::function<QVariant(const QMetaProperty &)> &read) {
    QString text;
    for (int i = 0; i < type.propertyCount(); ++i)
        text += u'\n' + textOf(read(type.property(i)));
    return text;
}

QString textOf(const QAbstractItemModel &model) {
    QString text;
    const auto roles = model.roleNames().keys();
    for (int row = 0; row < model.rowCount(); ++row) {
        for (const int role : roles)
            text += u'\n' + textOf(model.index(row, 0).data(role));
    }
    return text;
}

QString textOf(const QVariant &value) {
    if (auto *object = value.value<QObject *>())
        return readableText(*object);
    if (value.metaType().flags().testFlag(QMetaType::IsGadget) && value.metaType().metaObject())
        return textOf(*value.metaType().metaObject(), [&value](const QMetaProperty &property) {
            return property.readOnGadget(value.constData());
        });
    QString text = value.toString();
    if (value.canConvert<QVariantMap>()) {
        for (const QVariant &item : value.toMap())
            text += u'\n' + textOf(item);
    } else if (value.canConvert<QVariantList>()) {
        for (const QVariant &item : value.toList())
            text += u'\n' + textOf(item);
    }
    return text;
}

} // namespace

QString readableText(const QObject &object) {
    QString text = textOf(*object.metaObject(), [&object](const QMetaProperty &property) {
        return property.read(&object);
    });
    if (const auto *model = qobject_cast<const QAbstractItemModel *>(&object))
        text += textOf(*model);
    return text;
}

SessionForTests::SessionForTests(const QString &scene, const QString &pingProgram,
                                 const app::Account::Clock &clock)
    : m_isStarted(start(service, scene)),
      session(catalog, preferences, optionsWith(service, pingProgram, clock, openedLinks)) {
    const auto isReady = [this] {
        using enum networks::Supported;
        const auto &networks = session.service.networks();
        const auto &support = networks.support;
        // An old service has no status for the tunnel.
        const bool hasStatus =
            networks.local && (networks.tunnel || support.importTunnel == networks::Supported::No);
        return m_isStarted && session.policySaver.isRead() && hasStatus &&
               support.importTunnel != Unknown && support.deleteTunnel != Unknown &&
               support.ping != Unknown && support.dnsCheck != Unknown &&
               session.navigation.current().route == Route::Main;
    };
    if (!QTest::qWaitFor(isReady, patience))
        qFatal("The app does not connect");
    // Those with which the app finds out what the service can do are not what a test looks for.
    service.takeCalls();
}

void SessionForTests::changePolicy(const QJsonObject &change) {
    QSignalSpy changed(&session.policySaver, &app::PolicySaver::policyChanged);
    service.control(u"change_settings"_s,
                    {{u"value"_s, QJsonObject{{u"local_network_access"_s, change}}}});
    if (!changed.wait(patience))
        qFatal("The change does not arrive");
}
