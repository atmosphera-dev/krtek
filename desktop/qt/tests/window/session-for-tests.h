// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "client-for-tests.h"
#include "fake-service.h"
#include "session.h"

// Everything behind the window, connected to a fake service, for tests of the classes behind the pages.
class SessionForTests {
public:
    explicit SessionForTests(
        const QString &scene, const QString &pingProgram = {},
        const krtek::app::Account::Clock &clock = &QDateTime::currentDateTimeUtc);

    // Merges something into the settings of the service, as another app does, and waits until it is here.
    void changePolicy(const QJsonObject &change);
    // The private networks, as this app knows them.
    const krtek::networks::Policy &policy() const { return *session.policySaver.policy(); }
    krtek::Route route() const { return session.navigation.current().route; }

    FakeService service;
    krtek::Preferences preferences;
    krtek::Catalog catalog;
    QList<QUrl> openedLinks;

private:
    const bool m_isStarted;

public:
    krtek::app::Session session;
};

// Everything that QML can read from an object, also from the objects in its properties.
QString readableText(const QObject &object);
