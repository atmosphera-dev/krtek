// SPDX-License-Identifier: GPL-3.0-or-later
// From test/e2e/mocked/launch.
#include "app-for-tests.h"

using namespace Qt::StringLiterals;
using namespace krtek;

namespace {

const auto cannotContact =
    u"Unable to contact the Krtek system service, your connection might be unsecure. Please "
    "troubleshoot or send a problem report by clicking the \"Learn more\" button."_s;
const auto isOff = u"Krtek’s system service is off. To turn it on:"_s;
const auto command = u"sudo systemctl enable --now krtek-daemon.service"_s;

} // namespace

class LaunchTest : public QObject {
    Q_OBJECT

private slots:
    void waitsForTheService() {
        AppForTests app({.startService = false});
        QCOMPARE(app.route(), Route::Launch);
        QVERIFY(app.has(u"Connecting to Krtek system service..."_s));
        QVERIFY(app.has(cannotContact));
        QVERIFY(!app.has(isOff));
        // Settings work without the service, the account doesn't.
        QVERIFY(!app.isEnabled(u"Log in"_s));
        QCOMPARE(app.item(u"headline"_s)->property("text").toString(), QString());
        app.click(u"Settings"_s);
        QTRY_COMPARE(app.route(), Route::Settings);
        app.press(Qt::Key_Escape);
        QTRY_COMPARE(app.route(), Route::Launch);
        app.service.start();
        QTRY_COMPARE_WITH_TIMEOUT(app.route(), Route::Main, 20'000);
        QVERIFY(app.isEnabled(u"Account settings"_s));
    }

    void saysHowToTurnTheServiceOn() {
        AppForTests app({.startService = false, .serviceCommand = {u"echo"_s, u"inactive"_s}});
        QTRY_VERIFY(app.has(isOff));
        QVERIFY(app.has(command));
        QVERIFY(!app.has(cannotContact));
        QVERIFY(!app.has(u"Learn more"_s));
    }

    void doesNotCallAFailedServiceTurnedOff() {
        for (const auto &answer : {u"failed"_s, u"activating"_s}) {
            AppForTests app({.startService = false, .serviceCommand = {u"echo"_s, answer}});
            QTest::qWait(100);
            QVERIFY(app.has(cannotContact));
        }
        AppForTests app({.startService = false, .serviceCommand = {u"/no/such/program"_s}});
        QTest::qWait(100);
        QVERIFY(app.has(cannotContact));
    }

    void comesBackWhenTheServiceIsLost() {
        AppForTests app(u"connected"_s);
        app.click(u"Connection details"_s);
        QTRY_COMPARE(app.route(), Route::ConnectionDetails);
        app.service.kill();
        QTRY_COMPARE(app.route(), Route::Launch);
        QCOMPARE(app.item(u"headline"_s)->property("text").toString(), QString());
        QVERIFY(!app.isEnabled(u"Account settings"_s));
        app.service.start();
        QTRY_COMPARE_WITH_TIMEOUT(app.route(), Route::Main, 20'000);
    }

    void explainsWhatToTry() {
        AppForTests app({.startService = false});
        app.click(u"Learn more"_s);
        QTRY_VERIFY(app.has(u"Restarting the Krtek background process"_s));
        QVERIFY(app.has(u"Disabling third party antivirus software"_s));
        app.press(Qt::Key_Escape);
        QTRY_VERIFY(!app.has(u"Restarting your computer"_s));
        QCOMPARE(app.focusName(), u"Learn more"_s);
        app.press(Qt::Key_Return);
        QTRY_VERIFY(app.has(u"Send problem report"_s));
        app.click(u"Send problem report"_s);
        QTRY_COMPARE(app.route(), Route::ProblemReport);
        app.press(Qt::Key_Escape);
        QTRY_COMPARE(app.route(), Route::Launch);
    }
};

QTEST_MAIN(LaunchTest)
#include "tst_launch.moc"
