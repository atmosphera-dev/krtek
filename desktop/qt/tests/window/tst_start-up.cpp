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
};

QTEST_MAIN(StartUpTest)
#include "tst_start-up.moc"
