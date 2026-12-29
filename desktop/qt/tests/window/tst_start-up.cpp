// SPDX-License-Identifier: GPL-3.0-or-later
// When the service connects by itself (main/settings.ts).
#include "installed-app.h"
#include "session-for-tests.h"

#include <QTest>

using namespace Qt::StringLiterals;

class StartUpTest : public QObject {
    Q_OBJECT

private slots:
    void connectsByItselfOnlyWithBoth() {
        const InstalledApp installed;
        SessionForTests app(u"logged-in"_s);
        auto &startUp = app.session.startUp;
        const auto told = [&app] { return app.service.takeRequest(u"SetAutoConnect"_s); };
        startUp.setConnects(false);
        startUp.setConnects(true);
        QVERIFY(startUp.connects());
        QVERIFY(app.preferences.values().autoConnect);
        startUp.setLaunchesApp(true);
        QTRY_COMPARE(app.session.service.settings().autoConnect, true);
        QCOMPARE(told(), QJsonValue(true));

        // Something else in the file is not about this.
        app.preferences.change([](auto &values) { values.startMinimized = true; });
        startUp.setLaunchesApp(false);
        QTRY_COMPARE(app.session.service.settings().autoConnect, false);
        QCOMPARE(app.service.takeCalls().count(u"SetAutoConnect"_s), 1);
        startUp.setConnects(false);
        startUp.setLaunchesApp(true);
        startUp.setConnects(true);
        QTRY_COMPARE(app.session.service.settings().autoConnect, true);
        startUp.setConnects(false);
        QTRY_COMPARE(app.session.service.settings().autoConnect, false);
        QCOMPARE(app.service.takeCalls().count(u"SetAutoConnect"_s), 2);
    }

    void keepsTheLastOfQuickChoices() {
        const InstalledApp installed;
        SessionForTests app(u"logged-in"_s);
        auto &startUp = app.session.startUp;
        startUp.setConnects(true);
        app.service.holdNext(u"SetAutoConnect"_s);
        startUp.setLaunchesApp(true);
        waitForCall(app.service, u"SetAutoConnect"_s);
        // What the service has is still the old value, which is the one that is wanted now.
        startUp.setConnects(false);
        app.service.release(u"SetAutoConnect"_s);
        waitForCall(app.service, u"SetAutoConnect"_s);
        QTRY_COMPARE(app.session.service.settings().autoConnect, false);
    }

    void sendsAChoiceAgainAfterSomebodyElseHasChangedIt() {
        const InstalledApp installed;
        SessionForTests app(u"logged-in"_s);
        auto &startUp = app.session.startUp;
        startUp.setConnects(true);
        startUp.setLaunchesApp(true);
        QTRY_COMPARE(app.session.service.settings().autoConnect, true);
        app.service.takeCalls();
        // The service takes the change, but then another app makes its own, and that is heard of first.
        app.service.control(u"answer"_s, {{u"call"_s, u"SetAutoConnect"_s},
                                          {u"type"_s, u"Empty"_s},
                                          {u"value"_s, QJsonObject()},
                                          {u"hold"_s, true}});
        startUp.setConnects(false);
        waitForCall(app.service, u"SetAutoConnect"_s);
        app.service.control(
            u"change_settings"_s,
            {{u"value"_s, QJsonObject{{u"auto_connect"_s, true}, {u"allow_lan"_s, true}}}});
        QTRY_VERIFY(app.session.service.settings().allowLan);
        app.service.release(u"SetAutoConnect"_s);
        waitFor(app.session.client.getSettings());
        // That change stays until the user chooses something here.
        QVERIFY(!app.service.takeCalls().contains(u"SetAutoConnect"_s));
        QVERIFY(app.session.service.settings().autoConnect);
        startUp.setLaunchesApp(false);
        QTRY_COMPARE(app.session.service.settings().autoConnect, false);
    }

    void tellsItLaterWhenTheServiceIsAway() {
        const InstalledApp installed;
        SessionForTests app(u"logged-in"_s);
        auto &startUp = app.session.startUp;
        startUp.setConnects(true);
        startUp.setLaunchesApp(true);
        QTRY_COMPARE(app.session.service.settings().autoConnect, true);
        app.service.kill();
        QTRY_COMPARE(app.session.service.contact(), krtek::service::ServiceState::Contact::Lost);
        startUp.setConnects(false);
        app.service.start();
        app.service.control(u"change_settings"_s,
                            {{u"value"_s, QJsonObject{{u"auto_connect"_s, true}}}});
        QTRY_COMPARE(app.session.service.contact(),
                     krtek::service::ServiceState::Contact::Connected);
        QTRY_COMPARE(app.session.service.settings().autoConnect, false);

        // Once it is told, a change by somebody else stays.
        app.service.control(u"change_settings"_s,
                            {{u"value"_s, QJsonObject{{u"auto_connect"_s, true}}}});
        QTRY_COMPARE(app.session.service.settings().autoConnect, true);
        app.service.takeCalls();
        app.session.client.giveUp(u"a test"_s);
        QTRY_COMPARE(app.session.service.contact(), krtek::service::ServiceState::Contact::Lost);
        QTRY_COMPARE(app.session.service.contact(),
                     krtek::service::ServiceState::Contact::Connected);
        QVERIFY(!app.service.takeCalls().contains(u"SetAutoConnect"_s));
    }
};

QTEST_MAIN(StartUpTest)
#include "tst_start-up.moc"
