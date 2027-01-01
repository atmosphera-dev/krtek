// SPDX-License-Identifier: GPL-3.0-or-later
#include "settings/access-methods.h"

#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek;
using namespace krtek::settings;

namespace {

const Catalog catalog;

AccessMethods methods() {
    return {
        .direct = {.id = u"1"_s, .name = u"Direct"_s, .method = BuiltInMethod::Direct},
        .bridges = {.id = u"2"_s, .name = u"Bridges"_s, .method = BuiltInMethod::Bridges},
        .encryptedDnsProxy = {.id = u"3"_s, .method = BuiltInMethod::EncryptedDnsProxy},
        .domainFronting = {.id = u"4"_s, .method = BuiltInMethod::DomainFronting},
        .custom = {
            {.id = u"5"_s, .name = u"Mine"_s, .enabled = true, .method = Proxy(Shadowsocks())}}};
}

AccessMethodRow row(int position, const QString &idInUse = {},
                    const QHash<QString, AccessTest> &tests = {}) {
    return accessMethodRows(methods(), idInUse, tests, catalog).at(position);
}

} // namespace

class AccessMethodsTest : public QObject {
    Q_OBJECT

private slots:
    void showsTheBuiltInOnesFirst() {
        const auto rows = accessMethodRows(methods(), u"2"_s, {}, catalog);
        QStringList keys;
        for (const auto &row : rows)
            keys << row.key;
        QCOMPARE(keys, (QStringList{u"1"_s, u"2"_s, u"3"_s, u"4"_s, u"5"_s}));
        QCOMPARE(rows[1].name, u"Bridges"_s);
        QVERIFY(rows[1].isInUse && !rows[1].isOwn && !rows[1].isOn);
        QVERIFY(rows[4].isOwn && rows[4].isOn && !rows[4].isInUse);
    }

    void explainsTheBuiltInOnes() {
        QCOMPARE(row(0).helpIcon, u"language"_s);
        QCOMPARE(row(1).helpIcon, u"device-hub"_s);
        QCOMPARE(row(2).helpIcon, u"dns"_s);
        QCOMPARE(row(3).helpIcon, u"account-tree"_s);
        QVERIFY(row(4).helpIcon.isEmpty());
        for (int i = 0; i < 5; ++i)
            QCOMPARE(row(i).hasDnsWarning, i == 2);
        QCOMPARE(row(0).help.size(), 2);
        QCOMPARE(row(1).help.size(), 2);
        QCOMPARE(row(2).help.size(), 2);
        QCOMPARE(row(3).help.size(), 4);
        QCOMPARE(row(3).help.first(),
                 u"The app communicates with a Mullvad API server via Domain fronting."_s);
        QCOMPARE(row(4).help, QStringList());
    }

    void saysWhatTheTestFound_data() {
        QTest::addColumn<AccessTest>("test");
        QTest::addColumn<bool>("isInUse");
        QTest::addColumn<QString>("status");
        QTest::newRow("nothing") << AccessTest() << false << QString();
        QTest::newRow("in use") << AccessTest() << true << u"In use"_s;
        QTest::newRow("testing") << AccessTest{.isRunning = true} << true << u"Testing..."_s;
        QTest::newRow("reachable") << AccessTest{.isReachable = true} << true << u"API reachable"_s;
        QTest::newRow("unreachable")
            << AccessTest{.isReachable = false} << false << u"API unreachable"_s;
    }
    void saysWhatTheTestFound() {
        QFETCH(AccessTest, test);
        QFETCH(bool, isInUse);
        const auto shown = row(0, isInUse ? u"1"_s : QString(), {{u"1"_s, test}});
        QTEST(shown.status, "status");
        QCOMPARE(shown.isTesting, test.isRunning);
        QCOMPARE(shown.hasResult, test.isReachable.has_value());
        QCOMPARE(shown.isReachable, test.isReachable.value_or(false));
    }

    void findsAMethodByItsId() {
        QCOMPARE(findAccessMethod(methods(), u"2"_s)->name, u"Bridges"_s);
        QCOMPARE(findAccessMethod(methods(), u"5"_s)->name, u"Mine"_s);
        QVERIFY(!findAccessMethod(methods(), u"6"_s));
    }
};

QTEST_APPLESS_MAIN(AccessMethodsTest)
#include "tst_access-methods.moc"
