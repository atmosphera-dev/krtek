// SPDX-License-Identifier: GPL-3.0-or-later
#include "account-state.h"
#include "result.h"
#include "tunnel-state.h"

#include <QMetaEnum>
#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek;

class SourcesTest : public QObject {
    Q_OBJECT

private slots:
    // The service writes them to its log, so they stay those of the old app.
    void haveTheNamesOfTheOldApp() {
        using enum tunnel::DisconnectSource;
        QCOMPARE(tunnel::sourceText(DisconnectButton), u"desktop gui-disconnect-button"_s);
        QCOMPARE(tunnel::sourceText(ExpiredAccount), u"desktop gui-expired-account"_s);
        QCOMPARE(tunnel::sourceText(LoginUnblock), u"desktop gui-login-unblock"_s);
        QCOMPARE(tunnel::sourceText(DeviceRevoked), u"desktop gui-device-revoked"_s);
        QCOMPARE(tunnel::sourceText(QuitButton), u"desktop gui-quit-button"_s);
        QCOMPARE(tunnel::sourceText(TrayDisconnect), u"desktop tray-disconnect"_s);
        QCOMPARE(tunnel::sourceText(TrayDisconnectQuit), u"desktop tray-disconnect-quit"_s);
        QCOMPARE(account::sourceText(account::LogoutSource::LogoutButton),
                 u"desktop gui-logout-button"_s);
        QCOMPARE(account::sourceText(account::LogoutSource::DeviceRevoked),
                 u"desktop gui-device-revoked"_s);
    }

    void aResultIsAValueOrAnError() {
        const Result<QString, int> good = u"value"_s;
        const Result<QString, int> bad = 7;
        QVERIFY(good && good.isOk());
        QCOMPARE(good.value(), u"value"_s);
        QVERIFY(!bad);
        QCOMPARE(bad.error(), 7);
        QVERIFY(good != bad);
    }
};

QTEST_APPLESS_MAIN(SourcesTest)
#include "tst_sources.moc"
