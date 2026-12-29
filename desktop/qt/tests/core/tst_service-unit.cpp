// SPDX-License-Identifier: GPL-3.0-or-later
// From mullvad-cli/src/service.rs.
#include "desktop/service-unit.h"

#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek::desktop;

class ServiceUnitTest : public QObject {
    Q_OBJECT

private slots:
    void tellsAFailingServiceFromOneThatIsOff_data() {
        QTest::addColumn<QByteArray>("properties");
        QTest::addColumn<ServiceUnit>("unit");
        using enum ServiceUnit;
        QTest::newRow("failed") << "ActiveState=failed\nNRestarts=5\n"_ba << Failing;
        QTest::newRow("other order") << "NRestarts=5\nActiveState=failed\n"_ba << Failing;
        QTest::newRow("failed at once") << "ActiveState=failed\nNRestarts=0\n"_ba << Failing;
        // A slow one never reaches systemd's limit.
        QTest::newRow("restarts slowly") << "ActiveState=active\nNRestarts=3\n"_ba << Failing;
        QTest::newRow("restarts a lot") << "ActiveState=activating\nNRestarts=12\n"_ba << Failing;
        QTest::newRow("restarts once") << "ActiveState=activating\nNRestarts=1\n"_ba << Fine;
        QTest::newRow("runs") << "ActiveState=active\nNRestarts=0\n"_ba << Fine;
        QTest::newRow("off") << "ActiveState=inactive\nNRestarts=0\n"_ba << Off;
        QTest::newRow("no systemd") << QByteArray() << Fine;
    }

    void tellsAFailingServiceFromOneThatIsOff() {
        QFETCH(const QByteArray, properties);
        QTEST(readServiceUnit(properties), "unit");
    }
};

QTEST_APPLESS_MAIN(ServiceUnitTest)
#include "tst_service-unit.moc"
