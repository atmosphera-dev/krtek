// SPDX-License-Identifier: GPL-3.0-or-later
#include "desktop/update-page.h"

#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek;

class UpdatePageTest : public QObject {
    Q_OBJECT

private slots:
    void saysWhichVersionIsTheLatest() {
        const Catalog catalog;
        const auto page = desktop::updatePage({}, u"2026.5"_s, catalog);
        QVERIFY(!page.hasUpdate);
        QCOMPARE(page.versionText, u"Latest version: 2026.5"_s);
        QVERIFY(page.changes.isEmpty());
    }

    void showsWhatIsNew() {
        const Catalog catalog;
        const versions::VersionInfo info{
            .suggested = versions::Upgrade{.version = u"2027.1"_s, .changelog = {u"Faster"_s}}};
        const auto page = desktop::updatePage(info, u"2026.5"_s, catalog);
        QVERIFY(page.hasUpdate);
        QCOMPARE(page.versionText, u"Version 2027.1"_s);
        QCOMPARE(page.changes, QStringList{u"Faster"_s});
    }
};

QTEST_GUILESS_MAIN(UpdatePageTest)
#include "tst_update-page.moc"
